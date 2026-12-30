# HardwareScope Architecture

This document describes the system architecture, collector contract, polling schedule, SQLite persistence & retention tiers, deterministic **Explain My PC** rules engine, and Tauri 2 IPC boundaries of **HardwareScope**.

---

## 1. High-Level System Overview

HardwareScope is an offline-first desktop application composed of a **React + TypeScript** UI layer (two webview windows: main dashboard and compact floating mini widget) communicating over **Tauri 2 IPC** with a **Rust** backend that owns hardware collection, local SQLite storage, insight evaluation, and redacted report generation.

### ASCII Architecture Diagram

```text
+------------------------------------------------------------------------------+
|                       Frontend (React 18 + TypeScript + Recharts)            |
|  +----------------------------------+    +--------------------------------+  |
|  | Main Dashboard (index.html)      |    | Compact Mini Widget            |  |
|  | - 5 Overview Cards & Drill-Downs |    | (widget.html)                  |  |
|  | - Timeline, Insights & Exports   |    | - Always-on-top, Opacity, Lock |  |
|  | - 5 Profiles & Dark/Light Themes |    | - Selectable Live Metrics      |  |
|  +----------------+-----------------+    +---------------+----------------+  |
|                   |         src/lib/tauri.ts             |                   |
+-------------------+--------------------------------------+-------------------+
                    |   Tauri 2 IPC (Commands + Events)    |
                    v                                      v
+------------------------------------------------------------------------------+
|                         Rust Backend (src-tauri/)                            |
|                                                                              |
|  +------------------------------------------------------------------------+  |
|  | Tauri Shell, System Tray, Multi-Window Manager & Autostart Integration |  |
|  +-----------------------------------+------------------------------------+  |
|                                      |                                       |
|  +-----------------------------------v------------------------------------+  |
|  | Monitoring Orchestrator (src-tauri/src/monitoring/)                    |  |
|  | - Adaptive per-subsystem scheduler (2s / 5s / 15s / 15m / on-change)   |  |
|  | - Hidden-window throttling (reduce_when_hidden)                        |  |
|  | - Per-collector timeout & failure isolation -> degraded_collectors     |  |
|  +---+--------------------+---------------------+---------------------+---+  |
|      |                    |                     |                     |      |
|      v                    v                     v                     v      |
|  +------------------------------------------------------------------------+  |
|  | Independent Hardware Providers (src-tauri/src/providers/)              |  |
|  | - CPU & RAM: sysinfo + Win32 Performance / Memory APIs                 |  |
|  | - GPU: Windows DXGI/PDH counters + optional dynamic NVIDIA NVML        |  |
|  | - Storage: Windows volumes/throughput + IOCTL SMART/NVMe health        |  |
|  | - Battery & Power: Win32 Power APIs / IOCTL battery queries            |  |
|  | - Fans & Temps: Optional read-only sensor providers                    |  |
|  +-----------------------------------+------------------------------------+  |
|                                      |                                       |
|            +-------------------------+-------------------------+             |
|            v                                                   v             |
|  +--------------------------------------+  +------------------------------+  |
|  | Local Persistence (database/)        |  | Insights & Export (insights/)|  |
|  | SQLite via rusqlite (bundled)        |  | - Explain My PC rules engine |  |
|  | - metrics (component + timestamp)    |  | - Sustained window+cooldowns |  |
|  | - hardware_inventory (+ diffing)     |  | - Session comparator         |  |
|  | - events (timeline + alerts)         |  | - Redacted CSV/JSON/HTML     |  |
|  | - settings (profiles, retention)     |  |   exporter with preview      |  |
|  +--------------------------------------+  +------------------------------+  |
+------------------------------------------------------------------------------+
```

### Mermaid Component Diagram

