//! HardwareScope Tauri 2 application library.
//!
//! Wires together:
//! - Hardware telemetry providers (`providers`)
//! - SQLite persistence, rollups, and redacted report export (`database`)
//! - Deterministic Explain My PC rules, inventory diffing, and session comparisons (`insights`)
//! - Adaptive background monitoring scheduler (`monitoring`)
//! - Tauri 2 IPC commands, system tray menu, floating mini widget controls, and opt-in startup

pub mod database;
pub mod insights;
pub mod models;
pub mod monitoring;
pub mod providers;

use std::path::PathBuf;
use std::sync::Arc;

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{
    AppHandle, Manager, PhysicalPosition, Position, RunEvent, State, WebviewWindow, WindowEvent,
};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};
use tracing::{info, warn};
use tracing_subscriber::EnvFilter;

use crate::database::export::{build_export_preview, save_export_file as write_export_file};
use crate::database::Database;
use crate::insights::comparison::compare_sessions as run_session_comparison;
use crate::models::{
    AppSettings, CollectorCapability, ExplainReport, ExportFormat, ExportPreview,
    ExportRedactionOptions, ExportSaveResult, HardwareSnapshot, HistoryQuery, HistorySeries,
    InventoryReport, SessionCompareRequest, SessionComparison, TimelineEvent, WidgetSettings,
};
use crate::monitoring::MonitoringRuntime;

/// Managed Tauri state shared across commands, tray handlers, and window hooks.
pub struct AppState {
    pub runtime: Arc<MonitoringRuntime>,
    pub export_dir: PathBuf,
}

// ---------------------------------------------------------------------------
// Tauri 2 IPC Commands (exact 1:1 parity with `src/lib/tauri.ts`)
// ---------------------------------------------------------------------------

#[tauri::command]
async fn get_live_snapshot(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<HardwareSnapshot, String> {
    if let Some(snapshot) = state.runtime.latest_snapshot() {
        return Ok(snapshot);
    }
    state.runtime.refresh_now(Some(&app)).await
}

#[tauri::command]
async fn get_capabilities(
    state: State<'_, AppState>,
) -> Result<Vec<CollectorCapability>, String> {
    Ok(state.runtime.capabilities())
}

#[tauri::command]
async fn get_metric_history(
    state: State<'_, AppState>,
    query: HistoryQuery,
) -> Result<HistorySeries, String> {
    let db = state.runtime.db();
    tokio::task::spawn_blocking(move || db.query_metric_history(&query))
        .await
        .map_err(|e| format!("History query task error: {e}"))?
        .map_err(|e| format!("Failed to query metric history: {e}"))
}

#[tauri::command]
async fn get_timeline_events(
    state: State<'_, AppState>,
    since_ms: Option<i64>,
    limit: Option<usize>,
) -> Result<Vec<TimelineEvent>, String> {
    let db = state.runtime.db();
    tokio::task::spawn_blocking(move || db.get_timeline_events(since_ms, limit))
        .await
        .map_err(|e| format!("Timeline query task error: {e}"))?
        .map_err(|e| format!("Failed to query timeline events: {e}"))
}

#[tauri::command]
async fn get_explain_report(
    state: State<'_, AppState>,
    window_minutes: Option<u32>,
) -> Result<ExplainReport, String> {
    let mins = window_minutes.unwrap_or(60);
    let runtime = Arc::clone(&state.runtime);
    tokio::task::spawn_blocking(move || runtime.build_explain_report(mins))
        .await
        .map_err(|e| format!("Explain report task error: {e}"))
}

#[tauri::command]
async fn get_inventory_and_diffs(
    state: State<'_, AppState>,
) -> Result<InventoryReport, String> {
    let runtime = Arc::clone(&state.runtime);
    tokio::task::spawn_blocking(move || runtime.get_inventory_report())
        .await
        .map_err(|e| format!("Inventory task error: {e}"))?
}

#[tauri::command]
async fn compare_sessions(
    state: State<'_, AppState>,
    request: SessionCompareRequest,
) -> Result<SessionComparison, String> {
    let db = state.runtime.db();
    tokio::task::spawn_blocking(move || run_session_comparison(&db, &request))
        .await
        .map_err(|e| format!("Session comparison task error: {e}"))?
        .map_err(|e| format!("Failed to compare sessions: {e}"))
}

#[tauri::command]
async fn get_settings(state: State<'_, AppState>) -> Result<AppSettings, String> {
    Ok(state.runtime.get_settings())
}

#[tauri::command]
async fn update_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: AppSettings,
) -> Result<AppSettings, String> {
    let prev = state.runtime.get_settings();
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
        if let Err(err) = apply_startup_setting(&app, sanitized.start_with_windows) {
            warn!(error = %err, "Failed to update Windows startup preference");
            return Err(err);
        }
    }

    if prev.widget != sanitized.widget {
        apply_widget_window_settings(&app, &state.runtime, &sanitized.widget);
    }

    state.runtime.set_settings(sanitized)
}

