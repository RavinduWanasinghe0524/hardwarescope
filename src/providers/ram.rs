//! RAM & commit charge telemetry provider.
//!
//! Combines `sysinfo` for cross-platform memory & top process memory consumers with
//! Windows `GlobalMemoryStatusEx` (`#[cfg(windows)]`) for accurate physical memory
//! and system commit charge / commit limit readings.

use crate::models::{
    Availability, CollectorCapability, ComponentType, MetricReading, ProcessUsage, RamModuleInfo,
    RamSnapshot,
};
use crate::providers::now_ms;
use sysinfo::{MemoryRefreshKind, ProcessRefreshKind, ProcessesToUpdate, RefreshKind, System};

const SYSINFO_SOURCE: &str = "sysinfo";
#[cfg(windows)]
const WIN32_MEMORY_SOURCE: &str = "Win32 GlobalMemoryStatusEx";
const TOP_PROCESS_LIMIT: usize = 8;

/// Collects system RAM utilization, commit charge, SMBIOS DIMM metadata, and top memory processes.
pub struct RamProvider {
    system: System,
    cached_modules: Vec<RamModuleInfo>,
    capability: CollectorCapability,
}

impl RamProvider {
    pub fn new() -> Self {
        let system = System::new_with_specifics(
            RefreshKind::nothing()
                .with_memory(MemoryRefreshKind::nothing().with_ram().with_swap())
                .with_processes(ProcessRefreshKind::nothing().with_memory()),
        );

        let cached_modules = read_platform_ram_modules();

        let source = if cfg!(windows) {
            if cached_modules.is_empty() {
                "Win32 GlobalMemoryStatusEx + sysinfo"
            } else {
                "Win32 GlobalMemoryStatusEx + SMBIOS + sysinfo"
            }
        } else {
            SYSINFO_SOURCE
        };

        let notes = if cached_modules.is_empty() {
            "Physical RAM, commit charge, and top memory processes. Physical DIMM slot metadata is omitted when SMBIOS tables are unavailable."
        } else {
            "Physical RAM, commit charge, SMBIOS Type 17 DIMM details, and top memory processes."
        };

        let capability = CollectorCapability {
            collector_id: "ram".to_string(),
            name: "Memory & Commit".to_string(),
            component: ComponentType::Ram,
            supported: true,
            availability: Availability::Available,
            poll_interval_secs: 2,
            source: source.to_string(),
            requires_elevation: false,
            last_success_ms: None,
            last_error: None,
            notes: Some(notes.to_string()),
        };

        Self {
            system,
            cached_modules,
            capability,
        }
    }

    pub fn capability(&self) -> CollectorCapability {
        self.capability.clone()
    }

    pub fn collect(&mut self) -> RamSnapshot {
        let ts = now_ms();

        self.system
            .refresh_memory_specifics(MemoryRefreshKind::nothing().with_ram().with_swap());
        self.system.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing().with_memory(),
        );

        let (total_bytes, available_bytes, used_bytes, committed_bytes, commit_limit_bytes, source) =
            collect_platform_memory(&self.system, ts);

        let usage_pct = match compute_ram_usage_pct(total_bytes, available_bytes) {
            Some(pct) => MetricReading::available(pct, "%", ts, &source),
            None => MetricReading::unavailable(
                "%",
                ts,
                &source,
                Availability::Unavailable,
                Some("Total physical RAM was reported as zero or unavailable.".to_string()),
            ),
        };

        let raw_processes: Vec<(u32, String, u64)> = self
            .system
            .processes()
            .values()
            .map(|proc_info| {
                (
                    proc_info.pid().as_u32(),
                    proc_info.name().to_string_lossy().into_owned(),
                    proc_info.memory(),
                )
            })
            .collect();

        let top_processes = select_top_memory_processes(&raw_processes, TOP_PROCESS_LIMIT);

        let modules = self.cached_modules.clone();

        let availability = if total_bytes > 0 {
            Availability::Available
        } else {
            Availability::Unavailable
        };

        self.capability.availability = availability;
        self.capability.source = source.clone();
        if availability == Availability::Available {
            self.capability.last_success_ms = Some(ts);
            self.capability.last_error = None;
        }

