//! End-to-end integration tests for the HardwareScope Rust backend pipeline.
//!
//! Exercises `hardwarescope_lib` public APIs across:
//! 1. Synthetic `HardwareSnapshot` -> in-memory SQLite `Database` -> rollups & pruning
//! 2. `RulesEngine` (sustained load, cooldowns, Workload vs HardwareHealth separation,
//!    non-causal battery correlation, wear/error deltas)
//! 3. `extract_inventory` / `compute_inventory_hash` / `merge_first_seen` / `diff_inventory`
//! 4. `compare_sessions` (Battery vs AC windows, Wh integration, honest deltas)
//! 5. `build_export_preview` & `save_export_file` (default serial-number & hostname
//!    redaction across CSV, JSON, and HTML, plus no zero-substitution)
//! 6. Core spec invariants (4-state drive health, battery capacity consistency,
//!    GPU power aggregation without zero-substitution, settings persistence)

use hardwarescope::database::export::{build_export_preview, save_export_file};
use hardwarescope::database::Database;
use hardwarescope::insights::comparison::compare_sessions;
use hardwarescope::insights::inventory::{
    compute_inventory_hash, diff_inventory, extract_inventory, merge_first_seen,
};
use hardwarescope::insights::rules::RulesEngine;
use hardwarescope::models::{
    AlertThresholds, AppSettings, Availability, BatterySnapshot, ChargingState, ComponentType,
    CpuSnapshot, ExportFormat, ExportRedactionOptions, GpuSnapshot, HardwareSnapshot, HealthStatus,
    HistoryQuery, InsightCategory, InventoryChangeType, InventoryReport, MetricReading,
    PowerSnapshot, PowerSource, ProcessUsage, RamSnapshot, RetentionSettings, SensorCategory,
    SensorSnapshot, SessionCompareRequest, StorageDriveSnapshot, StorageVolumeSnapshot,
    ViewProfile,
};
use hardwarescope::providers::{
    aggregate_gpu_power, classify_drive_health, compute_battery_capacity_health, DriveHealthInputs,
};

const GIB: u64 = 1_073_741_824;

#[derive(Clone)]
struct SyntheticParams {
    ts_ms: i64,
    cpu_pct: f64,
    ram_total_gib: u64,
    ram_pct: f64,
    gpu_pct: f64,
    gpu_temp_c: f64,
    on_battery: bool,
    discharge_w: Option<f64>,
    drive_wear_pct: f64,
    drive_errors: f64,
    drive_health: HealthStatus,
    drive_serial: Option<String>,
}

impl Default for SyntheticParams {
    fn default() -> Self {
        Self {
            ts_ms: 1_750_000_000_000,
            cpu_pct: 32.0,
            ram_total_gib: 16,
            ram_pct: 52.0,
            gpu_pct: 20.0,
            gpu_temp_c: 58.0,
            on_battery: false,
            discharge_w: None,
            drive_wear_pct: 4.0,
            drive_errors: 0.0,
            drive_health: HealthStatus::Normal,
            drive_serial: Some("SN-PRIVATE-99881122".to_string()),
        }
    }
}

