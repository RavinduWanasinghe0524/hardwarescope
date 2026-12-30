//! Adaptive background monitoring scheduler for HardwareScope.
//!
//! Responsibilities:
//! - Runs hardware collectors off the UI thread via `tokio::task::spawn_blocking`.
//! - Schedules collectors at configurable per-subsystem intervals (default:
//!   CPU/RAM/throughput 2s, GPU 5s, Battery 15s, Storage health 15m).
//! - Automatically throttles polling (3x slower) when both the main dashboard
//!   and mini widget are hidden and `settings.polling.reduce_when_hidden` is true.
//! - Maintains the latest live `HardwareSnapshot` in shared `Arc<RwLock<...>>`
//!   plus a monotonic `AtomicU64` revision counter, a `tokio::sync::watch` channel
//!   for snapshots, and a `tokio::sync::broadcast` channel for timeline events so
//!   GPUI views can reactively subscribe or poll cleanly with zero UI-framework coupling.
//! - Persists telemetry into SQLite, evaluates deterministic rules, detects
//!   hardware inventory diffs, and runs periodic retention rollups.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use tokio::runtime::Handle;
use tokio::sync::{broadcast, watch, Notify};
use tracing::{debug, info, warn};

use crate::database::Database;
use crate::insights::inventory::{
    compute_inventory_hash, diff_inventory, extract_inventory, merge_first_seen,
};
use crate::insights::rules::RulesEngine;
use crate::models::{
    AppSettings, Availability, CollectorCapability, ExplainReport, HardwareInventoryItem,
    HardwareSnapshot, InventoryReport, TimelineEvent,
};
use crate::providers::ProviderRegistry;

const HIDDEN_POLL_MULTIPLIER: u64 = 3;
const RETENTION_INTERVAL_SECS: u64 = 15 * 60;
const EVENT_CHANNEL_CAPACITY: usize = 128;

/// Pure-Rust monitoring service runtime shared between Tokio collectors and GPUI views.
pub struct MonitoringRuntime {
    db: Arc<Database>,
    settings: Arc<RwLock<AppSettings>>,
    latest_snapshot: Arc<RwLock<Option<HardwareSnapshot>>>,
    snapshot_rev: Arc<AtomicU64>,
    snapshot_tx: watch::Sender<Option<HardwareSnapshot>>,
    event_tx: broadcast::Sender<TimelineEvent>,
    rules_engine: Arc<Mutex<RulesEngine>>,
    registry: Arc<Mutex<ProviderRegistry>>,
    main_visible: Arc<AtomicBool>,
    widget_visible: Arc<AtomicBool>,
    shutdown: Arc<AtomicBool>,
    wake: Arc<Notify>,
    last_inventory_hash: Arc<Mutex<Option<String>>>,
}

impl MonitoringRuntime {
    /// Creates a new `MonitoringRuntime` backed by `db` and loads persisted settings.
    pub fn new(db: Arc<Database>) -> Self {
        let initial_settings = db.load_settings().unwrap_or_default();
        let initial_widget_visible = initial_settings.widget.enabled;
        let initial_inv_hash = db
            .load_latest_inventory_snapshot()
            .ok()
            .flatten()
            .map(|(hash, _, _)| hash);
        let (snapshot_tx, _) = watch::channel(None);
        let (event_tx, _) = broadcast::channel(EVENT_CHANNEL_CAPACITY);

        Self {
            db,
            settings: Arc::new(RwLock::new(initial_settings)),
            latest_snapshot: Arc::new(RwLock::new(None)),
            snapshot_rev: Arc::new(AtomicU64::new(0)),
            snapshot_tx,
            event_tx,
            rules_engine: Arc::new(Mutex::new(RulesEngine::new())),
            registry: Arc::new(Mutex::new(ProviderRegistry::new())),
            main_visible: Arc::new(AtomicBool::new(true)),
            widget_visible: Arc::new(AtomicBool::new(initial_widget_visible)),
            shutdown: Arc::new(AtomicBool::new(false)),
            wake: Arc::new(Notify::new()),
            last_inventory_hash: Arc::new(Mutex::new(initial_inv_hash)),
        }
    }

    pub fn db(&self) -> Arc<Database> {
        Arc::clone(&self.db)
    }

    /// Monotonically increasing counter incremented on every new snapshot or settings update.
    pub fn snapshot_revision(&self) -> u64 {
        self.snapshot_rev.load(Ordering::SeqCst)
    }

    /// Subscribes to live `HardwareSnapshot` updates via a `tokio::sync::watch` receiver.
    pub fn subscribe_snapshots(&self) -> watch::Receiver<Option<HardwareSnapshot>> {
        self.snapshot_tx.subscribe()
    }

