//! HardwareScope telemetry provider registry.
//!
//! Coordinates independent CPU, RAM, GPU, Storage, Battery, Sensor, and Power
//! providers while isolating provider failures so one unavailable driver or IOCTL
//! never blocks or crashes the rest of the snapshot.

pub mod battery;
pub mod cpu;
pub mod gpu;
pub mod ram;
pub mod sensors;
pub mod storage;

pub use crate::models::compute_battery_capacity_health;
pub use storage::{classify_drive_health, DriveHealthInputs};

use crate::models::{
    Availability, BatterySnapshot, CollectorCapability, CpuSnapshot, GpuSnapshot, HardwareSnapshot,
    MetricReading, PowerSnapshot, RamSnapshot, SensorSnapshot, StorageDriveSnapshot,
    StorageVolumeSnapshot,
};
use battery::BatteryProvider;
use cpu::CpuProvider;
use gpu::GpuProvider;
use ram::RamProvider;
use sensors::SensorProvider;
use storage::StorageProvider;

const POWER_OVERLAP_NOTE: &str = "Component power readings (CPU package, GPU board) are subsets of total system draw and may overlap or exclude display, memory, storage, chipset, and VRMs. Battery discharge reflects net system draw on battery power only.";

/// Returns the current UTC timestamp in milliseconds since the Unix epoch.
pub(crate) fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// Top-level facade owning all hardware telemetry providers.
pub struct ProviderRegistry {
    cpu: CpuProvider,
    ram: RamProvider,
    gpu: GpuProvider,
    storage: StorageProvider,
    battery: BatteryProvider,
    sensors: SensorProvider,
}

impl ProviderRegistry {
    /// Initializes all hardware telemetry providers safely.
    pub fn new() -> Self {
        Self {
            cpu: CpuProvider::new(),
            ram: RamProvider::new(),
            gpu: GpuProvider::new(),
            storage: StorageProvider::new(),
            battery: BatteryProvider::new(),
            sensors: SensorProvider::new(),
        }
    }

    /// Returns self-reported capabilities and runtime status for every collector.
    pub fn capabilities(&self) -> Vec<CollectorCapability> {
        vec![
            self.cpu.capability(),
            self.ram.capability(),
            self.gpu.capability(),
            self.storage.capability(),
            self.battery.capability(),
            self.sensors.capability(),
        ]
    }

    /// Collects a fresh CPU snapshot.
    pub fn collect_cpu(&mut self) -> CpuSnapshot {
        self.cpu.collect()
    }

    /// Collects a fresh RAM and commit charge snapshot.
    pub fn collect_ram(&mut self) -> RamSnapshot {
        self.ram.collect()
    }

    /// Enumerates all GPU adapters (integrated + discrete) and collects supported telemetry.
    pub fn collect_gpus(&mut self) -> Vec<GpuSnapshot> {
        self.gpu.collect()
    }

    /// Collects physical storage drives and mounted logical volumes.
    /// Set `include_health = true` on slow health intervals to refresh SMART/NVMe counters.
    pub fn collect_storage(
        &mut self,
        include_health: bool,
    ) -> (Vec<StorageDriveSnapshot>, Vec<StorageVolumeSnapshot>) {
        self.storage.collect(include_health)
    }

    /// Collects battery status, capacity health, discharge rate, and cycle count.
    pub fn collect_battery(&mut self) -> BatterySnapshot {
        self.battery.collect()
    }

    /// Collects read-only OS-exposed thermal/hardware sensors.
    pub fn collect_sensors(&mut self) -> Vec<SensorSnapshot> {
        self.sensors.collect()
    }

    /// Combines battery discharge W with supported CPU package W and GPU board W readings,
    /// attaching an explicit overlap transparency note and never substituting `0.0` when
    /// no component power telemetry is available.
    pub fn collect_power(
        &self,
        battery: &BatterySnapshot,
        cpu: &CpuSnapshot,
        gpus: &[GpuSnapshot],
    ) -> PowerSnapshot {
        let ts = now_ms();
        let gpu_total_w = aggregate_gpu_power(gpus, ts);

        PowerSnapshot {
            battery_discharge_w: battery.discharge_rate_w.clone(),
            cpu_package_w: cpu.package_power_w.clone(),
            gpu_total_w,
            power_source: battery.power_source,
            overlap_note: POWER_OVERLAP_NOTE.to_string(),
        }
    }

    /// Collects a complete point-in-time `HardwareSnapshot` across all subsystems.
    pub fn collect_full_snapshot(&mut self, include_storage_health: bool) -> HardwareSnapshot {
        let timestamp_ms = now_ms();

        let cpu = self.collect_cpu();
        let ram = self.collect_ram();
        let gpus = self.collect_gpus();
        let (drives, volumes) = self.collect_storage(include_storage_health);
        let battery = self.collect_battery();
        let sensors = self.collect_sensors();
        let power = self.collect_power(&battery, &cpu, &gpus);

        let capabilities = self.capabilities();
        let degraded_collectors = capabilities
            .iter()
            .filter(|cap| {
                matches!(
                    cap.availability,
                    Availability::Error | Availability::PermissionRequired
                )
            })
            .map(|cap| cap.collector_id.clone())
            .collect();

        HardwareSnapshot {
            timestamp_ms,
            cpu,
            gpus,
            ram,
            drives,
            volumes,
            battery,
            sensors,
            power,
            capabilities,
            degraded_collectors,
        }
    }
}

