//! Privacy-first report export (CSV, JSON, and self-contained HTML) with
//! field redaction preview and safe local file writing.
//!
//! By default (`ExportRedactionOptions::default()`), drive serial numbers and
//! machine hostname are excluded from shared exports.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use chrono::DateTime;
use serde::Serialize;

use crate::database::DatabaseError;
use crate::models::{
    ExplainReport, ExportFormat, ExportPreview, ExportRedactionOptions, ExportSaveResult,
    HardwareInventoryItem, HardwareSnapshot, InventoryReport, MetricReading, TimelineEvent,
};

#[derive(Debug, Serialize)]
struct JsonExportEnvelope<'a> {
    generator: &'static str,
    generated_at_ms: i64,
    hostname: String,
    redacted_fields: &'a [String],
    snapshot: &'a HardwareSnapshot,
    explain_report: &'a ExplainReport,
    inventory: &'a InventoryReport,
    recent_events: &'a [TimelineEvent],
}

/// Builds a redacted export preview in CSV, JSON, or self-contained HTML format.
pub fn build_export_preview(
    snapshot: &HardwareSnapshot,
    explain: &ExplainReport,
    inventory: &InventoryReport,
    events: &[TimelineEvent],
    format: ExportFormat,
    redaction: &ExportRedactionOptions,
) -> ExportPreview {
    let mut redacted_fields = Vec::new();
    let mut serials_to_scrub: Vec<String> = Vec::new();
    let mut process_replacements: HashMap<String, String> = HashMap::new();
    let mut volume_replacements: Vec<(String, String)> = Vec::new();

    if redaction.exclude_serial_numbers {
        redacted_fields.push("serial_number".to_string());
        for drive in &snapshot.drives {
            if let Some(serial) = &drive.serial_number {
                if !serial.trim().is_empty() {
                    serials_to_scrub.push(serial.clone());
                }
            }
        }
        for item in &inventory.items {
            if let Some(serial) = &item.serial_number {
                if !serial.trim().is_empty() && !serials_to_scrub.contains(serial) {
                    serials_to_scrub.push(serial.clone());
                }
            }
        }
    }

    let hostname = if redaction.exclude_hostname {
        redacted_fields.push("hostname".to_string());
        "[REDACTED]".to_string()
    } else {
        sysinfo::System::host_name().unwrap_or_else(|| "Unknown".to_string())
    };

    if redaction.exclude_volume_paths {
        redacted_fields.push("volume_mount_points".to_string());
        for (idx, vol) in snapshot.volumes.iter().enumerate() {
            let alias = format!("Volume-{}", idx + 1);
            if !vol.mount_point.trim().is_empty() {
                volume_replacements.push((vol.mount_point.clone(), alias));
            }
            if !vol.label.trim().is_empty() {
                volume_replacements.push((vol.label.clone(), "[REDACTED]".to_string()));
            }
        }
        // Replace longer paths/labels first so nested paths are scrubbed cleanly.
        volume_replacements.sort_by(|a, b| b.0.len().cmp(&a.0.len()));
    }

    if redaction.exclude_process_names {
        redacted_fields.push("process_names".to_string());
        let mut next_idx = 1usize;
        for proc in snapshot
            .cpu
            .top_processes
            .iter()
            .chain(snapshot.ram.top_processes.iter())
        {
            if !process_replacements.contains_key(&proc.name) {
                process_replacements.insert(proc.name.clone(), format!("process-{next_idx}"));
                next_idx += 1;
            }
        }
    }

    let sanitized_snapshot = sanitize_snapshot(
        snapshot,
        redaction,
        &serials_to_scrub,
        &process_replacements,
        &volume_replacements,
    );
    let sanitized_inventory = sanitize_inventory(inventory, redaction, &serials_to_scrub);
    let sanitized_explain = sanitize_explain(
        explain,
        redaction,
        &serials_to_scrub,
        &process_replacements,
        &volume_replacements,
    );
    let sanitized_events: Vec<TimelineEvent> = events
        .iter()
        .map(|ev| {
            sanitize_event(
                ev,
                redaction,
                &serials_to_scrub,
                &process_replacements,
                &volume_replacements,
            )
        })
        .collect();

    let timestamp_slug = format_timestamp_slug(snapshot.timestamp_ms);
    let ext = match format {
        ExportFormat::Csv => "csv",
        ExportFormat::Json => "json",
        ExportFormat::Html => "html",
    };
    let suggested_filename = format!("hardwarescope-report-{timestamp_slug}.{ext}");

    let content = match format {
        ExportFormat::Json => render_json(
            &hostname,
            &redacted_fields,
            &sanitized_snapshot,
            &sanitized_explain,
            &sanitized_inventory,
            &sanitized_events,
        ),
        ExportFormat::Csv => render_csv(&sanitized_snapshot),
        ExportFormat::Html => render_html(
            &hostname,
            &redacted_fields,
            &sanitized_snapshot,
            &sanitized_explain,
            &sanitized_inventory,
            &sanitized_events,
        ),
    };

    ExportPreview {
        format,
        content,
        redacted_fields,
        suggested_filename,
    }
}

