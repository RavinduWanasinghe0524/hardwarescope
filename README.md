# HardwareScope

> **Understand your hardware at a glance.**

HardwareScope is an open-source, offline-first, account-free, Windows-first desktop hardware monitor written in **100% pure Rust** using **GPUI (`gpui 0.3.0`)** for GPU-accelerated native rendering and **SQLite (`rusqlite`)** for local history.

It ships as a **single native executable** (`hardwarescope.exe`) with **zero browser engine, zero WebView2, zero Node.js, and zero telemetry**. Every reading carries its physical unit, provider source, timestamp, and explicit availability state — HardwareScope never substitutes `0` for unavailable sensors and never invents drive health percentages or failure dates.

---

## Core Principles

- **100% Pure-Rust Native UI**: GPU-accelerated desktop interface powered by GPUI (Direct3D 11 + DirectWrite on Windows) for crisp typography, low memory footprint, and instant startup.
- **Offline-first & zero telemetry**: No accounts, no cloud sync, no background analytics, and no outbound network requests. All history stays locally in SQLite.
- **Honest missing data**: Unavailable, unsupported, or permission-gated sensors are explicitly labeled (`Unavailable`, `Unsupported`, `PermissionRequired`, `Error`) — never silently displayed as `0`.
- **No fabricated predictions**: Storage reliability uses a transparent 4-state model (`Normal`, `Attention`, `Warning`, `Unknown`) backed by SMART/NVMe counters. Battery capacity health is computed strictly as `(full_charge_capacity / design_capacity) * 100` when both values are present and consistent, with inconsistent firmware values flagged clearly.
- **Privacy-safe exports**: Diagnostic exports (CSV, JSON, HTML) exclude hardware serial numbers and hostnames by default and provide a live redaction preview before saving or copying.
- **Non-admin default & low overhead**: Core monitoring runs without Administrator privileges, isolates collectors off the UI thread on Tokio, and applies 3x background throttling when windows are hidden.

---

## Features

- **Overview Dashboard & 10 Native Views**: Overview (5 clickable telemetry cards), CPU, GPU, RAM, Storage, Battery & Power, Sensors, Explain My PC, Timeline & Diffs, and Settings — with **Dark / Light / System** themes.
- **Floating Compact Mini Widget**: Native GPUI `WindowKind::Floating` overlay with 7 selectable canonical metrics, adjustable opacity, position lock, and live 1-second updates.
- **Opt-In Windows Startup**: Per-user `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` integration (disabled by default, requires no Administrator privileges).
- **Multi-GPU & Multi-Drive Support**: Monitors integrated + dedicated GPUs (Windows DXGI + optional dynamic NVIDIA NVML) and SATA, NVMe, HDD, and external drives with volume mapping.
- **Explain My PC (Local Rules Engine)**: Deterministic, offline rules engine that explains sustained system behavior with concrete evidence and time ranges — cleanly separating **Workload** activity from **Hardware Health** alerts, with sustained-threshold windows and cooldowns.
- **History, Timeline & Session Comparisons**: Tiered SQLite storage (24h raw, 7d 1-minute aggregates, 90d hourly aggregates), drive wear/error deltas over time, hardware inventory snapshot diffs, and side-by-side session comparisons.
- **5 Built-In View Profiles**: `Everyday`, `Laptop`, `Gaming`, `Storage`, and `Developer`.
- **Redacted Exports**: Export system reports to **CSV**, **JSON**, or **HTML** with configurable privacy redaction, live preview, clipboard copy, and local file save.

---

## Repository Structure

```text
hardwarescope/
├── Cargo.toml                  # Pure-Rust workspace & release profile (gpui 0.3.0, rusqlite, sysinfo, windows, nvml-wrapper)
├── assets/
│   └── icons/                  # Application icon assets
├── src/
│   ├── main.rs                 # GPUI application entrypoint & Tokio runtime bootstrap
│   ├── lib.rs                  # Library root & unit test suite
│   ├── models.rs               # Canonical hardware, snapshot, history, insight & settings contracts
│   ├── providers/              # Independent hardware collectors (CPU, GPU, RAM, Storage, Battery, Sensors)
│   ├── monitoring/             # Adaptive Tokio scheduler (2s/5s/15s/15m, 3x hidden throttling, WAL checkpoint)
│   ├── database/               # Bundled SQLite schema, tiered rollups, inventory diffs & redacted exporter
│   ├── insights/               # Deterministic Explain My PC rules engine, cooldowns & session comparator
│   └── ui/                     # Native GPUI shell, ThemePalette, SharedBackend, MiniWidget, components & 10 pages
├── tests/
│   └── integration_pipeline.rs # End-to-end persistence, retention, rules & export redaction tests
├── docs/
│   ├── ARCHITECTURE.md
│   ├── HARDWARE_SUPPORT.md
│   └── ACCEPTANCE_CHECKLIST.md
└── .github/workflows/
    ├── ci.yml                  # Pure-Rust Windows CI (fmt, check, test, release build)
    └── release.yml             # Tag-triggered Windows release packaging & GitHub Releases upload
```

