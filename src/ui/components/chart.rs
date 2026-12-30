//! GPU-accelerated GPUI telemetry history bar/sparkline chart with explicit null gaps.

use gpui::{div, prelude::*, px, Div, FontWeight, Rgba, SharedString};

use crate::models::{Availability, HistoryResolution, HistorySeries};
use crate::ui::components::formatters::format_relative_time;
use crate::ui::theme::ThemePalette;

const MAX_BARS: usize = 72;

fn resolution_label(res: HistoryResolution) -> &'static str {
    match res {
        HistoryResolution::Raw => "Raw",
        HistoryResolution::Minute => "1m avg",
        HistoryResolution::Hourly => "1h avg",
    }
}

fn format_stat_value(val: f64, unit: &str) -> String {
    let trimmed = unit.trim();
    match trimmed {
        "%" => format!("{val:.1}%"),
        "°C" | "C" => format!("{val:.1} °C"),
        "W" => format!("{val:.1} W"),
        "MHz" => {
            if val >= 1000.0 {
                format!("{:.2} GHz", val / 1000.0)
            } else {
                format!("{val:.0} MHz")
            }
        }
        "" => format!("{val:.1}"),
        other => format!("{val:.1} {other}"),
    }
}

/// Renders a crisp GPU-accelerated telemetry history plot.
///
/// - Preserves unavailable readings as explicit visual gaps (never substituted with `0`).
/// - Displays min / avg / latest summary stats in the header.
/// - Renders an optional warning threshold/limit reference line.
/// - Shows a clean empty state when no samples have been recorded yet.
pub fn history_chart(
    title: impl Into<SharedString>,
    series: &HistorySeries,
    color: Rgba,
    height_px: f32,
    limit: Option<f64>,
    theme: &ThemePalette,
) -> Div {
    let plot_h = height_px.max(72.0);
    let inner_h = (plot_h - 14.0).max(40.0);

    // Collect valid finite available readings for summary statistics.
    let mut valid_values: Vec<f64> = Vec::new();
    let mut has_gaps = false;
    for pt in &series.points {
        if pt.availability == Availability::Available {
            if let Some(v) = pt.value.filter(|v| v.is_finite()) {
                valid_values.push(v);
                continue;
            }
        }
        has_gaps = true;
    }

    let stats_row = if valid_values.is_empty() {
        div()
            .text_xs()
            .text_color(theme.text_muted)
            .child("No available readings")
    } else {
        let min_v = valid_values.iter().copied().fold(f64::INFINITY, f64::min);
        let max_v = valid_values
            .iter()
            .copied()
            .fold(f64::NEG_INFINITY, f64::max);
        let avg_v = valid_values.iter().sum::<f64>() / valid_values.len() as f64;
        let latest_v = *valid_values.last().unwrap_or(&avg_v);

        let mut row = div()
            .flex()
            .items_center()
            .gap_3()
            .text_xs()
            .child(stat_chip(
                "Latest",
                format_stat_value(latest_v, &series.unit),
                color,
                theme,
            ))
            .child(stat_chip(
                "Avg",
                format_stat_value(avg_v, &series.unit),
                theme.text_primary,
                theme,
            ))
            .child(stat_chip(
                "Min",
                format_stat_value(min_v, &series.unit),
                theme.text_secondary,
                theme,
            ))
            .child(stat_chip(
                "Max",
                format_stat_value(max_v, &series.unit),
                theme.text_secondary,
                theme,
            ));

        if let Some(lim) = limit.filter(|l| l.is_finite() && *l > 0.0) {
            row = row.child(stat_chip(
                "Limit",
                format_stat_value(lim, &series.unit),
                theme.status_warning,
                theme,
            ));
        }

        row
    };

    let header = div()
        .flex()
        .items_center()
        .justify_between()
        .flex_wrap()
        .gap_2()
        .w_full()
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .w(px(8.0))
                        .h(px(8.0))
                        .rounded_full()
                        .bg(color)
                        .flex_none(),
                )
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text_primary)
                        .child(title.into()),
                )
                .child(
                    div()
                        .px(px(6.0))
                        .py(px(1.0))
                        .rounded_sm()
                        .bg(theme.bg_surface_alt)
                        .text_xs()
                        .text_color(theme.text_muted)
                        .child(format!(
                            "{} · {} pts",
                            resolution_label(series.resolution),
                            series.points.len()
                        )),
                ),
        )
        .child(stats_row);

    // Build plot body or clean empty state.
    let plot_body = if series.points.is_empty() || valid_values.is_empty() {
        let empty_msg = if series.points.is_empty() {
            "Collecting telemetry history samples..."
        } else {
            "All samples in this time window were unavailable."
        };
        div()
            .flex()
            .items_center()
            .justify_center()
            .w_full()
            .h(px(plot_h))
            .rounded_md()
            .bg(theme.bg_surface_alt)
            .border_1()
            .border_color(theme.border)
            .child(
                div()
                    .text_xs()
                    .text_color(theme.text_muted)
                    .child(empty_msg),
            )
    } else {
        // Downsample into at most MAX_BARS buckets while preserving null/unavailable gaps.
        let buckets = downsample_points(&series.points, MAX_BARS);

        let observed_max = valid_values.iter().copied().fold(0.0_f64, f64::max);

        let y_max = if series.unit.trim() == "%" {
            100.0
        } else {
            let ceiling = observed_max.max(limit.filter(|l| l.is_finite()).unwrap_or(0.0));
            if ceiling <= 0.0 {
                1.0
            } else {
                ceiling * 1.12
            }
        };

        let bar_body_color = Rgba { a: 0.72, ..color };
        let warn_body_color = Rgba {
            a: 0.80,
            ..theme.status_warning
        };
        let grid_line_color = Rgba {
            a: 0.35,
            ..theme.border_strong
        };

        let mut bars_row = div().flex().flex_row().items_end().gap(px(2.0)).size_full();

        for bucket_val in buckets {
            match bucket_val {
                Some(v) => {
                    let ratio = (v / y_max).clamp(0.0, 1.0);
                    let bar_h = ((ratio as f32) * inner_h).max(2.0);
                    let over_limit = limit.is_some_and(|l| l.is_finite() && v >= l);
                    let cap_color = if over_limit {
                        theme.status_warning
                    } else {
                        color
                    };
                    let fill_color = if over_limit {
                        warn_body_color
                    } else {
                        bar_body_color
                    };

                    bars_row = bars_row.child(
                        div()
                            .flex_1()
                            .h(px(bar_h))
                            .flex()
                            .flex_col()
                            .rounded_t_sm()
                            .overflow_hidden()
                            .bg(fill_color)
                            .child(div().w_full().h(px(2.0)).bg(cap_color).flex_none()),
                    );
                }
                None => {
                    // Explicit null gap: faint baseline marker, never a fake 0-value bar.
                    bars_row = bars_row.child(
                        div()
                            .flex_1()
                            .h(px(2.0))
                            .rounded_full()
                            .bg(theme.status_unknown_bg),
                    );
                }
            }
        }

        let mut plot = div()
            .relative()
            .w_full()
            .h(px(plot_h))
            .px_2()
            .pt(px(8.0))
            .pb(px(6.0))
            .rounded_md()
            .bg(theme.bg_surface_alt)
            .border_1()
            .border_color(theme.border)
            .overflow_hidden()
            // Subtle 50% horizontal guide line
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(px(plot_h * 0.5))
                    .h(px(1.0))
                    .bg(grid_line_color),
            )
            // Subtle 25% horizontal guide line
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(px(plot_h * 0.25))
                    .h(px(1.0))
                    .bg(Rgba {
                        a: 0.20,
                        ..theme.border_strong
                    }),
            );

        if let Some(lim) = limit.filter(|l| l.is_finite() && *l > 0.0 && *l <= y_max) {
            let ratio_from_top = (1.0 - (lim / y_max)).clamp(0.02, 0.96) as f32;
            let limit_top = 8.0 + ratio_from_top * inner_h;
            plot = plot.child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(px(limit_top))
                    .h(px(1.0))
                    .bg(Rgba {
                        a: 0.75,
                        ..theme.status_warning
                    }),
            );
        }

        plot.child(bars_row)
    };

    // Footer time range + explicit gap legend when gaps exist.
    let start_label = series
        .points
        .first()
        .map(|p| format_relative_time(p.timestamp_ms))
        .unwrap_or_else(|| "—".to_string());
    let end_label = series
        .points
        .last()
        .map(|p| format_relative_time(p.timestamp_ms))
        .unwrap_or_else(|| "—".to_string());

    let mut footer = div()
        .flex()
        .items_center()
        .justify_between()
        .w_full()
        .text_xs()
        .text_color(theme.text_muted)
        .child(start_label);

    if has_gaps {
        footer = footer.child("Gaps = unavailable sensor samples");
    }

    footer = footer.child(end_label);

    div()
        .flex()
        .flex_col()
        .gap_2()
        .w_full()
        .p_4()
        .rounded_lg()
        .bg(theme.bg_surface)
        .border_1()
        .border_color(theme.border)
        .child(header)
        .child(plot_body)
        .child(footer)
}