fn make_snapshot(p: &SyntheticParams) -> HardwareSnapshot {
    let ts = p.ts_ms;
    let total_bytes = p.ram_total_gib * GIB;
    let used_bytes = ((p.ram_pct / 100.0) * total_bytes as f64) as u64;
    let available_bytes = total_bytes.saturating_sub(used_bytes);
    let power_source = if p.on_battery {
        PowerSource::Battery
    } else {
        PowerSource::Ac
    };
    let charging_state = if p.on_battery {
        ChargingState::Discharging
    } else {
        ChargingState::Full
    };

    let discharge_reading = match p.discharge_w {
        Some(w) if p.on_battery => MetricReading::available(w, "W", ts, "Win32 Battery IOCTL"),
        _ => MetricReading::unavailable(
            "W",
            ts,
            "Win32 Battery IOCTL",
            Availability::Unavailable,
            Some("System is on AC power; battery is not discharging.".to_string()),
        ),
    };

    HardwareSnapshot {
        timestamp_ms: ts,
        cpu: CpuSnapshot {
            model: "AMD Ryzen 7 7840HS".to_string(),
            cores: 8,
            logical_processors: 16,
            total_usage_pct: MetricReading::available(p.cpu_pct, "%", ts, "sysinfo"),
            per_core_usage_pct: vec![
                MetricReading::available(p.cpu_pct, "%", ts, "sysinfo"),
                MetricReading::available((p.cpu_pct * 0.9).min(100.0), "%", ts, "sysinfo"),
            ],
            clock_mhz: MetricReading::available(3800.0, "MHz", ts, "sysinfo"),
            temperature_c: MetricReading::unavailable(
                "°C",
                ts,
                "sysinfo",
                Availability::PermissionRequired,
                Some("Requires elevated sensor provider".to_string()),
            ),
            package_power_w: MetricReading::unavailable(
                "W",
                ts,
                "sysinfo",
                Availability::Unsupported,
                None,
            ),
            top_processes: vec![ProcessUsage {
                pid: 4242,
                name: "compiler.exe".to_string(),
                cpu_usage_pct: Some(p.cpu_pct * 0.7),
                memory_bytes: Some(2 * GIB),
            }],
            source: "sysinfo".to_string(),
            availability: Availability::Available,
        },
        gpus: vec![
            GpuSnapshot {
                id: "gpu-0-dgpu".to_string(),
                name: "NVIDIA GeForce RTX 4060 Laptop GPU".to_string(),
                vendor: "NVIDIA".to_string(),
                is_integrated: false,
                utilization_pct: MetricReading::available(p.gpu_pct, "%", ts, "NVIDIA NVML"),
                vram_used_mb: MetricReading::available(2048.0, "MB", ts, "NVIDIA NVML"),
                vram_total_mb: MetricReading::available(8192.0, "MB", ts, "NVIDIA NVML"),
                shared_memory_mb: MetricReading::available(8192.0, "MB", ts, "Win32 DXGI"),
                temperature_c: MetricReading::available(p.gpu_temp_c, "°C", ts, "NVIDIA NVML"),
                power_w: MetricReading::available(35.0, "W", ts, "NVIDIA NVML"),
                clock_mhz: MetricReading::available(1920.0, "MHz", ts, "NVIDIA NVML"),
                source: "Win32 DXGI + NVIDIA NVML".to_string(),
                availability: Availability::Available,
            },
            GpuSnapshot {
                id: "gpu-1-igpu".to_string(),
                name: "AMD Radeon 780M Graphics".to_string(),
                vendor: "AMD".to_string(),
                is_integrated: true,
                utilization_pct: MetricReading::unavailable(
                    "%",
                    ts,
                    "Win32 DXGI",
                    Availability::Unsupported,
                    None,
                ),
                vram_used_mb: MetricReading::unavailable(
                    "MB",
                    ts,
                    "Win32 DXGI",
                    Availability::Unsupported,
                    None,
                ),
                vram_total_mb: MetricReading::available(512.0, "MB", ts, "Win32 DXGI"),
                shared_memory_mb: MetricReading::available(8192.0, "MB", ts, "Win32 DXGI"),
                temperature_c: MetricReading::unavailable(
                    "°C",
                    ts,
                    "Win32 DXGI",
                    Availability::Unsupported,
                    None,
                ),
                power_w: MetricReading::unavailable(
                    "W",
                    ts,
                    "Win32 DXGI",
                    Availability::Unsupported,
                    None,
                ),
                clock_mhz: MetricReading::unavailable(
                    "MHz",
                    ts,
                    "Win32 DXGI",
                    Availability::Unsupported,
                    None,
                ),
                source: "Win32 DXGI".to_string(),
                availability: Availability::Available,
            },
        ],
        ram: RamSnapshot {
            total_bytes,
            available_bytes,
            used_bytes,
            usage_pct: MetricReading::available(p.ram_pct, "%", ts, "Win32 GlobalMemoryStatusEx"),
            committed_bytes: MetricReading::available(
                (used_bytes as f64) * 1.15,
                "B",
                ts,
                "Win32 GlobalMemoryStatusEx",
            ),
            commit_limit_bytes: MetricReading::available(
                (total_bytes as f64) * 1.5,
                "B",
                ts,
                "Win32 GlobalMemoryStatusEx",
            ),
            modules: vec![],
            top_processes: vec![ProcessUsage {
                pid: 4242,
                name: "compiler.exe".to_string(),
                cpu_usage_pct: Some(p.cpu_pct * 0.7),
                memory_bytes: Some(2 * GIB),
            }],
            source: "Win32 GlobalMemoryStatusEx + sysinfo".to_string(),
            availability: Availability::Available,
        },
        drives: vec![StorageDriveSnapshot {
            id: "physical-drive-0".to_string(),
            model: "Samsung SSD 990 PRO 1TB".to_string(),
            interface_type: "NVMe".to_string(),
            media_type: "NVMe SSD".to_string(),
            capacity_bytes: Some(1_000_204_886_016),
            read_bytes_per_sec: MetricReading::available(12_500_000.0, "B/s", ts, "sysinfo Disks"),
            write_bytes_per_sec: MetricReading::available(4_200_000.0, "B/s", ts, "sysinfo Disks"),
            temperature_c: MetricReading::available(42.0, "°C", ts, "Win32 Storage IOCTL"),
            wear_pct: MetricReading::available(p.drive_wear_pct, "%", ts, "Win32 Storage IOCTL"),
            power_on_hours: MetricReading::available(1150.0, "h", ts, "Win32 Storage IOCTL"),
            error_count: MetricReading::available(
                p.drive_errors,
                "errors",
                ts,
                "Win32 Storage IOCTL",
            ),
            nvme_warning: Some(p.drive_health == HealthStatus::Warning),
            health_status: p.drive_health,
            health_reason: match p.drive_health {
                HealthStatus::Normal => "NVMe SMART counters within normal thresholds.".to_string(),
                HealthStatus::Attention => {
                    "Elevated wear or media error counter observed.".to_string()
                }
                HealthStatus::Warning => "NVMe critical warning bitmask active.".to_string(),
                HealthStatus::Unknown => "SMART counters unavailable.".to_string(),
            },
            serial_number: p.drive_serial.clone(),
            source: "Win32 Storage IOCTL + sysinfo".to_string(),
            availability: Availability::Available,
        }],
        volumes: vec![StorageVolumeSnapshot {
            mount_point: "C:\\".to_string(),
            label: "WindowsOS".to_string(),
            file_system: "NTFS".to_string(),
            total_bytes: 900 * GIB,
            free_bytes: 400 * GIB,
            used_bytes: 500 * GIB,
            drive_id: Some("physical-drive-0".to_string()),
        }],
        battery: BatterySnapshot {
            present: true,
            charge_pct: MetricReading::available(78.0, "%", ts, "Win32 GetSystemPowerStatus"),
            power_source,
            charging_state,
            remaining_minutes: if p.on_battery {
                MetricReading::available(165.0, "min", ts, "Win32 GetSystemPowerStatus")
            } else {
                MetricReading::unavailable(
                    "min",
                    ts,
                    "Win32 GetSystemPowerStatus",
                    Availability::Unavailable,
                    None,
                )
            },
            design_capacity_mwh: MetricReading::available(
                60_000.0,
                "mWh",
                ts,
                "Win32 Battery IOCTL",
            ),
            full_charge_capacity_mwh: MetricReading::available(
                52_800.0,
                "mWh",
                ts,
                "Win32 Battery IOCTL",
            ),
            capacity_health_pct: MetricReading::available(88.0, "%", ts, "Win32 Battery IOCTL"),
            discharge_rate_w: discharge_reading.clone(),
            cycle_count: MetricReading::available(112.0, "cycles", ts, "Win32 Battery IOCTL"),
            inconsistent_reading: false,
            note: None,
            source: "Win32 Power + Battery IOCTL".to_string(),
            availability: Availability::Available,
        },
        sensors: vec![
            SensorSnapshot {
                id: "sensor-0-nvme".to_string(),
                name: "NVMe Composite".to_string(),
                category: SensorCategory::Temperature,
                value: Some(42.0),
                unit: "°C".to_string(),
                limit_value: Some(70.0),
                source: "sysinfo Components".to_string(),
                timestamp_ms: ts,
                availability: Availability::Available,
            },
            SensorSnapshot {
                id: "sensor-1-cpu-fan".to_string(),
                name: "CPU Fan Speed".to_string(),
                category: SensorCategory::Fan,
                value: None,
                unit: "RPM".to_string(),
                limit_value: None,
                source: "sysinfo Components".to_string(),
                timestamp_ms: ts,
                availability: Availability::Unsupported,
            },
        ],
        power: PowerSnapshot {
            battery_discharge_w: discharge_reading,
            cpu_package_w: MetricReading::unavailable(
                "W",
                ts,
                "sysinfo",
                Availability::Unsupported,
                None,
            ),
            gpu_total_w: MetricReading::available(35.0, "W", ts, "Aggregated GPU Telemetry"),
            power_source,
            overlap_note: "Component power readings overlap with total battery discharge."
                .to_string(),
        },
        capabilities: vec![],
        degraded_collectors: vec![],
    }
}

