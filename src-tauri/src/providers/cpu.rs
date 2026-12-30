//! CPU telemetry provider using `sysinfo`.
//!
//! Exposes CPU model, physical core and logical processor counts, total and per-core
//! utilization, clock speed, and top CPU-consuming processes. Package temperature and
//! package power are marked unavailable unless provided by a verified hardware provider.

use crate::models::{
    Availability, CollectorCapability, ComponentType, CpuSnapshot, MetricReading, ProcessUsage,
};
use crate::providers::now_ms;
use sysinfo::{CpuRefreshKind, ProcessRefreshKind, ProcessesToUpdate, RefreshKind, System};

const SOURCE: &str = "sysinfo";
const TOP_PROCESS_LIMIT: usize = 8;

/// Collects CPU utilization, clock speed, topology, and top CPU processes.
pub struct CpuProvider {
    system: System,
    capability: CollectorCapability,
}

impl CpuProvider {
    pub fn new() -> Self {
        let mut system = System::new_with_specifics(
            RefreshKind::nothing()
                .with_cpu(CpuRefreshKind::nothing().with_cpu_usage().with_frequency())
                .with_processes(ProcessRefreshKind::nothing().with_cpu()),
        );
        // Prime initial CPU counters so subsequent reads produce meaningful deltas.
        system.refresh_cpu_specifics(CpuRefreshKind::nothing().with_cpu_usage().with_frequency());

        let capability = CollectorCapability {
            collector_id: "cpu".to_string(),
            name: "CPU Telemetry".to_string(),
            component: ComponentType::Cpu,
            supported: true,
            availability: Availability::Available,
            poll_interval_secs: 2,
            source: SOURCE.to_string(),
            requires_elevation: false,
            last_success_ms: None,
            last_error: None,
            notes: Some(
                "Core usage, frequency, and top processes via sysinfo. CPU package temperature and RAPL power require a verified sensor provider."
                    .to_string(),
            ),
        };

        Self { system, capability }
    }

    pub fn capability(&self) -> CollectorCapability {
        self.capability.clone()
    }

    pub fn collect(&mut self) -> CpuSnapshot {
        let ts = now_ms();

        self.system
            .refresh_cpu_specifics(CpuRefreshKind::nothing().with_cpu_usage().with_frequency());
        self.system.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing().with_cpu(),
        );

        let cpus = self.system.cpus();
        let logical_processors = cpus.len() as u32;
        let cores = self
            .system
            .physical_core_count()
            .map(|c| c as u32)
            .unwrap_or(logical_processors);

        let model = cpus
            .first()
            .map(|c| {
                let brand = c.brand().trim();
                if !brand.is_empty() {
                    brand.to_string()
                } else {
                    let name = c.name().trim();
                    if !name.is_empty() {
                        name.to_string()
                    } else {
                        "Unknown CPU".to_string()
                    }
                }
            })
            .unwrap_or_else(|| "Unknown CPU".to_string());

        let total_usage_pct = if cpus.is_empty() {
            MetricReading::unavailable(
                "%",
                ts,
                SOURCE,
                Availability::Unavailable,
                Some("No logical CPU entries reported by OS.".to_string()),
            )
        } else {
            let raw = self.system.global_cpu_usage() as f64;
            build_usage_reading(raw, ts, SOURCE)
        };

        let per_core_usage_pct: Vec<MetricReading> = cpus
            .iter()
            .map(|cpu| build_usage_reading(cpu.cpu_usage() as f64, ts, SOURCE))
            .collect();

        let freqs: Vec<u64> = cpus.iter().map(|cpu| cpu.frequency()).collect();
        let clock_mhz = match average_nonzero_clock_mhz(&freqs) {
            Some(mhz) => MetricReading::available(mhz, "MHz", ts, SOURCE),
            None => MetricReading::unavailable(
                "MHz",
                ts,
                SOURCE,
                Availability::Unavailable,
                Some("CPU clock frequency was not exposed by the operating system.".to_string()),
            ),
        };

        // Honesty rule: never fabricate CPU package temperature or package power.
        let temperature_c = MetricReading::unavailable(
            "°C",
            ts,
            SOURCE,
            Availability::Unavailable,
            Some(
                "CPU package temperature is unavailable without a verified platform sensor provider."
                    .to_string(),
            ),
        );

        let package_power_w = MetricReading::unavailable(
            "W",
            ts,
            SOURCE,
            Availability::Unsupported,
            Some(
                "CPU package power (RAPL/MSR) requires an optional verified hardware sensor provider."
                    .to_string(),
            ),
        );

        let raw_processes: Vec<(u32, String, f64)> = self
            .system
            .processes()
            .values()
            .map(|proc_info| {
                let pid = proc_info.pid().as_u32();
                let name = proc_info.name().to_string_lossy().into_owned();
                let cpu_raw = proc_info.cpu_usage() as f64;
                (pid, name, cpu_raw)
            })
            .collect();

