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
    div, prelude::*, px, AnyElement, Context, Div, ElementId, FontWeight, SharedString, Stateful,
    Window,
};

use crate::models::{
    ChargingState, ComponentType, HistoryQuery, HistoryResolution, HistorySeries, PowerSource,
    ViewProfile,
};
use crate::ui::app::HardwareScopeApp;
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

/// Primary bordered card surface matching the active `ThemePalette`.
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

/// Secondary inset card surface for nested stats, sub-tiles, or callouts.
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

/// Reusable interactive pill button (filter tabs, window selectors, toggles).
pub(super) fn pill_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    active: bool,
    theme: &ThemePalette,
) -> Stateful<Div> {
    let hover_bg = if active {
        theme.bg_active
    } else {
        theme.bg_hover
    };
    div()
        .id(id)
        .px_3()
        .py_1()
        .rounded_md()
        .cursor_pointer()
        .border_1()
        .border_color(if active { theme.accent } else { theme.border })
        .bg(if active {
            theme.accent_subtle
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
            theme.accent
        } else {
            theme.text_secondary
        })
        .child(label.into())
}

/// Action button styled with either primary teal accent or secondary surface styling.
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
        .py(px(6.0))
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
            theme.bg_surface_alt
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
                        .text_lg()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text_primary)
                        .child(title.to_string()),
                )
                .child(
                    div()
                        .text_sm()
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

/// Renders a 15m / 1h / 6h history window selector bound to `app.ui.history_window_mins`.
pub(super) fn history_window_selector(
    id_prefix: &'static str,
    active_mins: u32,
    theme: ThemePalette,
    cx: &mut Context<HardwareScopeApp>,
) -> Div {
    const WINDOWS: &[(u32, &str)] = &[(15, "15m"), (60, "1h"), (360, "6h")];
    div()
        .flex()
        .items_center()
        .gap_1()
        .children(WINDOWS.iter().enumerate().map(|(idx, (mins, label))| {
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

pub(super) fn profile_description(profile: ViewProfile) -> &'static str {
    match profile {
        ViewProfile::Everyday => "Balanced view of CPU, memory, storage health, GPU, and battery.",
        ViewProfile::Laptop => {
            "Prioritizes battery charge, discharge draw, and thermal efficiency."
        }
        ViewProfile::Gaming => {
            "Prioritizes GPU load, VRAM, thermals, and CPU frame-pacing headroom."
        }
        ViewProfile::Storage => {
            "Prioritizes SSD/NVMe health, temperatures, throughput, and free space."
        }
        ViewProfile::Developer => {
            "Prioritizes multi-core CPU saturation, RAM commit charge, and disk I/O."
        }
    }
}

pub(super) fn power_source_label(source: PowerSource) -> &'static str {
    match source {
        PowerSource::Ac => "AC Power",
        PowerSource::Battery => "Battery (DC)",
        PowerSource::Unknown => "Unknown",
    }
}

pub(super) fn charging_state_label(state: ChargingState) -> &'static str {
    match state {
        ChargingState::Charging => "Charging",
        ChargingState::Discharging => "Discharging",
        ChargingState::Full => "Full",
        ChargingState::Idle => "Idle / Plugged In",
        ChargingState::NotPresent => "Not Present",
        ChargingState::Unknown => "Unknown",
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
                format!("••••••{tail} (masked)")
            }
        }
    }
}
