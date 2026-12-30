//! Deterministic local rules engine and "Explain My PC" report generator.
//!
//! Enforces:
//! - Sustained thresholds (prevents single-sample spike noise)
//! - Per-rule cooldowns (prevents alert spam)
//! - Explicit separation of `InsightCategory::Workload` vs `InsightCategory::HardwareHealth`
//! - Strict correlation-not-causation phrasing for battery discharge vs CPU/GPU load
//! - Zero fabricated failure dates or invented drive health percentages

use std::collections::{HashMap, VecDeque};

use chrono::DateTime;
use uuid::Uuid;

use crate::models::{
    AlertThresholds, Availability, ChargingState, ExplainReport, HardwareSnapshot, HealthStatus,
    InsightCategory, InsightItem, PowerSource, SensorCategory, Severity, TimelineEvent,
};

const MAX_HISTORY_SAMPLES: usize = 1_800; // ~1 hour at 2-second cadence
const GIB: f64 = 1_073_741_824.0;

/// Stateful deterministic rules engine evaluated on live hardware snapshots.
pub struct RulesEngine {
    history: VecDeque<HardwareSnapshot>,
    cooldowns: HashMap<String, i64>,
    last_power_source: Option<PowerSource>,
    last_charging_state: Option<ChargingState>,
    baseline_drive_wear: HashMap<String, (i64, f64)>,
    baseline_drive_errors: HashMap<String, (i64, f64)>,
}

impl Default for RulesEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl RulesEngine {
    pub fn new() -> Self {
        Self {
            history: VecDeque::with_capacity(256),
            cooldowns: HashMap::new(),
            last_power_source: None,
            last_charging_state: None,
            baseline_drive_wear: HashMap::new(),
            baseline_drive_errors: HashMap::new(),
        }
    }

