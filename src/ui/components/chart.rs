//! Real GPU-accelerated smooth vector telemetry charts built with `gpui::canvas` + `gpui::PathBuilder`.
//!
//! Features:
//! - Anti-aliased smooth cubic Bezier polyline stroke (`PathBuilder::stroke`)
//! - Soft low-alpha translucent area polygon underneath (`PathBuilder::fill`)
//! - Subtle hairline reference gridlines and optional dashed limit line
//! - Honest null-gap handling: breaks the curve cleanly whenever a sample is unavailable or `None`
//! - Crisp terminal indicator dot at the latest valid reading

use gpui::{
    canvas, div, fill, point, prelude::*, px, size, Bounds, Div, FontWeight, PathBuilder, Pixels,
    Point, Rgba, SharedString,
};

use crate::models::{Availability, HistoryPoint, HistoryResolution, HistorySeries};
use crate::ui::components::formatters::format_relative_time;
use crate::ui::theme::ThemePalette;

const MAX_PLOT_SAMPLES: usize = 120;

fn resolution_label(res: HistoryResolution) -> &'static str {
    match res {
        HistoryResolution::Raw => "Live",
        HistoryResolution::Minute => "1m",
        HistoryResolution::Hourly => "1h",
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

/// Renders a full-width smooth GPU-rendered vector telemetry history chart.
///
/// - Breaks lines cleanly across unavailable/missing samples (never substitutes `0`).
/// - Displays minimal header: title + resolution on left, crisp latest value + muted `avg / max` on right.
/// - Draws optional dashed threshold limit line when `limit` is provided.
pub fn history_chart(
    title: impl Into<SharedString>,
    series: &HistorySeries,
    color: Rgba,
    height_px: f32,
    limit: Option<f64>,
    theme: &ThemePalette,
) -> Div {
    let plot_h = height_px.max(68.0);
    let (valid_values, has_gaps) = extract_stats(&series.points);

    let header_stats = if valid_values.is_empty() {
        div()
            .text_xs()
            .text_color(theme.text_muted)
            .child("No readings")
    } else {
        let max_v = valid_values
            .iter()
            .copied()
            .fold(f64::NEG_INFINITY, f64::max);
        let avg_v = valid_values.iter().sum::<f64>() / valid_values.len() as f64;
        let latest_v = *valid_values.last().unwrap_or(&avg_v);

        let mut meta_parts = format!(
            "avg {} · max {}",
            format_stat_value(avg_v, &series.unit),
            format_stat_value(max_v, &series.unit)
        );
        if let Some(lim) = limit.filter(|l| l.is_finite() && *l > 0.0) {
            meta_parts.push_str(&format!(
                " · limit {}",
                format_stat_value(lim, &series.unit)
            ));
        }

        div()
            .flex()
            .items_center()
            .gap_3()
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.text_primary)
                    .child(format_stat_value(latest_v, &series.unit)),
            )
            .child(
                div()
                    .text_size(px(11.0))
                    .text_color(theme.text_muted)
                    .child(meta_parts),
            )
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
                .gap(px(7.0))
                .child(
                    div()
                        .w(px(6.0))
                        .h(px(6.0))
                        .rounded_full()
                        .bg(color)
                        .flex_none(),
                )
                .child(
                    div()
                        .text_size(px(13.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text_primary)
                        .child(title.into()),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(theme.text_muted)
                        .child(resolution_label(series.resolution)),
                ),
        )
        .child(header_stats);

    let plot_body = if series.points.is_empty() || valid_values.is_empty() {
        let empty_msg = if series.points.is_empty() {
            "Collecting telemetry samples..."
        } else {
            "No available sensor readings in this window"
        };
        div()
            .flex()
            .items_center()
            .justify_center()
            .w_full()
            .h(px(plot_h))
            .rounded_md()
            .bg(theme.bg_surface_alt)
            .child(
                div()
                    .text_xs()
                    .text_color(theme.text_muted)
                    .child(empty_msg),
            )
    } else {
        let samples = downsample_points(&series.points, MAX_PLOT_SAMPLES);
        let y_max = compute_y_max(&series.unit, &valid_values, limit);
        build_vector_canvas(samples, y_max, color, limit, plot_h, false, *theme)
    };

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
        .text_size(px(11.0))
        .text_color(theme.text_muted)
        .child(start_label);

    if has_gaps {
        footer = footer.child("Gaps indicate unavailable readings");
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

/// Sleek frameless compact GPU vector sparkline suitable for embedding inside Overview cards.
pub fn mini_sparkline(
    series: &HistorySeries,
    color: Rgba,
    height_px: f32,
    theme: &ThemePalette,
) -> Div {
    let plot_h = height_px.max(36.0);
    let (valid_values, _) = extract_stats(&series.points);

    if series.points.is_empty() || valid_values.is_empty() {
        return div()
            .flex()
            .items_center()
            .justify_center()
            .w_full()
            .h(px(plot_h))
            .rounded_md()
            .bg(theme.bg_surface_alt)
            .child(
                div()
                    .text_size(px(11.0))
                    .text_color(theme.text_muted)
                    .child("Collecting..."),
            );
    }

    let samples = downsample_points(&series.points, 64);
    let y_max = compute_y_max(&series.unit, &valid_values, None);
    build_vector_canvas(samples, y_max, color, None, plot_h, true, *theme)
}

fn build_vector_canvas(
    samples: Vec<Option<f64>>,
    y_max: f64,
    color: Rgba,
    limit: Option<f64>,
    height_px: f32,
    compact: bool,
    theme: ThemePalette,
) -> Div {
    let area_fill = Rgba {
        a: if theme.is_dark { 0.14 } else { 0.12 },
        ..color
    };
    let grid_color = Rgba {
        a: if theme.is_dark { 0.35 } else { 0.55 },
        ..theme.border
    };
    let limit_color = Rgba {
        a: 0.72,
        ..theme.status_warning
    };
    let halo_color = Rgba { a: 0.24, ..color };
    let stroke_width = if compact { px(1.75) } else { px(2.0) };

    let plot_canvas = canvas(
        |_bounds, _window, _cx| {},
        move |bounds: Bounds<Pixels>, _, window, _cx| {
            let w = bounds.size.width.as_f32();
            let h = bounds.size.height.as_f32();
            if w <= 8.0 || h <= 8.0 || samples.is_empty() {
                return;
            }

            let pad_x: f32 = if compact { 4.0 } else { 6.0 };
            let pad_top: f32 = if compact { 6.0 } else { 10.0 };
            let pad_bottom: f32 = if compact { 5.0 } else { 8.0 };

            let plot_w = (w - pad_x * 2.0).max(1.0);
            let plot_h = (h - pad_top - pad_bottom).max(1.0);
            let origin_x = bounds.origin.x.as_f32() + pad_x;
            let origin_y = bounds.origin.y.as_f32() + pad_top;
            let baseline_y = origin_y + plot_h;

            // 1. Subtle horizontal reference gridlines
            let grid_levels: &[f32] = if compact { &[0.5] } else { &[0.25, 0.5, 0.75] };
            for &frac in grid_levels {
                let gy = origin_y + plot_h * frac;
                let line_bounds = Bounds {
                    origin: point(px(origin_x), px(gy)),
                    size: size(px(plot_w), px(1.0)),
                };
                window.paint_quad(fill(line_bounds, grid_color));
            }

            // 2. Optional dashed threshold limit line
            if let Some(lim) = limit.filter(|l| l.is_finite() && *l > 0.0 && *l <= y_max) {
                let ly = origin_y + ((1.0 - (lim / y_max)) as f32).clamp(0.0, 1.0) * plot_h;
                let mut limit_builder =
                    PathBuilder::stroke(px(1.0)).dash_array(&[px(4.0), px(4.0)]);
                limit_builder.move_to(point(px(origin_x), px(ly)));
                limit_builder.line_to(point(px(origin_x + plot_w), px(ly)));
                if let Ok(path) = limit_builder.build() {
                    window.paint_path(path, limit_color);
                }
            }

            // 3. Partition into contiguous available runs (honest null gaps)
            let n = samples.len();
            let mut runs: Vec<Vec<(f32, f32)>> = Vec::new();
            let mut current_run: Vec<(f32, f32)> = Vec::new();

            for (idx, val_opt) in samples.iter().enumerate() {
                if let Some(val) = val_opt.filter(|v| v.is_finite()) {
                    let t = if n <= 1 {
                        1.0
                    } else {
                        idx as f32 / (n - 1) as f32
                    };
                    let x = origin_x + t * plot_w;
                    let norm = (val / y_max).clamp(0.0, 1.0) as f32;
                    let y = origin_y + (1.0 - norm) * plot_h;
                    current_run.push((x, y));
                } else if !current_run.is_empty() {
                    runs.push(std::mem::take(&mut current_run));
                }
            }
            if !current_run.is_empty() {
                runs.push(current_run);
            }

            // 4. Paint smooth area fill + crisp anti-aliased stroke per contiguous run
            let mut last_valid_pt: Option<(f32, f32)> = None;

            for run in &runs {
                if let Some(&last) = run.last() {
                    last_valid_pt = Some(last);
                }
                if run.len() == 1 {
                    let (px_x, px_y) = run[0];
                    paint_dot(window, px_x, px_y, 2.5, color, theme.bg_surface);
                    continue;
                }

                // Smooth translucent area polygon underneath curve
                let mut area_builder = PathBuilder::fill();
                area_builder.move_to(point(px(run[0].0), px(baseline_y)));
                area_builder.line_to(point(px(run[0].0), px(run[0].1)));
                append_smooth_segments(&mut area_builder, run, origin_y, baseline_y);
                let last = run[run.len() - 1];
                area_builder.line_to(point(px(last.0), px(baseline_y)));
                area_builder.close();
                if let Ok(path) = area_builder.build() {
                    window.paint_path(path, area_fill);
                }

                // Crisp anti-aliased polyline stroke on top
                let mut stroke_builder = PathBuilder::stroke(stroke_width);
                stroke_builder.move_to(point(px(run[0].0), px(run[0].1)));
                append_smooth_segments(&mut stroke_builder, run, origin_y, baseline_y);
                if let Ok(path) = stroke_builder.build() {
                    window.paint_path(path, color);
                }
            }

            // 5. Crisp terminal dot marker at latest valid point
            if let Some((lx, ly)) = last_valid_pt {
                let halo_r = if compact { 4.5 } else { 5.5 };
                let core_r = if compact { 2.5 } else { 3.0 };

                let mut halo = fill(
                    Bounds {
                        origin: point(px(lx - halo_r), px(ly - halo_r)),
                        size: size(px(halo_r * 2.0), px(halo_r * 2.0)),
                    },
                    halo_color,
                );
                halo.corner_radii = px(halo_r).into();
                window.paint_quad(halo);

                paint_dot(window, lx, ly, core_r, color, theme.bg_surface);
            }
        },
    )
    .size_full();

    div()
        .w_full()
        .h(px(height_px))
        .rounded_md()
        .bg(theme.bg_surface_alt)
        .overflow_hidden()
        .child(plot_canvas)
}

/// Appends smooth, overshoot-clamped cubic Bezier segments through `pts`.
fn append_smooth_segments(builder: &mut PathBuilder, pts: &[(f32, f32)], min_y: f32, max_y: f32) {
    if pts.len() < 2 {
        return;
    }
    let tension: f32 = 0.22;
    for i in 0..(pts.len() - 1) {
        let p0 = if i > 0 { pts[i - 1] } else { pts[i] };
        let p1 = pts[i];
        let p2 = pts[i + 1];
        let p3 = if i + 2 < pts.len() {
            pts[i + 2]
        } else {
            pts[i + 1]
        };

        let dx = p2.0 - p1.0;
        let c1x = p1.0 + dx * 0.35;
        let c2x = p2.0 - dx * 0.35;

        // Tangent slopes clamped to keep curve strictly monotonic/bounded inside plot
        let c1y = (p1.1 + (p2.1 - p0.1) * tension)
            .clamp(p1.1.min(p2.1), p1.1.max(p2.1))
            .clamp(min_y, max_y);
        let c2y = (p2.1 - (p3.1 - p1.1) * tension)
            .clamp(p1.1.min(p2.1), p1.1.max(p2.1))
            .clamp(min_y, max_y);

        let to: Point<Pixels> = point(px(p2.0), px(p2.1));
        let ctrl_a: Point<Pixels> = point(px(c1x), px(c1y));
        let ctrl_b: Point<Pixels> = point(px(c2x), px(c2y));
        builder.cubic_bezier_to(to, ctrl_a, ctrl_b);
    }
}

fn paint_dot(
    window: &mut gpui::Window,
    cx: f32,
    cy: f32,
    radius: f32,
    color: Rgba,
    ring_color: Rgba,
) {
    let mut dot = fill(
        Bounds {
            origin: point(px(cx - radius), px(cy - radius)),
            size: size(px(radius * 2.0), px(radius * 2.0)),
        },
        color,
    );
    dot.corner_radii = px(radius).into();
    dot.border_widths = px(1.0).into();
    dot.border_color = ring_color.into();
    window.paint_quad(dot);
}

fn extract_stats(points: &[HistoryPoint]) -> (Vec<f64>, bool) {
    let mut valid = Vec::new();
    let mut has_gaps = false;
    for pt in points {
        if pt.availability == Availability::Available {
            if let Some(v) = pt.value.filter(|v| v.is_finite()) {
                valid.push(v);
                continue;
            }
        }
        has_gaps = true;
    }
    (valid, has_gaps)
}

fn compute_y_max(unit: &str, valid_values: &[f64], limit: Option<f64>) -> f64 {
    if unit.trim() == "%" {
        return 100.0;
    }
    let observed_max = valid_values.iter().copied().fold(0.0_f64, f64::max);
    let ceiling = observed_max.max(limit.filter(|l| l.is_finite()).unwrap_or(0.0));
    if ceiling <= 0.0 {
        1.0
    } else {
        ceiling * 1.12
    }
}

/// Downsamples `HistoryPoint`s into at most `max_buckets` averaged points while preserving
/// unavailable/missing gaps as `None`.
fn downsample_points(points: &[HistoryPoint], max_buckets: usize) -> Vec<Option<f64>> {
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