```mermaid
flowchart TB
    subgraph UI["Frontend (WebView2 / React + Recharts)"]
        Main["Main Dashboard (index.html)"]
        Widget["Compact Mini Widget (widget.html)"]
        IPCClient["Typed IPC Bridge (src/lib/tauri.ts)"]
        Main --> IPCClient
        Widget --> IPCClient
    end

    subgraph Core["Rust Backend (Tauri 2)"]
        Tray["Tray & Window Manager"]
        Orch["Monitoring Orchestrator (Off UI Thread)"]
        subgraph Providers["Independent Collectors"]
            CPU["CPU & RAM Provider"]
            GPU["GPU Provider (DXGI/PDH + Dynamic NVML)"]
            Storage["Storage & SMART/NVMe Provider"]
            Battery["Battery & Power Provider"]
            Sensors["Optional Fan & Temp Provider"]
        end
        DB[("SQLite (rusqlite)\nmetrics | hardware_inventory\nevents | settings")]
        Rules["Explain My PC\n(Deterministic Rules & Cooldowns)"]
        Export["Redacted Exporter\n(CSV / JSON / HTML)"]
    end

    IPCClient <-->|"Commands & hardwarescope:// Events"| Tray
    IPCClient <-->|"invoke()"| Orch
    IPCClient <-->|"invoke()"| DB
    IPCClient <-->|"invoke()"| Rules
    IPCClient <-->|"invoke()"| Export

    Orch --> CPU & GPU & Storage & Battery & Sensors
    Orch -->|"Persist Samples & Inventory"| DB
    Orch -->|"Evaluate Thresholds"| Rules
    Rules -->|"Record Timeline Events"| DB
    Export -->|"Read Snapshot & History"| DB
```

---

## 2. Independent Collector Contract

Every hardware data source in `src-tauri/src/providers/` implements a strict isolation and honesty contract modeled in `src-tauri/src/models.rs` and mirrored 1:1 in `src/types/hardware.ts`.

### Contract Guarantees
1. **Capability Declaration (`CollectorCapability`)**: Each collector reports its subsystem (`ComponentType`), provider source name, whether it is available on the host, whether elevated permissions are needed, and its nominal polling cadence.
2. **Typed Optional Readings (`MetricReading`)**:
   - `value: Option<f64>` — **never** `0.0` as a fallback for a missing or failed reading.
   - `unit: String` — explicit physical unit (`%`, `MHz`, `°C`, `W`, `MB`, `bytes/s`, `mWh`, `RPM`, etc.).
   - `source: String` — human-readable provider origin (e.g., `Windows PDH`, `NVIDIA NVML`, `NVMe IOCTL`).
   - `timestamp_ms: i64` — UTC Unix epoch timestamp in milliseconds.
   - `availability: Availability` — one of:
     - `Available`
     - `Unavailable`
     - `Unsupported`
     - `PermissionRequired`
     - `Error`
3. **Thread & Timeout Isolation**:
   - All polling runs on background Tokio tasks / blocking worker pools, completely off the UI thread.
   - Slow or hung OS/driver calls are bounded by per-collector timeouts.
   - A failed or timed-out collector appends its name to `HardwareSnapshot.degraded_collectors` without blocking other subsystems.
4. **Domain-Specific Honesty Rules**:
   - **Storage Health (`HealthStatus`)**: Strictly 4 states — `Normal`, `Attention`, `Warning`, `Unknown` — with a plain-language `health_reason`. Never invents drive health percentages or estimated failure dates.
   - **Battery Health**: `capacity_health_pct = (full_charge_capacity_mwh / design_capacity_mwh) * 100.0` only when both fields exist and pass sanity validation; otherwise omitted or flagged with `inconsistent_reading: true` and an explanatory `note`.
   - **Power Overlap**: `PowerSnapshot` carries an explicit `overlap_note` explaining that battery discharge watts represent total system draw while CPU/GPU package power represent overlapping subsets. Time-integrated energy is only computed when units and sampling coverage are known.

---

## 3. Polling Schedule & Background Throttling

The Monitoring Orchestrator schedules each subsystem independently to balance responsiveness against low CPU and disk overhead:

