//! Shared GPUI navigation routes, backend controller bridge, and UI state.

use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use tokio::runtime::Handle;
use tracing::warn;

use crate::database::export::{build_export_preview, save_export_file};
use crate::database::Database;
use crate::insights::comparison::compare_sessions as run_session_comparison;
use crate::models::{
    AppSettings, CollectorCapability, ExplainReport, ExportFormat, ExportPreview,
    ExportRedactionOptions, ExportSaveResult, HardwareSnapshot, HistoryQuery, HistorySeries,
    InventoryReport, SensorCategory, SessionCompareRequest, SessionComparison, Severity,
    TimelineEvent, ViewProfile, WidgetSettings,
};
use crate::monitoring::MonitoringRuntime;

/// Top-level sidebar navigation routes in the HardwareScope desktop app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum NavRoute {
    #[default]
    Overview,
    Cpu,
    Gpu,
    Ram,
    Storage,
    Battery,
    Sensors,
    Explain,
    Timeline,
    Settings,
}

impl NavRoute {
    /// Ordered list of all navigation routes for the sidebar rail.
    pub const ALL: &'static [NavRoute] = &[
        NavRoute::Overview,
        NavRoute::Cpu,
        NavRoute::Gpu,
        NavRoute::Ram,
        NavRoute::Storage,
        NavRoute::Battery,
        NavRoute::Sensors,
        NavRoute::Explain,
        NavRoute::Timeline,
        NavRoute::Settings,
    ];

    pub fn label(self) -> &'static str {
        match self {
            NavRoute::Overview => "Overview",
            NavRoute::Cpu => "CPU",
            NavRoute::Gpu => "GPU",
            NavRoute::Ram => "RAM",
            NavRoute::Storage => "Storage",
            NavRoute::Battery => "Battery & Power",
            NavRoute::Sensors => "Sensors",
            NavRoute::Explain => "Explain My PC",
            NavRoute::Timeline => "Timeline & Diffs",
            NavRoute::Settings => "Settings",
        }
    }

    pub fn short_tag(self) -> &'static str {
        match self {
            NavRoute::Overview => "OVW",
            NavRoute::Cpu => "CPU",
            NavRoute::Gpu => "GPU",
            NavRoute::Ram => "RAM",
            NavRoute::Storage => "DSK",
            NavRoute::Battery => "PWR",
            NavRoute::Sensors => "SNS",
            NavRoute::Explain => "EXP",
            NavRoute::Timeline => "LOG",
            NavRoute::Settings => "CFG",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            NavRoute::Overview => "At-a-glance live telemetry and profile highlights",
            NavRoute::Cpu => "Utilization, per-core load, clocks, and top CPU consumers",
            NavRoute::Gpu => "Adapter telemetry, VRAM, thermals, and power draw",
            NavRoute::Ram => "Physical memory, commit charge, modules, and top processes",
            NavRoute::Storage => "Physical drive SMART/NVMe health, throughput, and volumes",
            NavRoute::Battery => "Charge, capacity health, discharge rate, and power overlap",
            NavRoute::Sensors => "Temperatures, fans, voltages, and collector capabilities",
            NavRoute::Explain => "Deterministic workload vs hardware health insights",
            NavRoute::Timeline => "Persisted alerts, inventory diffs, and session comparison",
            NavRoute::Settings => "Theme, polling intervals, retention, alerts, and widget",
        }
    }
}

/// Pure-Rust backend controller shared across GPUI windows (main dashboard & mini widget).
pub struct SharedBackend {
    db: Arc<Database>,
    runtime: Arc<MonitoringRuntime>,
    settings: Arc<RwLock<AppSettings>>,
    tokio_handle: Handle,
    export_dir: PathBuf,
}

impl SharedBackend {
    pub fn new(
        db: Arc<Database>,
        runtime: Arc<MonitoringRuntime>,
        tokio_handle: Handle,
        export_dir: PathBuf,
    ) -> Self {
        let initial_settings = runtime.get_settings();
        Self {
            db,
            runtime,
            settings: Arc::new(RwLock::new(initial_settings)),
            tokio_handle,
            export_dir,
        }
    }

    pub fn db(&self) -> Arc<Database> {
        Arc::clone(&self.db)
    }

    pub fn runtime(&self) -> Arc<MonitoringRuntime> {
        Arc::clone(&self.runtime)
    }

    pub fn tokio_handle(&self) -> &Handle {
        &self.tokio_handle
    }

    pub fn export_dir(&self) -> &Path {
        &self.export_dir
    }

    /// Monotonic counter bumped whenever a new snapshot or settings update arrives.
    pub fn snapshot_revision(&self) -> u64 {
        self.runtime.snapshot_revision()
    }

    /// Returns the most recently collected `HardwareSnapshot`, if available.
    pub fn live_snapshot(&self) -> Option<HardwareSnapshot> {
        self.runtime.latest_snapshot()
    }