    /// Subscribes to newly emitted `TimelineEvent`s via a `tokio::sync::broadcast` receiver.
    pub fn subscribe_events(&self) -> broadcast::Receiver<TimelineEvent> {
        self.event_tx.subscribe()
    }

    pub fn get_settings(&self) -> AppSettings {
        self.settings
            .read()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }

    pub fn set_settings(&self, next: AppSettings) -> Result<AppSettings, String> {
        self.db
            .save_settings(&next)
            .map_err(|e| format!("Failed to persist settings: {e}"))?;
        if let Ok(mut guard) = self.settings.write() {
            *guard = next.clone();
        }
        self.snapshot_rev.fetch_add(1, Ordering::SeqCst);
        self.wake.notify_waiters();
        Ok(next)
    }

    pub fn set_main_visible(&self, visible: bool) {
        let prev = self.main_visible.swap(visible, Ordering::SeqCst);
        if prev != visible {
            debug!(visible, "Main window visibility updated");
            self.wake.notify_waiters();
        }
    }

    pub fn set_widget_visible(&self, visible: bool) {
        let prev = self.widget_visible.swap(visible, Ordering::SeqCst);
        if prev != visible {
            debug!(visible, "Widget window visibility updated");
            self.wake.notify_waiters();
        }
    }

    pub fn latest_snapshot(&self) -> Option<HardwareSnapshot> {
        self.latest_snapshot
            .read()
            .ok()
            .and_then(|guard| guard.clone())
    }

    pub fn capabilities(&self) -> Vec<CollectorCapability> {
        if let Some(snap) = self.latest_snapshot() {
            if !snap.capabilities.is_empty() {
                return snap.capabilities;
            }
        }
        self.registry
            .lock()
            .map(|reg| reg.capabilities())
            .unwrap_or_default()
    }

    pub fn build_explain_report(&self, window_minutes: u32) -> ExplainReport {
        let settings = self.get_settings();
        let latest = self.latest_snapshot();
        let since_ms =
            chrono::Utc::now().timestamp_millis() - (window_minutes.max(1) as i64) * 60_000;
        let recent_events = self
            .db
            .get_timeline_events(Some(since_ms), Some(200))
            .unwrap_or_default();

        match self.rules_engine.lock() {
            Ok(engine) => engine.build_explain_report(
                window_minutes,
                &settings.alerts,
                latest.as_ref(),
                &recent_events,
            ),
            Err(_) => ExplainReport {
                generated_at_ms: chrono::Utc::now().timestamp_millis(),
                window_minutes: window_minutes.max(1),
                summary: "Rules engine unavailable.".to_string(),
                insights: vec![],
                notes: vec!["Internal rules engine lock error.".to_string()],
            },
        }
    }

    pub fn get_inventory_report(&self) -> Result<InventoryReport, String> {
        let latest_inv = self
            .db
            .load_latest_inventory_snapshot()
            .map_err(|e| format!("Failed to read hardware inventory: {e}"))?;
        let diffs = self
            .db
            .load_inventory_diffs()
            .map_err(|e| format!("Failed to read inventory diffs: {e}"))?;

        if let Some((_, captured_at_ms, items)) = latest_inv {
            return Ok(InventoryReport {
                captured_at_ms,
                items,
                diffs,
            });
        }

        // Fall back to deriving inventory from the latest cached snapshot if DB has none yet.
        if let Some(snap) = self.latest_snapshot() {
            let items = extract_inventory(&snap);
            return Ok(InventoryReport {
                captured_at_ms: snap.timestamp_ms,
                items,
                diffs,
            });
        }

        Ok(InventoryReport {
            captured_at_ms: chrono::Utc::now().timestamp_millis(),
            items: Vec::new(),
            diffs,
        })
    }

    /// Performs an immediate full hardware collection on a blocking thread,
    /// persists metrics, evaluates rules & inventory diffs, and broadcasts updates.
    pub async fn refresh_now(self: &Arc<Self>) -> Result<HardwareSnapshot, String> {
        let registry = Arc::clone(&self.registry);
        let snapshot = tokio::task::spawn_blocking(move || {
            let mut reg = registry
                .lock()
                .map_err(|_| "Collector registry lock poisoned".to_string())?;
            Ok::<HardwareSnapshot, String>(reg.collect_full_snapshot(true))
        })
        .await
        .map_err(|e| format!("Collector task join error: {e}"))??;

        self.process_collected_snapshot(snapshot.clone()).await;
        Ok(snapshot)
    }

