# HardwareScope Architecture

This document describes the pure-Rust native architecture, GPUI UI layer, `SharedBackend` bridge, Tokio `MonitoringRuntime`, independent collector contract, SQLite schema & retention tiers, deterministic **Explain My PC** rules engine, and export redaction pipeline of **HardwareScope**.

---

## 1. High-Level System Overview

HardwareScope is a **100% pure-Rust** desktop application with **zero Node.js, zero webview, and zero IPC serialization overhead**. The GPU-accelerated native interface (`gpui 0.3.0` + `gpui_platform 0.3.0`, rendering via Direct3D 11 + DirectWrite on Windows) communicates directly in-process with `SharedBackend`, which coordinates a background Tokio `MonitoringRuntime`, bundled SQLite storage (`rusqlite`), the local rules engine, and the redacted report exporter.

### ASCII Architecture Diagram

```text
+------------------------------------------------------------------------------+
|               Native GPUI Desktop UI (gpui 0.3.0 / D3D11 + DirectWrite)      |
|  +----------------------------------+    +--------------------------------+  |
|  | Main Dashboard Window            |    | Compact Floating Mini Widget   |  |
|  | (src/ui/app.rs + src/ui/pages/)  |    | (src/ui/widget.rs)             |  |
|  | - 10 NavRoutes & 5 View Profiles |    | - WindowKind::Floating         |  |
|  | - 5 Overview Cards & Drill-Downs |    | - Selectable Metrics, Opacity  |  |
|  | - Export Modal & Dark/Light UI   |    | - Position Lock & 1s Refresh   |  |
|  +----------------+-----------------+    +---------------+----------------+  |
|                   |         In-Process Arc<SharedBackend> |                   |
|                   |        (src/ui/state.rs — Zero IPC)   |                   |
+-------------------+---------------------------------------+------------------+
                    v                                       v
+------------------------------------------------------------------------------+
|                    SharedBackend & Tokio MonitoringRuntime                   |
|                                                                              |
|  +------------------------------------------------------------------------+  |
|  | MonitoringRuntime (src/monitoring/scheduler.rs)                        |  |
|  | - Adaptive scheduler: 2s (CPU/RAM/IO), 5s (GPU), 15s (Battery),        |  |
|  |   15m (Storage SMART/NVMe), on-startup/change (Inventory)              |  |
|  | - 3x background throttling when main & widget windows are hidden       |  |
|  | - AtomicU64 snapshot_rev + watch::Sender + broadcast::Sender           |  |
|  | - Per-collector timeouts & isolation -> degraded_collectors            |  |
|  | - Graceful stop() flushing SQLite WAL checkpoint                       |  |
|  +---+--------------------+---------------------+---------------------+---+  |
|      |                    |                     |                     |      |
|      v                    v                     v                     v      |
|  +------------------------------------------------------------------------+  |
|  | Independent Hardware Providers (src/providers/)                        |  |
|  | - CPU & RAM: sysinfo + Win32 GlobalMemoryStatusEx / Performance Info   |  |
|  | - GPU: Windows DXGI + optional dynamic NVIDIA NVML (nvml-wrapper)      |  |
|  | - Storage: Volumes/throughput + NVMe Health Log (0x02) / SMART IOCTLs  |  |
|  | - Battery & Power: Win32 Power APIs & Battery IOCTLs                   |  |
|  | - Fans & Temps: Optional read-only sensor providers                    |  |
|  +-----------------------------------+------------------------------------+  |
|                                      |                                       |
|            +-------------------------+-------------------------+             |
|            v                                                   v             |
|  +--------------------------------------+  +------------------------------+  |
|  | Local Persistence (src/database/)    |  | Insights & Export            |  |
|  | SQLite via rusqlite (bundled, WAL)   |  | (src/insights/ & export.rs)  |  |
|  | - metrics (component + timestamp)    |  | - Explain My PC rules engine |  |
|  | - hardware_inventory (+ diffs)       |  | - Sustained window+cooldowns |  |
|  | - events (timeline + alerts)         |  | - Session comparator         |  |
|  | - settings (profiles, retention)     |  | - Redacted CSV/JSON/HTML     |  |
|  | - 24h raw / 7d 1m / 90d 1h rollups   |  |   exporter with live preview |  |
|  +--------------------------------------+  +------------------------------+  |
+------------------------------------------------------------------------------+
```