    /// Evaluates a freshly collected snapshot against sustained thresholds and
    /// cooldowns, returning any newly emitted `TimelineEvent` records.
    pub fn evaluate_live(
        &mut self,
        snapshot: &HardwareSnapshot,
        thresholds: &AlertThresholds,
    ) -> Vec<TimelineEvent> {
        let now_ms = snapshot.timestamp_ms;
        let cooldown_ms = (thresholds.cooldown_secs.max(1) as i64) * 1_000;

        self.history.push_back(snapshot.clone());
        while self.history.len() > MAX_HISTORY_SAMPLES {
            self.history.pop_front();
        }

        let mut events = Vec::new();

        // 1. Sustained High CPU (Workload)
        let cpu_dur_ms = (thresholds.cpu_high_duration_secs.max(1) as i64) * 1_000;
        if let Some((avg_cpu, max_cpu, span_secs)) =
            self.sustained_cpu_exceedance(now_ms, cpu_dur_ms, thresholds.cpu_high_pct)
        {
            if self.try_fire_cooldown("cpu_sustained_high", now_ms, cooldown_ms) {
                let top_proc_desc = snapshot
                    .cpu
                    .top_processes
                    .first()
                    .map(|p| format!("{} ({:.1}% CPU)", p.name, p.cpu_usage_pct.unwrap_or(0.0)))
                    .unwrap_or_else(|| "top process unavailable".to_string());

                let mut evidence = vec![
                    format!(
                        "Average CPU utilization: {:.1}% (threshold {:.0}%)",
                        avg_cpu, thresholds.cpu_high_pct
                    ),
                    format!("Peak CPU utilization: {:.1}% over {}s", max_cpu, span_secs),
                    format!("Top sampled CPU process: {}", top_proc_desc),
                ];
                if let Some(clock) = snapshot.cpu.clock_mhz.value {
                    evidence.push(format!("Current CPU clock: {:.0} MHz", clock));
                }

                events.push(TimelineEvent {
                    id: format!("evt-{}", Uuid::new_v4()),
                    timestamp_ms: now_ms,
                    event_type: "cpu_sustained_high".to_string(),
                    severity: if avg_cpu >= 95.0 {
                        Severity::Warning
                    } else {
                        Severity::Attention
                    },
                    title: format!("Sustained high CPU workload ({:.0}% avg)", avg_cpu),
                    details: format!(
                        "CPU utilization stayed at or above {:.0}% for {}s. Top sampled consumer: {}.",
                        thresholds.cpu_high_pct, span_secs, top_proc_desc
                    ),
                    component_id: Some("cpu".to_string()),
                    evidence,
                });
            }
        }

        // 2. Sustained RAM Pressure (Workload)
        let ram_dur_ms = (thresholds.ram_high_duration_secs.max(1) as i64) * 1_000;
        if let Some((avg_ram, span_secs)) =
            self.sustained_ram_exceedance(now_ms, ram_dur_ms, thresholds.ram_high_pct)
        {
            if self.try_fire_cooldown("ram_sustained_pressure", now_ms, cooldown_ms) {
                let avail_gib = snapshot.ram.available_bytes as f64 / GIB;
                let total_gib = snapshot.ram.total_bytes as f64 / GIB;
                let commit_note = match (
                    snapshot.ram.committed_bytes.value,
                    snapshot.ram.commit_limit_bytes.value,
                ) {
                    (Some(c), Some(l)) if l > 0.0 => {
                        format!(
                            "Commit charge: {:.1} / {:.1} GiB ({:.0}%)",
                            c / GIB,
                            l / GIB,
                            (c / l) * 100.0
                        )
                    }
                    _ => "Commit charge unavailable".to_string(),
                };
                let top_mem_proc = snapshot
                    .ram
                    .top_processes
                    .first()
                    .map(|p| {
                        let mb = p.memory_bytes.unwrap_or(0) as f64 / (1024.0 * 1024.0);
                        format!("{} ({:.0} MiB)", p.name, mb)
                    })
                    .unwrap_or_else(|| "top process unavailable".to_string());

                events.push(TimelineEvent {
                    id: format!("evt-{}", Uuid::new_v4()),
                    timestamp_ms: now_ms,
                    event_type: "ram_sustained_pressure".to_string(),
                    severity: if avg_ram >= 94.0 || avail_gib < 1.0 {
                        Severity::Warning
                    } else {
                        Severity::Attention
                    },
                    title: format!("Sustained memory pressure ({:.0}% used)", avg_ram),
                    details: format!(
                        "RAM remained above {:.0}% for {}s with {:.2} GiB available out of {:.1} GiB. Top memory process: {}.",
                        thresholds.ram_high_pct, span_secs, avail_gib, total_gib, top_mem_proc
                    ),
                    component_id: Some("ram".to_string()),
                    evidence: vec![
                        format!("Average RAM usage: {:.1}% over {}s", avg_ram, span_secs),
                        format!("Available RAM: {:.2} GiB of {:.1} GiB", avail_gib, total_gib),
                        commit_note,
                        format!("Top sampled RAM process: {}", top_mem_proc),
                    ],
                });
            }
        }

        // 3. GPU Thermal Threshold (HardwareHealth)
        for gpu in &snapshot.gpus {
            if let Some(temp) = gpu.temperature_c.value {
                let sustained_gpu =
                    self.sustained_gpu_temp(&gpu.id, now_ms, 10_000, thresholds.gpu_temp_high_c);
                let critical_spike = temp >= thresholds.gpu_temp_high_c + 8.0;
                if sustained_gpu || critical_spike {
                    let rule_key = format!("gpu_temp_high:{}", gpu.id);
                    if self.try_fire_cooldown(&rule_key, now_ms, cooldown_ms) {
                        events.push(TimelineEvent {
                            id: format!("evt-{}", Uuid::new_v4()),
                            timestamp_ms: now_ms,
                            event_type: "gpu_temp_high".to_string(),
                            severity: if temp >= thresholds.gpu_temp_high_c + 8.0 {
                                Severity::Critical
                            } else {
                                Severity::Warning
                            },
                            title: format!("{} temperature elevated ({:.1} °C)", gpu.name, temp),
                            details: format!(
                                "GPU temperature reached {:.1} °C, exceeding the configured {:.0} °C limit.",
                                temp, thresholds.gpu_temp_high_c
                            ),
                            component_id: Some(gpu.id.clone()),
                            evidence: vec![
                                format!("GPU temperature: {:.1} °C", temp),
                                format!("Configured limit: {:.0} °C", thresholds.gpu_temp_high_c),
                                format!("Source: {}", gpu.temperature_c.source),
                            ],
                        });
                    }
                }
            }
        }

        // 4. Sensor Thermal Limit (HardwareHealth)
        for sensor in &snapshot.sensors {
            if sensor.category == SensorCategory::Temperature {
                if let (Some(val), Some(limit)) = (sensor.value, sensor.limit_value) {
                    if val >= limit {
                        let rule_key = format!("sensor_over_limit:{}", sensor.id);
                        if self.try_fire_cooldown(&rule_key, now_ms, cooldown_ms) {
                            events.push(TimelineEvent {
                                id: format!("evt-{}", Uuid::new_v4()),
                                timestamp_ms: now_ms,
                                event_type: "sensor_temp_limit".to_string(),
                                severity: Severity::Warning,
                                title: format!(
                                    "{} exceeded reported limit ({:.1} {})",
                                    sensor.name, val, sensor.unit
                                ),
                                details: format!(
                                    "Temperature sensor reported {:.1} {} against a reported limit of {:.1} {}.",
                                    val, sensor.unit, limit, sensor.unit
                                ),
                                component_id: Some(sensor.id.clone()),
                                evidence: vec![
                                    format!("Observed: {:.1} {}", val, sensor.unit),
                                    format!("Reported limit: {:.1} {}", limit, sensor.unit),
                                    format!("Source: {}", sensor.source),
                                ],
                            });
                        }
                    }
                }
            }
        }

        // 5. Storage Thermal, Health Warnings & Wear/Error Deltas (HardwareHealth)
        for drive in &snapshot.drives {
            if let Some(temp) = drive.temperature_c.value {
                if temp >= thresholds.drive_temp_high_c {
                    let rule_key = format!("drive_temp_high:{}", drive.id);
                    if self.try_fire_cooldown(&rule_key, now_ms, cooldown_ms) {
                        events.push(TimelineEvent {
                            id: format!("evt-{}", Uuid::new_v4()),
                            timestamp_ms: now_ms,
                            event_type: "storage_temp_high".to_string(),
                            severity: if temp >= thresholds.drive_temp_high_c + 10.0 {
                                Severity::Critical
                            } else {
                                Severity::Warning
                            },
                            title: format!("{} temperature high ({:.1} °C)", drive.model, temp),
                            details: format!(
                                "Drive temperature reached {:.1} °C (threshold {:.0} °C).",
                                temp, thresholds.drive_temp_high_c
                            ),
                            component_id: Some(drive.id.clone()),
                            evidence: vec![
                                format!("Drive temperature: {:.1} °C", temp),
                                format!("Threshold: {:.0} °C", thresholds.drive_temp_high_c),
                                format!("Source: {}", drive.temperature_c.source),
                            ],
                        });
                    }
                }
            }

            if drive.nvme_warning == Some(true) || drive.health_status == HealthStatus::Warning {
                let rule_key = format!("drive_warning:{}", drive.id);
                if self.try_fire_cooldown(&rule_key, now_ms, cooldown_ms) {
                    events.push(TimelineEvent {
                        id: format!("evt-{}", Uuid::new_v4()),
                        timestamp_ms: now_ms,
                        event_type: "storage_health_warning".to_string(),
                        severity: Severity::Critical,
                        title: format!("Storage warning reported by {}", drive.model),
                        details: format!(
                            "Device-reported storage health is {:?}: {}. Back up critical data promptly.",
                            drive.health_status, drive.health_reason
                        ),
                        component_id: Some(drive.id.clone()),
                        evidence: vec![
                            format!("Health state: {:?}", drive.health_status),
                            format!("Reason: {}", drive.health_reason),
                            format!("NVMe critical warning flag: {:?}", drive.nvme_warning),
                        ],
                    });
                }
            }

            // Track wear % delta across intervals
            if let Some(wear) = drive.wear_pct.value {
                if let Some((prev_ts, prev_wear)) = self.baseline_drive_wear.get(&drive.id).copied()
                {
                    if wear > prev_wear + 0.01 {
                        let delta = wear - prev_wear;
                        let rule_key = format!("drive_wear_delta:{}", drive.id);
                        if self.try_fire_cooldown(&rule_key, now_ms, cooldown_ms) {
                            events.push(TimelineEvent {
                                id: format!("evt-{}", Uuid::new_v4()),
                                timestamp_ms: now_ms,
                                event_type: "storage_wear_delta".to_string(),
                                severity: Severity::Attention,
                                title: format!(
                                    "{} wear indicator increased by {:.1}%",
                                    drive.model, delta
                                ),
                                details: format!(
                                    "Reported drive wear rose from {:.1}% to {:.1}% since {}.",
                                    prev_wear,
                                    wear,
                                    format_utc_time(prev_ts)
                                ),
                                component_id: Some(drive.id.clone()),
                                evidence: vec![
                                    format!("Previous wear: {:.1}%", prev_wear),
                                    format!("Current wear: {:.1}% (+{:.1}%)", wear, delta),
                                ],
                            });
                        }
                        self.baseline_drive_wear
                            .insert(drive.id.clone(), (now_ms, wear));
                    }
                } else {
                    self.baseline_drive_wear
                        .insert(drive.id.clone(), (now_ms, wear));
                }
            }

            // Track error count delta across intervals
            if let Some(errs) = drive.error_count.value {
                if let Some((prev_ts, prev_errs)) =
                    self.baseline_drive_errors.get(&drive.id).copied()
                {
                    if errs > prev_errs {
                        let delta = errs - prev_errs;
                        let rule_key = format!("drive_error_delta:{}", drive.id);
                        if self.try_fire_cooldown(&rule_key, now_ms, cooldown_ms) {
                            events.push(TimelineEvent {
                                id: format!("evt-{}", Uuid::new_v4()),
                                timestamp_ms: now_ms,
                                event_type: "storage_error_delta".to_string(),
                                severity: Severity::Warning,
                                title: format!(
                                    "{} recorded +{:.0} new media/SMART error(s)",
                                    drive.model, delta
                                ),
                                details: format!(
                                    "Device error counter increased from {:.0} to {:.0} since {}. Monitor closely and maintain backups.",
                                    prev_errs,
                                    errs,
                                    format_utc_time(prev_ts)
                                ),
                                component_id: Some(drive.id.clone()),
                                evidence: vec![
                                    format!("Previous error count: {:.0}", prev_errs),
                                    format!("Current error count: {:.0} (+{:.0})", errs, delta),
                                ],
                            });
                        }
                        self.baseline_drive_errors
                            .insert(drive.id.clone(), (now_ms, errs));
                    }
                } else {
                    self.baseline_drive_errors
                        .insert(drive.id.clone(), (now_ms, errs));
                }
            }
        }

        // 6. Low Free Disk Space (HardwareHealth)
        for vol in &snapshot.volumes {
            if vol.total_bytes == 0 {
                continue;
            }
            let free_pct = (vol.free_bytes as f64 / vol.total_bytes as f64) * 100.0;
            let free_gib = vol.free_bytes as f64 / GIB;
            if free_pct < 10.0 || free_gib < 15.0 {
                let rule_key = format!("volume_low_space:{}", vol.mount_point);
                if self.try_fire_cooldown(&rule_key, now_ms, cooldown_ms.max(1_800_000)) {
                    let severity = if free_pct < 5.0 || free_gib < 5.0 {
                        Severity::Warning
                    } else {
                        Severity::Attention
                    };
                    events.push(TimelineEvent {
                        id: format!("evt-{}", Uuid::new_v4()),
                        timestamp_ms: now_ms,
                        event_type: "low_disk_space".to_string(),
                        severity,
                        title: format!(
                            "Low free space on {} ({:.1} GiB / {:.1}% free)",
                            vol.mount_point, free_gib, free_pct
                        ),
                        details: format!(
                            "Volume {} ({}) has {:.1} GiB remaining out of {:.1} GiB.",
                            vol.mount_point,
                            if vol.label.is_empty() {
                                &vol.file_system
                            } else {
                                &vol.label
                            },
                            free_gib,
                            vol.total_bytes as f64 / GIB
                        ),
                        component_id: vol
                            .drive_id
                            .clone()
                            .or_else(|| Some(vol.mount_point.clone())),
                        evidence: vec![
                            format!("Mount: {}", vol.mount_point),
                            format!("Free space: {:.1} GiB ({:.1}%)", free_gib, free_pct),
                        ],
                    });
                }
            }
        }

        // 7. Charger / Power Source State Changes (Workload)
        let current_source = snapshot.battery.power_source;
        let current_charging = snapshot.battery.charging_state;
        let charge_note = snapshot
            .battery
            .charge_pct
            .value
            .map(|c| format!("{c:.0}%"))
            .unwrap_or_else(|| "Unavailable".to_string());
        let mut emitted_power_transition = false;

        if let Some(prev_source) = self.last_power_source {
            if prev_source != current_source
                && prev_source != PowerSource::Unknown
                && current_source != PowerSource::Unknown
            {
                emitted_power_transition = true;
                events.push(TimelineEvent {
                    id: format!("evt-{}", Uuid::new_v4()),
                    timestamp_ms: now_ms,
                    event_type: "power_source_change".to_string(),
                    severity: Severity::Info,
                    title: format!(
                        "Power source switched from {:?} to {:?}",
                        prev_source, current_source
                    ),
                    details: format!(
                        "System transitioned from {:?} to {:?} (battery charge: {}, state: {:?}).",
                        prev_source, current_source, charge_note, current_charging
                    ),
                    component_id: Some("battery".to_string()),
                    evidence: vec![
                        format!("Previous source: {:?}", prev_source),
                        format!("Current source: {:?}", current_source),
                        format!("Charging state: {:?}", current_charging),
                        format!("Charge level: {}", charge_note),
                    ],
                });
            }
        }
        if !emitted_power_transition {
            if let Some(prev_charging) = self.last_charging_state {
                if prev_charging != current_charging
                    && prev_charging != ChargingState::Unknown
                    && current_charging != ChargingState::Unknown
                    && current_charging != ChargingState::NotPresent
                {
                    events.push(TimelineEvent {
                        id: format!("evt-{}", Uuid::new_v4()),
                        timestamp_ms: now_ms,
                        event_type: "charger_state_change".to_string(),
                        severity: Severity::Info,
                        title: format!(
                            "Battery state changed from {:?} to {:?}",
                            prev_charging, current_charging
                        ),
                        details: format!(
                            "Battery charging state transitioned to {:?} at {} charge on {:?} power.",
                            current_charging, charge_note, current_source
                        ),
                        component_id: Some("battery".to_string()),
                        evidence: vec![
                            format!("Previous state: {:?}", prev_charging),
                            format!("Current state: {:?}", current_charging),
                            format!("Charge level: {}", charge_note),
                        ],
                    });
                }
            }
        }
        self.last_power_source = Some(current_source);
        self.last_charging_state = Some(current_charging);

        // 8. Battery Discharge Correlated with CPU/GPU Load (Workload — correlation ONLY)
        if snapshot.battery.present && snapshot.battery.power_source == PowerSource::Battery {
            if let Some((avg_drain, avg_cpu, max_gpu, span_secs)) = self
                .sustained_battery_drain_correlation(
                    now_ms,
                    20_000,
                    thresholds.battery_drain_high_w,
                )
            {
                if self.try_fire_cooldown("battery_drain_high", now_ms, cooldown_ms) {
                    let correlation_clause = if max_gpu >= 25.0 && avg_cpu >= 45.0 {
                        "Observed concurrently with elevated CPU and GPU activity (correlation observed; other subsystems such as display brightness may also contribute)."
                    } else if max_gpu >= 25.0 {
                        "Observed concurrently with active GPU utilization (correlation observed, not proven sole cause)."
                    } else if avg_cpu >= 45.0 {
                        "Observed concurrently with elevated CPU utilization (correlation observed, not proven sole cause)."
                    } else {
                        "Elevated total system discharge observed on battery without sustained high CPU/GPU load; display brightness, radios, or attached peripherals may be contributing."
                    };

                    events.push(TimelineEvent {
                        id: format!("evt-{}", Uuid::new_v4()),
                        timestamp_ms: now_ms,
                        event_type: "battery_drain_high".to_string(),
                        severity: Severity::Attention,
                        title: format!("Elevated battery discharge ({:.1} W avg)", avg_drain),
                        details: format!(
                            "Battery discharge averaged {:.1} W over {}s (threshold {:.0} W). {}",
                            avg_drain,
                            span_secs,
                            thresholds.battery_drain_high_w,
                            correlation_clause
                        ),
                        component_id: Some("battery".to_string()),
                        evidence: vec![
                            format!(
                                "Average discharge rate: {:.1} W over {}s",
                                avg_drain, span_secs
                            ),
                            format!("Concurrent avg CPU utilization: {:.1}%", avg_cpu),
                            format!("Concurrent peak GPU utilization: {:.1}%", max_gpu),
                        ],
                    });
                }
            }
        }

        // 9. Battery Capacity Degradation / Inconsistency (HardwareHealth)
        if snapshot.battery.present {
            if snapshot.battery.inconsistent_reading {
                if self.try_fire_cooldown(
                    "battery_inconsistent",
                    now_ms,
                    cooldown_ms.max(3_600_000),
                ) {
                    events.push(TimelineEvent {
                        id: format!("evt-{}", Uuid::new_v4()),
                        timestamp_ms: now_ms,
                        event_type: "battery_inconsistent".to_string(),
                        severity: Severity::Attention,
                        title: "Battery firmware reported inconsistent capacity readings".to_string(),
                        details: snapshot.battery.note.clone().unwrap_or_else(|| {
                            "Design capacity and full charge capacity values are inconsistent; capacity health percentage was intentionally omitted.".to_string()
                        }),
                        component_id: Some("battery".to_string()),
                        evidence: vec![
                            format!("Design capacity: {:?}", snapshot.battery.design_capacity_mwh.value),
                            format!("Full charge capacity: {:?}", snapshot.battery.full_charge_capacity_mwh.value),
                        ],
                    });
                }
            } else if let Some(health_pct) = snapshot.battery.capacity_health_pct.value {
                if health_pct < 80.0 {
                    if self.try_fire_cooldown(
                        "battery_capacity_degraded",
                        now_ms,
                        cooldown_ms.max(3_600_000),
                    ) {
                        let severity = if health_pct < 60.0 {
                            Severity::Warning
                        } else {
                            Severity::Attention
                        };
                        events.push(TimelineEvent {
                            id: format!("evt-{}", Uuid::new_v4()),
                            timestamp_ms: now_ms,
                            event_type: "battery_capacity_degraded".to_string(),
                            severity,
                            title: format!("Battery capacity below 80% ({:.1}% of design)", health_pct),
                            details: format!(
                                "Estimated battery capacity is {:.1}% of original design capacity based on firmware full-charge vs design mWh.",
                                health_pct
                            ),
                            component_id: Some("battery".to_string()),
                            evidence: vec![
                                format!("Capacity health: {:.1}%", health_pct),
                                format!(
                                    "Full / Design: {:?} / {:?} mWh",
                                    snapshot.battery.full_charge_capacity_mwh.value,
                                    snapshot.battery.design_capacity_mwh.value
                                ),
                                format!("Cycle count: {:?}", snapshot.battery.cycle_count.value),
                            ],
                        });
                    }
                }
            }
        }

        events
    }

