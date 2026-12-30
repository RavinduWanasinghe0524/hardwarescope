//! Metric rollup aggregation (`raw -> 1m -> 1h`) and retention pruning.
//!
//! Defaults (configurable via `RetentionSettings`):
//! - Raw samples: 24 hours
//! - 1-minute aggregates: 7 days
//! - 1-hour aggregates: 90 days

use rusqlite::{params, Connection};

use crate::models::RetentionSettings;

const ONE_MINUTE_MS: i64 = 60_000;
const ONE_HOUR_MS: i64 = 3_600_000;
const ONE_DAY_MS: i64 = 86_400_000;

/// Summary of rows aggregated and pruned during a retention maintenance pass.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RetentionReport {
    pub rolled_up_1m: usize,
    pub rolled_up_1h: usize,
    pub pruned_raw: usize,
    pub pruned_1m: usize,
    pub pruned_1h: usize,
    pub pruned_events: usize,
}

/// Runs `raw -> 1m` and `1m -> 1h` rollups for completed time buckets, then
/// prunes expired rows according to `retention`.
///
/// Unavailable readings (`value IS NULL`) are never coerced to `0.0`: if all
/// samples in a bucket are unavailable, the aggregated bucket keeps `value = NULL`
/// and preserves an explicit non-Available status.
pub fn run_rollups_and_prune(
    conn: &mut Connection,
    retention: &RetentionSettings,
    now_ms: i64,
) -> rusqlite::Result<RetentionReport> {
    let mut report = RetentionReport::default();

    let current_minute_start = (now_ms / ONE_MINUTE_MS) * ONE_MINUTE_MS;
    let current_hour_start = (now_ms / ONE_HOUR_MS) * ONE_HOUR_MS;

    let raw_cutoff = now_ms - (retention.raw_hours.max(1) as i64) * ONE_HOUR_MS;
    let minute_cutoff = now_ms - (retention.minute_days.max(1) as i64) * ONE_DAY_MS;
    let hourly_cutoff = now_ms - (retention.hourly_days.max(1) as i64) * ONE_DAY_MS;

    let tx = conn.transaction()?;

    // 1. Roll up completed raw samples into 1-minute aggregates.
    // Only aggregates buckets strictly before the current in-progress minute
    // that have not yet been rolled up.
    report.rolled_up_1m = tx.execute(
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
        )
        SELECT
            r.component_id,
            r.component_type,
            r.metric_name,
            '1m' AS resolution,
            AVG(r.value) AS value,
            MIN(r.value) AS min_value,
            MAX(r.value) AS max_value,
            COUNT(*) AS sample_count,
            MAX(r.unit) AS unit,
            MAX(r.source) AS source,
            CASE
                WHEN COUNT(r.value) > 0 THEN 'Available'
                ELSE MAX(r.availability)
            END AS availability,
            (r.timestamp_ms / 60000) * 60000 AS bucket_ms
        FROM metrics r
        WHERE r.resolution = 'raw'
          AND r.timestamp_ms < ?1
          AND NOT EXISTS (
              SELECT 1
              FROM metrics m
              WHERE m.component_id = r.component_id
                AND m.metric_name = r.metric_name
                AND m.resolution = '1m'
                AND m.timestamp_ms = (r.timestamp_ms / 60000) * 60000
          )
        GROUP BY r.component_id, r.component_type, r.metric_name, bucket_ms
        "#,
        params![current_minute_start],
    )?;

    // 2. Roll up completed 1-minute aggregates into 1-hour aggregates.
    report.rolled_up_1h = tx.execute(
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
        )
        SELECT
            m.component_id,
            m.component_type,
            m.metric_name,
            '1h' AS resolution,
            AVG(m.value) AS value,
            MIN(COALESCE(m.min_value, m.value)) AS min_value,
            MAX(COALESCE(m.max_value, m.value)) AS max_value,
            SUM(m.sample_count) AS sample_count,
            MAX(m.unit) AS unit,
            MAX(m.source) AS source,
            CASE
                WHEN COUNT(m.value) > 0 THEN 'Available'
                ELSE MAX(m.availability)
            END AS availability,
            (m.timestamp_ms / 3600000) * 3600000 AS bucket_ms
        FROM metrics m
        WHERE m.resolution = '1m'
          AND m.timestamp_ms < ?1
          AND NOT EXISTS (
              SELECT 1
              FROM metrics h
              WHERE h.component_id = m.component_id
                AND h.metric_name = m.metric_name
                AND h.resolution = '1h'
                AND h.timestamp_ms = (m.timestamp_ms / 3600000) * 3600000
          )
        GROUP BY m.component_id, m.component_type, m.metric_name, bucket_ms
        "#,
        params![current_hour_start],
    )?;

    // 3. Prune expired raw, 1m, and 1h metric rows.
    report.pruned_raw = tx.execute(
        "DELETE FROM metrics WHERE resolution = 'raw' AND timestamp_ms < ?1",
        params![raw_cutoff],
    )?;

    report.pruned_1m = tx.execute(
        "DELETE FROM metrics WHERE resolution = '1m' AND timestamp_ms < ?1",
        params![minute_cutoff],
    )?;

    report.pruned_1h = tx.execute(
        "DELETE FROM metrics WHERE resolution = '1h' AND timestamp_ms < ?1",
        params![hourly_cutoff],
    )?;

    // 4. Prune timeline events older than the hourly retention window (keep inventory diffs).
    report.pruned_events = tx.execute(
        "DELETE FROM events WHERE timestamp_ms < ?1 AND event_type != 'inventory_diff'",
        params![hourly_cutoff],
    )?;

    tx.commit()?;
    Ok(report)
}
