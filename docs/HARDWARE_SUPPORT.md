# Hardware & Provider Support Matrix

HardwareScope targets **Windows 10 and Windows 11 (x86_64)** first, using native Windows APIs, `sysinfo`, optional dynamic NVIDIA NVML, and optional read-only sensor providers.

Because Windows hardware spans thousands of OEM laptops, motherboards, SSD controllers, USB enclosures, and driver versions, not every sensor exists on every machine. HardwareScope always reports **what is actually exposed** rather than fabricating numbers.

---

## Availability States

Every reading surfaces an explicit `Availability` state alongside its `source`, `unit`, and `timestamp_ms`:

| State | Meaning | UI Treatment |
| --- | --- | --- |
| `Available` | Sensor read succeeded and passed sanity validation | Value + unit displayed normally |
| `Unavailable` | Sensor is normally supported, but no valid sample is currently exposed | Shown as unavailable (never `0`) with source context |
| `Unsupported` | Hardware, OS, or driver lacks this capability (e.g., battery on a desktop, SMART on a blocked USB bridge) | Clearly labeled as unsupported |
| `PermissionRequired` | Access denied without Administrator privileges or privileged provider | Labeled as requiring elevation; app never forces UAC |
| `Error` | Collector timed out or hit a runtime error | Recorded in `degraded_collectors` without affecting other cards |

---

## Detailed Subsystem Support Matrix

### 1. CPU

| Reading | Primary Source / API | Non-Admin Support | Notes & Variance |
| --- | --- | --- | --- |
| Model name, physical cores, logical processors | `sysinfo` / Win32 System Info | Yes | Consistently available across Intel & AMD CPUs |
| Total & per-core utilization (%) | `sysinfo` / Windows PDH | Yes | Sampled every `2s` (default) |
| Clock frequency (MHz) | `sysinfo` / Windows performance info | Yes | Reflects OS-reported nominal/current frequency; turbo precision varies by firmware |
| Top CPU processes | `sysinfo` process enumeration | Yes (current user; some system process paths restricted) | Process names optionally redacted in exports |
| Package temperature (°C) | Optional sensor provider / ACPI thermal zones | Varies (often requires optional provider or elevation) | Frequently `Unavailable` or `PermissionRequired` on standard accounts without a sensor driver |
| Package power (W) | Optional sensor provider (RAPL / vendor MSR) | Varies (often requires optional provider or elevation) | Never guessed when unavailable |

---

### 2. GPU (Multi-GPU: Integrated + Dedicated)

HardwareScope enumerates **all** active adapters (e.g., Intel/AMD integrated GPU + NVIDIA/AMD dedicated GPU) independently.

| Reading | Windows DXGI / PDH Counters | Optional NVIDIA NVML (`nvml.dll`) | AMD / Intel Native Telemetry | Non-Admin Support |
| --- | --- | --- | --- | --- |
| Adapter name, vendor, integrated vs. dedicated | Yes (DXGI) | Yes | Planned (Phase 5) | Yes |
| GPU utilization (%) | Yes (PDH GPU Engine counters) | Yes | Planned (Phase 5) | Yes |
| Dedicated VRAM used & total (MB) | Yes (DXGI / PDH Adapter Memory) | Yes | Planned (Phase 5) | Yes |
| Shared system GPU memory (MB) | Yes (DXGI / PDH) | Supplemental | Planned (Phase 5) | Yes |
| GPU temperature (°C) | Not generally exposed via standard PDH | **Yes (NVIDIA)** | Planned (Phase 5 — ADL/ADLX, IGCL) | Yes (with NVIDIA driver) |
| Board power draw (W) | Not generally exposed via standard PDH | **Yes (NVIDIA)** | Planned (Phase 5) | Yes (with NVIDIA driver) |
| Core / memory clocks (MHz) | Not generally exposed via standard PDH | **Yes (NVIDIA)** | Planned (Phase 5) | Yes (with NVIDIA driver) |

**Dynamic NVML Loading:**
- HardwareScope uses `nvml-wrapper`, which dynamically resolves `nvml.dll` at runtime.
- On machines without NVIDIA GPUs or without NVIDIA drivers installed, the NVML collector cleanly reports `Unsupported` and falls back to Windows DXGI/PDH counters without errors.
- Basic/headless Microsoft Basic Display Adapters cleanly mark unsupported telemetry as `Unsupported` or `Unavailable`.

---

### 3. Memory (RAM)

| Reading | Primary Source / API | Non-Admin Support | Notes & Variance |
| --- | --- | --- | --- |
| Total, available, used, usage (%) | `sysinfo` / Win32 `GlobalMemoryStatusEx` | Yes | Sampled every `2s` |
| Committed bytes & commit limit | Win32 `GetPerformanceInfo` | Yes | Tracks virtual memory commit pressure separately from physical RAM |
| Top memory processes | `sysinfo` process enumeration | Yes | Ranked by working set / resident memory |
| Physical DIMM / module info (speed, slots, form factor) | SMBIOS / WMI (`Win32_PhysicalMemory`) when exposed | Usually Yes (firmware-dependent) | Soldered laptop RAM or restricted OEM BIOS tables may omit part numbers or individual sticks |

---

### 4. Storage & Reliability (SATA, NVMe, HDD, External)