    /// Generates a deterministic "Explain My PC" report over `window_minutes`.
    pub fn build_explain_report(
        &self,
        window_minutes: u32,
        thresholds: &AlertThresholds,
        latest: Option<&HardwareSnapshot>,
        recent_events: &[TimelineEvent],
    ) -> ExplainReport {
        let now_ms = latest
            .map(|s| s.timestamp_ms)
            .unwrap_or_else(|| chrono::Utc::now().timestamp_millis());
        let window_mins = window_minutes.max(1);
        let cutoff_ms = now_ms - (window_mins as i64) * 60_000;

        let window_samples: Vec<&HardwareSnapshot> = self
            .history
            .iter()
            .filter(|s| s.timestamp_ms >= cutoff_ms)
            .collect();

        let time_range_label =
            if let (Some(first), Some(last)) = (window_samples.first(), window_samples.last()) {
                format!(
                    "Last {} min ({} – {} UTC, {} samples)",
                    window_mins,
                    format_utc_hms(first.timestamp_ms),
                    format_utc_hms(last.timestamp_ms),
                    window_samples.len()
                )
            } else {
                format!("Last {} minutes (latest snapshot)", window_mins)
            };

        let mut insights: Vec<InsightItem> = Vec::new();
        let mut notes: Vec<String> = Vec::new();

        // --- WORKLOAD INSIGHTS ---
        let cpu_vals: Vec<f64> = window_samples
            .iter()
            .filter_map(|s| s.cpu.total_usage_pct.value)
            .collect();
        if !cpu_vals.is_empty() {
            let avg_cpu = mean(&cpu_vals);
            let max_cpu = cpu_vals.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            let high_frac = cpu_vals
                .iter()
                .filter(|&&v| v >= thresholds.cpu_high_pct)
                .count() as f64
                / cpu_vals.len() as f64;

            if high_frac >= 0.35 || avg_cpu >= thresholds.cpu_high_pct * 0.85 {
                let top_proc = latest
                    .and_then(|s| s.cpu.top_processes.first())
                    .map(|p| format!("{} ({:.1}% CPU)", p.name, p.cpu_usage_pct.unwrap_or(0.0)))
                    .unwrap_or_else(|| "Unavailable".to_string());

                insights.push(InsightItem {
                    id: "ins-workload-cpu".to_string(),
                    category: InsightCategory::Workload,
                    severity: if avg_cpu >= thresholds.cpu_high_pct {
                        Severity::Warning
                    } else {
                        Severity::Attention
                    },
                    title: format!("Elevated CPU workload ({:.1}% average)", avg_cpu),
                    explanation: format!(
                        "CPU utilization averaged {:.1}% (peak {:.1}%) across the window, with {:.0}% of samples at or above the {:.0}% threshold. Top sampled process: {}.",
                        avg_cpu,
                        max_cpu,
                        high_frac * 100.0,
                        thresholds.cpu_high_pct,
                        top_proc
                    ),
                    time_range: time_range_label.clone(),
                    evidence: vec![
                        format!("Avg CPU: {:.1}% | Peak CPU: {:.1}%", avg_cpu, max_cpu),
                        format!("Samples >= {:.0}%: {:.0}%", thresholds.cpu_high_pct, high_frac * 100.0),
                        format!("Top sampled CPU process: {}", top_proc),
                    ],
                    component_id: Some("cpu".to_string()),
                });
            }
        }

        // RAM pressure across window
        let ram_vals: Vec<f64> = window_samples
            .iter()
            .filter_map(|s| s.ram.usage_pct.value)
            .collect();
        if !ram_vals.is_empty() {
            let avg_ram = mean(&ram_vals);
            let max_ram = ram_vals.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            if avg_ram >= thresholds.ram_high_pct * 0.92 || max_ram >= thresholds.ram_high_pct {
                let avail_gib = latest
                    .map(|s| s.ram.available_bytes as f64 / GIB)
                    .unwrap_or(0.0);
                let top_mem = latest
                    .and_then(|s| s.ram.top_processes.first())
                    .map(|p| {
                        format!(
                            "{} ({:.0} MiB)",
                            p.name,
                            p.memory_bytes.unwrap_or(0) as f64 / (1024.0 * 1024.0)
                        )
                    })
                    .unwrap_or_else(|| "Unavailable".to_string());

                insights.push(InsightItem {
                    id: "ins-workload-ram".to_string(),
                    category: InsightCategory::Workload,
                    severity: if avg_ram >= thresholds.ram_high_pct {
                        Severity::Warning
                    } else {
                        Severity::Attention
                    },
                    title: format!("High memory utilization ({:.1}% average)", avg_ram),
                    explanation: format!(
                        "Memory usage averaged {:.1}% (peak {:.1}%) with {:.2} GiB currently available. High memory commitment can increase paging to disk.",
                        avg_ram, max_ram, avail_gib
                    ),
                    time_range: time_range_label.clone(),
                    evidence: vec![
                        format!("Avg RAM: {:.1}% | Peak RAM: {:.1}%", avg_ram, max_ram),
                        format!("Available RAM: {:.2} GiB", avail_gib),
                        format!("Top memory process: {}", top_mem),
                    ],
                    component_id: Some("ram".to_string()),
                });
            }
        }

        // Battery discharge correlated with CPU/GPU activity (strictly non-causal)
        let battery_discharge_samples: Vec<(f64, f64, f64)> = window_samples
            .iter()
            .filter(|s| s.battery.present && s.battery.power_source == PowerSource::Battery)
            .filter_map(|s| {
                let drain = s.battery.discharge_rate_w.value?;
                let cpu = s.cpu.total_usage_pct.value.unwrap_or(0.0);
                let gpu = s
                    .gpus
                    .iter()
                    .filter_map(|g| g.utilization_pct.value)
                    .fold(0.0_f64, f64::max);
                Some((drain, cpu, gpu))
            })
            .collect();

        if !battery_discharge_samples.is_empty() {
            let avg_drain = battery_discharge_samples.iter().map(|x| x.0).sum::<f64>()
                / battery_discharge_samples.len() as f64;
            let active_load_samples: Vec<&(f64, f64, f64)> = battery_discharge_samples
                .iter()
                .filter(|(_, cpu, gpu)| *cpu >= 40.0 || *gpu >= 20.0)
                .collect();

            if avg_drain >= thresholds.battery_drain_high_w * 0.75
                && !active_load_samples.is_empty()
            {
                let active_drain = active_load_samples.iter().map(|x| x.0).sum::<f64>()
                    / active_load_samples.len() as f64;
                let active_share = (active_load_samples.len() as f64
                    / battery_discharge_samples.len() as f64)
                    * 100.0;

                insights.push(InsightItem {
                    id: "ins-workload-battery-correlation".to_string(),
                    category: InsightCategory::Workload,
                    severity: if avg_drain >= thresholds.battery_drain_high_w {
                        Severity::Attention
                    } else {
                        Severity::Info
                    },
                    title: "Higher battery discharge coincides with CPU/GPU activity".to_string(),
                    explanation: format!(
                        "Battery discharge averaged {:.1} W overall and {:.1} W during intervals with active CPU/GPU load ({:.0}% of battery samples). This reflects an observed correlation in the window rather than proven sole causation (display brightness, radios, and peripherals also draw battery power).",
                        avg_drain, active_drain, active_share
                    ),
                    time_range: time_range_label.clone(),
                    evidence: vec![
                        format!("Overall avg battery discharge: {:.1} W", avg_drain),
                        format!("Avg discharge during active CPU/GPU load: {:.1} W", active_drain),
                        format!("Active load overlap: {:.0}% of battery samples", active_share),
                    ],
                    component_id: Some("battery".to_string()),
                });
            }
        }

        // --- HARDWARE HEALTH INSIGHTS ---
        if let Some(snap) = latest {
            // Storage drive 4-state health & thermal checks
            for drive in &snap.drives {
                match drive.health_status {
                    HealthStatus::Warning | HealthStatus::Attention => {
                        insights.push(InsightItem {
                            id: format!("ins-health-drive-{}", drive.id),
                            category: InsightCategory::HardwareHealth,
                            severity: if drive.health_status == HealthStatus::Warning {
                                Severity::Critical
                            } else {
                                Severity::Attention
                            },
                            title: format!(
                                "{} health status is {:?}",
                                drive.model, drive.health_status
                            ),
                            explanation: format!(
                                "{}. HardwareScope reports device counters honestly and does not fabricate drive health percentages or failure dates.",
                                drive.health_reason
                            ),
                            time_range: "Latest storage health poll".to_string(),
                            evidence: vec![
                                format!("Drive: {} ({})", drive.model, drive.interface_type),
                                format!("Health state: {:?}", drive.health_status),
                                format!("Wear: {:?}", drive.wear_pct.value),
                                format!("Error counter: {:?}", drive.error_count.value),
                            ],
                            component_id: Some(drive.id.clone()),
                        });
                    }
                    HealthStatus::Normal | HealthStatus::Unknown => {}
                }

                if let Some(temp) = drive.temperature_c.value {
                    if temp >= thresholds.drive_temp_high_c {
                        insights.push(InsightItem {
                            id: format!("ins-health-drive-temp-{}", drive.id),
                            category: InsightCategory::HardwareHealth,
                            severity: Severity::Warning,
                            title: format!("{} running warm ({:.1} °C)", drive.model, temp),
                            explanation: format!(
                                "Current drive temperature ({:.1} °C) is at or above the {:.0} °C threshold.",
                                temp, thresholds.drive_temp_high_c
                            ),
                            time_range: "Latest storage poll".to_string(),
                            evidence: vec![
                                format!("Temperature: {:.1} °C", temp),
                                format!("Threshold: {:.0} °C", thresholds.drive_temp_high_c),
                            ],
                            component_id: Some(drive.id.clone()),
                        });
                    }
                }
            }

            // Low disk space check
            for vol in &snap.volumes {
                if vol.total_bytes > 0 {
                    let free_pct = (vol.free_bytes as f64 / vol.total_bytes as f64) * 100.0;
                    let free_gib = vol.free_bytes as f64 / GIB;
                    if free_pct < 10.0 || free_gib < 15.0 {
                        insights.push(InsightItem {
                            id: format!("ins-health-vol-{}", vol.mount_point),
                            category: InsightCategory::HardwareHealth,
                            severity: if free_pct < 5.0 || free_gib < 5.0 {
                                Severity::Warning
                            } else {
                                Severity::Attention
                            },
                            title: format!("Low free storage on {}", vol.mount_point),
                            explanation: format!(
                                "{:.1} GiB ({:.1}%) remaining on {}. Very low free space can slow SSD writes and block updates.",
                                free_gib, free_pct, vol.mount_point
                            ),
                            time_range: "Latest volume poll".to_string(),
                            evidence: vec![
                                format!("Free: {:.1} GiB ({:.1}%)", free_gib, free_pct),
                                format!("Total: {:.1} GiB", vol.total_bytes as f64 / GIB),
                            ],
                            component_id: vol.drive_id.clone().or_else(|| Some(vol.mount_point.clone())),
                        });
                    }
                }
            }

            // GPU thermals
            for gpu in &snap.gpus {
                if let Some(temp) = gpu.temperature_c.value {
                    if temp >= thresholds.gpu_temp_high_c {
                        insights.push(InsightItem {
                            id: format!("ins-health-gpu-temp-{}", gpu.id),
                            category: InsightCategory::HardwareHealth,
                            severity: Severity::Warning,
                            title: format!("{} temperature elevated ({:.1} °C)", gpu.name, temp),
                            explanation: format!(
                                "GPU temperature is {:.1} °C (configured limit {:.0} °C). Check airflow and cooling under load.",
                                temp, thresholds.gpu_temp_high_c
                            ),
                            time_range: "Latest GPU poll".to_string(),
                            evidence: vec![
                                format!("GPU temp: {:.1} °C", temp),
                                format!("Limit: {:.0} °C", thresholds.gpu_temp_high_c),
                            ],
                            component_id: Some(gpu.id.clone()),
                        });
                    }
                }
            }

            // Battery capacity health / inconsistency
            if snap.battery.present {
                if snap.battery.inconsistent_reading {
                    insights.push(InsightItem {
                        id: "ins-health-battery-inconsistent".to_string(),
                        category: InsightCategory::HardwareHealth,
                        severity: Severity::Attention,
                        title: "Battery capacity readings are inconsistent".to_string(),
                        explanation: snap.battery.note.clone().unwrap_or_else(|| {
                            "Firmware reported inconsistent design vs full charge capacity values; health percentage was omitted.".to_string()
                        }),
                        time_range: "Latest battery poll".to_string(),
                        evidence: vec![
                            format!("Design capacity: {:?} mWh", snap.battery.design_capacity_mwh.value),
                            format!("Full charge capacity: {:?} mWh", snap.battery.full_charge_capacity_mwh.value),
                        ],
                        component_id: Some("battery".to_string()),
                    });
                } else if let Some(health_pct) = snap.battery.capacity_health_pct.value {
                    let severity = if health_pct < 60.0 {
                        Severity::Warning
                    } else if health_pct < 80.0 {
                        Severity::Attention
                    } else {
                        Severity::Info
                    };
                    insights.push(InsightItem {
                        id: "ins-health-battery-capacity".to_string(),
                        category: InsightCategory::HardwareHealth,
                        severity,
                        title: format!("Battery retains {:.1}% of design capacity", health_pct),
                        explanation:
                            "Computed as (full_charge_capacity / design_capacity) * 100 from firmware battery counters."
                                .to_string(),
                        time_range: "Latest battery poll".to_string(),
                        evidence: vec![
                            format!("Estimated capacity health: {:.1}%", health_pct),
                            format!("Design capacity: {:?} mWh", snap.battery.design_capacity_mwh.value),
                            format!("Full charge capacity: {:?} mWh", snap.battery.full_charge_capacity_mwh.value),
                            format!("Cycle count: {:?}", snap.battery.cycle_count.value),
                        ],
                        component_id: Some("battery".to_string()),
                    });
                }
            }

            // Note degraded / unavailable collectors so the user knows what was excluded from rules
            if !snap.degraded_collectors.is_empty() {
                notes.push(format!(
                    "Collectors currently unavailable or unsupported ({}) were excluded from automated rules rather than substituted with zero.",
                    snap.degraded_collectors.join(", ")
                ));
            }
            if snap.cpu.temperature_c.availability != Availability::Available {
                notes.push(format!(
                    "CPU temperature is {:?} on this system and is excluded from thermal rules.",
                    snap.cpu.temperature_c.availability
                ));
            }
        }

        // Note any recent power source transitions observed in persisted events
        let power_switches = recent_events
            .iter()
            .filter(|e| e.timestamp_ms >= cutoff_ms && e.event_type == "power_source_change")
            .count();
        if power_switches > 0 {
            notes.push(format!(
                "{} AC/Battery power source transition(s) occurred during the last {} minutes.",
                power_switches, window_mins
            ));
        }

        let summary = build_summary_text(&insights);

        ExplainReport {
            generated_at_ms: now_ms,
            window_minutes: window_mins,
            summary,
            insights,
            notes,
        }
    }