---

## Hardware Support Summary

| Subsystem | Standard Readings (Non-Admin) | Optional / Hardware-Dependent Readings | Notes |
| --- | --- | --- | --- |
| **CPU** | Model, physical cores, logical processors, total & per-core %, clock frequency, top processes | Package temperature, package power (W) | Temp/power depend on firmware or optional sensor providers |
| **GPU** | Multi-GPU enumeration (integrated + dedicated), dedicated/shared VRAM via Windows DXGI | Utilization, temp, board power, GPU/memory clocks via optional **NVIDIA NVML** | `nvml.dll` loaded dynamically; AMD/Intel native telemetry planned for Phase 5 |
| **Memory (RAM)** | Total, available, used, usage %, committed bytes, commit limit (`GlobalMemoryStatusEx` / performance info), history, top users | Physical DIMM/module details | Module metadata depends on firmware/SMBIOS exposure |
| **Storage** | Physical drives & volumes (SATA/NVMe/HDD/external), read/write throughput | NVMe Health Log (`0x02`) & SMART counters (temp, wear, error counters, power-on hours, NVMe warnings) | 4-state health (`Normal`, `Attention`, `Warning`, `Unknown`); some USB bridges/RAID block SMART |
| **Battery & Power** | Presence, charge %, AC/DC source, charging state, remaining time, design & full capacity, estimated health %, discharge W | Cycle count, CPU/GPU power comparisons | Desktops cleanly report no battery; inconsistent firmware values are flagged |
| **Fans & Temps** | Read-only sensor listings with name, value, limits, source, timestamp | Board/chassis fan RPM & thermal probes via optional providers | Fan speed control is out of scope for v1 |

See [docs/HARDWARE_SUPPORT.md](docs/HARDWARE_SUPPORT.md) for the complete API, provider, and permission matrix.

---

## Prerequisites (Windows Development)

Building HardwareScope requires **only Rust and MSVC** — no Node.js, no npm, and no WebView2 SDK:

1. **Rust & Cargo** (stable toolchain, Rust `1.85+`, Edition 2021) — [rustup.rs](https://rustup.rs/)
2. **Visual Studio 2022 C++ Build Tools** with the **"Desktop development with C++"** workload (`MSVC` compiler + **Windows 10/11 SDK**)

> **Note:** NVIDIA drivers (`nvml.dll`) are **not** required to build or run HardwareScope. NVML is loaded dynamically at runtime when an NVIDIA GPU is present.

---

## Build, Run & Test Commands

```powershell
# Run in development mode
cargo run

# Formatting, type/lint check & full test suite (unit + integration)
cargo fmt --check
cargo check --all-targets
cargo test

# Build optimized standalone native release binary
cargo build --release
```

The standalone release binary is emitted at `target/release/hardwarescope.exe` (stripped, thin-LTO, size-optimized).

---

## Documentation

- [Architecture & Data Model](docs/ARCHITECTURE.md) — GPUI native architecture, `SharedBackend` & Tokio `MonitoringRuntime`, collector contract, polling schedule, SQLite schema & retention tiers, rules engine, and export redaction.
- [Hardware & Provider Support Matrix](docs/HARDWARE_SUPPORT.md) — Win32 APIs, `sysinfo`, dynamic NVIDIA NVML, HKCU autostart, non-admin vs. elevated permissions, and hardware variance notes.
- [v0.1.0 Acceptance Checklist](docs/ACCEPTANCE_CHECKLIST.md) — Release verification criteria for the native GPUI binary covering edge-case hardware, retention, redaction, WAL exit, and idle resource footprint.
- [Contributing Guide](CONTRIBUTING.md) — Data-honesty rules, collector contract, GPUI UI conventions, testing, and PR hygiene.

---

## Roadmap

- **Phase 1 — Windows Dashboard**: Core collectors (CPU, RAM, GPU, Battery, Storage), overview dashboard, drill-downs, and honest availability indicators.
- **Phase 2 — Hardware Detail**: Storage SMART/NVMe reliability (4-state health), dynamic NVIDIA NVML support, multi-drive and multi-GPU detail views.
- **Phase 3 — History & Insights**: Local SQLite storage with tiered retention, native charts, event timeline, health/inventory diffs, deterministic **Explain My PC** rules engine, session comparisons, and redacted CSV/JSON/HTML exports.
- **Phase 4 — Native GPUI Desktop Release (`v0.1.0` target)**: Pure-Rust GPUI multi-window app (main dashboard + floating mini widget), opt-in HKCU Windows startup, Dark/Light/System themes, 5 view profiles, and standalone Windows release archives.
- **Phase 5 — Expansion**: Expanded motherboard/fan sensor providers, native AMD/Intel GPU telemetry, system tray integration, and Linux/macOS support.

---

## Repository Metadata (GitHub)

- **Repository name**: `hardwarescope`
- **Recommended GitHub topics**: `rust`, `gpui`, `hardware-monitor`, `system-monitor`, `windows`

---

## License

HardwareScope is open-source software licensed under the [MIT License](LICENSE).
