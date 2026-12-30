# HardwareScope

> **Understand your hardware at a glance.**

HardwareScope is an open-source, offline-first, account-free, Windows-first desktop hardware monitor built with **Rust**, **Tauri 2**, **TypeScript (React + Recharts)**, and **SQLite (`rusqlite`)**.

It is designed around **honest hardware observability**: every reading carries its unit, source, timestamp, and explicit availability status. HardwareScope never substitutes `0` for unavailable sensors, never invents drive health percentages or failure dates, and never phones home.

---

## Core Principles

- **Offline-first & zero telemetry**: No accounts, no cloud sync, no background analytics, and no outbound network requests. All history stays locally in SQLite.
- **Honest missing data**: Unavailable, unsupported, or permission-gated sensors are explicitly labeled (`Unavailable`, `Unsupported`, `PermissionRequired`, `Error`) — never silently displayed as `0`.
- **No fabricated predictions**: Storage reliability uses a transparent 4-state model (`Normal`, `Attention`, `Warning`, `Unknown`) backed by SMART/NVMe counters. Battery capacity health is computed strictly as `(full_charge_capacity / design_capacity) * 100` when both values are present and sane, with inconsistent firmware values flagged clearly.
- **Privacy-safe exports**: Diagnostic exports (CSV, JSON, HTML) exclude hardware serial numbers and hostnames by default and provide a live redaction preview before saving.
- **Low overhead & non-admin default**: Core monitoring runs without Administrator privileges, isolates collectors off the UI thread, and reduces polling frequency when the window is hidden.

---

## Features

- **Overview Dashboard & Drill-Downs**: 5 primary summary cards (CPU, GPU, Memory, Storage, Battery/Power) with dedicated detail views and **Dark / Light / System** themes.
- **Movable Compact Mini Widget**: Lightweight floating overlay with selectable metrics, always-on-top toggle, adjustable opacity, and position lock.
- **System Tray & Opt-In Startup**: Minimize to tray, quick tray actions, and optional Windows login startup (disabled by default).
- **Multi-GPU & Multi-Drive Support**: Monitors integrated + dedicated GPUs (Windows DXGI/PDH counters + optional dynamic NVIDIA NVML) and SATA, NVMe, HDD, and external drives with volume mapping.
- **Explain My PC (Local Rules Engine)**: Deterministic, offline rules engine that explains sustained system behavior with concrete evidence and time ranges — cleanly separating **Workload** activity from **Hardware Health** warnings, with sustained-threshold cooldowns to prevent noisy alerts.
- **History, Timeline & Session Comparisons**: Tiered SQLite storage (24h raw, 7d 1-minute aggregates, 90d hourly aggregates), drive wear/error deltas over time, hardware inventory snapshot diffs, and side-by-side session comparisons.
- **5 Built-In View Profiles**: `Everyday`, `Laptop`, `Gaming`, `Storage`, and `Developer`.
- **Redacted Exports**: Export system reports to **CSV**, **JSON**, or **HTML** with configurable privacy redaction and preview.

---

## Hardware Support Summary

| Subsystem | Standard Readings (Non-Admin) | Optional / Hardware-Dependent Readings | Notes |
| --- | --- | --- | --- |
| **CPU** | Model, physical cores, logical processors, total & per-core %, clock frequency, top processes | Package temperature, package power (W) | Temp/power depend on firmware or optional sensor providers |
| **GPU** | Multi-GPU enumeration (integrated + dedicated), utilization, dedicated/shared VRAM via Windows counters | Temp, board power, GPU/memory clocks via optional **NVIDIA NVML** | `nvml.dll` loaded dynamically; AMD/Intel native telemetry planned for Phase 5 |
| **Memory (RAM)** | Total, available, used, usage %, committed bytes, commit limit, history, top users | Physical DIMM/module details | Module metadata depends on firmware/SMBIOS exposure |
| **Storage** | Physical drives & volumes (SATA/NVMe/HDD/external), read/write throughput | SMART/NVMe temp, wear, error counters, power-on hours, NVMe health warnings | 4-state health (`Normal`, `Attention`, `Warning`, `Unknown`); some USB bridges/RAID block SMART |
| **Battery & Power** | Presence, charge %, AC/DC source, charging state, remaining time, design & full capacity, estimated health %, discharge W | Cycle count, CPU/GPU power comparisons | Desktops cleanly report no battery; inconsistent firmware values are flagged |
| **Fans & Temps** | Read-only sensor listings with name, value, limits, source, timestamp | Board/chassis fan RPM & thermal probes via optional providers | Fan speed control is out of scope for v1 |