    fn try_fire_cooldown(&mut self, rule_key: &str, now_ms: i64, cooldown_ms: i64) -> bool {
        if let Some(&last_fired) = self.cooldowns.get(rule_key) {
            if now_ms - last_fired < cooldown_ms {
                return false;
            }
        }
        self.cooldowns.insert(rule_key.to_string(), now_ms);
        true
    }

    fn sustained_cpu_exceedance(
        &self,
        now_ms: i64,
        duration_ms: i64,
        threshold_pct: f64,
    ) -> Option<(f64, f64, i64)> {
        let mut streak: Vec<(i64, f64)> = Vec::new();
        for snap in self.history.iter().rev() {
            match snap.cpu.total_usage_pct.value {
                Some(v) if v >= threshold_pct => {
                    streak.push((snap.timestamp_ms, v));
                    if now_ms - snap.timestamp_ms >= duration_ms {
                        break;
                    }
                }
                _ => break,
            }
        }

        if streak.len() < 2 {
            return None;
        }
        let span_ms = streak.first()?.0 - streak.last()?.0;
        if span_ms < duration_ms {
            return None;
        }
        let avg = streak.iter().map(|(_, v)| *v).sum::<f64>() / streak.len() as f64;
        let max = streak
            .iter()
            .map(|(_, v)| *v)
            .fold(f64::NEG_INFINITY, f64::max);
        Some((avg, max, (span_ms / 1000).max(1)))
    }

