# Contributing to HardwareScope

Thank you for your interest in contributing to **HardwareScope**. HardwareScope is a **100% pure-Rust** native desktop hardware monitor built with **GPUI (`gpui 0.3.0`)** and **SQLite (`rusqlite`)**.

This guide covers our engineering principles, collector contract, GPUI UI conventions, local verification commands, and pull request hygiene.

---

## Core Engineering Principles

Every contribution must uphold these non-negotiable data-honesty and privacy rules:

### 1. Honest Missing-Data Rules
- **Never substitute `0` for unavailable readings.** If a sensor cannot be read, return `None` alongside an explicit `Availability` state in `src/models.rs`:
  - `Available` — reading succeeded and passed validation.
  - `Unavailable` — sensor is expected, but no valid sample was returned right now.
  - `Unsupported` — hardware, OS, or driver does not expose this capability (e.g., battery on a desktop PC, SMART on a blocked USB bridge).
  - `PermissionRequired` — reading requires Administrator elevation or a privileged provider.
  - `Error` — collector timed out or encountered a runtime error.
- Every `MetricReading` must carry its **unit**, **source**, and **timestamp (`timestamp_ms`)**.
- UI formatters (`src/ui/components/formatters.rs`) must never render `None`, `NaN`, non-finite, or non-`Available` values as `"0%"`, `"0 °C"`, or `"0 W"`.

### 2. No Fabricated Predictions or Opaque Scores
- **Storage health** must use the 4-state `HealthStatus` model: `Normal`, `Attention`, `Warning`, or `Unknown`, backed by concrete SMART/NVMe counter evidence. Never invent drive health percentages or estimated failure dates.
- **Battery capacity health** is computed strictly as `(full_charge_capacity / design_capacity) * 100.0` only when both values are present and consistent. Flag inconsistent firmware values (e.g., `full > design`, zero design capacity) explicitly via `inconsistent_reading = true` and an explanatory `note`.
- **Correlation is not causation**: Insights may correlate high resource draw with battery discharge over a time window, but must never claim an application *caused* battery wear or hardware degradation.
- **Power & energy integrity**: Only compute time-integrated energy when power units and sampling coverage are known. Always disclose overlapping power domains (e.g., total battery discharge vs. CPU/GPU package power).

### 3. Privacy & Offline-First Guarantee
- Do not add telemetry, analytics, update-check phone-homes, or outbound network calls.
- Exclude hardware **serial numbers** (`exclude_serial_numbers: true`) and **hostnames** (`exclude_hostname: true`) by default in exported reports (`ExportRedactionOptions`).

### 4. Read-Only Scope for v1
- HardwareScope v1 is strictly read-only. Do not add fan curve control, overclocking, voltage modification, or firmware write operations.

---

## Collector Contract

All hardware collectors live in `src/providers/` and are scheduled by `src/monitoring/scheduler.rs`.

When adding or modifying a collector:
1. **Declare Capabilities**: Expose a `CollectorCapability` describing the subsystem (`ComponentType`), source name, support status, and whether elevation is required.
2. **Respect Adaptive Polling**: Align with subsystem cadences (CPU/RAM/throughput `2s`, GPU `5s`, Battery `15s`, Storage health `15m`, Inventory on startup/device change) and honor 3x hidden-window throttling.
3. **Isolate Off the UI Thread**: Collectors run asynchronously on the Tokio runtime with bounded timeouts — never block the GPUI render thread.
4. **Fail Gracefully**: A slow or failing collector must never block other collectors. Record failures in `HardwareSnapshot.degraded_collectors` and emit explicit `Availability::Error` states.
5. **Stay Non-Admin Safe**: Never assume Administrator privileges and never trigger a UAC prompt at launch or during polling.
6. **Dynamic Vendor Libraries**: Libraries like `nvml.dll` must be loaded dynamically at runtime and degrade cleanly when absent.

---

## GPUI (`0.3.0`) UI Conventions

All native UI code lives under `src/ui/`:
- `src/ui/theme.rs`: `ThemePalette` (`Copy`) with `Rgba` tokens for Dark and Light themes plus semantic `health_colors`, `severity_colors`, and `availability_colors` helpers. Always pair status dots with clear text labels.
- `src/ui/state.rs`: `NavRoute`, `SharedBackend` (pure-Rust bridge to `Database` and `MonitoringRuntime`), and `UiState`.
- `src/ui/components/`: Reusable GPU-rendered formatters, badges, progress bars, metric cards, telemetry charts (with explicit null gaps for unavailable points), and export preview modal.
- `src/ui/pages/`: The 10 dashboard pages dispatched by `render_active_page(...)`.
- `src/ui/widget.rs`: Compact floating mini widget (`WindowKind::Floating`).

When editing GPUI views:
- Always attach `.id("unique-id")` or `.id(("prefix", idx))` before `.on_click(...)`, `.overflow_y_scroll()`, or tooltips (`StatefulInteractiveElement`).
- Use `cx.listener(move |this, _ev, _window, cx| { ...; cx.notify(); })` with `move` closures so captured state is `'static`.
- Keep heavy I/O and hardware polling off the render loop — trigger refreshes asynchronously via `backend.trigger_refresh_async()` and let the background snapshot revision timer call `cx.notify()`.
- Always use the formatters in `src/ui/components/formatters.rs` to preserve missing-data honesty across every page and widget.

---

## Local Verification & Testing

Run the full Rust verification suite before opening a pull request:

```powershell
cargo fmt --check
cargo check --all-targets
cargo test
```

For release-mode verification:

```powershell
cargo build --release
```

### What Tests Should Cover
Because physical hardware varies widely across developer machines and CI runners, write deterministic tests using fixtures/mocks covering:
- **Missing or absent hardware**: Desktop systems without batteries, non-NVIDIA GPUs, drives without SMART access.
- **Data honesty**: Confirm unavailable readings stay `None` (never coerced to `0`) and inconsistent battery readings set `inconsistent_reading = true`.
- **Unit conversions**: Bytes/MB/GB, mWh/W, percentage bounds, and interval deltas.
- **Rules engine & cooldowns**: Confirm sustained threshold windows, mid-window dips resetting duration, cooldown suppression, and strict `Workload` vs. `HardwareHealth` separation.
- **SQLite retention & pruning**: Verify raw -> 1-minute -> 1-hour rollups, pruning, and clean WAL checkpoint on shutdown.
- **Export redaction**: Verify serial numbers and hostnames are stripped by default in CSV, JSON, and HTML outputs.

---

## Pull Request Hygiene

- **Keep PRs focused**: One logical feature, provider, UI page, or bug fix per PR.
- **Document hardware testing**: Note the Windows version, CPU/GPU/storage configuration, and user privilege level (standard user vs. Administrator) used for manual checks.
- **Update docs when contracts change**: Update `docs/HARDWARE_SUPPORT.md` or `docs/ARCHITECTURE.md` whenever adding new sensors, providers, or schema changes.
- **No build artifacts**: Never commit `target/` or local `.db`/`.db-wal`/`.db-shm` files.
- **CI must be green**: All checks in `.github/workflows/ci.yml` (`cargo fmt --check`, `cargo check --all-targets`, `cargo test`, `cargo build --release`) must pass before merge.
