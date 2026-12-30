//! Side-by-side comparison of two historical monitoring sessions
//! (e.g., AC vs Battery, or two user-selected time windows).

use crate::database::{Database, DatabaseError};
use crate::models::{
    ComponentType, HistoryPoint, SessionCompareRequest, SessionComparison, SessionSummary,
};

const MAX_INTEGRATION_GAP_MS: i64 = 10 * 60_000; // 10 minutes

/// Computes aggregate telemetry summaries for two requested time windows and
/// produces honest deltas and contextual notes (power source / workload differences).
pub fn compare_sessions(
    db: &Database,
    req: &SessionCompareRequest,
) -> Result<SessionComparison, DatabaseError> {
    let session_a = summarize_session(db, &req.label_a, req.start_a_ms, req.end_a_ms)?;
    let session_b = summarize_session(db, &req.label_b, req.start_b_ms, req.end_b_ms)?;

    let cpu_delta_pct = delta(session_a.avg_cpu_pct, session_b.avg_cpu_pct);
    let ram_delta_pct = delta(session_a.avg_ram_pct, session_b.avg_ram_pct);
    let gpu_delta_pct = delta(session_a.avg_gpu_pct, session_b.avg_gpu_pct);
    let discharge_delta_w = delta(session_a.avg_discharge_w, session_b.avg_discharge_w);

    let mut notes = Vec::new();

    if session_a.power_source_summary != session_b.power_source_summary {
        notes.push(format!(
            "Power conditions differed between windows: '{}' ran on {} while '{}' ran on {}. Power mode differences affect CPU/GPU boost limits and battery discharge availability.",
            session_a.label,
            session_a.power_source_summary,
            session_b.label,
            session_b.power_source_summary
        ));
    }

    if discharge_delta_w.is_none()
        && (session_a.avg_discharge_w.is_some() || session_b.avg_discharge_w.is_some())
    {
        notes.push(
            "Battery discharge delta is omitted because one window did not record battery discharge wattage (for example, while on AC power)."
                .to_string(),
        );
    }

    if session_a.estimated_energy_wh.is_none() || session_b.estimated_energy_wh.is_none() {
        notes.push(
            "Time-integrated energy (Wh) is reported only when continuous battery discharge wattage coverage exists without large gaps."
                .to_string(),
        );
    }

    if let Some(d_cpu) = cpu_delta_pct {
        if d_cpu.abs() >= 15.0 {
            notes.push(format!(
                "Observed average CPU utilization shifted by {:+.1}% between '{}' and '{}'.",
                d_cpu, session_a.label, session_b.label
            ));
        }
    }

    if let Some(d_gpu) = gpu_delta_pct {
        if d_gpu.abs() >= 15.0 {
            notes.push(format!(
                "Observed average GPU utilization shifted by {:+.1}% between '{}' and '{}'.",
                d_gpu, session_a.label, session_b.label
            ));
        }
    }

    if session_a.sample_count == 0 || session_b.sample_count == 0 {
        notes.push(
            "One or both selected time ranges contain no persisted telemetry samples.".to_string(),
        );
    }

    Ok(SessionComparison {
        session_a,
        session_b,
        cpu_delta_pct,
        ram_delta_pct,
        gpu_delta_pct,
        discharge_delta_w,
        notes,
    })
}

