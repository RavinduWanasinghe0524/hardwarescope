//! Canonical data contracts for HardwareScope.
//!
//! All field names use `snake_case` and unit enum variants use `PascalCase`
//! to mirror `src/types/hardware.ts` 1:1 across the Tauri IPC boundary.
//!
//! Core honesty invariants:
//! - Never substitute `0` for an unavailable reading: use `MetricReading` with
//!   `value: None` and an explicit `Availability` state.
//! - Storage health is strictly 4-state (`Normal | Attention | Warning | Unknown`);
//!   never invent drive health percentages or predicted failure dates.
//! - Battery capacity health is computed as `(full_charge_capacity / design_capacity) * 100.0`
//!   only when both values exist and are consistent; inconsistent readings are flagged.
//! - Serial numbers are excluded from shared exports by default.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Tauri event name emitted whenever a new hardware snapshot is collected.
pub const EVENT_SNAPSHOT: &str = "hardwarescope://snapshot";

/// Tauri event name emitted when a new timeline event is recorded.
pub const EVENT_TIMELINE: &str = "hardwarescope://event";

/// Explicit availability state for every metric, sensor, and collector.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, Default)]
pub enum Availability {
    Available,
    #[default]
    Unavailable,
    Unsupported,
    PermissionRequired,
    Error,
}

/// Strictly 4-state storage/component health classification.
/// Never fabricate drive health percentages or exact failure dates.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, Default)]
pub enum HealthStatus {
    Normal,
    Attention,
    Warning,
    #[default]
    Unknown,
}

/// Hardware component category used across snapshots, history, and inventory.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum ComponentType {
    Cpu,
    Gpu,
    Ram,
    Storage,
    Battery,
    Sensor,
    Power,
    System,
}

/// Severity level for timeline events and Explain My PC insights.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, Default)]
pub enum Severity {
    #[default]
    Info,
    Attention,
    Warning,
    Critical,
}

/// Current AC / Battery power source state.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, Default)]
pub enum PowerSource {
    Ac,
    Battery,
    #[default]
    Unknown,
}

/// Current battery charging state.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, Default)]
pub enum ChargingState {
    Charging,
    Discharging,
    Full,
    Idle,
    NotPresent,
    #[default]
    Unknown,
}

/// Classification for generic hardware sensors.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, Default)]
pub enum SensorCategory {
    Temperature,
    Fan,
    Voltage,
    Power,
    Clock,
    #[default]
    Other,
}

/// Canonical wrapper for every numeric telemetry reading.
/// Guarantees unavailable data is represented with `value: None` and explicit provenance.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MetricReading {
    pub value: Option<f64>,
    pub unit: String,
    pub timestamp_ms: i64,
    pub source: String,
    pub availability: Availability,
    pub note: Option<String>,
}

impl MetricReading {
    pub fn available(
        value: f64,
        unit: impl Into<String>,
        timestamp_ms: i64,
        source: impl Into<String>,
    ) -> Self {
        if value.is_finite() {
            Self {
                value: Some(value),
                unit: unit.into(),
                timestamp_ms,
                source: source.into(),
                availability: Availability::Available,
                note: None,
            }
        } else {
            Self {
                value: None,
                unit: unit.into(),
                timestamp_ms,
                source: source.into(),
                availability: Availability::Error,
                note: Some("Non-finite sensor reading discarded".to_string()),
            }
        }
    }

    pub fn unavailable(
        unit: impl Into<String>,
        timestamp_ms: i64,
        source: impl Into<String>,
        availability: Availability,
        note: Option<String>,
    ) -> Self {
        let resolved_availability = match availability {
            Availability::Available => Availability::Unavailable,
            other => other,
        };
        Self {
            value: None,
            unit: unit.into(),
            timestamp_ms,
            source: source.into(),
            availability: resolved_availability,
            note,
        }
    }

    pub fn with_note(mut self, note: impl Into<String>) -> Self {
        self.note = Some(note.into());
        self
    }
}

/// Self-reported capability and runtime status for an independent collector.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CollectorCapability {
    pub collector_id: String,
    pub name: String,
    pub component: ComponentType,
    pub supported: bool,
    pub availability: Availability,
    pub poll_interval_secs: u64,
    pub source: String,
    pub requires_elevation: bool,
    pub last_success_ms: Option<i64>,
    pub last_error: Option<String>,
    pub notes: Option<String>,
}

