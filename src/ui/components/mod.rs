//! Reusable GPUI telemetry primitives, honest formatters, GPU vector charts, and export modal.

pub mod badges;
pub mod chart;
pub mod export_modal;
pub mod formatters;
pub mod metric_card;

pub use badges::{
    availability_pill, info_banner, kv_row, progress_bar, section_header, severity_badge,
    stat_pill_inline, status_badge,
};
pub use chart::{history_chart, mini_sparkline};
pub use export_modal::render_export_modal;
pub use formatters::{
    format_bytes, format_bytes_opt, format_clock_mhz, format_duration_mins, format_percent,
    format_reading, format_relative_time, format_temp, format_throughput, format_watts,
    unavailable_label,
};
pub use metric_card::{metric_card_shell, surface_card};
