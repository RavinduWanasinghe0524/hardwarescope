//! SQLite persistence layer for HardwareScope.
//!
//! Manages the 4 canonical tables (`metrics`, `hardware_inventory`, `events`,
//! `settings`), WAL checkpointing, historical queries, retention rollups, and
//! redacted report export.

pub mod export;
pub mod retention;
pub mod schema;

use std::path::Path;
use std::sync::Mutex;

use rusqlite::{params, Connection, OptionalExtension};
use thiserror::Error;

use crate::database::retention::RetentionReport;
use crate::database::schema::{
    availability_to_str, component_type_to_str, initialize_schema, resolution_to_str,
    severity_to_str, str_to_availability, str_to_severity,
};
use crate::models::{
    AppSettings, Availability, ComponentType, HardwareInventoryItem, HardwareSnapshot,
    HistoryPoint, HistoryQuery, HistoryResolution, HistorySeries, InventoryDiff, MetricReading,
    PowerSource, RetentionSettings, TimelineEvent,
};

const SETTINGS_KEY_APP: &str = "app_settings";
const SETTINGS_KEY_INVENTORY_DIFFS: &str = "inventory_diffs_history";
const MAX_STORED_INVENTORY_DIFFS: usize = 200;

/// Errors returned by SQLite persistence and export file operations.
#[derive(Debug, Error)]
pub enum DatabaseError {
    #[error("SQLite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("Serialization error: {0}")]
    Serde(#[from] serde_json::Error),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Database connection mutex poisoned")]
    LockPoisoned,
    #[error("Invalid path: {0}")]
    InvalidPath(String),
}

/// Thread-safe handle to the local HardwareScope SQLite database.
pub struct Database {
    conn: Mutex<Connection>,
}

impl Database {
    /// Opens (or creates) the SQLite database at `path` and initializes the schema.
    pub fn open(path: &Path) -> Result<Self, DatabaseError> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let conn = Connection::open(path)?;
        initialize_schema(&conn)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    /// Creates an isolated in-memory SQLite database (primarily for tests).
    pub fn open_in_memory() -> Result<Self, DatabaseError> {
        let conn = Connection::open_in_memory()?;
        initialize_schema(&conn)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    /// Persists all scalar readings from a `HardwareSnapshot` into `metrics` as `'raw'` rows.
    /// Unavailable readings are recorded with SQL `NULL` and their explicit `Availability`.
    pub fn record_snapshot(&self, snapshot: &HardwareSnapshot) -> Result<usize, DatabaseError> {
        let mut conn = self.conn.lock().map_err(|_| DatabaseError::LockPoisoned)?;
        let tx = conn.transaction()?;
        let mut inserted = 0usize;

        {
            let mut stmt = tx.prepare_cached(
                r#"
                INSERT INTO metrics (
                    component_id,
                    component_type,
                    metric_name,
                    resolution,
                    value,
                    min_value,
                    max_value,
                    sample_count,
                    unit,
                    source,
                    availability,
                    timestamp_ms
                ) VALUES (?1, ?2, ?3, 'raw', ?4, ?4, ?4, 1, ?5, ?6, ?7, ?8)
                "#,
            )?;

            let mut push_reading = |component_id: &str,
                                    component_type: ComponentType,
                                    metric_name: &str,
                                    reading: &MetricReading|
             -> rusqlite::Result<()> {
                let ts = if reading.timestamp_ms > 0 {
                    reading.timestamp_ms
                } else {
                    snapshot.timestamp_ms
                };
                stmt.execute(params![
                    component_id,
                    component_type_to_str(component_type),
                    metric_name,
                    reading.value,
                    reading.unit,
                    reading.source,
                    availability_to_str(reading.availability),
                    ts,
                ])?;
                inserted += 1;
                Ok(())
            };

            // CPU
            push_reading(
                "cpu",
                ComponentType::Cpu,
                "cpu_usage",
                &snapshot.cpu.total_usage_pct,
            )?;
            push_reading(
                "cpu",
                ComponentType::Cpu,
                "cpu_clock",
                &snapshot.cpu.clock_mhz,
            )?;
            push_reading(
                "cpu",
                ComponentType::Cpu,
                "cpu_temp",
                &snapshot.cpu.temperature_c,
            )?;
            push_reading(
                "cpu",
                ComponentType::Cpu,
                "cpu_power",
                &snapshot.cpu.package_power_w,
            )?;

            // RAM
            push_reading(
                "ram",
                ComponentType::Ram,
                "ram_usage",
                &snapshot.ram.usage_pct,
            )?;
            let avail_reading = MetricReading::available(
                snapshot.ram.available_bytes as f64,
                "B",
                snapshot.timestamp_ms,
                snapshot.ram.source.clone(),
            );
            push_reading(
                "ram",
                ComponentType::Ram,
                "ram_available_bytes",
                &avail_reading,
            )?;
            push_reading(
                "ram",
                ComponentType::Ram,
                "ram_committed_bytes",
                &snapshot.ram.committed_bytes,
            )?;
            push_reading(
                "ram",
                ComponentType::Ram,
                "ram_commit_limit_bytes",
                &snapshot.ram.commit_limit_bytes,
            )?;

            // GPUs
            for gpu in &snapshot.gpus {
                push_reading(
                    &gpu.id,
                    ComponentType::Gpu,
                    "gpu_usage",
                    &gpu.utilization_pct,
                )?;
                push_reading(
                    &gpu.id,
                    ComponentType::Gpu,
                    "gpu_vram_used",
                    &gpu.vram_used_mb,
                )?;
                push_reading(&gpu.id, ComponentType::Gpu, "gpu_temp", &gpu.temperature_c)?;
                push_reading(&gpu.id, ComponentType::Gpu, "gpu_power", &gpu.power_w)?;
                push_reading(&gpu.id, ComponentType::Gpu, "gpu_clock", &gpu.clock_mhz)?;
            }

            // Storage Drives
            for drive in &snapshot.drives {
                push_reading(
                    &drive.id,
                    ComponentType::Storage,
                    "drive_read",
                    &drive.read_bytes_per_sec,
                )?;
                push_reading(
                    &drive.id,
                    ComponentType::Storage,
                    "drive_write",
                    &drive.write_bytes_per_sec,
                )?;
                push_reading(
                    &drive.id,
                    ComponentType::Storage,
                    "drive_temp",
                    &drive.temperature_c,
                )?;
                push_reading(
                    &drive.id,
                    ComponentType::Storage,
                    "drive_wear",
                    &drive.wear_pct,
                )?;
                push_reading(
                    &drive.id,
                    ComponentType::Storage,
                    "drive_errors",
                    &drive.error_count,
                )?;
                push_reading(
                    &drive.id,
                    ComponentType::Storage,
                    "drive_poh",
                    &drive.power_on_hours,
                )?;
            }

            // Battery
            if snapshot.battery.present {
                push_reading(
                    "battery",
                    ComponentType::Battery,
                    "battery_charge",
                    &snapshot.battery.charge_pct,
                )?;
                push_reading(
                    "battery",
                    ComponentType::Battery,
                    "battery_discharge",
                    &snapshot.battery.discharge_rate_w,
                )?;
                push_reading(
                    "battery",
                    ComponentType::Battery,
                    "battery_health",
                    &snapshot.battery.capacity_health_pct,
                )?;
                push_reading(
                    "battery",
                    ComponentType::Battery,
                    "battery_remaining_min",
                    &snapshot.battery.remaining_minutes,
                )?;
            }

            // Power source marker (1.0 = AC, 0.0 = Battery, NULL = Unknown) for session comparisons
            let power_source_reading = match snapshot.power.power_source {
                PowerSource::Ac => {
                    MetricReading::available(1.0, "flag", snapshot.timestamp_ms, "power_state")
                }
                PowerSource::Battery => {
                    MetricReading::available(0.0, "flag", snapshot.timestamp_ms, "power_state")
                }
                PowerSource::Unknown => MetricReading::unavailable(
                    "flag",
                    snapshot.timestamp_ms,
                    "power_state",
                    Availability::Unavailable,
                    None,
                ),
            };
            push_reading(
                "power",
                ComponentType::Power,
                "power_source_ac",
                &power_source_reading,
            )?;
            push_reading(
                "power",
                ComponentType::Power,
                "battery_discharge",
                &snapshot.power.battery_discharge_w,
            )?;
            push_reading(
                "power",
                ComponentType::Power,
                "cpu_package_w",
                &snapshot.power.cpu_package_w,
            )?;
            push_reading(
                "power",
                ComponentType::Power,
                "gpu_total_w",
                &snapshot.power.gpu_total_w,
            )?;

            drop(push_reading);

            // Sensors
            for sensor in &snapshot.sensors {
                stmt.execute(params![
                    sensor.id,
                    component_type_to_str(ComponentType::Sensor),
                    "sensor_value",
                    sensor.value,
                    sensor.unit,
                    sensor.source,
                    availability_to_str(sensor.availability),
                    sensor.timestamp_ms,
                ])?;
                inserted += 1;
            }
        }

        tx.commit()?;
        Ok(inserted)
    }

    /// Queries metric history across `raw`, `1m`, and `1h` resolutions based on
    /// the requested time range, falling back cleanly if the preferred tier has
    /// no rows yet.
    pub fn query_metric_history(
        &self,
        query: &HistoryQuery,
    ) -> Result<HistorySeries, DatabaseError> {
        let conn = self.conn.lock().map_err(|_| DatabaseError::LockPoisoned)?;
        let span_ms = (query.end_ms - query.start_ms).max(0);

        let preferred_order = if span_ms <= 24 * 3_600_000 {
            [
                HistoryResolution::Raw,
                HistoryResolution::Minute,
                HistoryResolution::Hourly,
            ]
        } else if span_ms <= 7 * 86_400_000 {
            [
                HistoryResolution::Minute,
                HistoryResolution::Raw,
                HistoryResolution::Hourly,
            ]
        } else {
            [
                HistoryResolution::Hourly,
                HistoryResolution::Minute,
                HistoryResolution::Raw,
            ]
        };

        let mut selected_resolution = preferred_order[0];
        let mut unit = infer_default_unit(&query.metric_name).to_string();
        let mut points: Vec<HistoryPoint> = Vec::new();

        for res in preferred_order {
            let (fetched_unit, fetched_points) = fetch_series_for_resolution(
                &conn,
                query.component,
                query.component_id.as_deref(),
                &query.metric_name,
                res,
                query.start_ms,
                query.end_ms,
            )?;
            if !fetched_points.is_empty() {
                selected_resolution = res;
                if let Some(u) = fetched_unit {
                    unit = u;
                }
                points = fetched_points;
                break;
            }
        }

        if let Some(max_points) = query.max_points {
            if max_points > 0 && points.len() > max_points {
                points = downsample_points(points, max_points);
            }
        }

        Ok(HistorySeries {
            component: query.component,
            component_id: query.component_id.clone(),
            metric_name: query.metric_name.clone(),
            unit,
            resolution: selected_resolution,
            points,
        })
    }

    /// Queries raw/aggregated metric points across a window for internal analytics
    /// (session comparisons and historical trend rules).
    pub fn query_window_points(
        &self,
        component: ComponentType,
        component_id: Option<&str>,
        metric_name: &str,
        start_ms: i64,
        end_ms: i64,
    ) -> Result<Vec<HistoryPoint>, DatabaseError> {
        let series = self.query_metric_history(&HistoryQuery {
            component,
            component_id: component_id.map(|s| s.to_string()),
            metric_name: metric_name.to_string(),
            start_ms,
            end_ms,
            max_points: None,
        })?;
        Ok(series.points)
    }

    /// Inserts or updates a timeline event in the `events` table.
    pub fn insert_event(&self, event: &TimelineEvent) -> Result<(), DatabaseError> {
        let conn = self.conn.lock().map_err(|_| DatabaseError::LockPoisoned)?;
        let evidence_json = serde_json::to_string(&event.evidence)?;
        conn.execute(
            r#"
            INSERT OR REPLACE INTO events (
                id, timestamp_ms, event_type, severity, title, details, component_id, evidence_json
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
            "#,
            params![
                event.id,
                event.timestamp_ms,
                event.event_type,
                severity_to_str(event.severity),
                event.title,
                event.details,
                event.component_id,
                evidence_json,
            ],
        )?;
        Ok(())
    }

    /// Lists recorded timeline events ordered newest-first.
    pub fn get_timeline_events(
        &self,
        since_ms: Option<i64>,
        limit: Option<usize>,
    ) -> Result<Vec<TimelineEvent>, DatabaseError> {
        let conn = self.conn.lock().map_err(|_| DatabaseError::LockPoisoned)?;
        let effective_limit = limit.unwrap_or(200).min(1000) as i64;
        let min_ts = since_ms.unwrap_or(i64::MIN);

        let mut stmt = conn.prepare(
            r#"
            SELECT id, timestamp_ms, event_type, severity, title, details, component_id, evidence_json
            FROM events
            WHERE timestamp_ms >= ?1
            ORDER BY timestamp_ms DESC
            LIMIT ?2
            "#,
        )?;

        let rows = stmt.query_map(params![min_ts, effective_limit], |row| {
            let severity_str: String = row.get(3)?;
            let evidence_json: String = row.get(7)?;
            let evidence: Vec<String> = serde_json::from_str(&evidence_json).unwrap_or_default();
            Ok(TimelineEvent {
                id: row.get(0)?,
                timestamp_ms: row.get(1)?,
                event_type: row.get(2)?,
                severity: str_to_severity(&severity_str),
                title: row.get(4)?,
                details: row.get(5)?,
                component_id: row.get(6)?,
                evidence,
            })
        })?;

        let mut result = Vec::new();
        for row in rows {
            result.push(row?);
        }
        Ok(result)
    }

    /// Loads persisted `AppSettings`, returning `AppSettings::default()` if none exist yet.
    pub fn load_settings(&self) -> Result<AppSettings, DatabaseError> {
        let conn = self.conn.lock().map_err(|_| DatabaseError::LockPoisoned)?;
        let value_json: Option<String> = conn
            .query_row(
                "SELECT value_json FROM settings WHERE key = ?1",
                params![SETTINGS_KEY_APP],
                |row| row.get(0),
            )
            .optional()?;

        match value_json {
            Some(raw) => match serde_json::from_str::<AppSettings>(&raw) {
                Ok(parsed) => Ok(parsed),
                Err(_) => Ok(AppSettings::default()),
            },
            None => Ok(AppSettings::default()),
        }
    }

    /// Persists `AppSettings` into the `settings` table.
    pub fn save_settings(&self, settings: &AppSettings) -> Result<(), DatabaseError> {
        let conn = self.conn.lock().map_err(|_| DatabaseError::LockPoisoned)?;
        let value_json = serde_json::to_string(settings)?;
        let now_ms = chrono::Utc::now().timestamp_millis();
        conn.execute(
            r#"
            INSERT INTO settings (key, value_json, updated_at_ms)
            VALUES (?1, ?2, ?3)
            ON CONFLICT(key) DO UPDATE SET
                value_json = excluded.value_json,
                updated_at_ms = excluded.updated_at_ms
            "#,
            params![SETTINGS_KEY_APP, value_json, now_ms],
        )?;
        Ok(())
    }

    /// Persists a hardware inventory snapshot in `hardware_inventory`.
    pub fn save_inventory_snapshot(
        &self,
        snapshot_hash: &str,
        captured_at_ms: i64,
        items: &[HardwareInventoryItem],
    ) -> Result<(), DatabaseError> {
        let conn = self.conn.lock().map_err(|_| DatabaseError::LockPoisoned)?;
        let payload_json = serde_json::to_string(items)?;
        conn.execute(
            r#"
            INSERT INTO hardware_inventory (snapshot_hash, captured_at_ms, payload_json)
            VALUES (?1, ?2, ?3)
            "#,
            params![snapshot_hash, captured_at_ms, payload_json],
        )?;
        Ok(())
    }

    /// Loads the most recent hardware inventory snapshot, if any.
    pub fn load_latest_inventory_snapshot(
        &self,
    ) -> Result<Option<(String, i64, Vec<HardwareInventoryItem>)>, DatabaseError> {
        let conn = self.conn.lock().map_err(|_| DatabaseError::LockPoisoned)?;
        let row: Option<(String, i64, String)> = conn
            .query_row(
                r#"
                SELECT snapshot_hash, captured_at_ms, payload_json
                FROM hardware_inventory
                ORDER BY captured_at_ms DESC, id DESC
                LIMIT 1
                "#,
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;

        match row {
            Some((hash, captured_at_ms, payload_json)) => {
                let items: Vec<HardwareInventoryItem> = serde_json::from_str(&payload_json)?;
                Ok(Some((hash, captured_at_ms, items)))
            }
            None => Ok(None),
        }
    }

    /// Appends new inventory diffs into persisted diff history (bounded to the
    /// most recent 200 entries).
    pub fn append_inventory_diffs(&self, new_diffs: &[InventoryDiff]) -> Result<(), DatabaseError> {
        if new_diffs.is_empty() {
            return Ok(());
        }
        let mut existing = self.load_inventory_diffs()?;
        let mut combined = Vec::with_capacity(new_diffs.len() + existing.len());
        combined.extend_from_slice(new_diffs);
        combined.append(&mut existing);
        combined.truncate(MAX_STORED_INVENTORY_DIFFS);

        let conn = self.conn.lock().map_err(|_| DatabaseError::LockPoisoned)?;
        let value_json = serde_json::to_string(&combined)?;
        let now_ms = chrono::Utc::now().timestamp_millis();
        conn.execute(
            r#"
            INSERT INTO settings (key, value_json, updated_at_ms)
            VALUES (?1, ?2, ?3)
            ON CONFLICT(key) DO UPDATE SET
                value_json = excluded.value_json,
                updated_at_ms = excluded.updated_at_ms
            "#,
            params![SETTINGS_KEY_INVENTORY_DIFFS, value_json, now_ms],
        )?;
        Ok(())
    }

    /// Loads recorded inventory diffs ordered newest-first.
    pub fn load_inventory_diffs(&self) -> Result<Vec<InventoryDiff>, DatabaseError> {
        let conn = self.conn.lock().map_err(|_| DatabaseError::LockPoisoned)?;
        let value_json: Option<String> = conn
            .query_row(
                "SELECT value_json FROM settings WHERE key = ?1",
                params![SETTINGS_KEY_INVENTORY_DIFFS],
                |row| row.get(0),
            )
            .optional()?;

        match value_json {
            Some(raw) => Ok(serde_json::from_str(&raw).unwrap_or_default()),
            None => Ok(Vec::new()),
        }
    }

    /// Executes rollup aggregation (`raw -> 1m -> 1h`) and retention pruning.
    pub fn run_retention(
        &self,
        retention: &RetentionSettings,
        now_ms: i64,
    ) -> Result<RetentionReport, DatabaseError> {
        let mut conn = self.conn.lock().map_err(|_| DatabaseError::LockPoisoned)?;
        Ok(retention::run_rollups_and_prune(
            &mut conn, retention, now_ms,
        )?)
    }

    /// Flushes and truncates the SQLite WAL journal for clean application exit.
    pub fn flush_checkpoint(&self) -> Result<(), DatabaseError> {
        let conn = self.conn.lock().map_err(|_| DatabaseError::LockPoisoned)?;
        let _ = conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
        Ok(())
    }

    #[cfg(test)]
    pub(crate) fn count_metrics_by_resolution(
        &self,
        resolution: &str,
    ) -> Result<i64, DatabaseError> {
        let conn = self.conn.lock().map_err(|_| DatabaseError::LockPoisoned)?;
        let count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM metrics WHERE resolution = ?1",
            params![resolution],
            |r| r.get(0),
        )?;
        Ok(count)
    }

    #[cfg(test)]
    pub(crate) fn insert_raw_metric_for_test(
        &self,
        component_id: &str,
        component_type: ComponentType,
        metric_name: &str,
        value: Option<f64>,
        unit: &str,
        availability: Availability,
        timestamp_ms: i64,
    ) -> Result<(), DatabaseError> {
        let conn = self.conn.lock().map_err(|_| DatabaseError::LockPoisoned)?;
        conn.execute(
            r#"
            INSERT INTO metrics (
                component_id, component_type, metric_name, resolution,
                value, min_value, max_value, sample_count,
                unit, source, availability, timestamp_ms
            ) VALUES (?1, ?2, ?3, 'raw', ?4, ?4, ?4, 1, ?5, 'test', ?6, ?7)
            "#,
            params![
                component_id,
                component_type_to_str(component_type),
                metric_name,
                value,
                unit,
                availability_to_str(availability),
                timestamp_ms,
            ],
        )?;
        Ok(())
    }
}

fn fetch_series_for_resolution(
    conn: &Connection,
    component: ComponentType,
    component_id: Option<&str>,
    metric_name: &str,
    resolution: HistoryResolution,
    start_ms: i64,
    end_ms: i64,
) -> rusqlite::Result<(Option<String>, Vec<HistoryPoint>)> {
    let comp_str = component_type_to_str(component);
    let res_str = resolution_to_str(resolution);
    let mut unit: Option<String> = None;
    let mut points = Vec::new();

    if let Some(cid) = component_id {
        let mut stmt = conn.prepare(
            r#"
            SELECT timestamp_ms, value, min_value, max_value, availability, unit
            FROM metrics
            WHERE component_id = ?1
              AND metric_name = ?2
              AND resolution = ?3
              AND timestamp_ms >= ?4
              AND timestamp_ms <= ?5
            ORDER BY timestamp_ms ASC
            "#,
        )?;
        let rows = stmt.query_map(
            params![cid, metric_name, res_str, start_ms, end_ms],
            |row| {
                let avail_str: String = row.get(4)?;
                let row_unit: String = row.get(5)?;
                Ok((
                    row_unit,
                    HistoryPoint {
                        timestamp_ms: row.get(0)?,
                        value: row.get(1)?,
                        min_value: row.get(2)?,
                        max_value: row.get(3)?,
                        availability: str_to_availability(&avail_str),
                    },
                ))
            },
        )?;

        for row in rows {
            let (u, pt) = row?;
            if unit.is_none() && !u.is_empty() {
                unit = Some(u);
            }
            points.push(pt);
        }
    } else {
        // When component_id is omitted (e.g. aggregate across GPUs or single-instance CPU/RAM),
        // group by timestamp_ms to avoid duplicate timestamps.
        let mut stmt = conn.prepare(
            r#"
            SELECT
                timestamp_ms,
                AVG(value) AS avg_val,
                MIN(COALESCE(min_value, value)) AS min_val,
                MAX(COALESCE(max_value, value)) AS max_val,
                CASE WHEN COUNT(value) > 0 THEN 'Available' ELSE MAX(availability) END AS avail,
                MAX(unit) AS unit
            FROM metrics
            WHERE component_type = ?1
              AND metric_name = ?2
              AND resolution = ?3
              AND timestamp_ms >= ?4
              AND timestamp_ms <= ?5
            GROUP BY timestamp_ms
            ORDER BY timestamp_ms ASC
            "#,
        )?;
        let rows = stmt.query_map(
            params![comp_str, metric_name, res_str, start_ms, end_ms],
            |row| {
                let avail_str: String = row.get(4)?;
                let row_unit: String = row.get(5)?;
                Ok((
                    row_unit,
                    HistoryPoint {
                        timestamp_ms: row.get(0)?,
                        value: row.get(1)?,
                        min_value: row.get(2)?,
                        max_value: row.get(3)?,
                        availability: str_to_availability(&avail_str),
                    },
                ))
            },
        )?;

        for row in rows {
            let (u, pt) = row?;
            if unit.is_none() && !u.is_empty() {
                unit = Some(u);
            }
            points.push(pt);
        }
    }

    Ok((unit, points))
}

fn downsample_points(points: Vec<HistoryPoint>, max_points: usize) -> Vec<HistoryPoint> {
    if points.len() <= max_points || max_points == 0 {
        return points;
    }
    let chunk_size = (points.len() as f64 / max_points as f64).ceil() as usize;
    let mut out = Vec::with_capacity(max_points);

    for chunk in points.chunks(chunk_size.max(1)) {
        let mut sum = 0.0;
        let mut count = 0usize;
        let mut min_v: Option<f64> = None;
        let mut max_v: Option<f64> = None;
        let mut fallback_avail = Availability::Unavailable;

        for pt in chunk {
            if let Some(v) = pt.value {
                sum += v;
                count += 1;
                let lo = pt.min_value.unwrap_or(v);
                let hi = pt.max_value.unwrap_or(v);
                min_v = Some(min_v.map_or(lo, |cur| cur.min(lo)));
                max_v = Some(max_v.map_or(hi, |cur| cur.max(hi)));
            } else {
                fallback_avail = pt.availability;
            }
        }

        let ts = chunk.last().map(|p| p.timestamp_ms).unwrap_or(0);
        if count > 0 {
            out.push(HistoryPoint {
                timestamp_ms: ts,
                value: Some(((sum / count as f64) * 100.0).round() / 100.0),
                min_value: min_v,
                max_value: max_v,
                availability: Availability::Available,
            });
        } else {
            out.push(HistoryPoint {
                timestamp_ms: ts,
                value: None,
                min_value: None,
                max_value: None,
                availability: fallback_avail,
            });
        }
    }

    out
}

fn infer_default_unit(metric_name: &str) -> &'static str {
    if metric_name.contains("temp") {
        "°C"
    } else if metric_name.contains("power") || metric_name.contains("discharge") {
        "W"
    } else if metric_name.contains("clock") {
        "MHz"
    } else if metric_name.contains("vram") {
        "MB"
    } else if metric_name.contains("read") || metric_name.contains("write") {
        "B/s"
    } else if metric_name.contains("bytes") {
        "B"
    } else if metric_name.contains("min") {
        "min"
    } else if metric_name.contains("poh") {
        "h"
    } else if metric_name.contains("error") {
        "count"
    } else {
        "%"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{Severity, ViewProfile};

    #[test]
    fn schema_creates_all_four_tables() {
        let db = Database::open_in_memory().expect("in-memory db");
        let conn = db.conn.lock().unwrap();
        let tables: Vec<String> = {
            let mut stmt = conn
                .prepare("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")
                .unwrap();
            stmt.query_map([], |r| r.get(0))
                .unwrap()
                .map(|r| r.unwrap())
                .collect()
        };
        assert!(tables.contains(&"metrics".to_string()));
        assert!(tables.contains(&"hardware_inventory".to_string()));
        assert!(tables.contains(&"events".to_string()));
        assert!(tables.contains(&"settings".to_string()));
    }

    #[test]
    fn retention_rolls_up_and_prunes_expired_samples() {
        let db = Database::open_in_memory().expect("in-memory db");
        let now_ms: i64 = 1_750_000_000_000;
        let old_raw_ts = now_ms - (30 * 3_600_000); // 30h ago (older than 24h raw limit, within 7d 1m limit)
        let recent_raw_ts = now_ms - (5 * 60_000); // 5m ago (kept in raw AND rolled up to 1m)

        // Insert 2 samples in an old minute bucket and 1 unavailable sample in another old minute bucket
        db.insert_raw_metric_for_test(
            "cpu",
            ComponentType::Cpu,
            "cpu_usage",
            Some(20.0),
            "%",
            Availability::Available,
            old_raw_ts,
        )
        .unwrap();
        db.insert_raw_metric_for_test(
            "cpu",
            ComponentType::Cpu,
            "cpu_usage",
            Some(40.0),
            "%",
            Availability::Available,
            old_raw_ts + 5_000,
        )
        .unwrap();
        db.insert_raw_metric_for_test(
            "cpu",
            ComponentType::Cpu,
            "cpu_temp",
            None,
            "°C",
            Availability::PermissionRequired,
            old_raw_ts,
        )
        .unwrap();
        db.insert_raw_metric_for_test(
            "cpu",
            ComponentType::Cpu,
            "cpu_usage",
            Some(55.0),
            "%",
            Availability::Available,
            recent_raw_ts,
        )
        .unwrap();

        let retention = RetentionSettings {
            raw_hours: 24,
            minute_days: 7,
            hourly_days: 90,
        };
        let report = db.run_retention(&retention, now_ms).unwrap();

        assert!(report.rolled_up_1m >= 3);
        assert!(report.rolled_up_1h >= 2);
        assert_eq!(report.pruned_raw, 3); // 3 old raw rows pruned, recent 1 kept
        assert_eq!(db.count_metrics_by_resolution("raw").unwrap(), 1);
        assert!(db.count_metrics_by_resolution("1m").unwrap() >= 3);
        assert!(db.count_metrics_by_resolution("1h").unwrap() >= 2);

        // Verify unavailable reading stayed NULL (never 0) after 1m rollup
        let temp_series = db
            .query_metric_history(&HistoryQuery {
                component: ComponentType::Cpu,
                component_id: Some("cpu".to_string()),
                metric_name: "cpu_temp".to_string(),
                start_ms: old_raw_ts - 120_000,
                end_ms: old_raw_ts + 120_000,
                max_points: None,
            })
            .unwrap();
        assert_eq!(temp_series.points.len(), 1);
        assert_eq!(temp_series.points[0].value, None);
        assert_eq!(
            temp_series.points[0].availability,
            Availability::PermissionRequired
        );
    }

    #[test]
    fn settings_and_events_round_trip() {
        let db = Database::open_in_memory().expect("in-memory db");
        let mut settings = AppSettings::default();
        settings.active_profile = ViewProfile::Gaming;
        settings.start_with_windows = true;
        settings.retention.raw_hours = 48;

        db.save_settings(&settings).unwrap();
        let loaded = db.load_settings().unwrap();
        assert_eq!(loaded, settings);

        let ev = TimelineEvent {
            id: "evt-1".to_string(),
            timestamp_ms: 1_700_000_000_000,
            event_type: "cpu_sustained_high".to_string(),
            severity: Severity::Attention,
            title: "Sustained high CPU".to_string(),
            details: "CPU averaged 94% for 60s".to_string(),
            component_id: Some("cpu".to_string()),
            evidence: vec!["Avg CPU: 94%".to_string()],
        };
        db.insert_event(&ev).unwrap();
        let events = db.get_timeline_events(None, Some(10)).unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0], ev);
    }
}