    /// Returns self-reported capabilities for all registered hardware collectors.
    pub fn capabilities(&self) -> Vec<CollectorCapability> {
        self.runtime.capabilities()
    }

    /// Queries SQLite metric history across raw/1m/1h resolution tiers.
    pub fn metric_history(&self, query: &HistoryQuery) -> Result<HistorySeries, String> {
        self.db
            .query_metric_history(query)
            .map_err(|e| format!("Failed to query metric history: {e}"))
    }

    /// Queries persisted timeline events ordered newest-first.
    pub fn timeline_events(
        &self,
        since_ms: Option<i64>,
        limit: Option<usize>,
    ) -> Result<Vec<TimelineEvent>, String> {
        self.db
            .get_timeline_events(since_ms, limit)
            .map_err(|e| format!("Failed to query timeline events: {e}"))
    }

    /// Builds a deterministic Explain My PC report for `window_minutes`.
    pub fn explain_report(&self, window_minutes: u32) -> ExplainReport {
        self.runtime.build_explain_report(window_minutes)
    }

    /// Returns the latest hardware inventory snapshot and persisted inventory diffs.
    pub fn inventory_and_diffs(&self) -> Result<InventoryReport, String> {
        self.runtime.get_inventory_report()
    }

    /// Compares two historical monitoring windows side-by-side.
    pub fn compare_sessions(
        &self,
        request: &SessionCompareRequest,
    ) -> Result<SessionComparison, String> {
        run_session_comparison(&self.db, request)
            .map_err(|e| format!("Failed to compare sessions: {e}"))
    }

    /// Returns current persisted `AppSettings`.
    pub fn settings(&self) -> AppSettings {
        self.settings
            .read()
            .map(|g| g.clone())
            .unwrap_or_else(|_| self.runtime.get_settings())
    }

    /// Validates, applies (including Windows autostart registry), and persists updated settings.
    pub fn update_settings(&self, settings: AppSettings) -> Result<AppSettings, String> {
        let prev = self.settings();
        let mut sanitized = settings;
        sanitized.widget.opacity = sanitized.widget.opacity.clamp(0.25, 1.0);
        sanitized.polling.cpu_ram_secs = sanitized.polling.cpu_ram_secs.max(1);
        sanitized.polling.gpu_secs = sanitized.polling.gpu_secs.max(1);
        sanitized.polling.battery_secs = sanitized.polling.battery_secs.max(1);
        sanitized.polling.storage_health_mins = sanitized.polling.storage_health_mins.max(1);
        sanitized.retention.raw_hours = sanitized.retention.raw_hours.max(1);
        sanitized.retention.minute_days = sanitized.retention.minute_days.max(1);
        sanitized.retention.hourly_days = sanitized.retention.hourly_days.max(1);

        if prev.start_with_windows != sanitized.start_with_windows {
            if let Err(err) = Self::apply_windows_autostart(sanitized.start_with_windows) {
                warn!(error = %err, "Failed to update Windows startup preference");
                return Err(err);
            }
        }

        if prev.widget.enabled != sanitized.widget.enabled {
            self.runtime.set_widget_visible(sanitized.widget.enabled);
        }

        let persisted = self.runtime.set_settings(sanitized)?;
        if let Ok(mut guard) = self.settings.write() {
            *guard = persisted.clone();
        }
        Ok(persisted)
    }

    /// Convenience helper to update just the mini widget settings.
    pub fn update_widget_settings(&self, widget: WidgetSettings) -> Result<AppSettings, String> {
        let mut next = self.settings();
        next.widget = widget;
        self.update_settings(next)
    }

    /// Builds a redacted CSV, JSON, or self-contained HTML export preview.
    pub fn export_preview(
        &self,
        format: ExportFormat,
        redaction: &ExportRedactionOptions,
        window_minutes: u32,
    ) -> Result<ExportPreview, String> {
        let snapshot = self.live_snapshot().ok_or_else(|| {
            "No hardware snapshot collected yet; please wait a moment.".to_string()
        })?;
        let explain = self.explain_report(window_minutes);
        let inventory = self.inventory_and_diffs().unwrap_or(InventoryReport {
            captured_at_ms: snapshot.timestamp_ms,
            items: Vec::new(),
            diffs: Vec::new(),
        });
        let events = self.timeline_events(None, Some(100)).unwrap_or_default();

        Ok(build_export_preview(
            &snapshot, &explain, &inventory, &events, format, redaction,
        ))
    }

    /// Generates and writes a redacted report file locally.
    pub fn save_export(
        &self,
        format: ExportFormat,
        redaction: &ExportRedactionOptions,
        window_minutes: u32,
        path: Option<&str>,
    ) -> Result<ExportSaveResult, String> {
        let preview = self.export_preview(format, redaction, window_minutes)?;
        save_export_file(&preview, path, &self.export_dir)
            .map_err(|e| format!("Failed to save export report: {e}"))
    }

