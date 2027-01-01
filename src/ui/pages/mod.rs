//! GPUI dashboard pages for all 10 HardwareScope `NavRoute` views.

pub mod battery;
pub mod cpu;
pub mod explain;
pub mod gpu;
pub mod overview;
pub mod ram;
pub mod sensors;
pub mod settings;
pub mod storage;
pub mod timeline;

use chrono::Utc;
use gpui::{
    div, prelude::*, px, AnyElement, Context, Div, ElementId, FontWeight, Rgba, SharedString,
    Stateful, Window,
};

use crate::models::{
    Availability, ChargingState, ComponentType, HistoryQuery, HistoryResolution, HistorySeries,
    MetricReading, PowerSource, RamModuleInfo, ViewProfile,
};
use crate::ui::app::HardwareScopeApp;
use crate::ui::components::unavailable_label;
use crate::ui::state::{NavRoute, SharedBackend};
use crate::ui::theme::ThemePalette;

/// Dispatches the active navigation route to its dedicated GPUI dashboard page.
pub fn render_active_page(
    app: &mut HardwareScopeApp,
    window: &mut Window,
    cx: &mut Context<HardwareScopeApp>,
) -> AnyElement {
    match app.ui.active_route {
        NavRoute::Overview => overview::render(app, window, cx),
        NavRoute::Cpu => cpu::render(app, window, cx),
        NavRoute::Gpu => gpu::render(app, window, cx),
        NavRoute::Ram => ram::render(app, window, cx),
        NavRoute::Storage => storage::render(app, window, cx),
        NavRoute::Battery => battery::render(app, window, cx),
        NavRoute::Sensors => sensors::render(app, window, cx),
        NavRoute::Explain => explain::render(app, window, cx),
        NavRoute::Timeline => timeline::render(app, window, cx),
        NavRoute::Settings => settings::render(app, window, cx),
    }
}

/// Primary clean instrument card surface with crisp 1px hairline border.
pub(super) fn card(theme: &ThemePalette) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_3()
        .p_4()
        .rounded_lg()
        .bg(theme.bg_surface)
        .border_1()
        .border_color(theme.border)
}

/// Subtle recessed strip for secondary metrics without nested-card visual clutter.
pub(super) fn subcard(theme: &ThemePalette) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .p_3()
        .rounded_md()
        .bg(theme.bg_surface_alt)
        .border_1()
        .border_color(theme.border)
}

/// Outer track for native segmented controls (window selectors, filters, toggles).
pub(super) fn segmented_track(theme: &ThemePalette) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(2.0))
        .p(px(2.0))
        .rounded_md()
        .bg(theme.bg_surface_alt)
        .border_1()
        .border_color(theme.border)
}

/// Clean segmented button (used for window selectors, severity filters, category filters, etc.).
pub(super) fn pill_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    active: bool,
    theme: &ThemePalette,
) -> Stateful<Div> {
    let hover_bg = if active {
        theme.bg_surface
    } else {
        theme.bg_hover
    };
    div()
        .id(id)
        .px_2()
        .py(px(4.0))
        .rounded_sm()
        .cursor_pointer()
        .bg(if active {
            theme.bg_surface
        } else {
            theme.bg_surface_alt
        })
        .border_1()
        .border_color(if active {
            theme.border_strong
        } else {
            theme.bg_surface_alt
        })
        .hover(move |s| s.bg(hover_bg))
        .text_xs()
        .font_weight(if active {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        })
        .text_color(if active {
            theme.text_primary
        } else {
            theme.text_secondary
        })
        .child(label.into())
}