#[test]
fn end_to_end_snapshot_persistence_rollups_and_pruning() {
    let db = Database::open_in_memory().expect("in-memory SQLite database");
    // Align to an exact hour boundary so old_ts and old_ts + 10s fall in the same 1m bucket
    let now_ms: i64 = (1_750_000_000_000 / 3_600_000) * 3_600_000;
    let old_ts = now_ms - (30 * 3_600_000); // 30h ago -> older than 24h raw tier, within 7d 1m tier
    let recent_ts = now_ms - (3 * 60_000); // 3m ago -> retained in raw AND rolled up to 1m

    let snap_old_1 = make_snapshot(&SyntheticParams {
        ts_ms: old_ts,
        cpu_pct: 20.0,
        ..Default::default()
    });
    let snap_old_2 = make_snapshot(&SyntheticParams {
        ts_ms: old_ts + 10_000,
        cpu_pct: 40.0,
        ..Default::default()
    });
    let snap_recent = make_snapshot(&SyntheticParams {
        ts_ms: recent_ts,
        cpu_pct: 55.0,
        ..Default::default()
    });

    assert!(db.record_snapshot(&snap_old_1).unwrap() > 0);
    assert!(db.record_snapshot(&snap_old_2).unwrap() > 0);
    assert!(db.record_snapshot(&snap_recent).unwrap() > 0);

    let report = db
        .run_retention(&RetentionSettings::default(), now_ms)
        .expect("retention rollup & prune");

    assert!(
        report.rolled_up_1m > 0,
        "expected 1m rollups to be generated"
    );
    assert!(
        report.rolled_up_1h > 0,
        "expected 1h rollups to be generated"
    );
    assert!(
        report.pruned_raw > 0,
        "expected expired raw samples to be pruned"
    );

    // Old CPU samples were pruned from raw, so query falls back cleanly to 1m rollup (avg 30.0%)
    let old_cpu = db
        .query_metric_history(&HistoryQuery {
            component: ComponentType::Cpu,
            component_id: Some("cpu".to_string()),
            metric_name: "cpu_usage".to_string(),
            start_ms: old_ts - 120_000,
            end_ms: old_ts + 120_000,
            max_points: None,
        })
        .expect("query old CPU series");
    assert_eq!(old_cpu.points.len(), 1);
    assert_eq!(old_cpu.points[0].value, Some(30.0));
    assert_eq!(old_cpu.points[0].min_value, Some(20.0));
    assert_eq!(old_cpu.points[0].max_value, Some(40.0));
    assert_eq!(old_cpu.points[0].availability, Availability::Available);

    // Unavailable CPU temperature MUST stay NULL (never coerced to 0.0) across rollups
    let old_cpu_temp = db
        .query_metric_history(&HistoryQuery {
            component: ComponentType::Cpu,
            component_id: Some("cpu".to_string()),
            metric_name: "cpu_temp".to_string(),
            start_ms: old_ts - 120_000,
            end_ms: old_ts + 120_000,
            max_points: None,
        })
        .expect("query old unavailable CPU temp");
    assert_eq!(old_cpu_temp.points.len(), 1);
    assert_eq!(old_cpu_temp.points[0].value, None);
    assert_eq!(
        old_cpu_temp.points[0].availability,
        Availability::PermissionRequired
    );

    db.flush_checkpoint()
        .expect("WAL checkpoint should succeed cleanly");
}