    fn sustained_ram_exceedance(
        &self,
        now_ms: i64,
        duration_ms: i64,
        threshold_pct: f64,
    ) -> Option<(f64, i64)> {
        let mut streak: Vec<(i64, f64)> = Vec::new();
        for snap in self.history.iter().rev() {
            match snap.ram.usage_pct.value {
                Some(v) if v >= threshold_pct => {
                    streak.push((snap.timestamp_ms, v));
                    if now_ms - snap.timestamp_ms >= duration_ms {
                        break;
                    }
                }
                _ => break,
            }
        }

        if streak.len() < 2 {
            return None;
        }
        let span_ms = streak.first()?.0 - streak.last()?.0;
        if span_ms < duration_ms {
            return None;
        }
        let avg = streak.iter().map(|(_, v)| *v).sum::<f64>() / streak.len() as f64;
        Some((avg, (span_ms / 1000).max(1)))
    }

    fn sustained_gpu_temp(
        &self,
        gpu_id: &str,
        now_ms: i64,
        duration_ms: i64,
        threshold_c: f64,
    ) -> bool {
        let mut streak: Vec<i64> = Vec::new();
        for snap in self.history.iter().rev() {
            let temp = snap
                .gpus
                .iter()
                .find(|g| g.id == gpu_id)
                .and_then(|g| g.temperature_c.value);
            match temp {
                Some(t) if t >= threshold_c => {
                    streak.push(snap.timestamp_ms);
                    if now_ms - snap.timestamp_ms >= duration_ms {
                        break;
                    }
                }
                _ => break,
            }
        }
        if streak.len() < 2 {
            return false;
        }
        let span_ms = streak[0] - streak[streak.len() - 1];
        span_ms >= duration_ms
    }

