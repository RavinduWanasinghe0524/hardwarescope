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

/// Collects system RAM utilization, commit charge, optional module metadata, and top memory processes.
pub struct RamProvider {
    system: System,
    capability: CollectorCapability,
}

impl RamProvider {
    pub fn new() -> Self {
        let system = System::new_with_specifics(
            RefreshKind::nothing()
                .with_memory(MemoryRefreshKind::nothing().with_ram().with_swap())
                .with_processes(ProcessRefreshKind::nothing().with_memory()),
        );

        let source = if cfg!(windows) {
            "Win32 GlobalMemoryStatusEx + sysinfo"
        } else {
            SYSINFO_SOURCE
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
            notes: Some(
                "Physical RAM, commit charge, and top memory processes. Physical DIMM slot metadata is omitted when SMBIOS tables are unavailable without elevated access."
                    .to_string(),
            ),
        };

        Self { system, capability }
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

        // Physical DIMM slot inspection via raw SMBIOS firmware tables is not guaranteed
        // across locked-down standard user sessions; report empty rather than guessing.
        let modules: Vec<RamModuleInfo> = Vec::new();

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
}