        let top_processes =
            select_top_cpu_processes(&raw_processes, logical_processors, TOP_PROCESS_LIMIT);

        let availability = if cpus.is_empty() {
            Availability::Unavailable
        } else {
            Availability::Available
        };

        self.capability.availability = availability;
        if availability == Availability::Available {
            self.capability.last_success_ms = Some(ts);
            self.capability.last_error = None;
        }

        CpuSnapshot {
            model,
            cores,
            logical_processors,
            total_usage_pct,
            per_core_usage_pct,
            clock_mhz,
            temperature_c,
            package_power_w,
            top_processes,
            source: SOURCE.to_string(),
            availability,
        }
    }
}

impl Default for CpuProvider {
    fn default() -> Self {
        Self::new()
    }
}

/// Builds a clamped CPU utilization `MetricReading`, turning non-finite readings into `Error`.
pub fn build_usage_reading(raw_pct: f64, timestamp_ms: i64, source: &str) -> MetricReading {
    if !raw_pct.is_finite() {
        return MetricReading::unavailable(
            "%",
            timestamp_ms,
            source,
            Availability::Error,
            Some("Non-finite CPU utilization reading discarded.".to_string()),
        );
    }
    let clamped = raw_pct.clamp(0.0, 100.0);
    let rounded = (clamped * 10.0).round() / 10.0;
    MetricReading::available(rounded, "%", timestamp_ms, source)
}

/// Computes average non-zero CPU clock speed in MHz.
/// Returns `None` if no core reports a positive frequency (never substitutes `0.0`).
pub fn average_nonzero_clock_mhz(frequencies_mhz: &[u64]) -> Option<f64> {
    let mut sum: u128 = 0;
    let mut count: u64 = 0;
    for &freq in frequencies_mhz {
        if freq > 0 {
            sum += freq as u128;
            count += 1;
        }
    }
    if count == 0 {
        None
    } else {
        Some(((sum as f64) / (count as f64)).round())
    }
}

/// Selects the top CPU-consuming processes, normalizing per-core percentages to total CPU
/// capacity and excluding idle pseudo-processes.
pub fn select_top_cpu_processes(
    raw_processes: &[(u32, String, f64)],
    logical_processors: u32,
    limit: usize,
) -> Vec<ProcessUsage> {
    let divisor = logical_processors.max(1) as f64;
    let mut items: Vec<ProcessUsage> = raw_processes
        .iter()
        .filter(|(pid, name, cpu)| {
            if *pid == 0 {
                return false;
            }
            let lower = name.to_ascii_lowercase();
            if lower == "system idle process" || lower == "idle" {
                return false;
            }
            cpu.is_finite() && *cpu > 0.0
        })
        .map(|(pid, name, cpu)| {
            let normalized = (*cpu / divisor).clamp(0.0, 100.0);
            let rounded = (normalized * 10.0).round() / 10.0;
            ProcessUsage {
                pid: *pid,
                name: name.clone(),
                cpu_usage_pct: Some(rounded),
                memory_bytes: None,
            }
        })
        .collect();

    items.sort_by(|a, b| {
        b.cpu_usage_pct
            .unwrap_or(-1.0)
            .partial_cmp(&a.cpu_usage_pct.unwrap_or(-1.0))
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.pid.cmp(&b.pid))
    });
    items.truncate(limit);
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn average_nonzero_clock_never_returns_zero() {
        assert_eq!(average_nonzero_clock_mhz(&[]), None);
        assert_eq!(average_nonzero_clock_mhz(&[0, 0, 0]), None);
        assert_eq!(average_nonzero_clock_mhz(&[0, 3200, 3600]), Some(3400.0));
    }

    #[test]
    fn non_finite_cpu_usage_is_never_substituted_with_zero() {
        let reading = build_usage_reading(f64::NAN, 1_700_000_000_000, SOURCE);
        assert_eq!(reading.value, None);
        assert_eq!(reading.availability, Availability::Error);

        let valid = build_usage_reading(42.36, 1_700_000_000_000, SOURCE);
        assert_eq!(valid.value, Some(42.4));
        assert_eq!(valid.availability, Availability::Available);
    }

    #[test]
    fn top_cpu_processes_filters_idle_and_normalizes() {
        let procs = vec![
            (0, "System Idle Process".to_string(), 750.0),
            (101, "compiler.exe".to_string(), 400.0),
            (202, "browser.exe".to_string(), 120.0),
            (303, "sleeping.exe".to_string(), 0.0),
        ];
        let top = select_top_cpu_processes(&procs, 8, 5);
        assert_eq!(top.len(), 2);
        assert_eq!(top[0].name, "compiler.exe");
        assert_eq!(top[0].cpu_usage_pct, Some(50.0));
        assert_eq!(top[1].name, "browser.exe");
        assert_eq!(top[1].cpu_usage_pct, Some(15.0));
    }
}