    /// Spawns the adaptive background monitoring loop on the given Tokio runtime handle.
    pub fn start(self: &Arc<Self>, handle: &Handle) {
        let runtime = Arc::clone(self);
        handle.spawn(async move {
            info!("Starting HardwareScope adaptive monitoring scheduler");
            runtime.run_loop().await;
            info!("HardwareScope monitoring scheduler stopped cleanly");
        });
    }

    /// Signals the background scheduler to stop and flushes the SQLite WAL journal.
    pub fn stop(&self) {
        self.shutdown.store(true, Ordering::SeqCst);
        self.wake.notify_waiters();
        if let Err(err) = self.db.flush_checkpoint() {
            warn!(error = %err, "Failed to checkpoint SQLite WAL during shutdown");
        }
    }

    async fn run_loop(self: Arc<Self>) {
        // Initial full collection on startup (including storage health & inventory scan).
        if let Err(err) = self.refresh_now().await {
            warn!(error = %err, "Initial hardware snapshot collection failed");
        }

        let mut last_gpu_at = Instant::now();
        let mut last_battery_at = Instant::now();
        let mut last_storage_health_at = Instant::now();
        let mut last_retention_at = Instant::now();

        while !self.shutdown.load(Ordering::SeqCst) {
            let settings = self.get_settings();
            let hidden = !self.main_visible.load(Ordering::SeqCst)
                && !self.widget_visible.load(Ordering::SeqCst);
            let multiplier = if settings.polling.reduce_when_hidden && hidden {
                HIDDEN_POLL_MULTIPLIER
            } else {
                1
            };

            let cpu_ram_interval = Duration::from_secs(
                settings
                    .polling
                    .cpu_ram_secs
                    .max(1)
                    .saturating_mul(multiplier),
            );
            let gpu_interval =
                Duration::from_secs(settings.polling.gpu_secs.max(1).saturating_mul(multiplier));
            let battery_interval = Duration::from_secs(
                settings
                    .polling
                    .battery_secs
                    .max(1)
                    .saturating_mul(multiplier),
            );
            let storage_health_interval = Duration::from_secs(
                settings
                    .polling
                    .storage_health_mins
                    .max(1)
                    .saturating_mul(60),
            );

            tokio::select! {
                _ = tokio::time::sleep(cpu_ram_interval) => {}
                _ = self.wake.notified() => {
                    if self.shutdown.load(Ordering::SeqCst) {
                        break;
                    }
                }
            }

            if self.shutdown.load(Ordering::SeqCst) {
                break;
            }

            let now_inst = Instant::now();
            let due_gpu = now_inst.duration_since(last_gpu_at) >= gpu_interval;
            let due_battery = now_inst.duration_since(last_battery_at) >= battery_interval;
            let due_storage_health =
                now_inst.duration_since(last_storage_health_at) >= storage_health_interval;

            let prev_snapshot = self.latest_snapshot();
            let registry = Arc::clone(&self.registry);

            let collect_res = tokio::task::spawn_blocking(move || {
                let mut reg = registry
                    .lock()
                    .map_err(|_| "Collector registry lock poisoned".to_string())?;

                let snapshot = match prev_snapshot {
                    None => reg.collect_full_snapshot(true),
                    Some(prev) => {
                        let cpu = reg.collect_cpu();
                        let ram = reg.collect_ram();
                        let sensors = reg.collect_sensors();
                        let (drives, volumes) = reg.collect_storage(due_storage_health);
                        let gpus = if due_gpu {
                            reg.collect_gpus()
                        } else {
                            prev.gpus
                        };
                        let battery = if due_battery {
                            reg.collect_battery()
                        } else {
                            prev.battery
                        };
                        let power = reg.collect_power(&battery, &cpu, &gpus);
                        let capabilities = reg.capabilities();
                        let degraded_collectors = capabilities
                            .iter()
                            .filter(|c| {
                                matches!(
                                    c.availability,
                                    Availability::Error | Availability::PermissionRequired
                                )
                            })
                            .map(|c| c.collector_id.clone())
                            .collect();

                        HardwareSnapshot {
                            timestamp_ms: chrono::Utc::now().timestamp_millis(),
                            cpu,
                            gpus,
                            ram,
                            drives,
                            volumes,
                            battery,
                            sensors,
                            power,
                            capabilities,
                            degraded_collectors,
                        }
                    }
                };

                Ok::<HardwareSnapshot, String>(snapshot)
            })
            .await;

            match collect_res {
                Ok(Ok(snapshot)) => {
                    if due_gpu {
                        last_gpu_at = now_inst;
                    }
                    if due_battery {
                        last_battery_at = now_inst;
                    }
                    if due_storage_health {
                        last_storage_health_at = now_inst;
                    }
                    self.process_collected_snapshot(snapshot).await;
                }
                Ok(Err(err)) => {
                    warn!(error = %err, "Selective collector pass failed");
                }
                Err(err) => {
                    warn!(error = %err, "Collector blocking task panicked or cancelled");
                }
            }

            // Periodic retention rollup and pruning
            if now_inst.duration_since(last_retention_at)
                >= Duration::from_secs(RETENTION_INTERVAL_SECS)
            {
                last_retention_at = now_inst;
                let db = Arc::clone(&self.db);
                let retention = self.get_settings().retention;
                let now_ms = chrono::Utc::now().timestamp_millis();
                let _ = tokio::task::spawn_blocking(move || {
                    match db.run_retention(&retention, now_ms) {
                        Ok(report) => {
                            debug!(?report, "Completed periodic retention rollup & pruning");
                        }
                        Err(err) => {
                            warn!(error = %err, "Retention rollup & pruning failed");
                        }
                    }
                })
                .await;
            }
        }
    }