See [docs/HARDWARE_SUPPORT.md](docs/HARDWARE_SUPPORT.md) for the complete API, provider, and permission matrix.

---

## Prerequisites (Windows Development)

To build and run HardwareScope from source on Windows 10/11:

1. **Node.js 22+** (includes `npm`) — [nodejs.org](https://nodejs.org/)
2. **Rust & Cargo** (stable toolchain, Edition 2021) — [rustup.rs](https://rustup.rs/)
3. **Microsoft C++ Build Tools** — Visual Studio 2022 Build Tools with the **"Desktop development with C++"** workload (MSVC compiler + Windows 10/11 SDK)
4. **Microsoft Edge WebView2 Runtime** — pre-installed on Windows 11 and modern Windows 10; otherwise available from Microsoft

> **Note:** NVIDIA drivers (`nvml.dll`) are **not** required to build or run HardwareScope. NVML is loaded dynamically at runtime when an NVIDIA GPU is present.

---

## Build, Run & Test Commands

```bash
# Install frontend dependencies
npm install

# Run the Vite frontend in browser preview mode (no Rust build required)
npm run dev

# Run the full Tauri desktop app in development mode
npm run tauri dev

# Frontend checks
npm run typecheck
npm test
npm run build

# Rust backend checks (from src-tauri/)
cd src-tauri
cargo fmt --check
cargo check --all-targets
cargo test
cd ..

# Build Windows desktop installers (NSIS & MSI)
npm run tauri build
```

Built installers are output under `src-tauri/target/release/bundle/`.

---

## Documentation

- [Architecture & Data Model](docs/ARCHITECTURE.md) — Collector contract, polling schedule, SQLite schema & retention tiers, rules engine, and Tauri IPC boundaries.
- [Hardware & Provider Support Matrix](docs/HARDWARE_SUPPORT.md) — API sources, NVIDIA NVML behavior, non-admin vs. elevated permissions, and hardware variance notes.
- [v0.1.0 Acceptance Checklist](docs/ACCEPTANCE_CHECKLIST.md) — Release verification criteria covering edge-case hardware, retention, redaction, and clean Windows install testing.
- [Contributing Guide](CONTRIBUTING.md) — Collector rules, data honesty standards, testing, and PR guidelines.

---

## Roadmap

- **Phase 1 — Windows Dashboard**: Core collectors (CPU, RAM, GPU, Battery, Storage), overview dashboard, drill-downs, and honest availability indicators.
- **Phase 2 — Hardware Detail**: Storage SMART/NVMe reliability (4-state health), dynamic NVIDIA NVML support, multi-drive and multi-GPU detail views.
- **Phase 3 — History & Insights**: Local SQLite storage with tiered retention, charts, event timeline, health/inventory diffs, deterministic **Explain My PC** rules engine, session comparisons, and redacted CSV/JSON/HTML exports.
- **Phase 4 — Desktop Release (`v0.1.0` target)**: System tray integration, movable compact mini widget, opt-in Windows startup, Dark/Light/System themes, view profiles, and Windows NSIS/MSI installers.
- **Phase 5 — Expansion**: Expanded motherboard/fan sensor providers, native AMD/Intel GPU telemetry, and Linux/macOS support.

---

## Repository Metadata (GitHub)

- **Repository name**: `hardwarescope`
- **Recommended GitHub topics**: `rust`, `tauri`, `hardware-monitor`, `system-monitor`, `windows`

---

## License

HardwareScope is open-source software licensed under the [MIT License](LICENSE).
