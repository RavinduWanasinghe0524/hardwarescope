//! SQLite schema definitions, PRAGMA setup, and enum string codecs.

use rusqlite::Connection;

use crate::models::{Availability, ComponentType, HistoryResolution, Severity};

/// Current logical schema version stored in `settings`.
pub const SCHEMA_VERSION: i64 = 1;

/// Initializes SQLite durability/concurrency pragmas and creates all four
/// HardwareScope tables and indexes if they do not already exist.
pub fn initialize_schema(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        r#"
        PRAGMA journal_mode = WAL;
        PRAGMA synchronous = NORMAL;
        PRAGMA foreign_keys = ON;
        PRAGMA busy_timeout = 5000;

        CREATE TABLE IF NOT EXISTS metrics (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            component_id TEXT NOT NULL,
            component_type TEXT NOT NULL,
            metric_name TEXT NOT NULL,
            resolution TEXT NOT NULL CHECK (resolution IN ('raw', '1m', '1h')),
            value REAL,
            min_value REAL,
            max_value REAL,
            sample_count INTEGER NOT NULL DEFAULT 1,
            unit TEXT NOT NULL,
            source TEXT NOT NULL,
            availability TEXT NOT NULL,
            timestamp_ms INTEGER NOT NULL
        );

        CREATE INDEX IF NOT EXISTS idx_metrics_component_metric_res_ts
            ON metrics (component_id, metric_name, resolution, timestamp_ms);

        CREATE INDEX IF NOT EXISTS idx_metrics_type_metric_res_ts
            ON metrics (component_type, metric_name, resolution, timestamp_ms);

        CREATE INDEX IF NOT EXISTS idx_metrics_resolution_ts
            ON metrics (resolution, timestamp_ms);

        CREATE TABLE IF NOT EXISTS hardware_inventory (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            snapshot_hash TEXT NOT NULL,
            captured_at_ms INTEGER NOT NULL,
            payload_json TEXT NOT NULL
        );

        CREATE INDEX IF NOT EXISTS idx_inventory_captured_at
            ON hardware_inventory (captured_at_ms DESC);

        CREATE TABLE IF NOT EXISTS events (
            id TEXT PRIMARY KEY,
            timestamp_ms INTEGER NOT NULL,
            event_type TEXT NOT NULL,
            severity TEXT NOT NULL,
            title TEXT NOT NULL,
            details TEXT NOT NULL,
            component_id TEXT,
            evidence_json TEXT NOT NULL
        );

        CREATE INDEX IF NOT EXISTS idx_events_timestamp
            ON events (timestamp_ms DESC);

        CREATE TABLE IF NOT EXISTS settings (
            key TEXT PRIMARY KEY,
            value_json TEXT NOT NULL,
            updated_at_ms INTEGER NOT NULL
        );
        "#,
    )?;

    let now_ms = chrono::Utc::now().timestamp_millis();
    conn.execute(
        "INSERT OR IGNORE INTO settings (key, value_json, updated_at_ms) VALUES (?1, ?2, ?3)",
        rusqlite::params!["schema_version", SCHEMA_VERSION.to_string(), now_ms],
    )?;

    Ok(())
}

pub fn component_type_to_str(component: ComponentType) -> &'static str {
    match component {
        ComponentType::Cpu => "Cpu",
        ComponentType::Gpu => "Gpu",
        ComponentType::Ram => "Ram",
        ComponentType::Storage => "Storage",
        ComponentType::Battery => "Battery",
        ComponentType::Sensor => "Sensor",
        ComponentType::Power => "Power",
        ComponentType::System => "System",
    }
}

pub fn str_to_component_type(s: &str) -> ComponentType {
    match s {
        "Cpu" => ComponentType::Cpu,
        "Gpu" => ComponentType::Gpu,
        "Ram" => ComponentType::Ram,
        "Storage" => ComponentType::Storage,
        "Battery" => ComponentType::Battery,
        "Sensor" => ComponentType::Sensor,
        "Power" => ComponentType::Power,
        _ => ComponentType::System,
    }
}

pub fn availability_to_str(availability: Availability) -> &'static str {
    match availability {
        Availability::Available => "Available",
        Availability::Unavailable => "Unavailable",
        Availability::Unsupported => "Unsupported",
        Availability::PermissionRequired => "PermissionRequired",
        Availability::Error => "Error",
    }
}

pub fn str_to_availability(s: &str) -> Availability {
    match s {
        "Available" => Availability::Available,
        "Unsupported" => Availability::Unsupported,
        "PermissionRequired" => Availability::PermissionRequired,
        "Error" => Availability::Error,
        _ => Availability::Unavailable,
    }
}

pub fn severity_to_str(severity: Severity) -> &'static str {
    match severity {
        Severity::Info => "Info",
        Severity::Attention => "Attention",
        Severity::Warning => "Warning",
        Severity::Critical => "Critical",
    }
}

pub fn str_to_severity(s: &str) -> Severity {
    match s {
        "Attention" => Severity::Attention,
        "Warning" => Severity::Warning,
        "Critical" => Severity::Critical,
        _ => Severity::Info,
    }
}

pub fn resolution_to_str(resolution: HistoryResolution) -> &'static str {
    match resolution {
        HistoryResolution::Raw => "raw",
        HistoryResolution::Minute => "1m",
        HistoryResolution::Hourly => "1h",
    }
}

pub fn str_to_resolution(s: &str) -> HistoryResolution {
    match s {
        "1m" => HistoryResolution::Minute,
        "1h" => HistoryResolution::Hourly,
        _ => HistoryResolution::Raw,
    }
}