    fn sustained_battery_drain_correlation(
        &self,
        now_ms: i64,
        duration_ms: i64,
        threshold_w: f64,
    ) -> Option<(f64, f64, f64, i64)> {
        let mut streak: Vec<(i64, f64, f64, f64)> = Vec::new();
        for snap in self.history.iter().rev() {
            if !snap.battery.present || snap.battery.power_source != PowerSource::Battery {
                break;
            }
            match snap.battery.discharge_rate_w.value {
                Some(drain) if drain >= threshold_w => {
                    let cpu = snap.cpu.total_usage_pct.value.unwrap_or(0.0);
                    let gpu = snap
                        .gpus
                        .iter()
                        .filter_map(|g| g.utilization_pct.value)
                        .fold(0.0_f64, f64::max);
                    streak.push((snap.timestamp_ms, drain, cpu, gpu));
                    if now_ms - snap.timestamp_ms >= duration_ms {
                        break;
                    }
                }
                _ => break,
            }
        }

        if streak.len() < 2 {
            return None;
        }
        let span_ms = streak.first()?.0 - streak.last()?.0;
        if span_ms < duration_ms {
            return None;
        }
        let avg_drain = streak.iter().map(|x| x.1).sum::<f64>() / streak.len() as f64;
        let avg_cpu = streak.iter().map(|x| x.2).sum::<f64>() / streak.len() as f64;
        let max_gpu = streak.iter().map(|x| x.3).fold(0.0_f64, f64::max);
        Some((avg_drain, avg_cpu, max_gpu, (span_ms / 1000).max(1)))
    }
}

