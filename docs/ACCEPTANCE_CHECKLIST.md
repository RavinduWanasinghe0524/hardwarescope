# HardwareScope v0.1.0 Acceptance Checklist

This checklist defines the concrete verification criteria required before tagging and shipping **HardwareScope v0.1.0** on Windows (aligned with Specification Section 07).

---

## 1. Non-Admin Standard User Operation
- [ ] Application installs (user-scope NSIS or standard install) and launches cleanly under a **non-Administrator** Windows account without triggering any UAC elevation prompt.
- [ ] Core dashboard displays live CPU, RAM, GPU (Windows counters / NVML), storage volumes/throughput, and battery (on laptops) without errors.
- [ ] Any reading blocked by permissions (e.g., raw SATA SMART or privileged board sensors) displays `PermissionRequired` cleanly and never displays `0` or crashes the collector.

## 2. Desktop Systems Without Batteries
- [ ] Tested on a desktop PC or VM with no battery present.
- [ ] Battery card/section reports `present: false` / `Unsupported` cleanly with zero error banners or phantom `0%` battery health values.
- [ ] `Explain My PC` and `Power` views omit battery-only rules and do not emit false discharge alerts.

## 3. Multi-Drive & Mixed-Storage Setups
- [ ] Tested on a system with multiple storage types (e.g., NVMe + SATA SSD/HDD + external USB drive).
- [ ] Every physical drive and mounted volume is listed with accurate capacity, free/used bytes, and throughput.
- [ ] Drives exposing NVMe/SMART counters map strictly to `Normal`, `Attention`, or `Warning` with concrete counter evidence — **no invented health % or failure dates**.
- [ ] External USB or RAID drives that block SMART pass-through report health `Unknown` and `Unsupported`/`Unavailable` without degrading other drives.
- [ ] Health history records wear/error deltas across intervals without duplicating unchanged snapshots.

## 4. Multi-GPU & Unsupported GPU Handling
- [ ] Tested on hybrid integrated + dedicated GPU hardware (e.g., Intel/AMD iGPU + NVIDIA dGPU) and on a non-NVIDIA machine.
- [ ] Both integrated and dedicated GPUs appear independently with utilization, dedicated VRAM, and shared memory.
- [ ] On NVIDIA systems, dynamic `nvml.dll` loading populates temp, power, and clocks cleanly.
- [ ] On non-NVIDIA systems (AMD-only, Intel-only, or Microsoft Basic Display Adapter), absence of `nvml.dll` produces **zero errors** and degrades gracefully to Windows DXGI/PDH counters.

## 5. Provider Timeouts & Collector Failure Isolation
- [ ] Simulated slow or failing collector times out off the UI thread within its configured budget.
- [ ] Failed collector is surfaced in `HardwareSnapshot.degraded_collectors` with `Availability::Error`.
- [ ] All other collectors continue updating on schedule and the UI remains responsive (no frame freezes or deadlocks).

## 6. History Persistence, Aggregation & Retention Pruning
- [ ] Local SQLite database initializes automatically on first launch (`metrics`, `hardware_inventory`, `events`, `settings`) with expected indexes (`component` + `timestamp`).
- [ ] Tiered retention works and is verifiable via tests/fixtures:
  - Raw samples retained for `24 hours` (default).
  - 1-minute aggregates retained for `7 days` (default).
  - 1-hour aggregates retained for `90 days` (default).
- [ ] Configurable retention pruning deletes expired rows and prevents unbounded database growth.
- [ ] Timeline events, hardware inventory diffs, and session comparisons load accurately after app restart.

## 7. Unit Conversion & Data Honesty Audit
- [ ] Unit tests verify accurate conversions (bytes -> MB/GB, mWh/W, percentage bounds, interval throughput, and wear/error deltas).
- [ ] Battery estimated health equals `(full_charge_capacity_mwh / design_capacity_mwh) * 100.0` only when both values are present and valid.
- [ ] Inconsistent battery firmware readings (e.g., `full > design`, zero design capacity) set `inconsistent_reading: true` and show an explanatory note rather than misleading numbers.
- [ ] Audit confirms **no unavailable reading is coerced to `0`** anywhere in Rust models, TypeScript UI cards, charts, or exports.
- [ ] `Explain My PC` strictly separates `Workload` insights from `HardwareHealth` alerts, enforces sustained-threshold cooldowns, includes `evidence` + `time_range`, and never claims unproven causation.

## 8. Report Export & Privacy Redaction
- [ ] CSV, JSON, and HTML exports generate valid, readable output files.
- [ ] Live privacy preview (`generate_export_preview`) matches the exact content saved by `save_export_file`.
- [ ] By default, **serial numbers** (`exclude_serial_numbers: true`) and **hostnames** (`exclude_hostname: true`) are redacted from all exported formats.
- [ ] Toggling optional redaction flags (`exclude_volume_paths`, `exclude_process_names`) updates both preview and saved output accurately.

## 9. Desktop UX, Mini Widget, Tray & Clean Exit
- [ ] All 5 overview cards, drill-down views, Dark/Light/System themes, and 5 view profiles (`Everyday`, `Laptop`, `Gaming`, `Storage`, `Developer`) render cleanly at minimum (`960x640`) and default (`1280x820`) window sizes.
- [ ] Movable compact mini widget supports selectable metrics, always-on-top toggle, opacity adjustment, and position lock, and persists settings across restarts.
- [ ] System tray menu toggles dashboard, toggles mini widget, and exits cleanly.
- [ ] Opt-in Windows startup is **disabled by default** and cleanly adds/removes the startup entry when toggled.
- [ ] Exiting via tray or window close terminates all background polling tasks, flushes SQLite cleanly, and leaves zero orphaned processes or lock files.

## 10. Idle & Active Resource Footprint Measurement
- [ ] Measure CPU %, working set RAM (MB), and disk write activity over a 10-minute observation period:
  - Foreground dashboard open (active 2s/5s/15s polling).
  - Hidden / minimized to system tray (`reduce_when_hidden: true`) verifying polling throttles down noticeably.
  - Mini widget only visible.
- [ ] Record measured baseline figures in the release notes / QA log and confirm idle footprint stays lightweight with no memory leaks over repeated polling cycles.

## 11. Clean Windows Installer & Offline Verification
- [ ] Built NSIS (`.exe`) and/or MSI (`.msi`) installer from `npm run tauri build` or the GitHub Release workflow installs cleanly on a fresh Windows 10/11 test environment (with WebView2 present).
- [ ] Launch, browse all tabs, export a report, and close with **network adapters disabled** (100% offline verification, zero outbound network attempts).
- [ ] Uninstall cleanly removes application binaries, shortcuts, and any enabled startup entry without errors.

---

## Sign-Off Record

| Check Area | Tested Environment (OS / Hardware / User Role) | Result | Tester / Date |
| --- | --- | --- | --- |
| Non-Admin & Offline | | Pending | |
| Desktop (No Battery) | | Pending | |
| Multi-Drive & SMART/NVMe | | Pending | |
| Multi-GPU & Non-NVIDIA | | Pending | |
| Retention, Exports & UX | | Pending | |
| Clean Windows Installer | | Pending | |
