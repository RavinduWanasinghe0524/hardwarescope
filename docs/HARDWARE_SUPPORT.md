# Hardware & Provider Support Matrix

HardwareScope targets **Windows 10 and Windows 11 (x86_64)** first as a pure-Rust native GPUI binary, combining `sysinfo`, direct Win32 APIs (`windows` crate), optional dynamic **NVIDIA NVML** (`nvml-wrapper`), and optional read-only sensor providers.

Because Windows hardware varies widely across OEM laptops, motherboards, SSD controllers, USB enclosures, and drivers, not every sensor exists on every system. HardwareScope always reports **what is actually exposed** rather than fabricating values.

---

## Availability States

Every reading surfaces an explicit `Availability` state alongside its `source`, `unit`, and `timestamp_ms`:

| State | Meaning | UI Treatment |
| --- | --- | --- |
| `Available` | Sensor read succeeded and passed validation | Value + unit displayed normally |
| `Unavailable` | Sensor is normally supported, but no valid sample is currently exposed | Shown as `Unavailable` (never `0`) with source context |
| `Unsupported` | Hardware, OS, or driver lacks this capability (e.g., battery on a desktop, SMART on a blocked USB bridge) | Clearly labeled `Unsupported` |
| `PermissionRequired` | Access denied without Administrator privileges or a privileged provider | Labeled `Admin required`; app never forces UAC |
| `Error` | Collector timed out or hit a runtime error | Recorded in `degraded_collectors` without blocking other subsystems |

---

## Detailed Subsystem Support Matrix

### 1. CPU

| Reading | Primary Source / API | Non-Admin Support | Notes & Variance |
| --- | --- | --- | --- |
| Model name, physical cores, logical processors | `sysinfo` / Win32 System Information | Yes | Consistently available across Intel & AMD CPUs |
| Total & per-core utilization (%) | `sysinfo` / Windows performance counters | Yes | Sampled every `2s` (default) |
| Clock frequency (MHz) | `sysinfo` / Win32 CPU info | Yes | Reflects OS-reported frequency; per-core turbo granularity varies by firmware |
| Top CPU processes | `sysinfo` process enumeration | Yes (current user; some system process details restricted) | Process names optionally redacted in exports |
| Package temperature (°C) | Optional sensor provider / ACPI thermal zones | Varies (often requires optional provider or elevation) | Frequently `Unavailable` or `PermissionRequired` on standard accounts |
| Package power (W) | Optional sensor provider (RAPL / vendor MSR) | Varies (often requires optional provider or elevation) | Never estimated or substituted with `0` |

---

### 2. GPU (Multi-GPU: Integrated + Dedicated)

HardwareScope enumerates **all** active adapters (e.g., Intel/AMD integrated GPU + NVIDIA/AMD dedicated GPU) independently.

| Reading | Windows DXGI (`Win32_Graphics_Dxgi`) | Optional NVIDIA NVML (`nvml.dll`) | AMD / Intel Native Telemetry | Non-Admin Support |
| --- | --- | --- | --- | --- |
| Adapter name, vendor, integrated vs. dedicated | Yes (DXGI) | Yes | Planned (Phase 5) | Yes |
| Dedicated VRAM total / used (MB) | Yes (DXGI adapter description / memory) | Yes (live used & total) | Planned (Phase 5) | Yes |
| Shared system GPU memory (MB) | Yes (DXGI) | Supplemental | Planned (Phase 5) | Yes |
| GPU utilization (%) | Partial / OS-dependent | **Yes (NVIDIA)** | Planned (Phase 5) | Yes |
| GPU temperature (°C) | Not exposed by DXGI | **Yes (NVIDIA)** | Planned (Phase 5 — ADL/ADLX, IGCL) | Yes (with NVIDIA driver) |
| Board power draw (W) | Not exposed by DXGI | **Yes (NVIDIA)** | Planned (Phase 5) | Yes (with NVIDIA driver) |
| Core / memory clocks (MHz) | Not exposed by DXGI | **Yes (NVIDIA)** | Planned (Phase 5) | Yes (with NVIDIA driver) |

**Dynamic NVML Loading:**
- HardwareScope uses `nvml-wrapper`, which resolves `nvml.dll` dynamically at runtime.
- On machines without NVIDIA GPUs or drivers, NVML cleanly degrades without errors while Windows DXGI continues enumerating integrated/AMD/Intel adapters.
- Microsoft Basic Display Adapters and virtualized GPUs cleanly label unsupported fields as `Unsupported` or `Unavailable`.

---

### 3. Memory (RAM)

| Reading | Primary Source / API | Non-Admin Support | Notes & Variance |
| --- | --- | --- | --- |
| Total, available, used, usage (%) | `sysinfo` + Win32 `GlobalMemoryStatusEx` | Yes | Sampled every `2s` |
| Committed bytes & commit limit | Win32 `GetPerformanceInfo` (`Win32_System_Performance`) | Yes | Tracks virtual memory commit pressure separately from physical RAM |
| Top memory processes | `sysinfo` process enumeration | Yes | Ranked by resident memory / working set |
| Physical DIMM / module info | SMBIOS / OS firmware tables when exposed | Usually Yes (firmware-dependent) | Soldered laptop RAM or restricted BIOS tables may omit module details |

---

### 4. Storage & Reliability (SATA, NVMe, HDD, External)

