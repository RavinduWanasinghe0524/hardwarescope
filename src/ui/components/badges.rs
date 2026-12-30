//! Reusable status badges, availability pills, progress bars, headers, banners, and KV rows.

use gpui::{div, prelude::*, px, relative, Div, FontWeight, Rgba, SharedString};

use crate::models::{Availability, HealthStatus, Severity};
use crate::ui::components::formatters::unavailable_label;
use crate::ui::theme::ThemePalette;

/// Subtle translucent border derived from a semantic foreground accent color.
fn pill_border(fg: Rgba) -> Rgba {
    Rgba {
        a: (fg.a * 0.35).min(0.4),
        ..fg
    }
}

/// Strictly 4-state health status badge (`Normal | Attention | Warning | Unknown`).
///
/// ALWAYS pairs a colored circular dot with an explicit text label for accessibility.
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
        .gap(px(6.0))
        .px_2()
        .py(px(2.0))
        .rounded_full()
        .bg(bg)
        .border_1()
        .border_color(pill_border(fg))
        .whitespace_nowrap()
        .child(
            div()
                .w(px(7.0))
                .h(px(7.0))
                .rounded_full()
                .bg(fg)
                .flex_none(),
        )
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(fg)
                .child(text),
        )
}

/// Severity badge (`Info | Attention | Warning | Critical`) pairing dot + text label.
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
        .gap(px(6.0))
        .px_2()
        .py(px(2.0))
        .rounded_full()
        .bg(bg)
        .border_1()
        .border_color(pill_border(fg))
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
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(fg)
                .child(text),
        )
}

/// Availability and provenance pill (`Live · NVML`, `Unsupported`, `Admin required`, `Error`).
pub fn availability_pill(avail: Availability, source: Option<&str>, theme: &ThemePalette) -> Div {
    let (fg, bg) = theme.availability_colors(avail);
    let state_text = match avail {
        Availability::Available => "Live",
        other => unavailable_label(other),
    };
    let text: SharedString = match source.map(str::trim).filter(|s| !s.is_empty()) {
        Some(src) => format!("{state_text} · {src}").into(),
        None => state_text.into(),
    };

    div()
        .flex()
        .items_center()
        .gap(px(5.0))
        .px_2()
        .py(px(2.0))
        .rounded_sm()
        .bg(bg)
        .border_1()
        .border_color(pill_border(fg))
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
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(fg)
                .child(text),
        )
}

/// Precision horizontal progress bar with clamped `0..=100` fill.
pub fn progress_bar(pct: f64, color: Rgba, height_px: f32, theme: &ThemePalette) -> Div {
    let clamped = if pct.is_finite() {
        pct.clamp(0.0, 100.0)
    } else {
        0.0
    };
    let height = height_px.max(3.0);

    let mut track = div()
        .w_full()
        .h(px(height))
        .rounded_full()
        .bg(theme.bg_surface_alt)
        .border_1()
        .border_color(theme.border)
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

/// Section title + subtitle header block used to structure dashboard pages.
pub fn section_header(
    title: impl Into<SharedString>,
    subtitle: impl Into<SharedString>,
    theme: &ThemePalette,
) -> Div {
    let title_str: SharedString = title.into();
    let subtitle_str: SharedString = subtitle.into();

    let mut container = div().flex().flex_col().gap(px(2.0)).child(
        div()
            .text_base()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(theme.text_primary)
            .child(title_str),
    );

    if !subtitle_str.is_empty() {
        container = container.child(
            div()
                .text_xs()
                .text_color(theme.text_secondary)
                .child(subtitle_str),
        );
    }

    container
}

/// Accent-bordered informational or disclaimer banner.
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
        .p_3()
        .rounded_lg()
        .bg(bg)
        .border_1()
        .border_color(pill_border(accent))
        .child(
            div()
                .w(px(3.0))
                .min_h(px(28.0))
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
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(accent)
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

/// Two-column key-value telemetry detail row with bottom hairline divider.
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
        .py(px(6.0))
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