#[test]
fn end_to_end_rules_engine_sustained_load_cooldown_and_category_separation() {
    let db = Database::open_in_memory().expect("in-memory db");
    let mut engine = RulesEngine::new();
    let mut thresholds = AlertThresholds::default();
    thresholds.cpu_high_pct = 90.0;
    thresholds.cpu_high_duration_secs = 60;
    thresholds.cooldown_secs = 300;
    thresholds.battery_drain_high_w = 25.0;

    let t0: i64 = 1_750_000_000_000;

    // 1. Single high-CPU spike must NOT fire sustained CPU alert
    let s0 = make_snapshot(&SyntheticParams {
        ts_ms: t0,
        cpu_pct: 95.0,
        gpu_pct: 42.0,
        on_battery: true,
        discharge_w: Some(29.0),
        drive_wear_pct: 5.0,
        drive_errors: 0.0,
        ..Default::default()
    });
    let ev0 = engine.evaluate_live(&s0, &thresholds);
    assert!(
        !ev0.iter().any(|e| e.event_type == "cpu_sustained_high"),
        "single sample must not trigger sustained CPU alert"
    );

    // 2. 25s later: battery discharge sustained (>= 20s) fires with non-causal phrasing; CPU still < 60s
    let s1 = make_snapshot(&SyntheticParams {
        ts_ms: t0 + 25_000,
        cpu_pct: 94.0,
        gpu_pct: 45.0,
        on_battery: true,
        discharge_w: Some(31.0),
        drive_wear_pct: 5.0,
        drive_errors: 0.0,
        ..Default::default()
    });
    let ev1 = engine.evaluate_live(&s1, &thresholds);
    assert!(!ev1.iter().any(|e| e.event_type == "cpu_sustained_high"));
    let batt_ev = ev1
        .iter()
        .find(|e| e.event_type == "battery_drain_high")
        .expect("expected sustained battery_drain_high event");
    let batt_lower = batt_ev.details.to_lowercase();
    assert!(
        batt_lower.contains("correlation") || batt_lower.contains("concurrently"),
        "battery drain must be phrased as correlation: {}",
        batt_ev.details
    );
    assert!(
        !batt_lower.contains("caused by"),
        "battery drain must never claim causation: {}",
        batt_ev.details
    );

    // 3. 60s after t0: sustained CPU alert fires, plus wear/error delta & Attention health
    let s2 = make_snapshot(&SyntheticParams {
        ts_ms: t0 + 60_000,
        cpu_pct: 96.0,
        gpu_pct: 48.0,
        on_battery: true,
        discharge_w: Some(30.0),
        drive_wear_pct: 6.0,
        drive_errors: 2.0,
        drive_health: HealthStatus::Attention,
        ..Default::default()
    });
    let ev2 = engine.evaluate_live(&s2, &thresholds);
    let cpu_ev = ev2
        .iter()
        .find(|e| e.event_type == "cpu_sustained_high")
        .expect("expected cpu_sustained_high after 60s");
    assert!(cpu_ev.details.contains("compiler.exe"));
    assert!(ev2.iter().any(|e| e.event_type == "storage_wear_delta"));
    assert!(ev2.iter().any(|e| e.event_type == "storage_error_delta"));

    for ev in ev0.iter().chain(ev1.iter()).chain(ev2.iter()) {
        db.insert_event(ev).expect("persist timeline event");
    }

    // 4. 10s later (inside 300s cooldown): cpu_sustained_high MUST be suppressed
    let s3 = make_snapshot(&SyntheticParams {
        ts_ms: t0 + 70_000,
        cpu_pct: 97.0,
        on_battery: true,
        discharge_w: Some(30.0),
        drive_wear_pct: 6.0,
        drive_errors: 2.0,
        drive_health: HealthStatus::Attention,
        ..Default::default()
    });
    let ev3 = engine.evaluate_live(&s3, &thresholds);
    assert!(
        !ev3.iter().any(|e| e.event_type == "cpu_sustained_high"),
        "cooldown must suppress repeated CPU alert"
    );

    // 5. Verify Explain My PC separates Workload vs HardwareHealth with evidence & time ranges
    let persisted_events = db.get_timeline_events(None, Some(50)).unwrap();
    assert!(persisted_events.len() >= 3);

    let report = engine.build_explain_report(60, &thresholds, Some(&s3), &persisted_events);
    assert!(
        report
            .insights
            .iter()
            .any(|i| i.category == InsightCategory::Workload),
        "expected Workload insight"
    );
    assert!(
        report
            .insights
            .iter()
            .any(|i| i.category == InsightCategory::HardwareHealth),
        "expected HardwareHealth insight"
    );
    for insight in &report.insights {
        assert!(!insight.time_range.is_empty());
        assert!(!insight.evidence.is_empty());
    }
}