### Mermaid Component Diagram

```mermaid
flowchart TB
    subgraph UI["Native GPUI Layer (src/ui/ — gpui 0.3.0)"]
        Main["Main Dashboard\n(app.rs + 10 pages/)"]
        Widget["Floating Mini Widget\n(widget.rs)"]
        Backend["Arc<SharedBackend>\n(state.rs)"]
        Main --> Backend
        Widget --> Backend
    end

    subgraph Runtime["Tokio Background Runtime (src/monitoring/)"]
        Sched["MonitoringRuntime\n(Adaptive Scheduler + 3x Hidden Throttle)"]
        Pub["snapshot_rev (AtomicU64)\nwatch<HardwareSnapshot>\nbroadcast<TimelineEvent>"]
        Sched --> Pub
    end

    subgraph Providers["Independent Collectors (src/providers/)"]
        CPU["CPU & RAM\n(sysinfo + Win32)"]
        GPU["GPU\n(DXGI + Dynamic NVML)"]
        Storage["Storage\n(Volumes + NVMe 0x02 / SMART)"]
        Battery["Battery & Power\n(Win32 Power / IOCTL)"]
        Sensors["Optional Sensors\n(Read-Only)"]
    end

    subgraph Data["Local Persistence & Analysis"]
        DB[("SQLite (rusqlite WAL)\nmetrics | hardware_inventory\nevents | settings")]
        Rules["Explain My PC\n(Sustained Rules & Cooldowns)"]
        Export["Redacted Exporter\n(CSV / JSON / HTML)"]
    end

    Backend <-->|"live_snapshot / refresh / visibility / stop"| Sched
    Backend -->|"query / settings / history / comparison"| DB
    Backend -->|"explain_report"| Rules
    Backend -->|"export_preview / save_export"| Export

    Sched --> CPU & GPU & Storage & Battery & Sensors
    Sched -->|"Persist Samples, Inventory & Rollups"| DB
    Sched -->|"Evaluate Thresholds"| Rules
    Rules -->|"Record Timeline Events"| DB
    Export -->|"Read Snapshot, Inventory & Events"| DB
```

---

## 2. Independent Collector Contract

Every hardware data source in `src/providers/` adheres to a strict isolation and honesty contract defined in `src/models.rs`.

### Contract Guarantees
1. **Capability Declaration (`CollectorCapability`)**: Each collector reports its subsystem (`ComponentType`), provider source name, host support status, and whether elevated permissions are required.
2. **Typed Optional Readings (`MetricReading`)**:
   - `value: Option<f64>` — **never** `0.0` as a fallback for a missing or failed reading.
   - `unit: String` — explicit physical unit (`%`, `MHz`, `°C`, `W`, `MB`, `bytes/s`, `mWh`, `RPM`, etc.).
   - `source: String` — human-readable provider origin (e.g., `sysinfo`, `Windows DXGI`, `NVIDIA NVML`, `NVMe Health Log`).
   - `timestamp_ms: i64` — UTC Unix epoch timestamp in milliseconds.
   - `availability: Availability` — one of:
     - `Available`
     - `Unavailable`
     - `Unsupported`
     - `PermissionRequired`
     - `Error`
3. **Thread & Timeout Isolation**:
   - All hardware sampling executes on Tokio background tasks / blocking worker threads, completely decoupled from the GPUI render thread.
   - Slow or hung OS/driver calls are bounded by per-collector timeouts.
   - Any failing or timed-out collector appends its identifier to `HardwareSnapshot.degraded_collectors` without blocking other subsystems.
4. **Domain-Specific Honesty Rules**:
   - **Storage Health (`HealthStatus`)**: Strictly 4 states — `Normal`, `Attention`, `Warning`, `Unknown` — paired with a plain-language `health_reason`. Never invents drive health percentages or predicted failure dates.
   - **Battery Capacity Health**: `capacity_health_pct = (full_charge_capacity_mwh / design_capacity_mwh) * 100.0` only when both fields exist and pass sanity validation; otherwise omitted or flagged with `inconsistent_reading: true` and an explanatory `note`.
   - **Power Overlap**: `PowerSnapshot` includes an explicit `overlap_note` clarifying that battery discharge watts reflect total system draw while CPU/GPU package power represent overlapping subsets. Time-integrated energy is computed only when power units and sampling coverage are known.