fn summarize_session(
    db: &Database,
    label: &str,
    start_ms: i64,
    end_ms: i64,
) -> Result<SessionSummary, DatabaseError> {
    let (lo, hi) = if start_ms <= end_ms {
        (start_ms, end_ms)
    } else {
        (end_ms, start_ms)
    };

    let cpu_pts = db.query_window_points(ComponentType::Cpu, Some("cpu"), "cpu_usage", lo, hi)?;
    let ram_pts = db.query_window_points(ComponentType::Ram, Some("ram"), "ram_usage", lo, hi)?;
    let gpu_pts = db.query_window_points(ComponentType::Gpu, None, "gpu_usage", lo, hi)?;
    let gpu_temp_pts = db.query_window_points(ComponentType::Gpu, None, "gpu_temp", lo, hi)?;
    let discharge_pts = db.query_window_points(
        ComponentType::Battery,
        Some("battery"),
        "battery_discharge",
        lo,
        hi,
    )?;
    let power_source_pts = db.query_window_points(
        ComponentType::Power,
        Some("power"),
        "power_source_ac",
        lo,
        hi,
    )?;

    let sample_count = cpu_pts
        .len()
        .max(ram_pts.len())
        .max(gpu_pts.len())
        .max(discharge_pts.len()) as u64;

    let (avg_cpu_pct, max_cpu_pct) = avg_and_max(&cpu_pts);
    let (avg_ram_pct, max_ram_pct) = avg_and_max(&ram_pts);
    let (avg_gpu_pct, _) = avg_and_max(&gpu_pts);
    let (_, max_gpu_temp_c) = avg_and_max(&gpu_temp_pts);
    let (avg_discharge_w, _) = avg_and_max(&discharge_pts);

    let estimated_energy_wh = integrate_energy_wh(&discharge_pts, lo, hi);
    let power_source_summary = summarize_power_source(&power_source_pts);

    Ok(SessionSummary {
        label: label.to_string(),
        start_ms: lo,
        end_ms: hi,
        sample_count,
        avg_cpu_pct,
        max_cpu_pct,
        avg_ram_pct,
        max_ram_pct,
        avg_gpu_pct,
        max_gpu_temp_c,
        avg_discharge_w,
        estimated_energy_wh,
        power_source_summary,
    })
}

fn avg_and_max(points: &[HistoryPoint]) -> (Option<f64>, Option<f64>) {
    let mut sum = 0.0;
    let mut count = 0usize;
    let mut max_v: Option<f64> = None;

    for pt in points {
        if let Some(v) = pt.value {
            if v.is_finite() {
                sum += v;
                count += 1;
                let hi = pt.max_value.unwrap_or(v);
                max_v = Some(max_v.map_or(hi, |cur| cur.max(hi)));
            }
        }
    }

    if count == 0 {
        (None, None)
    } else {
        (Some(round1(sum / count as f64)), max_v.map(round1))
    }
}

/// Computes trapezoidal time-integrated energy (Wh) from discharge wattage samples
/// ONLY when at least 2 valid readings span >= 50% of the window without large gaps.
fn integrate_energy_wh(points: &[HistoryPoint], start_ms: i64, end_ms: i64) -> Option<f64> {
    let valid: Vec<(i64, f64)> = points
        .iter()
        .filter_map(|p| {
            p.value
                .filter(|v| v.is_finite() && *v >= 0.0)
                .map(|v| (p.timestamp_ms, v))
        })
        .collect();

    if valid.len() < 2 {
        return None;
    }

    let window_span_ms = (end_ms - start_ms).max(1);
    let mut covered_ms: i64 = 0;
    let mut total_wh = 0.0;

    for pair in valid.windows(2) {
        let dt_ms = pair[1].0 - pair[0].0;
        if dt_ms <= 0 || dt_ms > MAX_INTEGRATION_GAP_MS {
            continue;
        }
        covered_ms += dt_ms;
        let avg_w = (pair[0].1 + pair[1].1) * 0.5;
        let dt_hours = dt_ms as f64 / 3_600_000.0;
        total_wh += avg_w * dt_hours;
    }

    if (covered_ms as f64 / window_span_ms as f64) < 0.5 {
        return None;
    }

    Some((total_wh * 100.0).round() / 100.0)
}

fn summarize_power_source(points: &[HistoryPoint]) -> String {
    let mut ac_count = 0usize;
    let mut batt_count = 0usize;

    for pt in points {
        if let Some(v) = pt.value {
            if v >= 0.5 {
                ac_count += 1;
            } else {
                batt_count += 1;
            }
        }
    }

    let total = ac_count + batt_count;
    if total == 0 {
        return "Unknown (no power samples)".to_string();
    }
    if ac_count == total {
        return "AC (100% of samples)".to_string();
    }
    if batt_count == total {
        return "Battery (100% of samples)".to_string();
    }
    let ac_pct = ((ac_count as f64 / total as f64) * 100.0).round() as u32;
    let batt_pct = 100u32.saturating_sub(ac_pct);
    format!("Mixed ({ac_pct}% AC / {batt_pct}% Battery)")
}