/// Lightweight per-process CPU/RAM consumer summary.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProcessUsage {
    pub pid: u32,
    pub name: String,
    pub cpu_usage_pct: Option<f64>,
    pub memory_bytes: Option<u64>,
}

/// Physical RAM module metadata when exposed by firmware/SMBIOS.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RamModuleInfo {
    pub slot: Option<String>,
    pub manufacturer: Option<String>,
    pub part_number: Option<String>,
    pub capacity_bytes: Option<u64>,
    pub speed_mhz: Option<u32>,
    pub memory_type: Option<String>,
}

/// Snapshot of CPU usage, clocks, optional thermal/power telemetry, and top processes.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CpuSnapshot {
    pub model: String,
    pub cores: u32,
    pub logical_processors: u32,
    pub total_usage_pct: MetricReading,
    pub per_core_usage_pct: Vec<MetricReading>,
    pub clock_mhz: MetricReading,
    pub temperature_c: MetricReading,
    pub package_power_w: MetricReading,
    pub top_processes: Vec<ProcessUsage>,
    pub source: String,
    pub availability: Availability,
}

/// Snapshot of a single GPU adapter (integrated or dedicated).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GpuSnapshot {
    pub id: String,
    pub name: String,
    pub vendor: String,
    pub is_integrated: bool,
    pub utilization_pct: MetricReading,
    pub vram_used_mb: MetricReading,
    pub vram_total_mb: MetricReading,
    pub shared_memory_mb: MetricReading,
    pub temperature_c: MetricReading,
    pub power_w: MetricReading,
    pub clock_mhz: MetricReading,
    pub source: String,
    pub availability: Availability,
}

/// Snapshot of system memory, commit charge, optional module metadata, and top RAM consumers.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RamSnapshot {
    pub total_bytes: u64,
    pub available_bytes: u64,
    pub used_bytes: u64,
    pub usage_pct: MetricReading,
    pub committed_bytes: MetricReading,
    pub commit_limit_bytes: MetricReading,
    pub modules: Vec<RamModuleInfo>,
    pub top_processes: Vec<ProcessUsage>,
    pub source: String,
    pub availability: Availability,
}

/// Snapshot of a physical storage drive, throughput, SMART/NVMe counters, and 4-state health.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct StorageDriveSnapshot {
    pub id: String,
    pub model: String,
    pub interface_type: String,
    pub media_type: String,
    pub capacity_bytes: Option<u64>,
    pub read_bytes_per_sec: MetricReading,
    pub write_bytes_per_sec: MetricReading,
    pub temperature_c: MetricReading,
    pub wear_pct: MetricReading,
    pub power_on_hours: MetricReading,
    pub error_count: MetricReading,
    pub nvme_warning: Option<bool>,
    pub health_status: HealthStatus,
    pub health_reason: String,
    pub serial_number: Option<String>,
    pub source: String,
    pub availability: Availability,
}

/// Snapshot of a mounted logical volume / filesystem partition.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct StorageVolumeSnapshot {
    pub mount_point: String,
    pub label: String,
    pub file_system: String,
    pub total_bytes: u64,
    pub free_bytes: u64,
    pub used_bytes: u64,
    pub drive_id: Option<String>,
}

/// Snapshot of battery charge, capacity health, discharge rate, and consistency flags.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BatterySnapshot {
    pub present: bool,
    pub charge_pct: MetricReading,
    pub power_source: PowerSource,
    pub charging_state: ChargingState,
    pub remaining_minutes: MetricReading,
    pub design_capacity_mwh: MetricReading,
    pub full_charge_capacity_mwh: MetricReading,
    pub capacity_health_pct: MetricReading,
    pub discharge_rate_w: MetricReading,
    pub cycle_count: MetricReading,
    pub inconsistent_reading: bool,
    pub note: Option<String>,
    pub source: String,
    pub availability: Availability,
}

/// Generic temperature, fan, voltage, or power sensor reading.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SensorSnapshot {
    pub id: String,
    pub name: String,
    pub category: SensorCategory,
    pub value: Option<f64>,
    pub unit: String,
    pub limit_value: Option<f64>,
    pub source: String,
    pub timestamp_ms: i64,
    pub availability: Availability,
}