fn build_summary_text(insights: &[InsightItem]) -> String {
    let health_alerts: Vec<&InsightItem> = insights
        .iter()
        .filter(|i| {
            i.category == InsightCategory::HardwareHealth
                && matches!(
                    i.severity,
                    Severity::Attention | Severity::Warning | Severity::Critical
                )
        })
        .collect();
    let workload_alerts: Vec<&InsightItem> = insights
        .iter()
        .filter(|i| {
            i.category == InsightCategory::Workload
                && matches!(
                    i.severity,
                    Severity::Attention | Severity::Warning | Severity::Critical
                )
        })
        .collect();

    match (health_alerts.len(), workload_alerts.len()) {
        (0, 0) => "No sustained workload bottlenecks or hardware health warnings were observed in the selected window.".to_string(),
        (h, 0) => format!(
            "System workload looks steady, with {} hardware health item(s) flagged for review.",
            h
        ),
        (0, w) => format!(
            "Hardware health looks normal, with {} elevated workload observation(s) in the selected window.",
            w
        ),
        (h, w) => format!(
            "Observed {} elevated workload pattern(s) and {} hardware health item(s) requiring attention.",
            w, h
        ),
    }
}

fn mean(values: &[f64]) -> f64 {
    if values.is_empty() {
        0.0
    } else {
        values.iter().sum::<f64>() / values.len() as f64
    }
}

fn format_utc_hms(ts_ms: i64) -> String {
    DateTime::from_timestamp_millis(ts_ms)
        .map(|dt| dt.format("%H:%M:%S").to_string())
        .unwrap_or_else(|| ts_ms.to_string())
}