#[test]
fn end_to_end_inventory_diffs_preserve_first_seen_and_never_leak_serials() {
    let db = Database::open_in_memory().expect("in-memory db");
    let t0 = 1_750_000_000_000i64;
    let t1 = t0 + 86_400_000;

    let snap_a = make_snapshot(&SyntheticParams {
        ts_ms: t0,
        ram_total_gib: 16,
        drive_serial: Some("SN-ALPHA-SECRET-001".to_string()),
        ..Default::default()
    });
    let items_a = extract_inventory(&snap_a);
    let hash_a = compute_inventory_hash(&items_a);
    db.save_inventory_snapshot(&hash_a, t0, &items_a).unwrap();

    // Hardware changed: RAM upgraded 16 -> 32 GiB, second drive added, iGPU removed
    let mut snap_b = make_snapshot(&SyntheticParams {
        ts_ms: t1,
        ram_total_gib: 32,
        drive_serial: Some("SN-ALPHA-SECRET-001".to_string()),
        ..Default::default()
    });
    snap_b.gpus.retain(|g| !g.is_integrated);
    snap_b.drives.push(StorageDriveSnapshot {
        id: "physical-drive-1".to_string(),
        model: "Crucial MX500 2TB".to_string(),
        interface_type: "SATA".to_string(),
        media_type: "SSD".to_string(),
        capacity_bytes: Some(2_000_398_934_016),
        read_bytes_per_sec: MetricReading::available(0.0, "B/s", t1, "sysinfo Disks"),
        write_bytes_per_sec: MetricReading::available(0.0, "B/s", t1, "sysinfo Disks"),
        temperature_c: MetricReading::available(36.0, "°C", t1, "Win32 Storage IOCTL"),
        wear_pct: MetricReading::unavailable(
            "%",
            t1,
            "Win32 Storage IOCTL",
            Availability::Unavailable,
            None,
        ),
        power_on_hours: MetricReading::available(400.0, "h", t1, "Win32 Storage IOCTL"),
        error_count: MetricReading::available(0.0, "errors", t1, "Win32 Storage IOCTL"),
        nvme_warning: None,
        health_status: HealthStatus::Normal,
        health_reason: "OK".to_string(),
        serial_number: Some("SN-DO-NOT-LEAK-7744".to_string()),
        source: "Win32 Storage IOCTL + sysinfo".to_string(),
        availability: Availability::Available,
    });

    let mut items_b = extract_inventory(&snap_b);
    let hash_b = compute_inventory_hash(&items_b);
    assert_ne!(hash_a, hash_b);

    let (_, _, loaded_prev) = db
        .load_latest_inventory_snapshot()
        .unwrap()
        .expect("previous inventory snapshot");
    merge_first_seen(&loaded_prev, &mut items_b);

    // Unchanged CPU item must retain original first_seen_ms
    let cpu_item = items_b
        .iter()
        .find(|i| i.component == ComponentType::Cpu)
        .expect("CPU inventory item");
    assert_eq!(cpu_item.first_seen_ms, t0);
    assert_eq!(cpu_item.last_seen_ms, t1);

    let (diffs, events) = diff_inventory(&loaded_prev, &items_b, t1);
    db.save_inventory_snapshot(&hash_b, t1, &items_b).unwrap();
    db.append_inventory_diffs(&diffs).unwrap();

    let stored_diffs = db.load_inventory_diffs().unwrap();
    assert_eq!(stored_diffs.len(), 3);
    assert!(stored_diffs.iter().any(
        |d| d.change_type == InventoryChangeType::Changed && d.component == ComponentType::Ram
    ));
    assert!(stored_diffs
        .iter()
        .any(|d| d.change_type == InventoryChangeType::Added
            && d.component == ComponentType::Storage));
    assert!(stored_diffs.iter().any(
        |d| d.change_type == InventoryChangeType::Removed && d.component == ComponentType::Gpu
    ));

    for d in &stored_diffs {
        assert!(!d.summary.contains("SN-DO-NOT-LEAK-7744"));
        assert!(!d.summary.contains("SN-ALPHA-SECRET-001"));
    }
    for e in &events {
        assert!(!e.title.contains("SN-DO-NOT-LEAK-7744"));
        assert!(!e.details.contains("SN-DO-NOT-LEAK-7744"));
    }
}