/// Aggregate power telemetry with an explicit overlap note explaining system vs component draw.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PowerSnapshot {
    pub battery_discharge_w: MetricReading,
    pub cpu_package_w: MetricReading,
    pub gpu_total_w: MetricReading,
    pub power_source: PowerSource,
    pub overlap_note: String,
}

/// Complete point-in-time snapshot of all hardware subsystems.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct HardwareSnapshot {
    pub timestamp_ms: i64,
    pub cpu: CpuSnapshot,
    pub gpus: Vec<GpuSnapshot>,
    pub ram: RamSnapshot,
    pub drives: Vec<StorageDriveSnapshot>,
    pub volumes: Vec<StorageVolumeSnapshot>,
    pub battery: BatterySnapshot,
    pub sensors: Vec<SensorSnapshot>,
    pub power: PowerSnapshot,
    pub capabilities: Vec<CollectorCapability>,
    pub degraded_collectors: Vec<String>,
}

/// Storage resolution tier for queried metric history.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum HistoryResolution {
    Raw,
    Minute,
    Hourly,
}

/// Request parameters for `get_metric_history`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct HistoryQuery {
    pub component: ComponentType,
    pub component_id: Option<String>,
    pub metric_name: String,
    pub start_ms: i64,
    pub end_ms: i64,
    pub max_points: Option<usize>,
}

/// Single point in a metric history series (preserves unavailable gaps as `None`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct HistoryPoint {
    pub timestamp_ms: i64,
    pub value: Option<f64>,
    pub min_value: Option<f64>,
    pub max_value: Option<f64>,
    pub availability: Availability,
}

/// Metric history series returned by `get_metric_history`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct HistorySeries {
    pub component: ComponentType,
    pub component_id: Option<String>,
    pub metric_name: String,
    pub unit: String,
    pub resolution: HistoryResolution,
    pub points: Vec<HistoryPoint>,
}

/// Notable event persisted in SQLite and emitted on the timeline.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TimelineEvent {
    pub id: String,
    pub timestamp_ms: i64,
    pub event_type: String,
    pub severity: Severity,
    pub title: String,
    pub details: String,
    pub component_id: Option<String>,
    pub evidence: Vec<String>,
}

/// Separates workload observations from hardware-health signals.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum InsightCategory {
    Workload,
    HardwareHealth,
}

/// Deterministic local rules-engine insight backed by observed evidence.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct InsightItem {
    pub id: String,
    pub category: InsightCategory,
    pub severity: Severity,
    pub title: String,
    pub explanation: String,
    pub time_range: String,
    pub evidence: Vec<String>,
    pub component_id: Option<String>,
}

/// Explain My PC deterministic summary report.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ExplainReport {
    pub generated_at_ms: i64,
    pub window_minutes: u32,
    pub summary: String,
    pub insights: Vec<InsightItem>,
    pub notes: Vec<String>,
}

/// Captured hardware inventory record stored locally for diff tracking.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct HardwareInventoryItem {
    pub id: String,
    pub component: ComponentType,
    pub name: String,
    pub identifier: Option<String>,
    pub serial_number: Option<String>,
    pub specs: BTreeMap<String, String>,
    pub first_seen_ms: i64,
    pub last_seen_ms: i64,
}

/// Type of hardware inventory change detected between snapshots.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum InventoryChangeType {
    Added,
    Removed,
    Changed,
}

/// Diff entry describing an added, removed, or modified hardware component.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct InventoryDiff {
    pub id: String,
    pub timestamp_ms: i64,
    pub change_type: InventoryChangeType,
    pub component: ComponentType,
    pub item_name: String,
    pub previous_value: Option<String>,
    pub current_value: Option<String>,
    pub summary: String,
}

/// Combined response for `get_inventory_and_diffs`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct InventoryReport {
    pub captured_at_ms: i64,
    pub items: Vec<HardwareInventoryItem>,
    pub diffs: Vec<InventoryDiff>,
}

/// Request payload for `compare_sessions`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SessionCompareRequest {
    pub label_a: String,
    pub start_a_ms: i64,
    pub end_a_ms: i64,
    pub label_b: String,
    pub start_b_ms: i64,
    pub end_b_ms: i64,
}