/// Crisp action button styled with either accent primary or quiet ghost/secondary styling.
pub(super) fn action_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    primary: bool,
    theme: &ThemePalette,
) -> Stateful<Div> {
    let hover_bg = if primary {
        theme.accent_hover
    } else {
        theme.bg_hover
    };
    div()
        .id(id)
        .px_3()
        .py(px(5.0))
        .rounded_md()
        .cursor_pointer()
        .border_1()
        .border_color(if primary {
            theme.accent
        } else {
            theme.border_strong
        })
        .bg(if primary {
            theme.accent
        } else {
            theme.bg_surface
        })
        .hover(move |s| s.bg(hover_bg))
        .text_xs()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(if primary {
            theme.text_on_accent
        } else {
            theme.text_primary
        })
        .child(label.into())
}

/// Compact borderless metric cell (muted label above, crisp tabular value below).
pub(super) fn stat_cell(
    label: impl Into<SharedString>,
    value: impl Into<SharedString>,
    value_color: Rgba,
    theme: &ThemePalette,
) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(2.0))
        .min_w(px(90.0))
        .child(
            div()
                .text_xs()
                .text_color(theme.text_muted)
                .child(label.into()),
        )
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(value_color)
                .child(value.into()),
        )
}

/// Quiet, understated methodology or honesty footnote (replaces loud full-width AI alert boxes).
pub(super) fn quiet_footnote(text: impl Into<SharedString>, theme: &ThemePalette) -> Div {
    div()
        .flex()
        .items_center()
        .gap_2()
        .px_1()
        .text_xs()
        .text_color(theme.text_muted)
        .child(text.into())
}

/// Small muted section label used above horizontal metric strips or tables.
pub(super) fn micro_heading(text: impl Into<SharedString>, theme: &ThemePalette) -> Div {
    div()
        .text_xs()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.text_muted)
        .child(text.into())
}

/// Clean placeholder shown while the first live telemetry snapshot is being collected.
pub(super) fn loading_placeholder(title: &str, theme: &ThemePalette) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap_4()
        .w_full()
        .child(
            card(theme)
                .child(
                    div()
                        .text_base()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text_primary)
                        .child(title.to_string()),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.text_secondary)
                        .child("Collecting initial hardware telemetry snapshot locally..."),
                ),
        )
        .into_any_element()
}

/// Queries persisted SQLite metric history for `[now - window_mins, now]` with a clean empty fallback.
pub(super) fn query_history(
    backend: &SharedBackend,
    component: ComponentType,
    component_id: Option<String>,
    metric_name: &str,
    window_mins: u32,
    default_unit: &str,
) -> HistorySeries {
    let end_ms = Utc::now().timestamp_millis();
    let start_ms = end_ms - (window_mins.max(1) as i64) * 60_000;
    let query = HistoryQuery {
        component,
        component_id: component_id.clone(),
        metric_name: metric_name.to_string(),
        start_ms,
        end_ms,
        max_points: Some(120),
    };

    backend
        .metric_history(&query)
        .unwrap_or_else(|_| HistorySeries {
            component,
            component_id,
            metric_name: metric_name.to_string(),
            unit: default_unit.to_string(),
            resolution: HistoryResolution::Raw,
            points: Vec::new(),
        })
}

/// Renders a clean segmented 15m / 1h / 6h history window selector bound to `app.ui.history_window_mins`.
pub(super) fn history_window_selector(
    id_prefix: &'static str,
    active_mins: u32,
    theme: ThemePalette,
    cx: &mut Context<HardwareScopeApp>,
) -> Div {
    const WINDOWS: &[(u32, &str)] = &[(15, "15m"), (60, "1h"), (360, "6h")];
    segmented_track(&theme).children(WINDOWS.iter().enumerate().map(|(idx, (mins, label))| {
        let mins = *mins;
        let is_active = active_mins == mins;
        pill_button((id_prefix, idx), *label, is_active, &theme).on_click(cx.listener(
            move |app, _ev, _window, cx| {
                app.ui.history_window_mins = mins;
                cx.notify();
            },
        ))
    }))
}

pub(super) fn profile_label(profile: ViewProfile) -> &'static str {
    match profile {
        ViewProfile::Everyday => "Everyday",
        ViewProfile::Laptop => "Laptop",
        ViewProfile::Gaming => "Gaming",
        ViewProfile::Storage => "Storage",
        ViewProfile::Developer => "Developer",
    }
}