| Subsystem | Default Interval | Settings Field | Hidden-Window Behavior (`reduce_when_hidden: true`) |
| --- | --- | --- | --- |
| **CPU, RAM & Disk Throughput** | `2 seconds` | `polling.cpu_ram_secs` | Throttled to a slower cadence when both dashboard and widget are hidden |
| **GPU Metrics** | `5 seconds` | `polling.gpu_secs` | Throttled when hidden |
| **Battery & Power** | `15 seconds` | `polling.battery_secs` | Maintained or relaxed modestly for background discharge tracking |
| **Storage Health (SMART / NVMe)** | `15 minutes` | `polling.storage_health_mins` | Unchanged (already low-frequency, avoids waking idle disks unnecessarily) |
| **Hardware Inventory** | Startup, device change, or manual refresh | Event-driven | Only runs on startup, hardware change, or `refresh_now` |

The frontend notifies the backend of visibility transitions via `set_window_visibility` so background CPU usage stays minimal when minimized to the system tray.

---

## 4. SQLite Schema & Retention Tiers

All historical and configuration data is stored locally in a single SQLite database managed by `rusqlite` (compiled with the `bundled` feature so no system SQLite DLL is required).

### Tables

| Table | Purpose | Key Indexes & Notes |
| --- | --- | --- |
| `metrics` | Time-series samples and rolled-up aggregates for CPU, GPU, RAM, storage, battery, power, and sensors | Composite index on `(component, timestamp_ms)` (and resolution tier) for fast range queries and session comparisons |
| `hardware_inventory` | Point-in-time inventory snapshots of installed CPU, GPUs, RAM modules, drives, and battery metadata | Indexed by `captured_at_ms`; powers `InventoryDiff` (added/removed/changed hardware) and health-history wear/error deltas |
| `events` | Chronological `TimelineEvent` log of sustained alerts, hardware warnings, power source transitions, and inventory changes | Indexed by `timestamp_ms` and `component_id`; stores structured `evidence` payloads |
| `settings` | Persisted application settings (`AppSettings`), active `ViewProfile`, theme, widget config, alert thresholds, and retention/polling rules | Key-value / JSON document storage with schema defaults on first launch |

### Tiered Retention & Pruning

To keep long-term history useful while bounding disk growth, a periodic compaction and pruning job maintains three configurable retention tiers (`RetentionSettings`):

| Tier | Resolution | Default Retention | Rollup Contents |
| --- | --- | --- | --- |
| **Raw** | Native collector cadence (2s–15m) | **24 hours** (`raw_hours: 24`) | Exact sampled values |
| **1-Minute Aggregates** | 1-minute buckets | **7 days** (`minute_days: 7`) | Min, average, max, and sample count per metric |
| **1-Hour Aggregates** | 1-hour buckets | **90 days** (`hourly_days: 90`) | Min, average, max, and sample count per metric |

Records older than each tier's configured window are aggregated into the next coarser tier (where applicable) and pruned cleanly.

---

## 5. Deterministic Rules Engine (`Explain My PC`) & Cooldowns

The **Explain My PC** engine (`src-tauri/src/insights/`) evaluates live snapshots and SQLite history using 100% local, deterministic rules — no cloud APIs, no stochastic claims.

### Design Rules
1. **Strict Category Separation (`InsightCategory`)**:
   - `Workload`: Transient or sustained usage patterns (e.g., high CPU/GPU/RAM pressure, elevated disk throughput, high battery discharge paired with active processes, AC vs. battery performance/power differences).
   - `HardwareHealth`: Physical reliability or sensor warnings (e.g., SMART/NVMe `Attention`/`Warning` status, rising drive wear or error-count deltas over an interval, battery capacity degradation or inconsistent firmware values, thermal limit proximity).
2. **Sustained Thresholds & Cooldowns**:
   - Alerts require a condition to persist across a sustained evaluation window rather than firing on single-sample spikes.
   - Once emitted, each `(rule_id, component_id)` enters a cooldown window before re-emitting to avoid flooding the `events` timeline.