/// Safely writes an `ExportPreview` to disk.
///
/// If `requested_path` is provided, writes to that path (rejecting empty paths);
/// otherwise writes `preview.suggested_filename` inside `fallback_dir`.
pub fn save_export_file(
    preview: &ExportPreview,
    requested_path: Option<&str>,
    fallback_dir: &Path,
) -> Result<ExportSaveResult, DatabaseError> {
    let target_path: PathBuf = match requested_path {
        Some(raw) => {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                return Err(DatabaseError::InvalidPath(
                    "Export path cannot be empty".to_string(),
                ));
            }
            let p = PathBuf::from(trimmed);
            if p.is_dir() {
                p.join(&preview.suggested_filename)
            } else {
                p
            }
        }
        None => fallback_dir.join(&preview.suggested_filename),
    };

    if let Some(parent) = target_path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }

    let bytes = preview.content.as_bytes();
    std::fs::write(&target_path, bytes)?;

    Ok(ExportSaveResult {
        path: target_path.to_string_lossy().to_string(),
        bytes_written: bytes.len(),
        redacted_fields: preview.redacted_fields.clone(),
    })
}

fn sanitize_text(
    input: &str,
    serials: &[String],
    process_replacements: &HashMap<String, String>,
    volume_replacements: &[(String, String)],
) -> String {
    let mut out = input.to_string();
    for serial in serials {
        if !serial.is_empty() {
            out = out.replace(serial, "[REDACTED]");
        }
    }
    for (orig, replacement) in volume_replacements {
        if !orig.is_empty() {
            out = out.replace(orig, replacement);
        }
    }
    for (orig, replacement) in process_replacements {
        if !orig.is_empty() {
            out = out.replace(orig, replacement);
        }
    }
    out
}

fn sanitize_snapshot(
    snapshot: &HardwareSnapshot,
    redaction: &ExportRedactionOptions,
    serials: &[String],
    process_replacements: &HashMap<String, String>,
    volume_replacements: &[(String, String)],
) -> HardwareSnapshot {
    let mut cloned = snapshot.clone();

    if redaction.exclude_serial_numbers {
        for drive in &mut cloned.drives {
            drive.serial_number = None;
            drive.health_reason = sanitize_text(
                &drive.health_reason,
                serials,
                process_replacements,
                volume_replacements,
            );
        }
    }

    if redaction.exclude_volume_paths {
        for (idx, vol) in cloned.volumes.iter_mut().enumerate() {
            vol.mount_point = format!("Volume-{}", idx + 1);
            vol.label = "[REDACTED]".to_string();
        }
    }

    if redaction.exclude_process_names {
        for proc in &mut cloned.cpu.top_processes {
            if let Some(rep) = process_replacements.get(&proc.name) {
                proc.name = rep.clone();
            } else {
                proc.name = "[REDACTED]".to_string();
            }
        }
        for proc in &mut cloned.ram.top_processes {
            if let Some(rep) = process_replacements.get(&proc.name) {
                proc.name = rep.clone();
            } else {
                proc.name = "[REDACTED]".to_string();
            }
        }
    }

    cloned
}

fn sanitize_inventory(
    inventory: &InventoryReport,
    redaction: &ExportRedactionOptions,
    serials: &[String],
) -> InventoryReport {
    let empty_procs = HashMap::new();
    let empty_vols: &[(String, String)] = &[];
    let items: Vec<HardwareInventoryItem> = inventory
        .items
        .iter()
        .map(|item| {
            let mut next = item.clone();
            if redaction.exclude_serial_numbers {
                next.serial_number = None;
                if let Some(ident) = &next.identifier {
                    next.identifier = Some(sanitize_text(ident, serials, &empty_procs, empty_vols));
                }
                for val in next.specs.values_mut() {
                    *val = sanitize_text(val, serials, &empty_procs, empty_vols);
                }
            }
            next
        })
        .collect();

    let diffs = inventory
        .diffs
        .iter()
        .map(|d| {
            let mut next = d.clone();
            if redaction.exclude_serial_numbers {
                next.summary = sanitize_text(&next.summary, serials, &empty_procs, empty_vols);
                next.previous_value = next
                    .previous_value
                    .as_deref()
                    .map(|s| sanitize_text(s, serials, &empty_procs, empty_vols));
                next.current_value = next
                    .current_value
                    .as_deref()
                    .map(|s| sanitize_text(s, serials, &empty_procs, empty_vols));
            }
            next
        })
        .collect();

    InventoryReport {
        captured_at_ms: inventory.captured_at_ms,
        items,
        diffs,
    }
}