---

## 3. Adaptive Polling Schedule & Background Throttling

`MonitoringRuntime` (`src/monitoring/scheduler.rs`) schedules each subsystem independently to balance live responsiveness with minimal idle CPU and disk writes:

| Subsystem | Default Interval | Settings Field | Hidden-Window Behavior (`reduce_when_hidden: true`) |
| --- | --- | --- | --- |
| **CPU, RAM & Disk Throughput** | `2 seconds` | `polling.cpu_ram_secs` | Slowed by **3x** when both dashboard and mini widget are hidden |
| **GPU Metrics** | `5 seconds` | `polling.gpu_secs` | Slowed by **3x** when hidden |
| **Battery & Power** | `15 seconds` | `polling.battery_secs` | Slowed by **3x** when hidden |
| **Storage Health (SMART / NVMe)** | `15 minutes` | `polling.storage_health_mins` | Low-frequency by design; avoids unnecessary drive wakeups |
| **Hardware Inventory** | Startup, device change, or manual refresh | Event-driven | Runs on startup, hardware change detection, or `refresh_now` |

### UI Reactivity Without Polling Overhead
- `MonitoringRuntime` increments an atomic `snapshot_rev: Arc<AtomicU64>` and publishes snapshots via `tokio::sync::watch::Sender<Option<HardwareSnapshot>>` (and events via `tokio::sync::broadcast::Sender<TimelineEvent>`).
- GPUI views (`HardwareScopeApp` and `MiniWidget`) run a lightweight 1-second background timer (`cx.background_executor().timer(...)`) and call `cx.notify()` only when `backend.snapshot_revision()` advances.
- On exit, `SharedBackend::stop()` shuts down all scheduler tasks and runs a SQLite WAL checkpoint cleanly.

---

## 4. SQLite Schema & Retention Tiers

All history, inventory, alerts, and user preferences are stored locally in a single SQLite database (`rusqlite` with `bundled` feature, WAL mode enabled for concurrent non-blocking reads).

### 4-Table Schema

| Table | Purpose | Key Indexes & Notes |
| --- | --- | --- |
| `metrics` | Time-series samples and rolled-up aggregates for CPU, GPU, RAM, storage, battery, power, and sensors | Composite index on `(component, timestamp_ms)` (and resolution tier) for fast range queries and session comparisons |
| `hardware_inventory` | Point-in-time snapshots of installed CPU, GPUs, RAM modules, physical drives, and battery metadata | Indexed by `captured_at_ms`; powers `InventoryDiff` (added/removed/changed hardware) and health-history wear/error deltas |
| `events` | Chronological `TimelineEvent` log of sustained alerts, hardware warnings, power transitions, and inventory changes | Indexed by `timestamp_ms` and `component_id`; stores structured `evidence` details |
| `settings` | Persisted `AppSettings` (active `ViewProfile`, `ThemeMode`, `WidgetSettings`, `PollingSettings`, `RetentionSettings`, `AlertThresholds`, `start_with_windows`) | Key-value JSON storage initialized with safe defaults on first launch |

### Tiered Retention & Pruning

A periodic compaction and pruning job maintains three configurable retention tiers (`RetentionSettings`):

| Tier | Resolution | Default Retention | Rollup Contents |
| --- | --- | --- | --- |
| **Raw** | Native collector cadence (2s–15m) | **24 hours** (`raw_hours: 24`) | Exact sampled values |
| **1-Minute Aggregates** | 1-minute buckets | **7 days** (`minute_days: 7`) | Min, average, max, and sample count per metric |
| **1-Hour Aggregates** | 1-hour buckets | **90 days** (`hourly_days: 90`) | Min, average, max, and sample count per metric |

Expired rows are rolled up into the coarser tier where applicable and pruned so database size remains bounded over months of continuous operation.

---

## 5. Deterministic Rules Engine (`Explain My PC`) & Cooldowns

The **Explain My PC** engine (`src/insights/rules.rs`) evaluates live history and snapshots using 100% local, deterministic logic.