#[test]
fn end_to_end_session_comparison_ac_vs_battery() {
    let db = Database::open_in_memory().expect("in-memory db");
    let base_a = 1_750_000_000_000i64;
    let base_b = base_a + 3_600_000;

    // Session A: 30 minutes on Battery at 25% CPU, 18W discharge -> 9.0 Wh
    for i in 0..=6 {
        let snap = make_snapshot(&SyntheticParams {
            ts_ms: base_a + i * 300_000,
            cpu_pct: 25.0,
            ram_pct: 50.0,
            gpu_pct: 12.0,
            gpu_temp_c: 54.0,
            on_battery: true,
            discharge_w: Some(18.0),
            ..Default::default()
        });
        db.record_snapshot(&snap).unwrap();
    }

    // Session B: 30 minutes on AC at 60% CPU, higher GPU load, no battery discharge
    for i in 0..=6 {
        let snap = make_snapshot(&SyntheticParams {
            ts_ms: base_b + i * 300_000,
            cpu_pct: 60.0,
            ram_pct: 65.0,
            gpu_pct: 52.0,
            gpu_temp_c: 74.0,
            on_battery: false,
            discharge_w: None,
            ..Default::default()
        });
        db.record_snapshot(&snap).unwrap();
    }

    let cmp = compare_sessions(
        &db,
        &SessionCompareRequest {
            label_a: "Battery Run".to_string(),
            start_a_ms: base_a,
            end_a_ms: base_a + 1_800_000,
            label_b: "AC Run".to_string(),
            start_b_ms: base_b,
            end_b_ms: base_b + 1_800_000,
        },
    )
    .expect("session comparison");

    assert_eq!(cmp.session_a.avg_cpu_pct, Some(25.0));
    assert_eq!(cmp.session_b.avg_cpu_pct, Some(60.0));
    assert_eq!(cmp.cpu_delta_pct, Some(35.0));
    assert_eq!(cmp.session_a.estimated_energy_wh, Some(9.0));
    assert_eq!(cmp.session_b.estimated_energy_wh, None);
    assert_eq!(cmp.discharge_delta_w, None);
    assert!(cmp.session_a.power_source_summary.starts_with("Battery"));
    assert!(cmp.session_b.power_source_summary.starts_with("AC"));
    assert!(cmp
        .notes
        .iter()
        .any(|n| n.contains("Power conditions differed")));
}