| Reading | Primary Source / API | Non-Admin Support | Notes & Variance |
| --- | --- | --- | --- |
| Volumes (mount point, label, filesystem, total/free/used) | `sysinfo` / Win32 Volume APIs | Yes | Mapped to parent physical drives where exposed |
| Physical drives (model, interface, media type, capacity) | Windows Storage / `IOCTL_STORAGE_QUERY_PROPERTY` | Yes | Distinguishes NVMe, SATA, HDD, and removable/external drives |
| Read / write throughput (bytes/s) | Windows PDH PhysicalDisk counters | Yes | Sampled every `2s` |
| NVMe Health Info Log (temp, percentage used/wear, error counters, power-on hours, critical warnings) | Win32 `DeviceIoControl` (`IOCTL_STORAGE_QUERY_PROPERTY` — `StorageDeviceProtocolSpecificProperty`) | Often Yes on modern Windows 10/11 NVMe inbox driver; some controllers require Admin | Sampled every `15m` to avoid excess controller traffic |
| SATA / HDD SMART attributes | Win32 `DeviceIoControl` SMART/ATA pass-through | Often requires Administrator privileges or vendor driver support | USB-to-SATA/NVMe enclosures and hardware RAID controllers frequently block SMART pass-through -> reported as `Unsupported` / `Unknown` |
| Serial numbers | Storage device descriptor | Yes (when exposed) | **Excluded by default** from exported/shared reports |

#### 4-State Drive Health Mapping
HardwareScope **never invents drive health percentages or predicted failure dates**. Instead, drives are classified strictly into:
- **`Normal`**: SMART/NVMe counters are available and within nominal thresholds (no critical warnings, low wear, no elevated uncorrectable errors).
- **`Attention`**: Counters indicate early wear or non-critical anomalies (e.g., high wear threshold reached, rising error delta, elevated sustained drive temperature).
- **`Warning`**: Explicit NVMe critical warning bits, imminent SMART failure flags, or severe error counters detected.
- **`Unknown`**: SMART/NVMe counters are unavailable, unsupported (e.g., USB bridge), or permission-gated.

---

### 5. Battery & Power

| Reading | Primary Source / API | Non-Admin Support | Notes & Variance |
| --- | --- | --- | --- |
| Battery presence, charge %, AC/DC source, charging state, remaining time | Win32 `GetSystemPowerStatus` / `CallNtPowerInformation` | Yes | Desktop PCs cleanly report `present: false` and `Unsupported` |
| Design capacity (mWh), full charge capacity (mWh) | Win32 IOCTL Battery (`IOCTL_BATTERY_QUERY_INFORMATION`) | Yes | Firmware-reported; some OEMs report `mWh` vs `mAh` (converted only when voltage/units are known) |
| Estimated capacity health (%) | Derived: `(full_charge_capacity / design_capacity) * 100` | Yes | Computed only when both inputs are valid; inconsistent readings (e.g., `full > design` or `design == 0`) set `inconsistent_reading: true` with an explanatory note |
| Discharge / charge rate (W) | Win32 IOCTL Battery (`IOCTL_BATTERY_QUERY_STATUS`) | Yes | Some laptops only report rate while discharging on battery |
| Cycle count | Win32 IOCTL Battery (`BatteryInformation`) | Yes (firmware-dependent) | Many laptop OEMs return `0` or omit cycle count in ACPI — treated honestly when unsupported |
| Power comparison & energy totals | Combined Battery W + optional CPU/GPU W | Yes (for available domains) | Explicitly discloses domain overlap; time-integrated energy computed only when units and coverage are known |

---

### 6. Fans & Temperatures (Optional Providers)

| Reading | Primary Source / API | Non-Admin Support | Notes & Variance |
| --- | --- | --- | --- |
| Sensor name, value, unit, limits, source, timestamp | Optional read-only sensor providers (e.g., ACPI thermal zones, WMI, optional local LibreHardwareMonitor bridge) | Depends on provider | Many consumer motherboards & laptops lock SuperIO/EC registers behind kernel drivers |
| Fan speed control / curves | **Out of scope for v1** | N/A | HardwareScope v1 is strictly read-only |

---

## Non-Admin vs. Elevated Permission Summary

HardwareScope is designed to **run as a standard (non-Administrator) Windows user** by default and never triggers a UAC prompt at launch.

| Capability | Standard User (Default) | Running as Administrator |
| --- | --- | --- |
| Overview Dashboard, Charts, History, Explain My PC, Exports, Mini Widget, Tray | Full support | Full support |
| CPU usage, RAM, commit charge, top processes, volume usage, disk throughput | Full support | Full support |
| Multi-GPU DXGI/PDH counters & NVIDIA NVML telemetry | Full support | Full support |
| Battery charge, capacities, discharge W, health estimate | Full support | Full support |
| NVMe health via inbox Windows storage driver | Supported on most NVMe drives | Full support |
| Raw SATA SMART pass-through (`SMART_RCV_DRIVE_DATA` / ATA IOCTLs) | Often returns `PermissionRequired` | Supported (if controller allows pass-through) |
| Low-level motherboard SuperIO / MSR CPU package power & fan sensors | Often `PermissionRequired` or `Unavailable` | Supported when a compatible optional sensor provider is enabled |

---

## Hardware Variance Expectations

- **OEM Laptop Firmware**: Some laptops throttle or disable battery discharge-rate reporting while plugged in, omit cycle counts, or expose only one ACPI thermal zone. HardwareScope labels missing fields clearly instead of guessing.
- **External USB Drives & RAID Arrays**: USB enclosures and RAID controllers frequently hide physical SMART/NVMe logs from Windows. Those drives still show capacity, volumes, and throughput, while health stays `Unknown`.
- **Hybrid Graphics Laptops (Optimus / Switchable Graphics)**: Idle dedicated GPUs may enter D3 sleep states; waking them aggressively can drain battery. HardwareScope honors the `5s` GPU interval and throttles polling when hidden.
- **Virtual Machines**: VMs typically lack physical batteries, SMART telemetry, and hardware temperature/fan sensors. All unsupported subsystems degrade gracefully with clear availability labels.