fn sanitize_explain(
    explain: &ExplainReport,
    redaction: &ExportRedactionOptions,
    serials: &[String],
    process_replacements: &HashMap<String, String>,
    volume_replacements: &[(String, String)],
) -> ExplainReport {
    if !redaction.exclude_serial_numbers
        && !redaction.exclude_process_names
        && !redaction.exclude_volume_paths
    {
        return explain.clone();
    }
    let mut next = explain.clone();
    next.summary = sanitize_text(
        &next.summary,
        serials,
        process_replacements,
        volume_replacements,
    );
    for insight in &mut next.insights {
        insight.id = sanitize_text(
            &insight.id,
            serials,
            process_replacements,
            volume_replacements,
        );
        insight.title = sanitize_text(
            &insight.title,
            serials,
            process_replacements,
            volume_replacements,
        );
        insight.explanation = sanitize_text(
            &insight.explanation,
            serials,
            process_replacements,
            volume_replacements,
        );
        if let Some(cid) = &mut insight.component_id {
            *cid = sanitize_text(cid, serials, process_replacements, volume_replacements);
        }
        for ev in &mut insight.evidence {
            *ev = sanitize_text(ev, serials, process_replacements, volume_replacements);
        }
    }
    for note in &mut next.notes {
        *note = sanitize_text(note, serials, process_replacements, volume_replacements);
    }
    next
}

fn sanitize_event(
    event: &TimelineEvent,
    redaction: &ExportRedactionOptions,
    serials: &[String],
    process_replacements: &HashMap<String, String>,
    volume_replacements: &[(String, String)],
) -> TimelineEvent {
    if !redaction.exclude_serial_numbers
        && !redaction.exclude_process_names
        && !redaction.exclude_volume_paths
    {
        return event.clone();
    }
    let mut next = event.clone();
    next.title = sanitize_text(
        &next.title,
        serials,
        process_replacements,
        volume_replacements,
    );
    next.details = sanitize_text(
        &next.details,
        serials,
        process_replacements,
        volume_replacements,
    );
    if let Some(cid) = &mut next.component_id {
        *cid = sanitize_text(cid, serials, process_replacements, volume_replacements);
    }
    for ev in &mut next.evidence {
        *ev = sanitize_text(ev, serials, process_replacements, volume_replacements);
    }
    next
}

fn render_json(
    hostname: &str,
    redacted_fields: &[String],
    snapshot: &HardwareSnapshot,
    explain: &ExplainReport,
    inventory: &InventoryReport,
    events: &[TimelineEvent],
) -> String {
    let envelope = JsonExportEnvelope {
        generator: "HardwareScope 0.1.0",
        generated_at_ms: snapshot.timestamp_ms,
        hostname: hostname.to_string(),
        redacted_fields,
        snapshot,
        explain_report: explain,
        inventory,
        recent_events: events,
    };
    serde_json::to_string_pretty(&envelope).unwrap_or_else(|_| "{}".to_string())
}

fn push_reading_csv(
    rows: &mut Vec<String>,
    component: &str,
    name: &str,
    metric: &str,
    reading: &MetricReading,
) {
    let val = reading.value.map(|v| format!("{v:.2}")).unwrap_or_default();
    rows.push(format!(
        "{},{},{},{},{},{:?},{}",
        csv_escape(component),
        csv_escape(name),
        csv_escape(metric),
        csv_escape(&val),
        csv_escape(&reading.unit),
        reading.availability,
        csv_escape(&reading.source),
    ));
}