3. **Evidence-Backed Output (`ExplainReport` / `InsightItem`)**:
   - Every insight carries a human-readable `title`, `explanation`, `severity`, `time_range`, `component_id`, and concrete `evidence` strings (actual observed values, units, and top processes where relevant).
   - Correlates concurrent signals transparently without claiming unproven causation (e.g., notes high GPU/CPU draw during fast battery drain without claiming an app caused permanent battery wear).

---

## 6. Tauri 2 IPC Boundaries & Multi-Window Shell

### Windows
Configured in `src-tauri/tauri.conf.json` (identifier `dev.hardwarescope.app`):
- **`main`** (`index.html`): Primary dashboard (`1280x820`, minimum `960x640`), supports Dark/Light/System themes and 5 view profiles (`Everyday`, `Laptop`, `Gaming`, `Storage`, `Developer`).
- **`widget`** (`widget.html`): Compact floating mini widget (`300x260`, frameless/transparent, `alwaysOnTop: true`, hidden by default at startup), supports selectable metrics, opacity control, and position locking.
- **System Tray**: Provides quick toggle for dashboard visibility, mini widget visibility, and clean application exit.

### IPC Commands (`invoke`)

| Command | Direction | Description |
| --- | --- | --- |
| `get_live_snapshot` | UI -> Backend | Returns the latest `HardwareSnapshot` including `capabilities` and `degraded_collectors` |
| `get_capabilities` | UI -> Backend | Returns `Vec<CollectorCapability>` for all registered providers |
| `get_metric_history` | UI -> Backend | Queries `HistorySeries` for a component/metric over a time window across retention tiers |
| `get_timeline_events` | UI -> Backend | Queries recorded `TimelineEvent` items filtered by window or severity |
| `get_explain_report` | UI -> Backend | Runs deterministic **Explain My PC** rules for a selected window and returns `ExplainReport` |
| `get_inventory_and_diffs` | UI -> Backend | Returns current `HardwareInventoryItem` list plus historical `InventoryDiff` changes |
| `compare_sessions` | UI -> Backend | Compares two time windows (e.g., AC vs. battery or two workload sessions) returning `SessionComparison` |
| `get_settings` | UI -> Backend | Loads persisted `AppSettings` |
| `update_settings` | UI -> Backend | Validates and persists updated `AppSettings` (polling, retention, thresholds, profile, theme, autostart) |
| `generate_export_preview` | UI -> Backend | Generates an in-memory `ExportPreview` (CSV/JSON/HTML) applying `ExportRedactionOptions` |
| `save_export_file` | UI -> Backend | Writes the redacted export to a user-selected local path |
| `toggle_widget_window` | UI -> Backend | Shows or hides the compact floating mini widget window |
| `set_widget_options` | UI -> Backend | Updates mini widget always-on-top, opacity, position lock, and visible metrics |
| `set_window_visibility` | UI -> Backend | Informs the orchestrator whether UI windows are visible so background throttling can engage |
| `refresh_now` | UI -> Backend | Triggers an immediate out-of-band refresh across collectors and inventory |

### IPC Events (Backend -> UI)

| Event Name | Payload | Purpose |
| --- | --- | --- |
| `hardwarescope://snapshot` | `HardwareSnapshot` | Pushes updated live readings to open dashboard and widget windows |
| `hardwarescope://event` | `TimelineEvent` | Streams newly triggered sustained workload or hardware-health events to the UI |

### Privacy & Redaction Boundary
Exports are controlled by `ExportRedactionOptions`:
- `exclude_serial_numbers`: **`true` by default**
- `exclude_hostname`: **`true` by default**
- `exclude_volume_paths`: `false` by default (opt-in redaction)
- `exclude_process_names`: `false` by default (opt-in redaction)

Users inspect `ExportPreview` (including the explicit `redacted_fields` list) before writing any report to disk.