        RamSnapshot {
            total_bytes,
            available_bytes,
            used_bytes,
            usage_pct,
            committed_bytes,
            commit_limit_bytes,
            modules,
            top_processes,
            source,
            availability,
        }
    }
}

impl Default for RamProvider {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(windows)]
fn collect_platform_memory(
    system: &System,
    ts: i64,
) -> (u64, u64, u64, MetricReading, MetricReading, String) {
    match query_windows_memory_status() {
        Ok(win_mem) => {
            let total = win_mem.total_phys;
            let available = win_mem.avail_phys.min(total);
            let used = total.saturating_sub(available);

            let (committed_reading, limit_reading) =
                match compute_commit_charge(win_mem.total_pagefile, win_mem.avail_pagefile) {
                    Some((committed, limit)) => (
                        MetricReading::available(
                            committed as f64,
                            "bytes",
                            ts,
                            WIN32_MEMORY_SOURCE,
                        ),
                        MetricReading::available(limit as f64, "bytes", ts, WIN32_MEMORY_SOURCE),
                    ),
                    None => (
                        MetricReading::unavailable(
                            "bytes",
                            ts,
                            WIN32_MEMORY_SOURCE,
                            Availability::Unavailable,
                            Some("System commit limit was reported as zero.".to_string()),
                        ),
                        MetricReading::unavailable(
                            "bytes",
                            ts,
                            WIN32_MEMORY_SOURCE,
                            Availability::Unavailable,
                            Some("System commit limit was reported as zero.".to_string()),
                        ),
                    ),
                };

            (
                total,
                available,
                used,
                committed_reading,
                limit_reading,
                "Win32 GlobalMemoryStatusEx + sysinfo".to_string(),
            )
        }
        Err(err) => {
            tracing::warn!("GlobalMemoryStatusEx failed, falling back to sysinfo: {err}");
            let total = system.total_memory();
            let available = system.available_memory().min(total);
            let used = total.saturating_sub(available);
            let note = Some(format!(
                "Win32 GlobalMemoryStatusEx failed ({err}); commit charge unavailable."
            ));
            (
                total,
                available,
                used,
                MetricReading::unavailable(
                    "bytes",
                    ts,
                    WIN32_MEMORY_SOURCE,
                    Availability::Error,
                    note.clone(),
                ),
                MetricReading::unavailable(
                    "bytes",
                    ts,
                    WIN32_MEMORY_SOURCE,
                    Availability::Error,
                    note,
                ),
                SYSINFO_SOURCE.to_string(),
            )
        }
    }
}

#[cfg(not(windows))]
fn collect_platform_memory(
    system: &System,
    ts: i64,
) -> (u64, u64, u64, MetricReading, MetricReading, String) {
    let total = system.total_memory();
    let available = system.available_memory().min(total);
    let used = total.saturating_sub(available);
    let note = Some(
        "Windows commit charge telemetry is unavailable on non-Windows platforms.".to_string(),
    );

    (
        total,
        available,
        used,
        MetricReading::unavailable(
            "bytes",
            ts,
            SYSINFO_SOURCE,
            Availability::Unsupported,
            note.clone(),
        ),
        MetricReading::unavailable("bytes", ts, SYSINFO_SOURCE, Availability::Unsupported, note),
        SYSINFO_SOURCE.to_string(),
    )
}

#[cfg(windows)]
struct Win32MemoryStatus {
    total_phys: u64,
    avail_phys: u64,
    total_pagefile: u64,
    avail_pagefile: u64,
}

#[cfg(windows)]
fn query_windows_memory_status() -> Result<Win32MemoryStatus, String> {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

    let mut status = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };

    // SAFETY: `status` is properly initialized with `dwLength` set to its exact size.
    unsafe { GlobalMemoryStatusEx(&mut status) }
        .map_err(|e| format!("GlobalMemoryStatusEx error: {e}"))?;

    Ok(Win32MemoryStatus {
        total_phys: status.ullTotalPhys,
        avail_phys: status.ullAvailPhys,
        total_pagefile: status.ullTotalPageFile,
        avail_pagefile: status.ullAvailPageFile,
    })
}