fn render_csv(snapshot: &HardwareSnapshot) -> String {
    let mut rows = vec!["component,name,metric,value,unit,availability,source".to_string()];

    push_reading_csv(
        &mut rows,
        "Cpu",
        &snapshot.cpu.model,
        "total_usage_pct",
        &snapshot.cpu.total_usage_pct,
    );
    push_reading_csv(
        &mut rows,
        "Cpu",
        &snapshot.cpu.model,
        "clock_mhz",
        &snapshot.cpu.clock_mhz,
    );
    push_reading_csv(
        &mut rows,
        "Cpu",
        &snapshot.cpu.model,
        "temperature_c",
        &snapshot.cpu.temperature_c,
    );
    push_reading_csv(
        &mut rows,
        "Cpu",
        &snapshot.cpu.model,
        "package_power_w",
        &snapshot.cpu.package_power_w,
    );

    push_reading_csv(
        &mut rows,
        "Ram",
        "System Memory",
        "usage_pct",
        &snapshot.ram.usage_pct,
    );
    push_reading_csv(
        &mut rows,
        "Ram",
        "System Memory",
        "committed_bytes",
        &snapshot.ram.committed_bytes,
    );

    for gpu in &snapshot.gpus {
        push_reading_csv(
            &mut rows,
            "Gpu",
            &gpu.name,
            "utilization_pct",
            &gpu.utilization_pct,
        );
        push_reading_csv(
            &mut rows,
            "Gpu",
            &gpu.name,
            "vram_used_mb",
            &gpu.vram_used_mb,
        );
        push_reading_csv(
            &mut rows,
            "Gpu",
            &gpu.name,
            "temperature_c",
            &gpu.temperature_c,
        );
        push_reading_csv(&mut rows, "Gpu", &gpu.name, "power_w", &gpu.power_w);
    }

    for drive in &snapshot.drives {
        rows.push(format!(
            "Storage,{},health_status,{:?},state,{:?},{}",
            csv_escape(&drive.model),
            drive.health_status,
            drive.availability,
            csv_escape(&drive.source),
        ));
        push_reading_csv(
            &mut rows,
            "Storage",
            &drive.model,
            "temperature_c",
            &drive.temperature_c,
        );
        push_reading_csv(
            &mut rows,
            "Storage",
            &drive.model,
            "wear_pct",
            &drive.wear_pct,
        );
        push_reading_csv(
            &mut rows,
            "Storage",
            &drive.model,
            "error_count",
            &drive.error_count,
        );
        push_reading_csv(
            &mut rows,
            "Storage",
            &drive.model,
            "power_on_hours",
            &drive.power_on_hours,
        );
        if let Some(serial) = &drive.serial_number {
            rows.push(format!(
                "Storage,{},serial_number,{},text,{:?},{}",
                csv_escape(&drive.model),
                csv_escape(serial),
                drive.availability,
                csv_escape(&drive.source),
            ));
        }
    }

    for vol in &snapshot.volumes {
        let free_gb = vol.free_bytes as f64 / 1_073_741_824.0;
        rows.push(format!(
            "StorageVolume,{},free_gb,{:.2},GiB,Available,OS Volume",
            csv_escape(&vol.mount_point),
            free_gb
        ));
    }

    if snapshot.battery.present {
        push_reading_csv(
            &mut rows,
            "Battery",
            "System Battery",
            "charge_pct",
            &snapshot.battery.charge_pct,
        );
        push_reading_csv(
            &mut rows,
            "Battery",
            "System Battery",
            "capacity_health_pct",
            &snapshot.battery.capacity_health_pct,
        );
        push_reading_csv(
            &mut rows,
            "Battery",
            "System Battery",
            "discharge_rate_w",
            &snapshot.battery.discharge_rate_w,
        );
        push_reading_csv(
            &mut rows,
            "Battery",
            "System Battery",
            "cycle_count",
            &snapshot.battery.cycle_count,
        );
    }

    for sensor in &snapshot.sensors {
        let val = sensor.value.map(|v| format!("{v:.2}")).unwrap_or_default();
        rows.push(format!(
            "Sensor,{},{:?},{},{},{:?},{}",
            csv_escape(&sensor.name),
            sensor.category,
            csv_escape(&val),
            csv_escape(&sensor.unit),
            sensor.availability,
            csv_escape(&sensor.source),
        ));
    }

    rows.join("\n")
}

fn format_reading_html(r: &MetricReading) -> String {
    match r.value {
        Some(v) => {
            if r.unit.is_empty() {
                format!("{v:.1}")
            } else {
                format!("{v:.1} {}", html_escape(&r.unit))
            }
        }
        None => format!("{:?}", r.availability),
    }
}

