//! Clean native-instrument telemetry card primitives (`metric_card_shell` and `surface_card`).

use gpui::{div, prelude::*, px, Div, FontWeight, Rgba, SharedString};

use crate::models::{Availability, HealthStatus};
use crate::ui::components::badges::status_badge;
use crate::ui::components::formatters::unavailable_label;
use crate::ui::theme::ThemePalette;

/// Crisp bordered card surface matching the active `ThemePalette`.
pub fn surface_card(theme: &ThemePalette) -> Div {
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

/// Calm, native hardware-instrument metric card returning a plain `Div`.
///
/// Designed for generous breathing room and zero visual clutter:
/// - Small quiet title + subtle 6px subsystem dot on top row (status micro-badge only when present)
/// - Large crisp hero numeral (`28px` bold primary ink; muted ink when unavailable)
/// - Concise secondary metric line and quiet metadata provenance (no bordered pill soup)
///
/// Pages can attach `.id(...)` + `.on_click(...)` or append child elements (progress bars,
/// mini sparklines, detail rows) cleanly.
#[allow(clippy::too_many_arguments)]
pub fn metric_card_shell(
    title: impl Into<SharedString>,
    value: impl Into<SharedString>,
    subtitle: Option<String>,
    status: Option<HealthStatus>,
    avail: Availability,
    source: Option<&str>,
    accent: Rgba,
    theme: &ThemePalette,
) -> Div {
    let is_available = avail == Availability::Available;
    let value_color = if is_available {
        theme.text_primary
    } else {
        theme.text_muted
    };

    let mut header = div()
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .w_full()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(7.0))
                .min_w(px(0.0))
                .child(
                    div()
                        .w(px(6.0))
                        .h(px(6.0))
                        .rounded_full()
                        .bg(if is_available {
                            accent
                        } else {
                            theme.text_muted
                        })
                        .flex_none(),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.text_secondary)
                        .truncate()
                        .child(title.into()),
                ),
        );

    if let Some(health) = status {
        header = header.child(status_badge(health, None, theme));
    } else if !is_available {
        header = header.child(
            div()
                .text_size(px(11.0))
                .text_color(theme.text_muted)
                .whitespace_nowrap()
                .child(unavailable_label(avail)),
        );
    }

    let mut card = div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .p_4()
        .rounded_lg()
        .bg(theme.bg_surface)
        .border_1()
        .border_color(theme.border)
        .child(header)
        .child(
            div()
                .text_size(px(28.0))
                .font_weight(FontWeight::BOLD)
                .text_color(value_color)
                .child(value.into()),
        );

    if let Some(sub) = subtitle.filter(|s| !s.trim().is_empty()) {
        card = card.child(div().text_xs().text_color(theme.text_secondary).child(sub));
    }

    if let Some(src) = source.map(str::trim).filter(|s| !s.is_empty()) {
        card = card.child(
            div()
                .pt(px(2.0))
                .text_size(px(11.0))
                .text_color(theme.text_muted)
                .child(src.to_string()),
        );
    }

    card
}
