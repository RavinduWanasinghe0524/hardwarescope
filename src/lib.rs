//! HardwareScope — Pure-Rust GPUI Windows desktop hardware monitor library.
//!
//! Wires together:
//! - Hardware telemetry providers (`providers`)
//! - SQLite persistence, rollups, and redacted report export (`database`)
//! - Deterministic Explain My PC rules, inventory diffing, and session comparisons (`insights`)
//! - Adaptive background monitoring scheduler (`monitoring`)
//! - GPU-accelerated native GPUI desktop interface (`ui`)

pub mod database;
pub mod insights;
pub mod models;
pub mod monitoring;
pub mod providers;
pub mod ui;

/// Launches the HardwareScope GPUI desktop application.
pub fn run() {
    ui::app::run_app();
}
