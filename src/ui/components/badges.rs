//! Quiet, native-instrument UI primitives: micro status badges, progress bars, headers, callouts, and KV rows.

use gpui::{div, prelude::*, px, relative, Div, FontWeight, Rgba, SharedString};

use crate::models::{Availability, HealthStatus, Severity};
use crate::ui::components::formatters::unavailable_label;
use crate::ui::theme::ThemePalette;

/// Subtle translucent border derived from a semantic foreground color.
fn subtle_border(fg: Rgba) -> Rgba {
    Rgba {
        a: (fg.a * 0.22).min(0.24),
        ..fg
    }
}

/// Strictly 4-state health status micro-indicator (`Normal | Attention | Warning | Unknown`).
///
/// Always pairs a crisp 6px colored dot with an explicit text label on a quiet tinted pill.
pub fn status_badge(status: HealthStatus, label: Option<&str>, theme: &ThemePalette) -> Div {
    let (fg, bg) = theme.health_colors(status);
    let text: SharedString = match label {
        Some(custom) if !custom.is_empty() => custom.to_string().into(),
        _ => match status {
            HealthStatus::Normal => "Normal".into(),
            HealthStatus::Attention => "Attention".into(),
            HealthStatus::Warning => "Warning".into(),
            HealthStatus::Unknown => "Unknown".into(),
        },
    };

    div()
        .flex()
        .items_center()
        .gap(px(5.0))
        .px(px(7.0))
        .py(px(2.0))
        .rounded_full()
        .bg(bg)
        .border_1()
        .border_color(subtle_border(fg))
        .whitespace_nowrap()
        .child(
            div()
                .w(px(6.0))
                .h(px(6.0))
                .rounded_full()
                .bg(fg)
                .flex_none(),
        )
        .child(
            div()
                .text_size(px(11.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(fg)
                .child(text),
        )
}

/// Quiet severity indicator (`Info | Attention | Warning | Critical`) pairing dot + label.
pub fn severity_badge(severity: Severity, theme: &ThemePalette) -> Div {
    let (fg, bg) = theme.severity_colors(severity);
    let text = match severity {
        Severity::Info => "Info",
        Severity::Attention => "Attention",
        Severity::Warning => "Warning",
        Severity::Critical => "Critical",
    };

    div()
        .flex()
        .items_center()
        .gap(px(5.0))
        .px(px(7.0))
        .py(px(2.0))
        .rounded_full()
        .bg(bg)
        .border_1()
        .border_color(subtle_border(fg))
        .whitespace_nowrap()
        .child(
            div()
                .w(px(5.0))
                .h(px(5.0))
                .rounded_full()
                .bg(fg)
                .flex_none(),
        )
        .child(
            div()
                .text_size(px(11.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(fg)
                .child(text),
        )
}

/// Quiet provenance and availability metadata indicator.
///
/// Intentionally understated (plain muted metadata text + tiny 5px dot rather than loud bordered boxes)
/// so dense telemetry cards stay calm and scannable.
pub fn availability_pill(avail: Availability, source: Option<&str>, theme: &ThemePalette) -> Div {
    let src_clean = source.map(str::trim).filter(|s| !s.is_empty());

    match avail {
        Availability::Available => {
            let label: SharedString = match src_clean {
                Some(src) => src.to_string().into(),
                None => "Live".into(),
            };
            div()
                .flex()
                .items_center()
                .gap(px(5.0))
                .whitespace_nowrap()
                .child(
                    div()
                        .w(px(5.0))
                        .h(px(5.0))
                        .rounded_full()
                        .bg(theme.status_normal)
                        .flex_none(),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(theme.text_muted)
                        .child(label),
                )
        }
        Availability::Unavailable | Availability::Unsupported => {
            let state_text = unavailable_label(avail);
            let label: SharedString = match src_clean {
                Some(src) => format!("{state_text} · {src}").into(),
                None => state_text.into(),
            };
            div()
                .flex()
                .items_center()
                .gap(px(5.0))
                .whitespace_nowrap()
                .child(
                    div()
                        .w(px(5.0))
                        .h(px(5.0))
                        .rounded_full()
                        .bg(theme.text_muted)
                        .flex_none(),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(theme.text_muted)
                        .child(label),
                )
        }
        Availability::PermissionRequired | Availability::Error => {
            let (fg, bg) = theme.availability_colors(avail);
            let state_text = unavailable_label(avail);
            let label: SharedString = match src_clean {
                Some(src) => format!("{state_text} · {src}").into(),
                None => state_text.into(),
            };
            div()
                .flex()
                .items_center()
                .gap(px(5.0))
                .px(px(6.0))
                .py(px(1.0))
                .rounded_sm()
                .bg(bg)
                .whitespace_nowrap()
                .child(
                    div()
                        .w(px(5.0))
                        .h(px(5.0))
                        .rounded_full()
                        .bg(fg)
                        .flex_none(),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(fg)
                        .child(label),
                )
        }
    }
}

/// Sleek thin horizontal progress bar with clamped `0..=100` smooth fill.
pub fn progress_bar(pct: f64, color: Rgba, height_px: f32, theme: &ThemePalette) -> Div {
    let clamped = if pct.is_finite() {
        pct.clamp(0.0, 100.0)
    } else {
        0.0
    };
    let height = height_px.clamp(3.0, 12.0);

    let mut track = div()
        .w_full()
        .h(px(height))
        .rounded_full()
        .bg(theme.bg_surface_alt)
        .overflow_hidden();

    if clamped > 0.0 {
        track = track.child(
            div()
                .h_full()
                .w(relative((clamped / 100.0) as f32))
                .rounded_full()
                .bg(color),
        );
    }

    track
}

/// Clean typographic section header block.
pub fn section_header(
    title: impl Into<SharedString>,
    subtitle: impl Into<SharedString>,
    theme: &ThemePalette,
) -> Div {
    let title_str: SharedString = title.into();
    let subtitle_str: SharedString = subtitle.into();

    let mut container = div().flex().flex_col().gap(px(2.0)).child(
        div()
            .text_size(px(14.0))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(theme.text_primary)
            .child(title_str),
    );

    if !subtitle_str.is_empty() {
        container = container.child(
            div()
                .text_xs()
                .text_color(theme.text_muted)
                .child(subtitle_str),
        );
    }

    container
}

/// Subtle left-accented callout strip (compact, non-intrusive, native feel).
pub fn info_banner(
    title: impl Into<SharedString>,
    body: impl Into<SharedString>,
    accent: Rgba,
    bg: Rgba,
    theme: &ThemePalette,
) -> Div {
    let title_str: SharedString = title.into();
    let body_str: SharedString = body.into();

    div()
        .flex()
        .items_start()
        .gap_3()
        .w_full()
        .px_3()
        .py(px(9.0))
        .rounded_md()
        .bg(bg)
        .border_1()
        .border_color(subtle_border(accent))
        .child(
            div()
                .w(px(3.0))
                .min_h(px(22.0))
                .rounded_full()
                .bg(accent)
                .flex_none(),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .flex_1()
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text_primary)
                        .child(title_str),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.text_secondary)
                        .child(body_str),
                ),
        )
}

/// Compact inline label/value readout helper for dense horizontal telemetry strips.
pub fn stat_pill_inline(
    label: impl Into<SharedString>,
    value: impl Into<SharedString>,
    value_color: Rgba,
    theme: &ThemePalette,
) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(5.0))
        .whitespace_nowrap()
        .child(
            div()
                .text_size(px(11.0))
                .text_color(theme.text_muted)
                .child(label.into()),
        )
        .child(
            div()
                .text_size(px(12.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(value_color)
                .child(value.into()),
        )
}

/// Crisp two-column key-value row with hairline divider.
pub fn kv_row(
    label: impl Into<SharedString>,
    value: impl Into<SharedString>,
    theme: &ThemePalette,
) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_4()
        .w_full()
        .py(px(7.0))
        .border_b_1()
        .border_color(theme.border)
        .child(
            div()
                .text_xs()
                .text_color(theme.text_secondary)
                .child(label.into()),
        )
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.text_primary)
                .child(value.into()),
        )
}