    async fn process_collected_snapshot(&self, snapshot: HardwareSnapshot) {
        // 1. Update shared live snapshot cache immediately.
        if let Ok(mut guard) = self.latest_snapshot.write() {
            *guard = Some(snapshot.clone());
        }

        // 2. Evaluate deterministic rules engine.
        let alerts_cfg = self.get_settings().alerts;
        let mut emitted_events: Vec<TimelineEvent> = match self.rules_engine.lock() {
            Ok(mut engine) => engine.evaluate_live(&snapshot, &alerts_cfg),
            Err(_) => Vec::new(),
        };

        // 3. Persist snapshot metrics, check hardware inventory diff, and persist events off the async thread.
        let db = Arc::clone(&self.db);
        let snapshot_for_db = snapshot.clone();
        let last_hash_arc = Arc::clone(&self.last_inventory_hash);
        let rule_events_for_db = emitted_events.clone();

        let inv_events = tokio::task::spawn_blocking(move || {
            if let Err(err) = db.record_snapshot(&snapshot_for_db) {
                warn!(error = %err, "Failed to persist hardware snapshot to SQLite");
            }

            for ev in &rule_events_for_db {
                if let Err(err) = db.insert_event(ev) {
                    warn!(error = %err, event_id = %ev.id, "Failed to persist timeline event");
                }
            }

            check_and_persist_inventory(&db, &last_hash_arc, &snapshot_for_db)
        })
        .await
        .unwrap_or_default();

        emitted_events.extend(inv_events);

        // 4. Advance revision and notify reactive subscribers (GPUI views & mini widget).
        self.snapshot_rev.fetch_add(1, Ordering::SeqCst);
        let _ = self.snapshot_tx.send(Some(snapshot));
        for ev in emitted_events {
            let _ = self.event_tx.send(ev);
        }
    }
}

fn check_and_persist_inventory(
    db: &Database,
    last_hash_arc: &Mutex<Option<String>>,
    snapshot: &HardwareSnapshot,
) -> Vec<TimelineEvent> {
    let mut current_items: Vec<HardwareInventoryItem> = extract_inventory(snapshot);
    let current_hash = compute_inventory_hash(&current_items);

    let cached_same =
        last_hash_arc.lock().ok().and_then(|g| g.clone()).as_deref() == Some(current_hash.as_str());

    if cached_same {
        return Vec::new();
    }

    let previous_record = db.load_latest_inventory_snapshot().ok().flatten();
    let mut diff_events = Vec::new();

    match previous_record {
        Some((prev_hash, _, prev_items)) if prev_hash != current_hash => {
            merge_first_seen(&prev_items, &mut current_items);
            let (diffs, events) =
                diff_inventory(&prev_items, &current_items, snapshot.timestamp_ms);
            if let Err(err) =
                db.save_inventory_snapshot(&current_hash, snapshot.timestamp_ms, &current_items)
            {
                warn!(error = %err, "Failed to save updated hardware inventory");
            }
            if let Err(err) = db.append_inventory_diffs(&diffs) {
                warn!(error = %err, "Failed to append hardware inventory diffs");
            }
            for ev in &events {
                if let Err(err) = db.insert_event(ev) {
                    warn!(error = %err, "Failed to insert inventory diff event");
                }
            }
            diff_events = events;
        }
        None => {
            if let Err(err) =
                db.save_inventory_snapshot(&current_hash, snapshot.timestamp_ms, &current_items)
            {
                warn!(error = %err, "Failed to save initial hardware inventory snapshot");
            }
        }
        Some(_) => {}
    }

    if let Ok(mut guard) = last_hash_arc.lock() {
        *guard = Some(current_hash);
    }

    diff_events
}