impl Default for ProviderRegistry {
    fn default() -> Self {
        Self::new()
    }
}

/// Aggregates GPU board power draw across all GPUs reporting `Availability::Available`
/// finite watt values. Returns `Unavailable` (`value: None`) when no GPU exposes power.
pub fn aggregate_gpu_power(gpus: &[GpuSnapshot], timestamp_ms: i64) -> MetricReading {
    const SOURCE: &str = "Aggregated GPU Telemetry";

    if gpus.is_empty() {
        return MetricReading::unavailable(
            "W",
            timestamp_ms,
            SOURCE,
            Availability::Unavailable,
            Some("No GPU adapters detected.".to_string()),
        );
    }

    let mut sum_w = 0.0;
    let mut reporting_count = 0usize;

    for gpu in gpus {
        if gpu.power_w.availability == Availability::Available {
            if let Some(w) = gpu.power_w.value {
                if w.is_finite() && w >= 0.0 {
                    sum_w += w;
                    reporting_count += 1;
                }
            }
        }
    }

    if reporting_count == 0 {
        MetricReading::unavailable(
            "W",
            timestamp_ms,
            SOURCE,
            Availability::Unavailable,
            Some("No GPU adapter exposed power draw telemetry.".to_string()),
        )
    } else {
        let rounded = (sum_w * 10.0).round() / 10.0;
        let mut reading = MetricReading::available(rounded, "W", timestamp_ms, SOURCE);
        if reporting_count < gpus.len() {
            reading = reading.with_note(format!(
                "Sum reflects {reporting_count} of {} GPU adapter(s) that expose power telemetry.",
                gpus.len()
            ));
        }
        reading
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::PowerSource;

    #[test]
    fn aggregate_gpu_power_never_substitutes_zero_when_unsupported() {
        let gpus = vec![gpu::build_dxgi_only_gpu_snapshot(
            "gpu-0".to_string(),
            "Intel Iris Xe".to_string(),
            gpu::VENDOR_ID_INTEL,
            128 * 1024 * 1024,
            4096 * 1024 * 1024,
            1_700_000_000_000,
            Availability::Unsupported,
            "Unsupported",
        )];

        let agg = aggregate_gpu_power(&gpus, 1_700_000_000_000);
        assert_eq!(agg.value, None);
        assert_eq!(agg.availability, Availability::Unavailable);
    }

    #[test]
    fn aggregate_gpu_power_sums_supported_adapters_and_notes_partial_coverage() {
        let mut nv = gpu::build_dxgi_only_gpu_snapshot(
            "gpu-0".to_string(),
            "NVIDIA GeForce RTX 4060".to_string(),
            gpu::VENDOR_ID_NVIDIA,
            8192 * 1024 * 1024,
            8192 * 1024 * 1024,
            1_700_000_000_000,
            Availability::Available,
            "",
        );
        nv.power_w = MetricReading::available(42.5, "W", 1_700_000_000_000, "NVIDIA NVML");

        let igpu = gpu::build_dxgi_only_gpu_snapshot(
            "gpu-1".to_string(),
            "AMD Radeon(TM) Graphics".to_string(),
            gpu::VENDOR_ID_AMD,
            512 * 1024 * 1024,
            8192 * 1024 * 1024,
            1_700_000_000_000,
            Availability::Unsupported,
            "Unsupported",
        );

        let agg = aggregate_gpu_power(&[nv, igpu], 1_700_000_000_000);
        assert_eq!(agg.value, Some(42.5));
        assert_eq!(agg.availability, Availability::Available);
        assert!(agg.note.unwrap_or_default().contains("1 of 2"));
    }

    #[test]
    fn power_snapshot_preserves_overlap_note_and_source() {
        let registry = ProviderRegistry::new();
        let battery = battery::build_absent_battery_snapshot(
            PowerSource::Ac,
            1_700_000_000_000,
            "Win32",
            "Desktop",
        );
        let cpu = CpuSnapshot {
            model: "Test CPU".to_string(),
            cores: 8,
            logical_processors: 16,
            total_usage_pct: MetricReading::available(12.0, "%", 1_700_000_000_000, "sysinfo"),
            per_core_usage_pct: vec![],
            clock_mhz: MetricReading::available(3800.0, "MHz", 1_700_000_000_000, "sysinfo"),
            temperature_c: MetricReading::unavailable(
                "°C",
                1_700_000_000_000,
                "sysinfo",
                Availability::Unavailable,
                None,
            ),
            package_power_w: MetricReading::unavailable(
                "W",
                1_700_000_000_000,
                "sysinfo",
                Availability::Unsupported,
                None,
            ),
            top_processes: vec![],
            source: "sysinfo".to_string(),
            availability: Availability::Available,
        };

        let power = registry.collect_power(&battery, &cpu, &[]);
        assert_eq!(power.power_source, PowerSource::Ac);
        assert_eq!(power.battery_discharge_w.value, None);
        assert_eq!(power.cpu_package_w.value, None);
        assert_eq!(power.gpu_total_w.value, None);
        assert!(power.overlap_note.contains("overlap"));
    }

    #[test]
    #[ignore = "Live hardware diagnostic for local inspection"]
    fn live_hardware_diagnostic() {
        let mut reg = ProviderRegistry::new();
        std::thread::sleep(std::time::Duration::from_millis(250));
        let snap = reg.collect_full_snapshot(true);
        println!("=== CPU ===");
        println!(
            "model={} cores={} logical={} usage={:?} ({:?}) clock={:?} ({:?}) temp={:?} ({:?})",
            snap.cpu.model,
            snap.cpu.cores,
            snap.cpu.logical_processors,
            snap.cpu.total_usage_pct.value,
            snap.cpu.total_usage_pct.availability,
            snap.cpu.clock_mhz.value,
            snap.cpu.clock_mhz.availability,
            snap.cpu.temperature_c.value,
            snap.cpu.temperature_c.availability,
        );
        println!("=== RAM ===");
        println!(
            "total={}GB used={}GB usage={:?}% commit={:?}/{:?} modules={:?}",
            snap.ram.total_bytes / 1024 / 1024 / 1024,
            snap.ram.used_bytes / 1024 / 1024 / 1024,
            snap.ram.usage_pct.value,
            snap.ram.committed_bytes.value,
            snap.ram.commit_limit_bytes.value,
            snap.ram.modules,
        );
        println!("=== GPUs ({}) ===", snap.gpus.len());
        for g in &snap.gpus {
            println!(
                "  {} ({}, igpu={}) util={:?} vram={:?}/{:?}MB shared={:?}MB temp={:?}C power={:?}W clock={:?}MHz src={}",
                g.name,
                g.vendor,
                g.is_integrated,
                g.utilization_pct.value,
                g.vram_used_mb.value,
                g.vram_total_mb.value,
                g.shared_memory_mb.value,
                g.temperature_c.value,
                g.power_w.value,
                g.clock_mhz.value,
                g.source,
            );
        }
        println!("=== BATTERY ===");
        println!(
            "present={} avail={:?} charge={:?}% src={:?} state={:?} rem={:?}m design={:?}mWh full={:?}mWh health={:?}% discharge={:?}W cycles={:?} inc={} note={:?}",
            snap.battery.present,
            snap.battery.availability,
            snap.battery.charge_pct.value,
            snap.battery.power_source,
            snap.battery.charging_state,
            snap.battery.remaining_minutes.value,
            snap.battery.design_capacity_mwh.value,
            snap.battery.full_charge_capacity_mwh.value,
            snap.battery.capacity_health_pct.value,
            snap.battery.discharge_rate_w.value,
            snap.battery.cycle_count.value,
            snap.battery.inconsistent_reading,
            snap.battery.note,
        );
        println!("=== DRIVES ({}) ===", snap.drives.len());
        for d in &snap.drives {
            println!(
                "  {} [{}] iface={} media={} cap={:?} health={:?} ({}) temp={:?}C wear={:?}% poh={:?}h errs={:?} nvme_warn={:?} avail={:?}",
                d.id,
                d.model,
                d.interface_type,
                d.media_type,
                d.capacity_bytes,
                d.health_status,
                d.health_reason,
                d.temperature_c.value,
                d.wear_pct.value,
                d.power_on_hours.value,
                d.error_count.value,
                d.nvme_warning,
                d.availability,
            );
        }
        println!("=== VOLUMES ({}) ===", snap.volumes.len());
        for v in &snap.volumes {
            println!(
                "  {} label={} fs={} total={}GB free={}GB drive_id={:?}",
                v.mount_point,
                v.label,
                v.file_system,
                v.total_bytes / 1024 / 1024 / 1024,
                v.free_bytes / 1024 / 1024 / 1024,
                v.drive_id,
            );
        }
        println!("=== SENSORS ({}) ===", snap.sensors.len());
        for s in &snap.sensors {
            println!(
                "  {} ({:?}) val={:?} {} limit={:?} avail={:?} src={}",
                s.name, s.category, s.value, s.unit, s.limit_value, s.availability, s.source
            );
        }
        println!("=== POWER ===");
        println!(
            "source={:?} bat_w={:?} cpu_w={:?} gpu_w={:?}",
            snap.power.power_source,
            snap.power.battery_discharge_w.value,
            snap.power.cpu_package_w.value,
            snap.power.gpu_total_w.value,
        );
    }
}
