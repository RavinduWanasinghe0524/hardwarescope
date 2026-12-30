# HardwareScope v0.1.0 Acceptance Checklist

This checklist defines the concrete release verification criteria required before tagging and shipping **HardwareScope v0.1.0** as a standalone pure-Rust GPUI native binary on Windows.

---

## 1. Non-Admin Standard User Operation
- [ ] Standalone `hardwarescope.exe` launches and runs cleanly under a **non-Administrator** Windows user account without triggering any UAC elevation prompt.
- [ ] Core views display live CPU, RAM, GPU (DXGI / dynamic NVML), storage volumes/throughput, and battery (on laptops) without errors.
- [ ] Any permission-restricted sensor (e.g., raw SATA SMART or privileged board sensors) displays `Admin required` (`PermissionRequired`) cleanly and never displays `0` or crashes the app.
- [ ] Opt-in **Start with Windows** toggle cleanly writes and removes `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\HardwareScope` without Administrator privileges (and is disabled by default).

## 2. Desktop Systems Without Batteries
- [ ] Verified on a desktop PC or VM with no physical battery.
- [ ] Battery & Power page and Overview card display a clean desktop state (`No battery detected — desktop / AC-only system`, `Unsupported`) with zero error banners and no phantom `0%` battery health.
- [ ] `Explain My PC` omits battery-only discharge rules cleanly.

## 3. Multi-Drive & Mixed-Storage Setups
- [ ] Verified on hardware with multiple drives (e.g., NVMe + SATA SSD/HDD + external USB drive).
- [ ] All physical drives and mounted volumes display accurate capacity, free/used space, low-space badges, and live read/write throughput.
- [ ] Drives exposing NVMe Health Log (`0x02`) or SMART counters map strictly to 4-state `HealthStatus` (`Normal`, `Attention`, `Warning`, `Unknown`) with concrete counter evidence — **no invented health percentages or failure dates**.
- [ ] External USB or RAID drives blocking SMART pass-through report `Unknown` / `Unsupported` without degrading healthy drives.
- [ ] Health history records wear/error deltas over time without duplicating unchanged inventory snapshots.

## 4. Multi-GPU & Non-NVIDIA Handling
- [ ] Verified on hybrid integrated + dedicated GPU hardware (e.g., Intel/AMD iGPU + NVIDIA dGPU) and on a non-NVIDIA system.
- [ ] Multi-GPU switcher displays each adapter independently with vendor, source provenance (`NVIDIA NVML` vs. `Windows DXGI`), and VRAM metrics.
- [ ] On NVIDIA systems, dynamic `nvml.dll` loading populates utilization, temperature, power, and clocks cleanly.
- [ ] On non-NVIDIA systems (AMD-only, Intel-only, or Basic Display Adapter), absence of `nvml.dll` produces **zero errors** and degrades gracefully to DXGI with honest availability labels.

## 5. Provider Timeouts & Collector Failure Isolation
- [ ] A slow or failing collector times out off the GPUI render thread within its bounded timeout.
- [ ] Failed collector is reported in `HardwareSnapshot.degraded_collectors` with `Availability::Error`.
- [ ] All other collectors continue updating on schedule and the GPUI window stays smooth and responsive.

## 6. SQLite History, Aggregation, Retention & Clean WAL Exit
- [ ] Local SQLite database initializes automatically in WAL mode (`metrics`, `hardware_inventory`, `events`, `settings`) with `(component, timestamp_ms)` indexing.
- [ ] Tiered retention rollups and pruning pass automated tests and live verification:
  - Raw samples retained for `24 hours` (default).
  - 1-minute aggregates retained for `7 days` (default).
  - 1-hour aggregates retained for `90 days` (default).
- [ ] Timeline events, hardware inventory diffs, and session comparisons persist and reload accurately across restarts.
- [ ] Closing the app stops `MonitoringRuntime` cleanly, runs a SQLite WAL checkpoint, and leaves zero orphaned processes or uncheckpointed lock files.

## 7. Unit Conversion, Rules Engine & Data Honesty Audit
- [ ] Automated tests (`cargo test`) verify unit conversions (bytes/MB/GB, mWh/W, percentage bounds, throughput, wear/error deltas).
- [ ] Battery capacity health equals `(full_charge_capacity_mwh / design_capacity_mwh) * 100.0` only when both inputs are valid; inconsistent readings set `inconsistent_reading = true` with a visible warning banner.
- [ ] Audit confirms **no unavailable, `None`, `NaN`, or non-finite reading is formatted as `0`** in Rust models, GPUI cards, charts (must render explicit null gaps), mini widget, or exports.
- [ ] `Explain My PC` strictly separates `Workload` insights from `HardwareHealth` alerts, requires continuous sustained duration (mid-window dips reset duration), enforces cooldowns, includes `evidence` + `time_range`, and never claims unproven causation.

## 8. Report Export & Privacy Redaction
- [ ] CSV, JSON, and HTML exports generate valid, readable output via the native Export Modal.
- [ ] Live preview matches saved file and clipboard output byte-for-byte.
- [ ] By default, **serial numbers** (`exclude_serial_numbers: true`) and **hostnames** (`exclude_hostname: true`) are redacted across all three formats; Timeline/Inventory UI also masks serial numbers unless the user explicitly toggles reveal.
- [ ] Optional redaction flags (`exclude_volume_paths`, `exclude_process_names`) update both preview and saved output accurately.

## 9. Native GPUI UX, Floating Mini Widget & Offline Verification
- [ ] All 10 pages, 5 overview cards, Dark/Light/System themes, and 5 view profiles (`Everyday`, `Laptop`, `Gaming`, `Storage`, `Developer`) render crisply at both `960x640` minimum and `1280x820` default window sizes.
- [ ] Floating compact mini widget (`WindowKind::Floating`) supports all 7 canonical metric toggles, opacity adjustment, position lock, and persists settings across restarts.
- [ ] Runs **100% offline** with network adapters disabled — zero failed requests, zero telemetry, zero WebView/external runtime dependencies.

## 10. Idle & Active Resource Footprint Measurement
- [ ] Measure CPU %, private working set RAM (MB), and disk write rate over a 10-minute run of the `--release` binary:
  - Foreground dashboard open (2s/5s/15s polling).
  - Hidden/minimized window confirming **3x background throttling** reduces polling and CPU usage noticeably.
  - Mini widget only visible.
- [ ] Confirm low native memory footprint (no browser/WebView overhead) and zero memory growth across extended polling cycles.

## 11. Release Archive & Clean Windows Verification
- [ ] Release zip produced by `.github/workflows/release.yml` (`hardwarescope-v0.1.0-windows-x86_64.zip` containing `hardwarescope.exe`, `README.md`, `LICENSE`) extracts and runs cleanly on a fresh Windows 10/11 x64 machine without installing Node.js, Rust, or WebView2.
- [ ] SHA-256 checksum matches the uploaded release artifact.

---

## Sign-Off Record

| Check Area | Tested Environment (OS / Hardware / User Role) | Result | Tester / Date |
| --- | --- | --- | --- |
| Non-Admin, Autostart & Offline | | Pending | |
| Desktop (No Battery) | | Pending | |
| Multi-Drive & NVMe/SMART | | Pending | |
| Multi-GPU & Non-NVIDIA | | Pending | |
| Retention, WAL Exit & Exports | | Pending | |
| Release Binary & Idle Footprint | | Pending | |
