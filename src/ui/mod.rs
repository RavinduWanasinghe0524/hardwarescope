//! Native GPU-accelerated GPUI desktop interface for HardwareScope.
//!
//! Modules:
//! - `theme`: Dark/Light color palettes and semantic status color helpers.
//! - `state`: Navigation routes, `SharedBackend` bridge to SQLite/monitoring, and `UiState`.
//! - `components`: Reusable GPUI telemetry primitives (cards, badges, charts, tables, modals).
//! - `pages`: Route views for Overview, CPU, GPU, RAM, Storage, Battery, Sensors, Explain, Timeline, Settings.
//! - `widget`: Floating always-on-top compact desktop mini widget window.
//! - `app`: Top-level GPUI application lifecycle, Tokio runtime bootstrap, and root shell view.

pub mod app;
pub mod components;
pub mod pages;
pub mod state;
pub mod theme;
pub mod widget;
