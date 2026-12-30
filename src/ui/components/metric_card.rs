//! Reusable telemetry card primitives (`metric_card_shell` and `surface_card`).

use gpui::{div, prelude::*, px, Div, FontWeight, Rgba, SharedString};

use crate::models::{Availability, HealthStatus};
use crate::ui::components::badges::{availability_pill, status_badge};
use crate::ui::theme::ThemePalette;

/// Basic bordered card surface matching the active `ThemePalette`.
pub fn surface_card(theme: &ThemePalette) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .p_4()
        .rounded_lg()
        .bg(theme.bg_surface)
        .border_1()
        .border_color(theme.border)
}

/// Precision hardware-instrument metric card returning a plain `Div`.
///
/// Pages can attach `.id(...)` + `.on_click(...)` for drilldown navigation or append
/// child elements (progress bars, sparklines, sub-metrics) cleanly.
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
                .gap_2()
                .min_w(px(0.0))
                .child(
                    div()
                        .w(px(3.0))
                        .h(px(14.0))
                        .rounded_full()
                        .bg(if is_available {
                            accent
                        } else {
                            theme.status_unknown
                        })
                        .flex_none(),
                )
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text_secondary)
                        .truncate()
                        .child(title.into()),
                ),
        );

    if let Some(health) = status {
        header = header.child(status_badge(health, None, theme));
    } else if !is_available {
        header = header.child(availability_pill(avail, None, theme));
    }

    let mut card = div()
        .flex()
        .flex_col()
        .gap_2()
        .p_4()
        .rounded_lg()
        .bg(theme.bg_surface)
        .border_1()
        .border_color(theme.border)
        .child(header)
        .child(
            div()
                .text_2xl()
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
                .flex()
                .items_center()
                .justify_between()
                .pt_1()
                .child(availability_pill(avail, Some(src), theme)),
        );
    }

    card
}