#[test]
fn end_to_end_export_redacts_serials_and_hostname_by_default_across_formats() {
    let secret_serial = "SN-PRIVATE-99881122";
    let mut snap = make_snapshot(&SyntheticParams {
        drive_serial: Some(secret_serial.to_string()),
        ..Default::default()
    });
    // Also plant the serial in health_reason to verify text scrubbing
    snap.drives[0].health_reason = format!("Healthy NVMe drive ({secret_serial})");

    let items = extract_inventory(&snap);
    let inventory = InventoryReport {
        captured_at_ms: snap.timestamp_ms,
        items,
        diffs: vec![],
    };

    let mut engine = RulesEngine::new();
    let thresholds = AlertThresholds::default();
    let events = engine.evaluate_live(&snap, &thresholds);
    let mut explain = engine.build_explain_report(60, &thresholds, Some(&snap), &events);
    explain.notes.push(format!("Internal ref: {secret_serial}"));

    let default_opts = ExportRedactionOptions::default();
    assert!(default_opts.exclude_serial_numbers);
    assert!(default_opts.exclude_hostname);

    let host_name = sysinfo::System::host_name().filter(|h| {
        h.len() >= 6
            && !matches!(
                h.to_ascii_lowercase().as_str(),
                "localhost" | "windows" | "desktop"
            )
    });

    for fmt in [ExportFormat::Csv, ExportFormat::Json, ExportFormat::Html] {
        let preview =
            build_export_preview(&snap, &explain, &inventory, &events, fmt, &default_opts);
        assert!(
            !preview.content.contains(secret_serial),
            "Serial number leaked in {:?} export",
            fmt
        );
        assert!(preview
            .redacted_fields
            .contains(&"serial_number".to_string()));
        assert!(preview.redacted_fields.contains(&"hostname".to_string()));

        if let Some(ref host) = host_name {
            assert!(
                !preview.content.contains(host),
                "Hostname '{host}' leaked in {:?} export",
                fmt
            );
        }

        if fmt == ExportFormat::Json {
            let parsed: serde_json::Value =
                serde_json::from_str(&preview.content).expect("valid JSON export");
            assert_eq!(parsed["hostname"], "[REDACTED]");
            assert!(parsed["snapshot"]["drives"][0]["serial_number"].is_null());
            assert!(parsed["inventory"]["items"]
                .as_array()
                .unwrap()
                .iter()
                .all(|item| item["serial_number"].is_null()));
        }

        if fmt == ExportFormat::Csv {
            // Unavailable CPU temp must be empty value column, never 0
            assert!(preview
                .content
                .contains("Cpu,AMD Ryzen 7 7840HS,temperature_c,,°C,PermissionRequired,sysinfo"));
            assert!(!preview.content.contains(",serial_number,"));
        }

        if fmt == ExportFormat::Html {
            assert!(preview.content.contains("Host: [REDACTED]"));
        }
    }

    // Verify safe file export write & cleanup in temp directory
    let json_preview = build_export_preview(
        &snap,
        &explain,
        &inventory,
        &events,
        ExportFormat::Json,
        &default_opts,
    );
    let temp_dir = std::env::temp_dir().join(format!(
        "hardwarescope-integration-test-{}",
        snap.timestamp_ms
    ));
    let saved = save_export_file(&json_preview, None, &temp_dir).expect("save export file");
    assert_eq!(saved.bytes_written, json_preview.content.len());
    let disk_content = std::fs::read_to_string(&saved.path).expect("read saved export");
    assert!(!disk_content.contains(secret_serial));
    let _ = std::fs::remove_dir_all(&temp_dir);
}