| Reading | Primary Source / API | Non-Admin Support | Notes & Variance |
| --- | --- | --- | --- |
| Volumes (mount point, label, filesystem, total/free/used) | `sysinfo` / Win32 Volume APIs | Yes | Mapped to parent drives with low-space badges |
| Physical drives (model, interface, media type, capacity) | Win32 `IOCTL_STORAGE_QUERY_PROPERTY` (`Win32_System_Ioctl`) | Yes | Distinguishes NVMe, SATA, HDD, and removable/external drives |
| Read / write throughput (bytes/s) | Windows storage / disk counters | Yes | Sampled every `2s` |
| NVMe Health Info Log (`Log Page 0x02`: temp, percentage used/wear, media errors, power-on hours, critical warnings) | Win32 `DeviceIoControl` (`IOCTL_STORAGE_QUERY_PROPERTY` / `StorageDeviceProtocolSpecificProperty`) | Often Yes on modern Windows 10/11 inbox NVMe driver; some controllers require Admin | Sampled every `15m` to avoid excess controller traffic |
| SATA / HDD SMART attributes | Win32 `DeviceIoControl` SMART/ATA pass-through | Often requires Administrator privileges or vendor driver support | USB enclosures & hardware RAID controllers frequently block SMART -> reported as `Unsupported` / `Unknown` |
| Serial numbers | Storage device descriptor | Yes (when exposed) | Masked in Timeline/Inventory UI by default and **excluded by default** from exported reports |

#### 4-State Drive Health Mapping
HardwareScope **never invents drive health percentages or predicted failure dates**:
- **`Normal`**: SMART/NVMe counters are available and within nominal limits (no critical warnings, low wear, no elevated error deltas).
- **`Attention`**: Counters indicate elevated wear, rising error deltas over time, or sustained elevated drive temperature.
- **`Warning`**: Explicit NVMe critical warning flags, imminent SMART failure indicators, or severe media/uncorrectable error counts.
- **`Unknown`**: SMART/NVMe counters are unavailable, unsupported (e.g., USB bridge), or permission-gated.

---

### 5. Battery & Power

| Reading | Primary Source / API | Non-Admin Support | Notes & Variance |
| --- | --- | --- | --- |
| Battery presence, charge %, AC/DC source, charging state, remaining time | Win32 `GetSystemPowerStatus` / `Win32_System_Power` | Yes | Desktop PCs cleanly report `present: false` and `Unsupported` |
| Design capacity (mWh), full charge capacity (mWh) | Win32 Battery IOCTLs (`IOCTL_BATTERY_QUERY_INFORMATION`) | Yes | Firmware-reported; converted only when units are known |
| Estimated capacity health (%) | Derived: `(full_charge_capacity / design_capacity) * 100` | Yes | Computed only when both inputs are valid; inconsistent readings (`full > design` or `design == 0`) set `inconsistent_reading = true` with an explanatory note |
| Discharge / charge rate (W) | Win32 Battery IOCTLs (`IOCTL_BATTERY_QUERY_STATUS`) | Yes | Some laptops only report rate while discharging on battery |
| Cycle count | Win32 Battery IOCTLs | Yes (firmware-dependent) | Many laptop OEMs omit cycle count in ACPI — shown honestly when unavailable |
| Power summary & overlap | Battery W + optional CPU/GPU W | Yes (for available domains) | Explicitly discloses domain overlap; time-integrated energy computed only when units & coverage are known |

---

### 6. Fans, Temperatures & Windows Integration

| Capability | Primary Source / API | Non-Admin Support | Notes |
| --- | --- | --- | --- |
| Read-only temperature, fan, power & voltage sensors | Optional sensor providers / ACPI thermal zones when exposed | Depends on provider | Each reading displays name, value, limit, availability, source, and timestamp |
| Fan speed control / curves | **Out of scope for v1** | N/A | HardwareScope v1 is strictly read-only |
| Opt-in Start with Windows | Win32 Registry `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` (`Win32_System_Registry`) | **Yes (per-user)** | Disabled by default; adds/removes only the current user's `HardwareScope` Run entry |

---

## Non-Admin vs. Elevated Permission Summary

HardwareScope runs under a **standard (non-Administrator) Windows account** by default and never prompts for UAC elevation.

| Capability | Standard User (Default) | Running as Administrator |
| --- | --- | --- |
| Full GPUI Dashboard, Charts, History, Explain My PC, Exports, Floating Mini Widget | Full support | Full support |
| CPU usage, RAM, commit charge, top processes, volume usage, disk throughput | Full support | Full support |
| Multi-GPU DXGI enumeration & dynamic NVIDIA NVML telemetry | Full support | Full support |
| Battery charge, capacities, discharge W, health estimate | Full support | Full support |
| Opt-in Windows startup (`HKCU\...\Run`) | Full support | Full support |
| NVMe Health Log (`0x02`) via inbox Windows driver | Supported on most NVMe drives | Full support |
| Raw SATA SMART pass-through (`DeviceIoControl`) | Often returns `PermissionRequired` | Supported (if controller allows pass-through) |
| Low-level motherboard SuperIO / MSR CPU package power & fan sensors | Often `PermissionRequired` or `Unavailable` | Supported when a compatible optional sensor provider is active |

---

## Hardware Variance Expectations

- **OEM Laptop Firmware**: Some laptops pause discharge-rate reporting on AC power, omit cycle counts, or expose only one ACPI thermal zone. HardwareScope displays explicit availability labels instead of guessing.
- **External USB Drives & RAID Arrays**: Many USB-to-SATA/NVMe bridges and RAID controllers hide SMART/NVMe logs from Windows. Volumes and throughput remain visible while drive health stays `Unknown`.
- **Hybrid Graphics Laptops**: Idle dedicated GPUs may enter low-power sleep states; HardwareScope honors the `5s` GPU interval and 3x hidden-window throttling.
- **Virtual Machines**: VMs generally lack physical batteries, SMART logs, and motherboard fan/temp sensors; unsupported subsystems degrade cleanly without errors.