async fn build_export_preview_inner(
    app: &AppHandle,
    runtime: &Arc<MonitoringRuntime>,
    format: ExportFormat,
    redaction: ExportRedactionOptions,
    window_minutes: u32,
) -> Result<ExportPreview, String> {
    let snapshot = match runtime.latest_snapshot() {
        Some(s) => s,
        None => runtime.refresh_now(Some(app)).await?,
    };

    let rt = Arc::clone(runtime);
    tokio::task::spawn_blocking(move || {
        let explain = rt.build_explain_report(window_minutes);
        let inventory = rt.get_inventory_report().unwrap_or(InventoryReport {
            captured_at_ms: snapshot.timestamp_ms,
            items: Vec::new(),
            diffs: Vec::new(),
        });
        let events = rt
            .db()
            .get_timeline_events(None, Some(100))
            .unwrap_or_default();
        build_export_preview(&snapshot, &explain, &inventory, &events, format, &redaction)
    })
    .await
    .map_err(|e| format!("Export preview task error: {e}"))
}

#[tauri::command]
async fn generate_export_preview(
    app: AppHandle,
    state: State<'_, AppState>,
    format: ExportFormat,
    redaction: Option<ExportRedactionOptions>,
    window_minutes: Option<u32>,
) -> Result<ExportPreview, String> {
    build_export_preview_inner(
        &app,
        &state.runtime,
        format,
        redaction.unwrap_or_default(),
        window_minutes.unwrap_or(60),
    )
    .await
}

#[tauri::command]
async fn save_export_file(
    app: AppHandle,
    state: State<'_, AppState>,
    format: ExportFormat,
    redaction: Option<ExportRedactionOptions>,
    window_minutes: Option<u32>,
    path: Option<String>,
) -> Result<ExportSaveResult, String> {
    let preview = build_export_preview_inner(
        &app,
        &state.runtime,
        format,
        redaction.unwrap_or_default(),
        window_minutes.unwrap_or(60),
    )
    .await?;
    let export_dir = state.export_dir.clone();
    tokio::task::spawn_blocking(move || {
        write_export_file(&preview, path.as_deref(), &export_dir)
    })
    .await
    .map_err(|e| format!("Export save task error: {e}"))?
    .map_err(|e| format!("Failed to save export report: {e}"))
}

#[tauri::command]
async fn toggle_widget_window(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<bool, String> {
    let visible = toggle_widget_inner(&app, &state.runtime)?;
    Ok(visible)
}

#[tauri::command]
async fn set_widget_options(
    app: AppHandle,
    state: State<'_, AppState>,
    options: WidgetSettings,
) -> Result<WidgetSettings, String> {
    let mut sanitized = options;
    sanitized.opacity = sanitized.opacity.clamp(0.25, 1.0);

    apply_widget_window_settings(&app, &state.runtime, &sanitized);

    let mut current_settings = state.runtime.get_settings();
    current_settings.widget = sanitized.clone();
    let _ = state.runtime.set_settings(current_settings)?;
    Ok(sanitized)
}

#[tauri::command]
async fn set_window_visibility(
    state: State<'_, AppState>,
    visible: bool,
) -> Result<(), String> {
    state.runtime.set_main_visible(visible);
    Ok(())
}

#[tauri::command]
async fn refresh_now(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<HardwareSnapshot, String> {
    state.runtime.refresh_now(Some(&app)).await
}

// ---------------------------------------------------------------------------
// Window, Tray & Startup Helpers
// ---------------------------------------------------------------------------

fn show_main_window(app: &AppHandle, runtime: &MonitoringRuntime) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        runtime.set_main_visible(true);
    }
}

fn toggle_widget_inner(app: &AppHandle, runtime: &MonitoringRuntime) -> Result<bool, String> {
    let Some(widget) = app.get_webview_window("widget") else {
        return Err("Mini widget window is not available".to_string());
    };

    let currently_visible = widget.is_visible().unwrap_or(false);
    let next_visible = !currently_visible;

    let mut settings = runtime.get_settings();
    settings.widget.enabled = next_visible;

    if next_visible {
        configure_widget_window(&widget, &settings.widget);
        let _ = widget.show();
    } else {
        let _ = widget.hide();
    }

    runtime.set_widget_visible(next_visible);
    let _ = runtime.set_settings(settings);
    Ok(next_visible)
}

fn configure_widget_window(widget: &WebviewWindow, options: &WidgetSettings) {
    let _ = widget.set_always_on_top(options.always_on_top);
    if let (Some(x), Some(y)) = (options.x, options.y) {
        let _ = widget.set_position(Position::Physical(PhysicalPosition::new(x, y)));
    }
}

fn apply_widget_window_settings(
    app: &AppHandle,
    runtime: &MonitoringRuntime,
    options: &WidgetSettings,
) {
    if let Some(widget) = app.get_webview_window("widget") {
        configure_widget_window(&widget, options);
        if options.enabled {
            let _ = widget.show();
        } else {
            let _ = widget.hide();
        }
    }
    runtime.set_widget_visible(options.enabled);
}