/// Reads installed physical RAM DIMMs from the Windows raw SMBIOS firmware table (`RSMB`),
/// which is accessible to standard unprivileged users on Windows 10/11.
#[cfg(windows)]
fn read_platform_ram_modules() -> Vec<RamModuleInfo> {
    use windows::Win32::System::SystemInformation::{
        GetSystemFirmwareTable, FIRMWARE_TABLE_PROVIDER,
    };

    // 'RSMB' = 0x52534D42 (Raw SMBIOS firmware table provider)
    const RSMB_SIGNATURE: FIRMWARE_TABLE_PROVIDER = FIRMWARE_TABLE_PROVIDER(0x5253_4D42);

    // SAFETY: Querying required buffer size with `None` buffer is standard Win32 usage.
    let required = unsafe { GetSystemFirmwareTable(RSMB_SIGNATURE, 0, None) };
    if required == 0 || required > 1024 * 1024 {
        return Vec::new();
    }

    let mut buffer = vec![0u8; required as usize];
    // SAFETY: `buffer` is allocated with `required` bytes.
    let written = unsafe { GetSystemFirmwareTable(RSMB_SIGNATURE, 0, Some(buffer.as_mut_slice())) };
    if written == 0 || (written as usize) < 8 {
        return Vec::new();
    }

    parse_smbios_type17_modules(&buffer[..written as usize])
}

#[cfg(not(windows))]
fn read_platform_ram_modules() -> Vec<RamModuleInfo> {
    Vec::new()
}

/// Maps SMBIOS Type 17 Memory Type code (DMTF DSP0134) to a human-readable string.
pub fn smbios_memory_type_label(code: u8) -> Option<&'static str> {
    match code {
        0x12 => Some("DDR"),
        0x13 => Some("DDR2"),
        0x14 => Some("DDR2 FB-DIMM"),
        0x18 => Some("DDR3"),
        0x1A => Some("DDR4"),
        0x1B => Some("LPDDR"),
        0x1C => Some("LPDDR2"),
        0x1D => Some("LPDDR3"),
        0x1E => Some("LPDDR4"),
        0x1F => Some("Logical Non-Volatile"),
        0x20 => Some("HBM"),
        0x21 => Some("HBM2"),
        0x22 => Some("DDR5"),
        0x23 => Some("LPDDR5"),
        0x24 => Some("HBM3"),
        _ => None,
    }
}

fn clean_smbios_string(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "unknown"
            | "not specified"
            | "no dimm"
            | "empty"
            | "none"
            | "to be filled by o.e.m."
            | "0000"
            | "00000000"
            | "undefined"
    ) {
        return None;
    }
    Some(trimmed.to_string())
}