fn format_utc_time(ts_ms: i64) -> String {
    DateTime::from_timestamp_millis(ts_ms)
        .map(|dt| dt.format("%Y-%m-%d %H:%M UTC").to_string())
        .unwrap_or_else(|| ts_ms.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{
        BatterySnapshot, CpuSnapshot, GpuSnapshot, MetricReading, PowerSnapshot, ProcessUsage,
        RamSnapshot, StorageDriveSnapshot,
    };

    fn mk_snapshot(
        ts_ms: i64,
        cpu_pct: f64,
        ram_pct: f64,
        drain_w: Option<f64>,
    ) -> HardwareSnapshot {
        HardwareSnapshot {
            timestamp_ms: ts_ms,
            cpu: CpuSnapshot {
                model: "Test CPU".to_string(),
                cores: 8,
                logical_processors: 16,
                total_usage_pct: MetricReading::available(cpu_pct, "%", ts_ms, "sysinfo"),
                per_core_usage_pct: vec![],
                clock_mhz: MetricReading::available(3500.0, "MHz", ts_ms, "sysinfo"),
                temperature_c: MetricReading::unavailable(
                    "°C",
                    ts_ms,
                    "sysinfo",
                    Availability::Unavailable,
                    None,
                ),
                package_power_w: MetricReading::unavailable(
                    "W",
                    ts_ms,
                    "sysinfo",
                    Availability::Unavailable,
                    None,
                ),
                top_processes: vec![ProcessUsage {
                    pid: 42,
                    name: "blender.exe".to_string(),
                    cpu_usage_pct: Some(74.2),
                    memory_bytes: Some(2_000_000_000),
                }],
                source: "sysinfo".to_string(),
                availability: Availability::Available,
            },
            gpus: vec![GpuSnapshot {
                id: "gpu-0".to_string(),
                name: "Test RTX".to_string(),
                vendor: "NVIDIA".to_string(),
                is_integrated: false,
                utilization_pct: MetricReading::available(45.0, "%", ts_ms, "nvml"),
                vram_used_mb: MetricReading::available(2048.0, "MB", ts_ms, "nvml"),
                vram_total_mb: MetricReading::available(8192.0, "MB", ts_ms, "nvml"),
                shared_memory_mb: MetricReading::available(8192.0, "MB", ts_ms, "dxgi"),
                temperature_c: MetricReading::available(62.0, "°C", ts_ms, "nvml"),
                power_w: MetricReading::available(45.0, "W", ts_ms, "nvml"),
                clock_mhz: MetricReading::available(1800.0, "MHz", ts_ms, "nvml"),
                source: "nvml".to_string(),
                availability: Availability::Available,
            }],
            ram: RamSnapshot {
                total_bytes: 16 * 1_073_741_824,
                available_bytes: ((100.0 - ram_pct) / 100.0 * 16.0 * 1_073_741_824.0) as u64,
                used_bytes: (ram_pct / 100.0 * 16.0 * 1_073_741_824.0) as u64,
                usage_pct: MetricReading::available(ram_pct, "%", ts_ms, "sysinfo"),
                committed_bytes: MetricReading::available(12.0 * GIB, "B", ts_ms, "win32"),
                commit_limit_bytes: MetricReading::available(20.0 * GIB, "B", ts_ms, "win32"),
                modules: vec![],
                top_processes: vec![ProcessUsage {
                    pid: 42,
                    name: "blender.exe".to_string(),
                    cpu_usage_pct: Some(74.2),
                    memory_bytes: Some(2_000_000_000),
                }],
                source: "sysinfo".to_string(),
                availability: Availability::Available,
            },
            drives: vec![StorageDriveSnapshot {
                id: "drive-0".to_string(),
                model: "NVMe SSD".to_string(),
                interface_type: "NVMe".to_string(),
                media_type: "SSD".to_string(),
                capacity_bytes: Some(1_000_000_000_000),
                read_bytes_per_sec: MetricReading::available(0.0, "B/s", ts_ms, "win32"),
                write_bytes_per_sec: MetricReading::available(0.0, "B/s", ts_ms, "win32"),
                temperature_c: MetricReading::available(42.0, "°C", ts_ms, "nvme"),
                wear_pct: MetricReading::available(5.0, "%", ts_ms, "nvme"),
                power_on_hours: MetricReading::available(1000.0, "h", ts_ms, "nvme"),
                error_count: MetricReading::available(0.0, "count", ts_ms, "nvme"),
                nvme_warning: Some(false),
                health_status: HealthStatus::Normal,
                health_reason: "OK".to_string(),
                serial_number: Some("SN-123".to_string()),
                source: "nvme".to_string(),
                availability: Availability::Available,
            }],
            volumes: vec![],
            battery: BatterySnapshot {
                present: drain_w.is_some(),
                charge_pct: MetricReading::available(70.0, "%", ts_ms, "win32"),
                power_source: if drain_w.is_some() {
                    PowerSource::Battery
                } else {
                    PowerSource::Ac
                },
                charging_state: if drain_w.is_some() {
                    ChargingState::Discharging
                } else {
                    ChargingState::Full
                },
                remaining_minutes: MetricReading::available(120.0, "min", ts_ms, "win32"),
                design_capacity_mwh: MetricReading::available(50_000.0, "mWh", ts_ms, "win32"),
                full_charge_capacity_mwh: MetricReading::available(45_000.0, "mWh", ts_ms, "win32"),
                capacity_health_pct: MetricReading::available(90.0, "%", ts_ms, "win32"),
                discharge_rate_w: match drain_w {
                    Some(w) => MetricReading::available(w, "W", ts_ms, "win32"),
                    None => MetricReading::unavailable(
                        "W",
                        ts_ms,
                        "win32",
                        Availability::Unsupported,
                        None,
                    ),
                },
                cycle_count: MetricReading::available(100.0, "cycles", ts_ms, "win32"),
                inconsistent_reading: false,
                note: None,
                source: "win32".to_string(),
                availability: Availability::Available,
            },
            sensors: vec![],
            power: PowerSnapshot {
                battery_discharge_w: match drain_w {
                    Some(w) => MetricReading::available(w, "W", ts_ms, "win32"),
                    None => MetricReading::unavailable(
                        "W",
                        ts_ms,
                        "win32",
                        Availability::Unsupported,
                        None,
                    ),
                },
                cpu_package_w: MetricReading::unavailable(
                    "W",
                    ts_ms,
                    "sysinfo",
                    Availability::Unavailable,
                    None,
                ),
                gpu_total_w: MetricReading::available(45.0, "W", ts_ms, "nvml"),
                power_source: if drain_w.is_some() {
                    PowerSource::Battery
                } else {
                    PowerSource::Ac
                },
                overlap_note: "Overlap note".to_string(),
            },
            capabilities: vec![],
            degraded_collectors: vec![],
        }
    }

    #[test]
    fn sustained_cpu_rule_ignores_single_spike_and_respects_cooldown() {
        let mut engine = RulesEngine::new();
        let mut thresholds = AlertThresholds::default();
        thresholds.cpu_high_pct = 90.0;
        thresholds.cpu_high_duration_secs = 60;
        thresholds.cooldown_secs = 300;

        let t0 = 1_700_000_000_000i64;
        // Single spike -> must NOT fire
        let ev1 = engine.evaluate_live(&mk_snapshot(t0, 95.0, 40.0, None), &thresholds);
        assert!(ev1.is_empty());

        // Still under 60s -> must NOT fire
        let ev2 = engine.evaluate_live(&mk_snapshot(t0 + 30_000, 94.0, 40.0, None), &thresholds);
        assert!(ev2.is_empty());

        // Reaches 60s sustained -> MUST fire and cite blender.exe
        let ev3 = engine.evaluate_live(&mk_snapshot(t0 + 60_000, 96.0, 40.0, None), &thresholds);
        assert_eq!(ev3.len(), 1);
        assert_eq!(ev3[0].event_type, "cpu_sustained_high");
        assert!(ev3[0].details.contains("blender.exe"));

        // 10s later (inside 300s cooldown) -> suppressed
        let ev4 = engine.evaluate_live(&mk_snapshot(t0 + 70_000, 96.0, 40.0, None), &thresholds);
        assert!(ev4.is_empty());

        // After cooldown expires -> fires again
        let ev5 = engine.evaluate_live(&mk_snapshot(t0 + 361_000, 97.0, 40.0, None), &thresholds);
        assert!(ev5.iter().any(|e| e.event_type == "cpu_sustained_high"));
    }

    #[test]
    fn mid_window_dip_resets_sustained_cpu_duration() {
        let mut engine = RulesEngine::new();
        let mut thresholds = AlertThresholds::default();
        thresholds.cpu_high_pct = 90.0;
        thresholds.cpu_high_duration_secs = 60;

        let t0 = 1_700_000_000_000i64;
        assert!(engine
            .evaluate_live(&mk_snapshot(t0, 95.0, 40.0, None), &thresholds)
            .is_empty());
        assert!(engine
            .evaluate_live(&mk_snapshot(t0 + 30_000, 45.0, 40.0, None), &thresholds)
            .is_empty());
        assert!(engine
            .evaluate_live(&mk_snapshot(t0 + 65_000, 96.0, 40.0, None), &thresholds)
            .is_empty());
    }

    #[test]
    fn battery_discharge_phrased_as_correlation_not_causation() {
        let mut engine = RulesEngine::new();
        let thresholds = AlertThresholds::default();
        let t0 = 1_700_000_000_000i64;

        engine.evaluate_live(&mk_snapshot(t0, 60.0, 50.0, Some(30.0)), &thresholds);
        let events = engine.evaluate_live(
            &mk_snapshot(t0 + 25_000, 65.0, 50.0, Some(32.0)),
            &thresholds,
        );

        let drain_ev = events
            .iter()
            .find(|e| e.event_type == "battery_drain_high")
            .expect("expected battery_drain_high event");
        let lower = drain_ev.details.to_lowercase();
        assert!(lower.contains("correlation") || lower.contains("concurrently"));
        assert!(!lower.contains("caused by"));
    }

    #[test]
    fn wear_delta_and_category_separation_in_explain_report() {
        let mut engine = RulesEngine::new();
        let thresholds = AlertThresholds::default();
        let t0 = 1_700_000_000_000i64;

        let s1 = mk_snapshot(t0, 95.0, 50.0, Some(28.0));
        engine.evaluate_live(&s1, &thresholds);

        let mut s2 = mk_snapshot(t0 + 65_000, 96.0, 50.0, Some(29.0));
        s2.drives[0].wear_pct = MetricReading::available(6.0, "%", t0 + 65_000, "nvme");
        s2.drives[0].health_status = HealthStatus::Attention;
        s2.drives[0].health_reason = "Wear increased".to_string();
        let events = engine.evaluate_live(&s2, &thresholds);
        assert!(events.iter().any(|e| e.event_type == "storage_wear_delta"));

        let report = engine.build_explain_report(60, &thresholds, Some(&s2), &events);
        assert!(report
            .insights
            .iter()
            .any(|i| i.category == InsightCategory::Workload));
        assert!(report
            .insights
            .iter()
            .any(|i| i.category == InsightCategory::HardwareHealth));
        for insight in &report.insights {
            assert!(!insight.time_range.is_empty());
            assert!(!insight.evidence.is_empty());
        }
    }
}