fn stat_chip(label: &'static str, value: String, value_color: Rgba, theme: &ThemePalette) -> Div {
    div()
        .flex()
        .items_center()
        .gap_1()
        .child(div().text_color(theme.text_muted).child(label))
        .child(
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(value_color)
                .child(value),
        )
}

/// Downsamples a slice of `HistoryPoint`s into at most `max_buckets` averaged values.
/// Any bucket containing exclusively unavailable/`None` points becomes `None` (gap preserved).
fn downsample_points(
    points: &[crate::models::HistoryPoint],
    max_buckets: usize,
) -> Vec<Option<f64>> {
    if points.is_empty() || max_buckets == 0 {
        return Vec::new();
    }
    if points.len() <= max_buckets {
        return points
            .iter()
            .map(|p| {
                if p.availability == Availability::Available {
                    p.value.filter(|v| v.is_finite())
                } else {
                    None
                }
            })
            .collect();
    }

    let mut out = Vec::with_capacity(max_buckets);
    let total = points.len();
    for bucket_idx in 0..max_buckets {
        let start = (bucket_idx * total) / max_buckets;
        let end = (((bucket_idx + 1) * total) / max_buckets)
            .max(start + 1)
            .min(total);
        let mut sum = 0.0;
        let mut count = 0usize;
        for pt in &points[start..end] {
            if pt.availability == Availability::Available {
                if let Some(v) = pt.value.filter(|v| v.is_finite()) {
                    sum += v;
                    count += 1;
                }
            }
        }
        if count > 0 {
            out.push(Some(sum / count as f64));
        } else {
            out.push(None);
        }
    }
    out
}
