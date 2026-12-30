# Contributing to HardwareScope

Thank you for your interest in contributing to **HardwareScope**. This guide explains our engineering principles, collector contract, testing expectations, and pull request workflow.

---

## Core Engineering Principles

HardwareScope is built on **trustworthy, offline-first hardware observability**. Every contribution must uphold these rules:

### 1. Honest Missing-Data Rules
- **Never substitute `0` for unavailable readings.** If a sensor cannot be read, return `None` (`null` in TypeScript) alongside an explicit `Availability` state:
  - `Available` — reading succeeded and passed basic validation.
  - `Unavailable` — sensor exists or is expected, but no valid sample was returned right now.
  - `Unsupported` — hardware, OS, or driver does not expose this capability (e.g., battery on a desktop PC, SMART over an unsupported USB bridge).
  - `PermissionRequired` — reading requires Administrator elevation or a privileged provider.
  - `Error` — collector encountered a timeout or runtime failure.
- Every reading must include its **unit**, **source**, and **timestamp (`timestamp_ms`)**.

### 2. No Fabricated Predictions or Opaque Scores
- **Storage health** must use the 4-state model: `Normal`, `Attention`, `Warning`, or `Unknown`, backed by concrete SMART/NVMe counter evidence. Never invent drive health percentages or estimated failure dates.
- **Battery capacity health** is computed strictly as `(full_charge_capacity / design_capacity) * 100.0` only when both values are present and logically consistent. Flag inconsistent readings (e.g., `full > design`, zero capacity, impossible spikes) explicitly via `inconsistent_reading` and explanatory notes.
- **Correlation is not causation**: Insights may correlate high resource draw with battery discharge over a time window, but must never claim an application *caused* battery wear or hardware degradation.
- **Power & energy integrity**: Only compute time-integrated energy when power units and sampling coverage are known. Always disclose overlapping power domains (e.g., total battery discharge vs. CPU/GPU package power).

### 3. Privacy & Offline-First Guarantee
- Do not add telemetry, analytics, update-check phone-homes, or external API calls.
- Exclude hardware **serial numbers** and **hostnames** by default from exported/shared reports (`ExportRedactionOptions`).

### 4. Read-Only Scope for v1
- HardwareScope v1 is strictly read-only. Do not add fan curve control, overclocking, voltage modification, or registry/firmware write operations.

---

## Collector Contract

All hardware collectors live in `src-tauri/src/providers/` and are coordinated by `src-tauri/src/monitoring/`.

When adding or modifying a collector:
1. **Declare Capabilities**: Expose a `CollectorCapability` describing what the collector provides, its source name, whether it is supported on the current machine, and whether elevation is required.
2. **Respect Polling Intervals**: Match the polling cadence for your subsystem (CPU/RAM/throughput `2s`, GPU `5s`, Battery `15s`, Storage health `15m`, Inventory on startup/device change) and honor reduced polling when the app window is hidden.
3. **Isolate Off the UI Thread**: Collectors must execute asynchronously off the UI/Tauri main thread with bounded timeouts.
4. **Fail Gracefully**: A failing or slow collector must never block or crash other collectors. Record timeouts/failures in `degraded_collectors` and return explicit `Availability::Error` states.
5. **Stay Non-Admin Safe**: Never assume Administrator privileges and never trigger a UAC elevation prompt during startup or normal polling.
6. **Dynamic Optional Libraries**: Vendor libraries such as `nvml.dll` must be loaded dynamically at runtime and degrade cleanly on machines without that vendor's hardware.

---

## Keeping Contracts in Sync

Canonical data structures live in two mirrored files:
- Rust backend: `src-tauri/src/models.rs`
- TypeScript frontend: `src/types/hardware.ts`

Whenever you change a struct, enum variant, Tauri command signature, or event payload:
1. Update both `src-tauri/src/models.rs` and `src/types/hardware.ts` in the same PR.
2. Update IPC wrappers and browser-preview mock data in `src/lib/tauri.ts`.
3. Update `docs/HARDWARE_SUPPORT.md` and `docs/ARCHITECTURE.md` if new sensors, providers, or IPC commands are introduced.

---

## Local Verification & Testing

Before opening a pull request, run all frontend and backend checks locally:

```bash
# Frontend
npm run typecheck
npm test
npm run build

# Rust backend
cd src-tauri
cargo fmt --check
cargo check --all-targets
cargo test
```

### What Tests Should Cover
Because real hardware varies widely across developer machines and CI runners, write deterministic unit tests using fixtures/mocks for:
- **Missing or absent hardware**: Desktop systems without batteries, systems without NVIDIA GPUs, drives without SMART access.
- **Data honesty**: Confirm unavailable readings stay `None`/`null` (never coerced to `0`), and inconsistent battery capacities set `inconsistent_reading = true`.
- **Unit conversions**: Bytes/MB/GB, mWh/W, percentage bounds, and time-interval deltas.
- **Rules engine & cooldowns**: Confirm sustained thresholds trigger after the required window, respect cooldowns, and separate `Workload` insights from `HardwareHealth` alerts.
- **SQLite retention & pruning**: Verify raw -> 1-minute -> 1-hour aggregation and pruning behavior.
- **Export redaction**: Verify serial numbers and hostnames are stripped by default in CSV, JSON, and HTML outputs.

---

## Pull Request Hygiene

- **Keep PRs focused**: One logical feature, provider, or bug fix per PR.
- **Explain hardware testing**: In your PR description, list the Windows version, CPU/GPU/storage setup, and privilege level (standard user vs. Administrator) used to test your changes.
- **No generated artifacts**: Do not commit `node_modules/`, `dist/`, `src-tauri/target/`, or local `.db`/`.sqlite` files.
- **CI must be green**: All checks in `.github/workflows/ci.yml` (`typecheck`, `test`, `build`, `cargo fmt --check`, `cargo check`, `cargo test`) must pass before merge.