/// Aggregated statistics for a single monitoring session time window.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SessionSummary {
    pub label: String,
    pub start_ms: i64,
    pub end_ms: i64,
    pub sample_count: u64,
    pub avg_cpu_pct: Option<f64>,
    pub max_cpu_pct: Option<f64>,
    pub avg_ram_pct: Option<f64>,
    pub max_ram_pct: Option<f64>,
    pub avg_gpu_pct: Option<f64>,
    pub max_gpu_temp_c: Option<f64>,
    pub avg_discharge_w: Option<f64>,
    pub estimated_energy_wh: Option<f64>,
    pub power_source_summary: String,
}

/// Side-by-side comparison of two time windows (e.g. AC vs Battery or Before vs After).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SessionComparison {
    pub session_a: SessionSummary,
    pub session_b: SessionSummary,
    pub cpu_delta_pct: Option<f64>,
    pub ram_delta_pct: Option<f64>,
    pub gpu_delta_pct: Option<f64>,
    pub discharge_delta_w: Option<f64>,
    pub notes: Vec<String>,
}

/// User-selectable view profile emphasizing relevant metrics.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, Default)]
pub enum ViewProfile {
    #[default]
    Everyday,
    Laptop,
    Gaming,
    Storage,
    Developer,
}

/// Application color theme preference.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, Default)]
pub enum ThemeMode {
    #[default]
    Dark,
    Light,
    System,
}

/// Configuration for the movable compact desktop mini widget.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WidgetSettings {
    pub enabled: bool,
    pub always_on_top: bool,
    pub opacity: f64,
    pub locked: bool,
    pub metrics: Vec<String>,
    pub x: Option<i32>,
    pub y: Option<i32>,
}

impl Default for WidgetSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            always_on_top: true,
            opacity: 0.92,
            locked: false,
            metrics: vec![
                "cpu_usage".to_string(),
                "ram_usage".to_string(),
                "gpu_usage".to_string(),
                "battery_charge".to_string(),
            ],
            x: None,
            y: None,
        }
    }
}

/// Configurable SQLite retention tiers for raw, 1-minute, and hourly aggregates.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RetentionSettings {
    pub raw_hours: u32,
    pub minute_days: u32,
    pub hourly_days: u32,
}

impl Default for RetentionSettings {
    fn default() -> Self {
        Self {
            raw_hours: 24,
            minute_days: 7,
            hourly_days: 90,
        }
    }
}

/// Collector polling intervals and background visibility throttling.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PollingSettings {
    pub cpu_ram_secs: u64,
    pub gpu_secs: u64,
    pub battery_secs: u64,
    pub storage_health_mins: u64,
    pub reduce_when_hidden: bool,
}

impl Default for PollingSettings {
    fn default() -> Self {
        Self {
            cpu_ram_secs: 2,
            gpu_secs: 5,
            battery_secs: 15,
            storage_health_mins: 15,
            reduce_when_hidden: true,
        }
    }
}

/// Sustained alert thresholds and notification cooldown intervals.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AlertThresholds {
    pub cpu_high_pct: f64,
    pub cpu_high_duration_secs: u64,
    pub ram_high_pct: f64,
    pub ram_high_duration_secs: u64,
    pub gpu_temp_high_c: f64,
    pub drive_temp_high_c: f64,
    pub battery_drain_high_w: f64,
    pub cooldown_secs: u64,
}

impl Default for AlertThresholds {
    fn default() -> Self {
        Self {
            cpu_high_pct: 90.0,
            cpu_high_duration_secs: 60,
            ram_high_pct: 88.0,
            ram_high_duration_secs: 60,
            gpu_temp_high_c: 85.0,
            drive_temp_high_c: 60.0,
            battery_drain_high_w: 25.0,
            cooldown_secs: 300,
        }
    }
}

/// Top-level persisted application settings.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AppSettings {
    pub active_profile: ViewProfile,
    pub theme: ThemeMode,
    pub start_with_windows: bool,
    pub minimize_to_tray: bool,
    pub widget: WidgetSettings,
    pub retention: RetentionSettings,
    pub polling: PollingSettings,
    pub alerts: AlertThresholds,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            active_profile: ViewProfile::Everyday,
            theme: ThemeMode::Dark,
            start_with_windows: false,
            minimize_to_tray: true,
            widget: WidgetSettings::default(),
            retention: RetentionSettings::default(),
            polling: PollingSettings::default(),
            alerts: AlertThresholds::default(),
        }
    }
}