### Design Rules
1. **Strict Category Separation (`InsightCategory`)**:
   - `Workload`: Sustained high CPU/RAM/GPU utilization, elevated GPU temperatures under load, active battery discharge correlated with concurrent load, and AC vs. battery session differences.
   - `HardwareHealth`: SMART/NVMe `Attention`/`Warning` statuses, drive wear or error-count deltas over time, battery capacity degradation or inconsistent firmware readings, and sensor limit proximity.
2. **Sustained Duration Windows & Dip Reset**:
   - Sustained rules walk history backwards from the newest sample while the threshold holds continuously (any dip, unavailable sample, or AC/DC transition breaks the streak) and trigger only once the continuous span meets the configured duration.
   - Once emitted, each `(rule_id, component_id)` enters a cooldown period before re-emitting to avoid flooding the timeline.
3. **Evidence-Backed Output (`ExplainReport` / `InsightItem`)**:
   - Every insight carries `title`, `explanation`, `severity`, `time_range`, `component_id`, and concrete `evidence` strings (observed readings, units, and top processes where relevant).
   - Never asserts unproven causation (e.g., correlates high draw with rapid battery drain without claiming an app caused permanent battery wear).

---

## 6. In-Process UI Shell, Multi-Window Design & Export Redaction

### Windows & Navigation (`src/ui/`)
- **Main Dashboard (`src/ui/app.rs`)**: Opens at `1280x820` (minimum `960x640`), rendering a fixed sidebar (`10` `NavRoute`s), profile/theme/action topbar, active page from `src/ui/pages/`, and optional Export Preview modal (`src/ui/components/export_modal.rs`).
- **Compact Floating Mini Widget (`src/ui/widget.rs`)**: Secondary `WindowKind::Floating` GPUI window displaying user-selected canonical metrics (`cpu_usage`, `ram_usage`, `gpu_usage`, `gpu_temp`, `drive_temp`, `battery_charge`, `battery_discharge`) with live opacity controls and position lock.
- **Native File & Clipboard Integration**: Uses GPUI `0.3.0`'s native `cx.prompt_for_new_path(...)`, `cx.reveal_path(...)`, and `cx.write_to_clipboard(...)` directly without external dialog crates.
- **Opt-In Windows Startup**: `SharedBackend::apply_windows_autostart` writes/removes `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\HardwareScope` using `windows::Win32::System::Registry` (per-user, zero admin requirement).

### `SharedBackend` API Surface (`src/ui/state.rs`)

| Method | Purpose |
| --- | --- |
| `live_snapshot()` / `snapshot_revision()` | Reads the latest `HardwareSnapshot` and monotonic revision counter |
| `capabilities()` | Lists `Vec<CollectorCapability>` across all registered providers |
| `metric_history(&HistoryQuery)` | Queries SQLite time-series across raw / 1-min / 1-hour tiers |
| `timeline_events(since_ms, limit)` | Reads persisted `TimelineEvent` records newest-first |
| `explain_report(window_minutes)` | Runs deterministic **Explain My PC** rules for the selected window |
| `inventory_and_diffs()` | Returns current `HardwareInventoryItem`s and persisted `InventoryDiff`s |
| `compare_sessions(&SessionCompareRequest)` | Compares two historical time windows side-by-side (`SessionComparison`) |
| `settings()` / `update_settings(AppSettings)` | Loads, validates, applies (incl. HKCU autostart), and persists settings |
| `export_preview(...)` / `save_export(...)` | Builds redacted CSV/JSON/HTML previews and writes reports locally |
| `trigger_refresh_async()` / `refresh_now()` | Triggers immediate out-of-band collection across providers |
| `set_window_visibility(bool)` / `set_widget_visibility(bool)` | Signals visibility transitions to engage/disengage 3x hidden throttling |
| `stop()` | Stops background tasks and checkpoints the SQLite WAL journal |

### Privacy & Redaction Boundary (`src/database/export.rs`)
Exports are governed by `ExportRedactionOptions`:
- `exclude_serial_numbers`: **`true` by default**
- `exclude_hostname`: **`true` by default**
- `exclude_volume_paths`: `false` by default (opt-in redaction)
- `exclude_process_names`: `false` by default (opt-in redaction)

Users review the exact formatted `ExportPreview` and `redacted_fields` list inside the Export Modal before copying or saving any file.