    /// Triggers an immediate asynchronous hardware refresh on the Tokio background runtime.
    /// Non-blocking so GPUI event handlers stay responsive.
    pub fn trigger_refresh_async(&self) {
        let runtime = Arc::clone(&self.runtime);
        self.tokio_handle.spawn(async move {
            if let Err(err) = runtime.refresh_now().await {
                warn!(error = %err, "Manual hardware refresh failed");
            }
        });
    }

    /// Synchronously collects a fresh snapshot (useful outside the GPUI render loop).
    pub fn refresh_now(&self) -> Result<HardwareSnapshot, String> {
        let runtime = Arc::clone(&self.runtime);
        self.tokio_handle
            .block_on(async move { runtime.refresh_now().await })
    }

    /// Updates main dashboard window visibility for adaptive 3x background throttling.
    pub fn set_window_visibility(&self, visible: bool) {
        self.runtime.set_main_visible(visible);
    }

    /// Updates mini widget window visibility for adaptive 3x background throttling.
    pub fn set_widget_visibility(&self, visible: bool) {
        self.runtime.set_widget_visible(visible);
    }

    /// Stops the background monitoring scheduler and checkpoints the SQLite WAL journal.
    pub fn stop(&self) {
        self.runtime.stop();
    }

    /// Applies the opt-in launch-at-startup preference via Windows Registry
    /// `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` (per-user, no admin required).
    #[cfg(windows)]
    pub fn apply_windows_autostart(enabled: bool) -> Result<(), String> {
        use windows::core::PCWSTR;
        use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
        use windows::Win32::System::Registry::{
            RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
            KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ,
        };

        let subkey: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Run\0"
            .encode_utf16()
            .collect();
        let value_name: Vec<u16> = "HardwareScope\0".encode_utf16().collect();

        unsafe {
            let mut hkey = HKEY::default();
            let err = RegCreateKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey.as_ptr()),
                0,
                PCWSTR::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_SET_VALUE,
                None,
                &mut hkey,
                None,
            );
            if err.is_err() {
                return Err(format!(
                    "Failed to open HKCU Run registry key (code {})",
                    err.0
                ));
            }

            let op_result = if enabled {
                let exe = std::env::current_exe()
                    .map_err(|e| format!("Failed to resolve current executable path: {e}"))?;
                let quoted = format!("\"{}\"\0", exe.display());
                let wide: Vec<u16> = quoted.encode_utf16().collect();
                let bytes = std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2);
                let set_err =
                    RegSetValueExW(hkey, PCWSTR(value_name.as_ptr()), 0, REG_SZ, Some(bytes));
                if set_err.is_err() {
                    Err(format!(
                        "Failed to write HKCU Run startup value (code {})",
                        set_err.0
                    ))
                } else {
                    Ok(())
                }
            } else {
                let del_err = RegDeleteValueW(hkey, PCWSTR(value_name.as_ptr()));
                if del_err.is_ok() || del_err == ERROR_FILE_NOT_FOUND {
                    Ok(())
                } else {
                    Err(format!(
                        "Failed to remove HKCU Run startup value (code {})",
                        del_err.0
                    ))
                }
            };

            let _ = RegCloseKey(hkey);
            op_result
        }
    }

    #[cfg(not(windows))]
    pub fn apply_windows_autostart(_enabled: bool) -> Result<(), String> {
        Ok(())
    }
}

/// Interactive view-local state for the main GPUI dashboard window.
#[derive(Debug, Clone)]
pub struct UiState {
    pub active_route: NavRoute,
    pub active_profile: ViewProfile,
    pub selected_gpu_idx: usize,
    pub selected_drive_idx: usize,
    pub explain_window_mins: u32,
    pub history_window_mins: u32,
    pub timeline_severity_filter: Option<Severity>,
    pub sensor_category_filter: Option<SensorCategory>,
    pub reveal_serials: bool,
    pub export_modal_open: bool,
    pub export_format: ExportFormat,
    pub export_redaction: ExportRedactionOptions,
    pub export_status_msg: Option<String>,
    pub widget_open: bool,
    pub status_banner: Option<String>,
}

impl Default for UiState {
    fn default() -> Self {
        Self {
            active_route: NavRoute::Overview,
            active_profile: ViewProfile::Everyday,
            selected_gpu_idx: 0,
            selected_drive_idx: 0,
            explain_window_mins: 60,
            history_window_mins: 60,
            timeline_severity_filter: None,
            sensor_category_filter: None,
            reveal_serials: false,
            export_modal_open: false,
            export_format: ExportFormat::Json,
            export_redaction: ExportRedactionOptions::default(),
            export_status_msg: None,
            widget_open: false,
            status_banner: None,
        }
    }
}

impl UiState {
    /// Initializes UI state synchronized with persisted `AppSettings`.
    pub fn from_settings(settings: &AppSettings) -> Self {
        Self {
            active_profile: settings.active_profile,
            widget_open: settings.widget.enabled,
            ..Self::default()
        }
    }
}