/// Supported export formats for reports and diagnostics.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum ExportFormat {
    Csv,
    Json,
    Html,
}

/// Privacy redaction controls for shared reports.
/// Serial numbers and hostname are excluded by default.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ExportRedactionOptions {
    pub exclude_serial_numbers: bool,
    pub exclude_hostname: bool,
    pub exclude_volume_paths: bool,
    pub exclude_process_names: bool,
}

impl Default for ExportRedactionOptions {
    fn default() -> Self {
        Self {
            exclude_serial_numbers: true,
            exclude_hostname: true,
            exclude_volume_paths: false,
            exclude_process_names: false,
        }
    }
}

/// Generated export preview shown before writing or sharing a report.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ExportPreview {
    pub format: ExportFormat,
    pub content: String,
    pub redacted_fields: Vec<String>,
    pub suggested_filename: String,
}

/// Result returned after saving an export file locally.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ExportSaveResult {
    pub path: String,
    pub bytes_written: usize,
    pub redacted_fields: Vec<String>,
}

/// Computes battery capacity health strictly as `(full_charge_capacity / design_capacity) * 100.0`
/// only when both inputs are present, positive, finite, and internally consistent.
///
/// Returns `(health_pct, inconsistent_reading, note)`.
pub fn compute_battery_capacity_health(
    design_capacity_mwh: Option<f64>,
    full_charge_capacity_mwh: Option<f64>,
) -> (Option<f64>, bool, Option<String>) {
    match (design_capacity_mwh, full_charge_capacity_mwh) {
        (Some(design), Some(full)) => {
            if !design.is_finite() || !full.is_finite() || design <= 0.0 || full <= 0.0 {
                return (
                    None,
                    true,
                    Some(
                        "Battery firmware reported non-positive or invalid capacity values; health omitted."
                            .to_string(),
                    ),
                );
            }
            let ratio_pct = (full / design) * 100.0;
            if ratio_pct > 110.0 {
                return (
                    None,
                    true,
                    Some(format!(
                        "Full charge capacity ({full:.0} mWh) exceeds design capacity ({design:.0} mWh) by >10%; flagged as inconsistent."
                    )),
                );
            }
            let note = if ratio_pct > 100.0 {
                Some("Full charge capacity slightly exceeds rated design capacity (within manufacturing tolerance).".to_string())
            } else {
                None
            };
            (Some((ratio_pct * 10.0).round() / 10.0), false, note)
        }
        (None, None) => (
            None,
            false,
            Some("Design and full charge capacities were not reported by firmware.".to_string()),
        ),
        _ => (
            None,
            true,
            Some(
                "Only one of design capacity or full charge capacity was reported; capacity health cannot be calculated."
                    .to_string(),
            ),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn battery_health_computes_accurately() {
        let (health, inconsistent, note) =
            compute_battery_capacity_health(Some(50_000.0), Some(44_500.0));
        assert_eq!(health, Some(89.0));
        assert!(!inconsistent);
        assert!(note.is_none());
    }

    #[test]
    fn battery_health_flags_inconsistent_over_110_pct() {
        let (health, inconsistent, note) =
            compute_battery_capacity_health(Some(50_000.0), Some(62_000.0));
        assert_eq!(health, None);
        assert!(inconsistent);
        assert!(note.is_some());
    }

    #[test]
    fn battery_health_flags_zero_or_missing_side() {
        let (h1, inc1, _) = compute_battery_capacity_health(Some(0.0), Some(40_000.0));
        assert_eq!(h1, None);
        assert!(inc1);

        let (h2, inc2, _) = compute_battery_capacity_health(Some(50_000.0), None);
        assert_eq!(h2, None);
        assert!(inc2);
    }

    #[test]
    fn default_export_redaction_excludes_serial_numbers() {
        let opts = ExportRedactionOptions::default();
        assert!(opts.exclude_serial_numbers);
        assert!(opts.exclude_hostname);
    }

    #[test]
    fn metric_reading_unavailable_never_sets_zero() {
        let reading = MetricReading::unavailable(
            "RPM",
            1_700_000_000_000,
            "EC Sensor",
            Availability::Unsupported,
            Some("Fan tachometer not exposed".to_string()),
        );
        assert_eq!(reading.value, None);
        assert_eq!(reading.availability, Availability::Unsupported);
    }
}