pub(super) fn power_source_label(source: PowerSource) -> &'static str {
    match source {
        PowerSource::Ac => "AC Power",
        PowerSource::Battery => "Battery",
        PowerSource::Unknown => "Unknown",
    }
}

pub(super) fn charging_state_label(state: ChargingState) -> &'static str {
    match state {
        ChargingState::Charging => "Charging",
        ChargingState::Discharging => "Discharging",
        ChargingState::Full => "Full",
        ChargingState::Idle => "Plugged In",
        ChargingState::NotPresent => "Not Present",
        ChargingState::Unknown => "Unknown",
    }
}

/// Formats an integer with comma thousands separators (e.g. `43600` -> `"43,600"`).
pub(super) fn format_comma_u64(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// Formats a battery capacity `MetricReading` in mWh as `"43.6 Wh (43,600 mWh)"` or honest unavailable text.
pub(super) fn format_mwh_detailed(reading: &MetricReading) -> String {
    if reading.availability != Availability::Available {
        return unavailable_label(reading.availability).to_string();
    }
    match reading.value {
        Some(mwh) if mwh.is_finite() && mwh > 0.0 => {
            format!(
                "{:.1} Wh ({} mWh)",
                mwh / 1000.0,
                format_comma_u64(mwh.round() as u64)
            )
        }
        _ => unavailable_label(reading.availability).to_string(),
    }
}

/// Formats a pair of full/design battery capacities as `"43.6 / 50.0 Wh"` when both are available.
pub(super) fn format_wh_pair(full: &MetricReading, design: &MetricReading) -> String {
    match (
        full.availability,
        full.value,
        design.availability,
        design.value,
    ) {
        (Availability::Available, Some(f), Availability::Available, Some(d))
            if f.is_finite() && d.is_finite() && f > 0.0 && d > 0.0 =>
        {
            format!("{:.1} / {:.1} Wh", f / 1000.0, d / 1000.0)
        }
        (Availability::Available, Some(f), _, _) if f.is_finite() && f > 0.0 => {
            format!("{:.1} Wh full", f / 1000.0)
        }
        (_, _, Availability::Available, Some(d)) if d.is_finite() && d > 0.0 => {
            format!("{:.1} Wh design", d / 1000.0)
        }
        _ => unavailable_label(full.availability).to_string(),
    }
}

/// Summarizes detected SMBIOS RAM DIMMs concisely (e.g. `"2× DDR5 · 4800 MT/s"`).
pub(super) fn format_dimm_summary(modules: &[RamModuleInfo]) -> Option<String> {
    if modules.is_empty() {
        return None;
    }
    let count = modules.len();
    let mem_type = modules
        .iter()
        .find_map(|m| m.memory_type.as_deref())
        .filter(|s| !s.trim().is_empty());
    let speed = modules.iter().find_map(|m| m.speed_mhz).filter(|&s| s > 0);
    match (mem_type, speed) {
        (Some(t), Some(s)) => Some(format!("{count}× {t} · {s} MT/s")),
        (Some(t), None) => Some(format!("{count}× {t}")),
        (None, Some(s)) => Some(format!("{count} DIMMs · {s} MT/s")),
        (None, None) => Some(format!("{count} DIMM module(s)")),
    }
}

/// Masks hardware serial numbers by default unless explicitly revealed by the user.
pub(super) fn mask_serial(serial: Option<&str>, reveal: bool) -> String {
    match serial.map(str::trim).filter(|s| !s.is_empty()) {
        None => "Not reported".to_string(),
        Some(raw) if reveal => raw.to_string(),
        Some(raw) => {
            let chars: Vec<char> = raw.chars().collect();
            if chars.len() <= 4 {
                "•••• (hidden)".to_string()
            } else {
                let tail: String = chars[chars.len() - 4..].iter().collect();
                format!("••••••{tail}")
            }
        }
    }
}