fn delta(a: Option<f64>, b: Option<f64>) -> Option<f64> {
    match (a, b) {
        (Some(va), Some(vb)) => Some(round1(vb - va)),
        _ => None,
    }
}

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::Availability;

    #[test]
    fn compares_battery_session_vs_ac_session() {
        let db = Database::open_in_memory().unwrap();
        let base_a = 1_700_000_000_000i64;
        let base_b = base_a + 3_600_000;

        // Session A: 30 minutes on Battery, lower CPU, steady 15W discharge
        for i in 0..=6 {
            let ts = base_a + i * 300_000; // every 5m across 30m
            db.insert_raw_metric_for_test(
                "cpu",
                ComponentType::Cpu,
                "cpu_usage",
                Some(25.0),
                "%",
                Availability::Available,
                ts,
            )
            .unwrap();
            db.insert_raw_metric_for_test(
                "ram",
                ComponentType::Ram,
                "ram_usage",
                Some(50.0),
                "%",
                Availability::Available,
                ts,
            )
            .unwrap();
            db.insert_raw_metric_for_test(
                "gpu-0",
                ComponentType::Gpu,
                "gpu_usage",
                Some(10.0),
                "%",
                Availability::Available,
                ts,
            )
            .unwrap();
            db.insert_raw_metric_for_test(
                "battery",
                ComponentType::Battery,
                "battery_discharge",
                Some(15.0),
                "W",
                Availability::Available,
                ts,
            )
            .unwrap();
            db.insert_raw_metric_for_test(
                "power",
                ComponentType::Power,
                "power_source_ac",
                Some(0.0),
                "flag",
                Availability::Available,
                ts,
            )
            .unwrap();
        }

        // Session B: 30 minutes on AC, higher CPU & GPU, no battery discharge
        for i in 0..=6 {
            let ts = base_b + i * 300_000;
            db.insert_raw_metric_for_test(
                "cpu",
                ComponentType::Cpu,
                "cpu_usage",
                Some(55.0),
                "%",
                Availability::Available,
                ts,
            )
            .unwrap();
            db.insert_raw_metric_for_test(
                "ram",
                ComponentType::Ram,
                "ram_usage",
                Some(62.0),
                "%",
                Availability::Available,
                ts,
            )
            .unwrap();
            db.insert_raw_metric_for_test(
                "gpu-0",
                ComponentType::Gpu,
                "gpu_usage",
                Some(48.0),
                "%",
                Availability::Available,
                ts,
            )
            .unwrap();
            db.insert_raw_metric_for_test(
                "power",
                ComponentType::Power,
                "power_source_ac",
                Some(1.0),
                "flag",
                Availability::Available,
                ts,
            )
            .unwrap();
        }

        let cmp = compare_sessions(
            &db,
            &SessionCompareRequest {
                label_a: "Battery Session".to_string(),
                start_a_ms: base_a,
                end_a_ms: base_a + 1_800_000,
                label_b: "AC Session".to_string(),
                start_b_ms: base_b,
                end_b_ms: base_b + 1_800_000,
            },
        )
        .unwrap();

        assert_eq!(cmp.session_a.avg_cpu_pct, Some(25.0));
        assert_eq!(cmp.session_b.avg_cpu_pct, Some(55.0));
        assert_eq!(cmp.cpu_delta_pct, Some(30.0));
        assert_eq!(cmp.session_a.estimated_energy_wh, Some(7.5)); // 15W * 0.5h
        assert_eq!(cmp.session_b.estimated_energy_wh, None);
        assert_eq!(cmp.discharge_delta_w, None);
        assert!(cmp.session_a.power_source_summary.starts_with("Battery"));
        assert!(cmp.session_b.power_source_summary.starts_with("AC"));
        assert!(cmp
            .notes
            .iter()
            .any(|n| n.contains("Power conditions differed")));
    }
}