#[test]
fn spec_invariants_health_battery_gpu_power_and_settings() {
    // 1. 4-state drive health (never fabricates % or failure dates)
    assert_eq!(
        classify_drive_health(&DriveHealthInputs::default()).0,
        HealthStatus::Unknown
    );
    assert_eq!(
        classify_drive_health(&DriveHealthInputs {
            nvme_critical_warning: Some(0),
            wear_pct: Some(10.0),
            error_count: Some(0),
            ..Default::default()
        })
        .0,
        HealthStatus::Normal
    );
    assert_eq!(
        classify_drive_health(&DriveHealthInputs {
            nvme_critical_warning: Some(0),
            wear_pct: Some(85.0),
            ..Default::default()
        })
        .0,
        HealthStatus::Attention
    );
    assert_eq!(
        classify_drive_health(&DriveHealthInputs {
            nvme_critical_warning: Some(0x01),
            ..Default::default()
        })
        .0,
        HealthStatus::Warning
    );

    // 2. Battery capacity health = (full / design) * 100 only when consistent
    let (ok_pct, ok_inc, _) = compute_battery_capacity_health(Some(60_000.0), Some(51_000.0));
    assert_eq!(ok_pct, Some(85.0));
    assert!(!ok_inc);

    let (bad_pct, bad_inc, _) = compute_battery_capacity_health(Some(50_000.0), Some(62_000.0));
    assert_eq!(bad_pct, None);
    assert!(bad_inc);

    // 3. GPU power aggregation never substitutes 0.0 when unsupported
    let snap = make_snapshot(&SyntheticParams::default());
    let igpu_only = vec![snap.gpus[1].clone()];
    let agg_unsupported = aggregate_gpu_power(&igpu_only, snap.timestamp_ms);
    assert_eq!(agg_unsupported.value, None);
    assert_eq!(agg_unsupported.availability, Availability::Unavailable);

    // 4. Settings round-trip persistence in SQLite
    let db = Database::open_in_memory().expect("in-memory db");
    let mut settings = AppSettings::default();
    settings.active_profile = ViewProfile::Developer;
    settings.polling.cpu_ram_secs = 3;
    settings.retention.raw_hours = 48;
    db.save_settings(&settings).unwrap();
    assert_eq!(db.load_settings().unwrap(), settings);

    // Ensure empty inventory report serializes cleanly
    let empty_inv = InventoryReport {
        captured_at_ms: 0,
        items: vec![],
        diffs: vec![],
    };
    assert!(serde_json::to_string(&empty_inv).is_ok());
}