/// Parses SMBIOS `RawSMBIOSData` (8-byte Windows header + SMBIOS structure stream)
/// and extracts populated Type 17 (`Memory Device`) DIMM records.
pub fn parse_smbios_type17_modules(raw_smbios_data: &[u8]) -> Vec<RamModuleInfo> {
    if raw_smbios_data.len() < 8 {
        return Vec::new();
    }

    let declared_len = u32::from_le_bytes([
        raw_smbios_data[4],
        raw_smbios_data[5],
        raw_smbios_data[6],
        raw_smbios_data[7],
    ]) as usize;
    let table_end = (8 + declared_len).min(raw_smbios_data.len());
    let table = &raw_smbios_data[8..table_end];

    let mut modules = Vec::new();
    let mut pos = 0usize;

    while pos + 4 <= table.len() {
        let struct_type = table[pos];
        let struct_len = table[pos + 1] as usize;
        if struct_len < 4 || pos + struct_len > table.len() {
            break;
        }

        let formatted = &table[pos..pos + struct_len];

        // Walk the unformatted NUL-terminated string section ending with `\0\0`.
        let mut cursor = pos + struct_len;
        let mut strings: Vec<String> = Vec::new();
        if cursor + 1 < table.len() && table[cursor] == 0 && table[cursor + 1] == 0 {
            cursor += 2;
        } else {
            while cursor < table.len() {
                if table[cursor] == 0 {
                    cursor += 1;
                    break;
                }
                let start = cursor;
                while cursor < table.len() && table[cursor] != 0 {
                    cursor += 1;
                }
                let s = String::from_utf8_lossy(&table[start..cursor]).into_owned();
                strings.push(s);
                if cursor < table.len() && table[cursor] == 0 {
                    cursor += 1;
                }
            }
        }

        let get_str = |idx: u8| -> Option<String> {
            if idx == 0 {
                return None;
            }
            strings
                .get((idx - 1) as usize)
                .and_then(|s| clean_smbios_string(s))
        };

        if struct_type == 17 && struct_len >= 19 {
            let raw_size = u16::from_le_bytes([formatted[12], formatted[13]]);
            // raw_size == 0 means no DIMM is installed in this slot.
            if raw_size != 0 {
                let capacity_bytes = if raw_size == 0xFFFF {
                    None
                } else if raw_size == 0x7FFF && struct_len >= 32 {
                    let ext_mb = u32::from_le_bytes([
                        formatted[28],
                        formatted[29],
                        formatted[30],
                        formatted[31],
                    ]) & 0x7FFF_FFFF;
                    if ext_mb > 0 {
                        Some((ext_mb as u64) * 1024 * 1024)
                    } else {
                        None
                    }
                } else if (raw_size & 0x8000) != 0 {
                    Some(((raw_size & 0x7FFF) as u64) * 1024)
                } else {
                    Some((raw_size as u64) * 1024 * 1024)
                };

                let slot = get_str(formatted[16]).or_else(|| get_str(formatted[17]));
                let memory_type = smbios_memory_type_label(formatted[18]).map(String::from);

                let rated_speed = if struct_len >= 23 {
                    let s = u16::from_le_bytes([formatted[21], formatted[22]]);
                    if s > 0 && s != 0xFFFF {
                        Some(s as u32)
                    } else {
                        None
                    }
                } else {
                    None
                };

                let configured_speed = if struct_len >= 34 {
                    let s = u16::from_le_bytes([formatted[32], formatted[33]]);
                    if s > 0 && s != 0xFFFF {
                        Some(s as u32)
                    } else {
                        None
                    }
                } else {
                    None
                };

                // Prefer active configured speed when present, falling back to rated speed.
                let speed_mhz = configured_speed.or(rated_speed);
                let manufacturer = if struct_len >= 24 {
                    get_str(formatted[23])
                } else {
                    None
                };
                let part_number = if struct_len >= 27 {
                    get_str(formatted[26])
                } else {
                    None
                };

                modules.push(RamModuleInfo {
                    slot,
                    manufacturer,
                    part_number,
                    capacity_bytes,
                    speed_mhz,
                    memory_type,
                });
            }
        }

        // Type 127 = End-of-Table marker.
        if struct_type == 127 {
            break;
        }

        pos = cursor;
    }

    modules
}

/// Computes physical RAM usage percentage strictly from positive total bytes.
/// Returns `None` if `total_bytes == 0` so zero is never fabricated for missing data.
pub fn compute_ram_usage_pct(total_bytes: u64, available_bytes: u64) -> Option<f64> {
    if total_bytes == 0 {
        return None;
    }
    let used = total_bytes.saturating_sub(available_bytes.min(total_bytes));
    let pct = (used as f64 / total_bytes as f64) * 100.0;
    Some((pct * 10.0).round() / 10.0)
}

/// Computes `(committed_bytes, commit_limit_bytes)` from Windows pagefile/commit fields.
/// Returns `None` if `total_pagefile == 0`.
pub fn compute_commit_charge(total_pagefile: u64, avail_pagefile: u64) -> Option<(u64, u64)> {
    if total_pagefile == 0 {
        return None;
    }
    let committed = total_pagefile.saturating_sub(avail_pagefile.min(total_pagefile));
    Some((committed, total_pagefile))
}