fn render_html(
    hostname: &str,
    redacted_fields: &[String],
    snapshot: &HardwareSnapshot,
    explain: &ExplainReport,
    inventory: &InventoryReport,
    events: &[TimelineEvent],
) -> String {
    let generated_iso = DateTime::from_timestamp_millis(snapshot.timestamp_ms)
        .map(|dt| dt.to_rfc3339())
        .unwrap_or_else(|| snapshot.timestamp_ms.to_string());

    let redacted_label = if redacted_fields.is_empty() {
        "None".to_string()
    } else {
        redacted_fields.join(", ")
    };

    let mut insights_html = String::new();
    if explain.insights.is_empty() {
        insights_html.push_str("<p class=\"muted\">No notable workload or hardware health alerts in the selected window.</p>");
    } else {
        for ins in &explain.insights {
            let evidence_items: String = ins
                .evidence
                .iter()
                .map(|e| format!("<li>{}</li>", html_escape(e)))
                .collect();
            insights_html.push_str(&format!(
                "<div class=\"insight\"><h3>[{} / {:?}] {}</h3><p>{}</p><p class=\"muted\">Window: {}</p><ul>{}</ul></div>",
                html_escape(&format!("{:?}", ins.category)),
                ins.severity,
                html_escape(&ins.title),
                html_escape(&ins.explanation),
                html_escape(&ins.time_range),
                evidence_items
            ));
        }
    }

    let gpus_html: String =
        if snapshot.gpus.is_empty() {
            "<tr><td colspan=\"6\" class=\"muted\">No GPUs detected</td></tr>".to_string()
        } else {
            snapshot
                .gpus
                .iter()
                .map(|g| {
                    format!(
                    "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                    html_escape(&g.name),
                    if g.is_integrated { "Integrated" } else { "Dedicated" },
                    format_reading_html(&g.utilization_pct),
                    format_reading_html(&g.vram_used_mb),
                    format_reading_html(&g.temperature_c),
                    format_reading_html(&g.power_w),
                )
                })
                .collect()
        };

    let drives_html: String = if snapshot.drives.is_empty() {
        "<tr><td colspan=\"7\" class=\"muted\">No physical drives detected</td></tr>".to_string()
    } else {
        snapshot
            .drives
            .iter()
            .map(|d| {
                let serial_cell = d
                    .serial_number
                    .as_deref()
                    .map(html_escape)
                    .unwrap_or_else(|| "Redacted / Unavailable".to_string());
                format!(
                    "<tr><td>{}</td><td>{}</td><td><strong>{:?}</strong></td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                    html_escape(&d.model),
                    html_escape(&d.interface_type),
                    d.health_status,
                    format_reading_html(&d.temperature_c),
                    format_reading_html(&d.wear_pct),
                    html_escape(&d.health_reason),
                    serial_cell,
                )
            })
            .collect()
    };

    let volumes_html: String = snapshot
        .volumes
        .iter()
        .map(|v| {
            let total_gb = v.total_bytes as f64 / 1_073_741_824.0;
            let free_gb = v.free_bytes as f64 / 1_073_741_824.0;
            format!(
                "<tr><td>{}</td><td>{}</td><td>{}</td><td>{:.1} GiB</td><td>{:.1} GiB</td></tr>",
                html_escape(&v.mount_point),
                html_escape(&v.label),
                html_escape(&v.file_system),
                free_gb,
                total_gb,
            )
        })
        .collect();

    let events_html: String = if events.is_empty() {
        "<p class=\"muted\">No recent timeline events recorded.</p>".to_string()
    } else {
        let rows: String = events
            .iter()
            .take(25)
            .map(|ev| {
                let ts = DateTime::from_timestamp_millis(ev.timestamp_ms)
                    .map(|dt| dt.format("%Y-%m-%d %H:%M:%S UTC").to_string())
                    .unwrap_or_else(|| ev.timestamp_ms.to_string());
                format!(
                    "<tr><td>{}</td><td>{:?}</td><td>{}</td><td>{}</td></tr>",
                    html_escape(&ts),
                    ev.severity,
                    html_escape(&ev.title),
                    html_escape(&ev.details),
                )
            })
            .collect();
        format!(
            "<table><thead><tr><th>Time</th><th>Severity</th><th>Event</th><th>Details</th></tr></thead><tbody>{}</tbody></table>",
            rows
        )
    };

    let battery_html = if snapshot.battery.present {
        format!(
            "<ul><li>Charge: {} ({:?}, {:?})</li><li>Capacity Health: {}</li><li>Discharge Rate: {}</li><li>Cycles: {}</li></ul>",
            format_reading_html(&snapshot.battery.charge_pct),
            snapshot.battery.power_source,
            snapshot.battery.charging_state,
            format_reading_html(&snapshot.battery.capacity_health_pct),
            format_reading_html(&snapshot.battery.discharge_rate_w),
            format_reading_html(&snapshot.battery.cycle_count),
        )
    } else {
        "<p class=\"muted\">No battery detected (desktop or unsupported power controller).</p>"
            .to_string()
    };

    let ram_total_gb = snapshot.ram.total_bytes as f64 / 1_073_741_824.0;
    let ram_avail_gb = snapshot.ram.available_bytes as f64 / 1_073_741_824.0;

    format!(
        r#"<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1" />
  <title>HardwareScope Diagnostic Report</title>
  <style>
    body {{ font-family: system-ui, -apple-system, Segoe UI, sans-serif; margin: 2rem auto; max-width: 1024px; padding: 0 1rem; color: #0f172a; background: #f8fafc; line-height: 1.5; }}
    h1, h2, h3 {{ margin-top: 0; }}
    .card {{ background: #ffffff; border: 1px solid #e2e8f0; border-radius: 10px; padding: 1.25rem; margin-bottom: 1.25rem; }}
    .muted {{ color: #64748b; font-size: 0.9rem; }}
    .insight {{ border-left: 3px solid #3b82f6; padding-left: 0.85rem; margin-bottom: 1rem; }}
    table {{ width: 100%; border-collapse: collapse; font-size: 0.92rem; }}
    th, td {{ text-align: left; padding: 0.5rem 0.6rem; border-bottom: 1px solid #e2e8f0; }}
    th {{ background: #f1f5f9; font-weight: 600; }}
    code {{ background: #f1f5f9; padding: 0.15rem 0.35rem; border-radius: 4px; }}
  </style>
</head>
<body>
  <h1>HardwareScope Diagnostic Report</h1>
  <p class="muted">Generated: {generated_iso} | Host: {host} | Redacted fields: {redacted} | Inventory items: {inv_count}</p>

  <div class="card">
    <h2>Explain My PC Summary</h2>
    <p>{summary}</p>
    {insights}
  </div>

  <div class="card">
    <h2>CPU &amp; Memory</h2>
    <ul>
      <li><strong>CPU:</strong> {cpu_model} ({cores} cores / {logical} threads) — Usage: {cpu_usage}, Clock: {cpu_clock}, Temp: {cpu_temp}</li>
      <li><strong>RAM:</strong> {ram_usage} used ({ram_avail:.1} GiB available of {ram_total:.1} GiB total)</li>
      <li><strong>Power Note:</strong> {power_note}</li>
    </ul>
  </div>

  <div class="card">
    <h2>GPUs</h2>
    <table>
      <thead><tr><th>Adapter</th><th>Type</th><th>Utilization</th><th>VRAM Used</th><th>Temp</th><th>Power</th></tr></thead>
      <tbody>{gpus}</tbody>
    </table>
  </div>

  <div class="card">
    <h2>Storage Drives &amp; Health</h2>
    <table>
      <thead><tr><th>Model</th><th>Interface</th><th>Health</th><th>Temp</th><th>Wear</th><th>Details</th><th>Serial</th></tr></thead>
      <tbody>{drives}</tbody>
    </table>
  </div>

  <div class="card">
    <h2>Logical Volumes</h2>
    <table>
      <thead><tr><th>Mount</th><th>Label</th><th>File System</th><th>Free</th><th>Total</th></tr></thead>
      <tbody>{volumes}</tbody>
    </table>
  </div>

  <div class="card">
    <h2>Battery</h2>
    {battery}
  </div>

  <div class="card">
    <h2>Recent Timeline Events</h2>
    {events}
  </div>
</body>
</html>"#,
        generated_iso = html_escape(&generated_iso),
        host = html_escape(hostname),
        redacted = html_escape(&redacted_label),
        inv_count = inventory.items.len(),
        summary = html_escape(&explain.summary),
        insights = insights_html,
        cpu_model = html_escape(&snapshot.cpu.model),
        cores = snapshot.cpu.cores,
        logical = snapshot.cpu.logical_processors,
        cpu_usage = format_reading_html(&snapshot.cpu.total_usage_pct),
        cpu_clock = format_reading_html(&snapshot.cpu.clock_mhz),
        cpu_temp = format_reading_html(&snapshot.cpu.temperature_c),
        ram_usage = format_reading_html(&snapshot.ram.usage_pct),
        ram_avail = ram_avail_gb,
        ram_total = ram_total_gb,
        power_note = html_escape(&snapshot.power.overlap_note),
        gpus = gpus_html,
        drives = drives_html,
        volumes = volumes_html,
        battery = battery_html,
        events = events_html,
    )
}

fn format_timestamp_slug(timestamp_ms: i64) -> String {
    DateTime::from_timestamp_millis(timestamp_ms)
        .map(|dt| dt.format("%Y-%m-%dT%H-%M-%SZ").to_string())
        .unwrap_or_else(|| timestamp_ms.to_string())
}

fn csv_escape(input: &str) -> String {
    if input.contains(',') || input.contains('"') || input.contains('\n') || input.contains('\r') {
        format!("\"{}\"", input.replace('"', "\"\""))
    } else {
        input.to_string()
    }
}

fn html_escape(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{
        Availability, BatterySnapshot, ChargingState, ComponentType, CpuSnapshot, HealthStatus,
        PowerSnapshot, PowerSource, ProcessUsage, RamSnapshot, StorageDriveSnapshot,
        StorageVolumeSnapshot,
    };
    use std::collections::BTreeMap;

    fn sample_snapshot() -> HardwareSnapshot {
        let now = 1_700_000_000_000i64;
        HardwareSnapshot {
            timestamp_ms: now,
            cpu: CpuSnapshot {
                model: "Test CPU 8-Core".to_string(),
                cores: 8,
                logical_processors: 16,
                total_usage_pct: MetricReading::available(42.5, "%", now, "sysinfo"),
                per_core_usage_pct: vec![],
                clock_mhz: MetricReading::available(3600.0, "MHz", now, "sysinfo"),
                temperature_c: MetricReading::unavailable(
                    "°C",
                    now,
                    "sysinfo",
                    Availability::Unavailable,
                    None,
                ),
                package_power_w: MetricReading::unavailable(
                    "W",
                    now,
                    "sysinfo",
                    Availability::Unsupported,
                    None,
                ),
                top_processes: vec![ProcessUsage {
                    pid: 1001,
                    name: "secret_work_app.exe".to_string(),
                    cpu_usage_pct: Some(28.0),
                    memory_bytes: Some(500_000_000),
                }],
                source: "sysinfo".to_string(),
                availability: Availability::Available,
            },
            gpus: vec![],
            ram: RamSnapshot {
                total_bytes: 16 * 1_073_741_824,
                available_bytes: 8 * 1_073_741_824,
                used_bytes: 8 * 1_073_741_824,
                usage_pct: MetricReading::available(50.0, "%", now, "sysinfo"),
                committed_bytes: MetricReading::available(9_000_000_000.0, "B", now, "win32"),
                commit_limit_bytes: MetricReading::available(20_000_000_000.0, "B", now, "win32"),
                modules: vec![],
                top_processes: vec![ProcessUsage {
                    pid: 1001,
                    name: "secret_work_app.exe".to_string(),
                    cpu_usage_pct: Some(28.0),
                    memory_bytes: Some(500_000_000),
                }],
                source: "sysinfo".to_string(),
                availability: Availability::Available,
            },
            drives: vec![StorageDriveSnapshot {
                id: "drive-0".to_string(),
                model: "Samsung 990 PRO".to_string(),
                interface_type: "NVMe".to_string(),
                media_type: "SSD".to_string(),
                capacity_bytes: Some(1_000_000_000_000),
                read_bytes_per_sec: MetricReading::available(1000.0, "B/s", now, "win32"),
                write_bytes_per_sec: MetricReading::available(2000.0, "B/s", now, "win32"),
                temperature_c: MetricReading::available(40.0, "°C", now, "nvme"),
                wear_pct: MetricReading::available(2.0, "%", now, "nvme"),
                power_on_hours: MetricReading::available(500.0, "h", now, "nvme"),
                error_count: MetricReading::available(0.0, "count", now, "nvme"),
                nvme_warning: Some(false),
                health_status: HealthStatus::Normal,
                health_reason: "OK (serial SN-ULTRA-SECRET-998877)".to_string(),
                serial_number: Some("SN-ULTRA-SECRET-998877".to_string()),
                source: "nvme".to_string(),
                availability: Availability::Available,
            }],
            volumes: vec![StorageVolumeSnapshot {
                mount_point: "C:\\Users\\PrivateVault".to_string(),
                label: "ConfidentialDrive".to_string(),
                file_system: "NTFS".to_string(),
                total_bytes: 500_000_000_000,
                free_bytes: 200_000_000_000,
                used_bytes: 300_000_000_000,
                drive_id: Some("drive-0".to_string()),
            }],
            battery: BatterySnapshot {
                present: false,
                charge_pct: MetricReading::unavailable(
                    "%",
                    now,
                    "win32",
                    Availability::Unsupported,
                    None,
                ),
                power_source: PowerSource::Ac,
                charging_state: ChargingState::NotPresent,
                remaining_minutes: MetricReading::unavailable(
                    "min",
                    now,
                    "win32",
                    Availability::Unsupported,
                    None,
                ),
                design_capacity_mwh: MetricReading::unavailable(
                    "mWh",
                    now,
                    "win32",
                    Availability::Unsupported,
                    None,
                ),
                full_charge_capacity_mwh: MetricReading::unavailable(
                    "mWh",
                    now,
                    "win32",
                    Availability::Unsupported,
                    None,
                ),
                capacity_health_pct: MetricReading::unavailable(
                    "%",
                    now,
                    "win32",
                    Availability::Unsupported,
                    None,
                ),
                discharge_rate_w: MetricReading::unavailable(
                    "W",
                    now,
                    "win32",
                    Availability::Unsupported,
                    None,
                ),
                cycle_count: MetricReading::unavailable(
                    "cycles",
                    now,
                    "win32",
                    Availability::Unsupported,
                    None,
                ),
                inconsistent_reading: false,
                note: None,
                source: "win32".to_string(),
                availability: Availability::Unsupported,
            },
            sensors: vec![],
            power: PowerSnapshot {
                battery_discharge_w: MetricReading::unavailable(
                    "W",
                    now,
                    "win32",
                    Availability::Unsupported,
                    None,
                ),
                cpu_package_w: MetricReading::unavailable(
                    "W",
                    now,
                    "sysinfo",
                    Availability::Unsupported,
                    None,
                ),
                gpu_total_w: MetricReading::unavailable(
                    "W",
                    now,
                    "dxgi",
                    Availability::Unsupported,
                    None,
                ),
                power_source: PowerSource::Ac,
                overlap_note: "Component power readings may overlap.".to_string(),
            },
            capabilities: vec![],
            degraded_collectors: vec![],
        }
    }

    fn sample_inventory() -> InventoryReport {
        InventoryReport {
            captured_at_ms: 1_700_000_000_000,
            items: vec![HardwareInventoryItem {
                id: "inv-drive-0".to_string(),
                component: ComponentType::Storage,
                name: "Samsung 990 PRO".to_string(),
                identifier: Some("SN-ULTRA-SECRET-998877".to_string()),
                serial_number: Some("SN-ULTRA-SECRET-998877".to_string()),
                specs: BTreeMap::new(),
                first_seen_ms: 1_700_000_000_000,
                last_seen_ms: 1_700_000_000_000,
            }],
            diffs: vec![],
        }
    }

    fn sample_explain() -> ExplainReport {
        ExplainReport {
            generated_at_ms: 1_700_000_000_000,
            window_minutes: 60,
            summary: "Process secret_work_app.exe used 28% CPU on drive SN-ULTRA-SECRET-998877."
                .to_string(),
            insights: vec![],
            notes: vec![],
        }
    }

    #[test]
    fn default_redaction_strips_serial_numbers_across_all_formats() {
        let snap = sample_snapshot();
        let inv = sample_inventory();
        let explain = sample_explain();
        let opts = ExportRedactionOptions::default();

        for fmt in [ExportFormat::Json, ExportFormat::Csv, ExportFormat::Html] {
            let preview = build_export_preview(&snap, &explain, &inv, &[], fmt, &opts);
            assert!(
                !preview.content.contains("SN-ULTRA-SECRET-998877"),
                "Serial number leaked in {:?} export",
                fmt
            );
            assert!(preview
                .redacted_fields
                .contains(&"serial_number".to_string()));
            assert!(preview.redacted_fields.contains(&"hostname".to_string()));
        }
    }

    #[test]
    fn optional_redaction_strips_volume_paths_and_process_names() {
        use crate::models::{InsightCategory, InsightItem, Severity};

        let snap = sample_snapshot();
        let inv = sample_inventory();
        let mut explain = sample_explain();
        explain.insights.push(InsightItem {
            id: "ins-health-vol-C:\\Users\\PrivateVault".to_string(),
            category: InsightCategory::HardwareHealth,
            severity: Severity::Attention,
            title: "Low free storage on C:\\Users\\PrivateVault".to_string(),
            explanation: "ConfidentialDrive is nearly full.".to_string(),
            time_range: "Latest volume poll".to_string(),
            evidence: vec!["Mount: C:\\Users\\PrivateVault".to_string()],
            component_id: Some("C:\\Users\\PrivateVault".to_string()),
        });
        let events = vec![TimelineEvent {
            id: "evt-vol-1".to_string(),
            timestamp_ms: 1_700_000_000_000,
            event_type: "low_disk_space".to_string(),
            severity: Severity::Warning,
            title: "Low free space on C:\\Users\\PrivateVault".to_string(),
            details: "Volume C:\\Users\\PrivateVault (ConfidentialDrive) has low space."
                .to_string(),
            component_id: Some("C:\\Users\\PrivateVault".to_string()),
            evidence: vec!["Mount: C:\\Users\\PrivateVault".to_string()],
        }];
        let opts = ExportRedactionOptions {
            exclude_serial_numbers: true,
            exclude_hostname: true,
            exclude_volume_paths: true,
            exclude_process_names: true,
        };

        let json_preview =
            build_export_preview(&snap, &explain, &inv, &events, ExportFormat::Json, &opts);
        assert!(!json_preview.content.contains("PrivateVault"));
        assert!(!json_preview.content.contains("ConfidentialDrive"));
        assert!(!json_preview.content.contains("secret_work_app.exe"));
        assert!(json_preview.content.contains("process-1"));
        assert!(json_preview.content.contains("Volume-1"));
    }

    #[test]
    fn csv_never_substitutes_zero_for_unavailable_readings() {
        let snap = sample_snapshot();
        let inv = sample_inventory();
        let explain = sample_explain();
        let preview = build_export_preview(
            &snap,
            &explain,
            &inv,
            &[],
            ExportFormat::Csv,
            &ExportRedactionOptions::default(),
        );
        // temperature_c is Unavailable -> empty value column, never 0
        assert!(preview
            .content
            .contains("Cpu,Test CPU 8-Core,temperature_c,,°C,Unavailable,sysinfo"));
    }
}