/// Applies the opt-in launch-at-startup preference.
/// On Windows, `tauri-plugin-autostart` cleanly manages the per-user
/// `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` entry without requiring admin rights.
fn apply_startup_setting(app: &AppHandle, enabled: bool) -> Result<(), String> {
    let autolaunch = app.autolaunch();
    if enabled {
        autolaunch
            .enable()
            .map_err(|e| format!("Failed to enable Windows startup entry: {e}"))?;
    } else if autolaunch.is_enabled().unwrap_or(false) {
        autolaunch
            .disable()
            .map_err(|e| format!("Failed to remove Windows startup entry: {e}"))?;
    }
    Ok(())
}

fn setup_tray(app: &tauri::App) -> tauri::Result<()> {
    let open_item = MenuItem::with_id(
        app,
        "open_dashboard",
        "Open Dashboard",
        true,
        None::<&str>,
    )?;
    let widget_item = MenuItem::with_id(
        app,
        "toggle_widget",
        "Toggle Mini Widget",
        true,
        None::<&str>,
    )?;
    let separator = PredefinedMenuItem::separator(app)?;
    let exit_item = MenuItem::with_id(app, "exit", "Exit", true, None::<&str>)?;

    let menu = Menu::with_items(app, &[&open_item, &widget_item, &separator, &exit_item])?;

    let mut tray_builder = TrayIconBuilder::with_id("hardwarescope-tray")
        .tooltip("HardwareScope — Hardware Monitor")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app_handle, event| {
            let state = app_handle.state::<AppState>();
            match event.id().as_ref() {
                "open_dashboard" => {
                    show_main_window(app_handle, &state.runtime);
                }
                "toggle_widget" => {
                    if let Err(err) = toggle_widget_inner(app_handle, &state.runtime) {
                        warn!(error = %err, "Failed to toggle mini widget from tray");
                    }
                }
                "exit" => {
                    info!("Clean exit requested from system tray");
                    state.runtime.stop();
                    app_handle.exit(0);
                }
                _ => {}
            }
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app_handle = tray.app_handle();
                let state = app_handle.state::<AppState>();
                show_main_window(app_handle, &state.runtime);
            }
        });

    if let Some(icon) = app.default_window_icon() {
        tray_builder = tray_builder.icon(icon.clone());
    }

    let _tray = tray_builder.build(app)?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Application Entry Point
// ---------------------------------------------------------------------------

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("hardwarescope_lib=info,warn")),
        )
        .try_init();

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            None,
        ))
        .setup(|app| {
            let data_dir = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| std::env::temp_dir().join("hardwarescope"));
            let db_path = data_dir.join("hardwarescope.sqlite3");
            let export_dir = data_dir.join("exports");

            info!(path = %db_path.display(), "Opening HardwareScope SQLite database");
            let db = Arc::new(
                Database::open(&db_path).unwrap_or_else(|err| {
                    warn!(error = %err, "Failed to open SQLite file; falling back to in-memory DB");
                    Database::open_in_memory().expect("in-memory SQLite fallback")
                }),
            );

            let runtime = Arc::new(MonitoringRuntime::new(db));
            let initial_settings = runtime.get_settings();

            // Apply initial widget window visibility & options if enabled.
            apply_widget_window_settings(app.handle(), &runtime, &initial_settings.widget);

            // Manage application state before starting tray & scheduler.
            app.manage(AppState {
                runtime: Arc::clone(&runtime),
                export_dir,
            });

            if let Err(err) = setup_tray(app) {
                warn!(error = %err, "System tray initialization failed");
            }

            // Start the adaptive background monitoring scheduler.
            runtime.start(app.handle().clone());

            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let app_handle = window.app_handle();
                let state = app_handle.state::<AppState>();
                match window.label() {
                    "main" => {
                        let settings = state.runtime.get_settings();
                        if settings.minimize_to_tray {
                            api.prevent_close();
                            let _ = window.hide();
                            state.runtime.set_main_visible(false);
                        } else {
                            state.runtime.stop();
                            app_handle.exit(0);
                        }
                    }
                    "widget" => {
                        api.prevent_close();
                        let _ = window.hide();
                        state.runtime.set_widget_visible(false);
                        let mut settings = state.runtime.get_settings();
                        settings.widget.enabled = false;
                        let _ = state.runtime.set_settings(settings);
                    }
                    _ => {}
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_live_snapshot,
            get_capabilities,
            get_metric_history,
            get_timeline_events,
            get_explain_report,
            get_inventory_and_diffs,
            compare_sessions,
            get_settings,
            update_settings,
            generate_export_preview,
            save_export_file,
            toggle_widget_window,
            set_widget_options,
            set_window_visibility,
            refresh_now,
        ])
        .build(tauri::generate_context!())
        .expect("error while building HardwareScope Tauri application");

    app.run(|app_handle, event| {
        if let RunEvent::Exit = event {
            let state = app_handle.state::<AppState>();
            state.runtime.stop();
        }
    });
}