/// Selects the top memory-consuming processes sorted descending by resident memory bytes.
pub fn select_top_memory_processes(
    raw_processes: &[(u32, String, u64)],
    limit: usize,
) -> Vec<ProcessUsage> {
    let mut items: Vec<ProcessUsage> = raw_processes
        .iter()
        .filter(|(pid, _, mem)| *pid != 0 && *mem > 0)
        .map(|(pid, name, mem)| ProcessUsage {
            pid: *pid,
            name: name.clone(),
            cpu_usage_pct: None,
            memory_bytes: Some(*mem),
        })
        .collect();

    items.sort_by(|a, b| {
        b.memory_bytes
            .unwrap_or(0)
            .cmp(&a.memory_bytes.unwrap_or(0))
            .then_with(|| a.pid.cmp(&b.pid))
    });
    items.truncate(limit);
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ram_usage_pct_handles_zero_total_honestly() {
        assert_eq!(compute_ram_usage_pct(0, 0), None);
        assert_eq!(compute_ram_usage_pct(16_000, 4_000), Some(75.0));
        assert_eq!(compute_ram_usage_pct(16_000, 20_000), Some(0.0));
    }

    #[test]
    fn commit_charge_handles_zero_and_bounds() {
        assert_eq!(compute_commit_charge(0, 0), None);
        assert_eq!(
            compute_commit_charge(32_000, 12_000),
            Some((20_000, 32_000))
        );
        assert_eq!(compute_commit_charge(32_000, 40_000), Some((0, 32_000)));
    }

    #[test]
    fn top_memory_processes_sorts_descending() {
        let procs = vec![
            (0, "System Idle Process".to_string(), 999_999),
            (10, "small.exe".to_string(), 100_000),
            (20, "large.exe".to_string(), 900_000),
            (30, "zero.exe".to_string(), 0),
        ];
        let top = select_top_memory_processes(&procs, 5);
        assert_eq!(top.len(), 2);
        assert_eq!(top[0].name, "large.exe");
        assert_eq!(top[0].memory_bytes, Some(900_000));
        assert_eq!(top[1].name, "small.exe");
    }

    #[test]
    fn smbios_type17_parser_extracts_ddr5_module_and_skips_empty_slots() {
        // Construct a synthetic RawSMBIOSData buffer with 1 populated DDR5 DIMM + 1 empty slot.
        let mut table = Vec::new();

        // Populated Type 17 (length 34 bytes)
        let mut dimm1 = vec![0u8; 34];
        dimm1[0] = 17; // Type 17
        dimm1[1] = 34; // Length
        dimm1[12..14].copy_from_slice(&16384u16.to_le_bytes()); // 16384 MiB = 16 GiB
        dimm1[16] = 1; // Device Locator = string #1
        dimm1[18] = 0x22; // DDR5
        dimm1[21..23].copy_from_slice(&5600u16.to_le_bytes()); // Rated 5600 MT/s
        dimm1[23] = 2; // Manufacturer = string #2
        dimm1[26] = 3; // Part Number = string #3
        dimm1[32..34].copy_from_slice(&4800u16.to_le_bytes()); // Configured 4800 MT/s
        table.extend_from_slice(&dimm1);
        table.extend_from_slice(b"DIMM 0\0Micron Technology\0MTC8C1084S1SC56BD1\0\0");

        // Empty Type 17 (Size = 0)
        let mut dimm2 = vec![0u8; 27];
        dimm2[0] = 17;
        dimm2[1] = 27;
        dimm2[16] = 1;
        table.extend_from_slice(&dimm2);
        table.extend_from_slice(b"DIMM 1\0\0");

        // End-of-table Type 127
        table.extend_from_slice(&[127, 4, 0, 0, 0, 0]);

        let mut raw = vec![0u8; 8];
        raw[4..8].copy_from_slice(&(table.len() as u32).to_le_bytes());
        raw.extend_from_slice(&table);

        let modules = parse_smbios_type17_modules(&raw);
        assert_eq!(modules.len(), 1);
        assert_eq!(modules[0].slot.as_deref(), Some("DIMM 0"));
        assert_eq!(
            modules[0].manufacturer.as_deref(),
            Some("Micron Technology")
        );
        assert_eq!(
            modules[0].part_number.as_deref(),
            Some("MTC8C1084S1SC56BD1")
        );
        assert_eq!(modules[0].capacity_bytes, Some(16 * 1024 * 1024 * 1024));
        assert_eq!(modules[0].speed_mhz, Some(4800));
        assert_eq!(modules[0].memory_type.as_deref(), Some("DDR5"));
    }
}
