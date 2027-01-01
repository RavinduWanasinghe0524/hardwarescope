//! Timeline Events, Hardware Inventory & Diffs, and Session Comparison page.

use chrono::Utc;
use gpui::{div, prelude::*, px, AnyElement, Context, Div, FontWeight, Window};

use crate::models::{
    ComponentType, InventoryChangeType, SessionCompareRequest, SessionSummary, Severity,
};
use crate::ui::app::HardwareScopeApp;
use crate::ui::components::{format_relative_time, kv_row, severity_badge};
use crate::ui::pages::{
    action_button, card, mask_serial, micro_heading, pill_button, quiet_footnote, segmented_track,
    subcard,
};
use crate::ui::theme::ThemePalette;

fn component_name(c: ComponentType) -> &'static str {
    match c {
        ComponentType::Cpu => "CPU",
        ComponentType::Gpu => "GPU",
        ComponentType::Ram => "RAM",
        ComponentType::Storage => "Storage",
        ComponentType::Battery => "Battery",
        ComponentType::Sensor => "Sensor",
        ComponentType::Power => "Power",
        ComponentType::System => "System",
    }
}

fn format_opt_pct(val: Option<f64>) -> String {
    val.map(|v| format!("{v:.1}%"))
        .unwrap_or_else(|| "Unavailable".to_string())
}

fn format_opt_temp(val: Option<f64>) -> String {
    val.map(|v| format!("{v:.1} °C"))
        .unwrap_or_else(|| "Unavailable".to_string())
}

fn format_opt_w(val: Option<f64>) -> String {
    val.map(|v| format!("{v:.1} W"))
        .unwrap_or_else(|| "Unavailable".to_string())
}

fn format_opt_wh(val: Option<f64>) -> String {
    val.map(|v| format!("{v:.2} Wh"))
        .unwrap_or_else(|| "Unavailable".to_string())
}

fn format_delta(val: Option<f64>, unit: &str) -> String {
    val.map(|v| format!("{v:+.1}{unit}"))
        .unwrap_or_else(|| "—".to_string())
}

fn render_session_column(summary: &SessionSummary, theme: &ThemePalette) -> Div {
    subcard(theme)
        .flex_1()
        .min_w(px(280.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .pb_1()
                .border_b_1()
                .border_color(theme.border)
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text_primary)
                        .child(summary.label.clone()),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.text_muted)
                        .child(format!("{} samples", summary.sample_count)),
                ),
        )
        .child(kv_row(
            "Power Source",
            summary.power_source_summary.clone(),
            theme,
        ))
        .child(kv_row(
            "Avg / Max CPU",
            format!(
                "{} / {}",
                format_opt_pct(summary.avg_cpu_pct),
                format_opt_pct(summary.max_cpu_pct)
            ),
            theme,
        ))
        .child(kv_row(
            "Avg / Max RAM",
            format!(
                "{} / {}",
                format_opt_pct(summary.avg_ram_pct),
                format_opt_pct(summary.max_ram_pct)
            ),
            theme,
        ))
        .child(kv_row(
            "Avg GPU Load",
            format_opt_pct(summary.avg_gpu_pct),
            theme,
        ))
        .child(kv_row(
            "Peak GPU Temp",
            format_opt_temp(summary.max_gpu_temp_c),
            theme,
        ))
        .child(kv_row(
            "Avg Discharge",
            format_opt_w(summary.avg_discharge_w),
            theme,
        ))
        .child(kv_row(
            "Estimated Energy",
            format_opt_wh(summary.estimated_energy_wh),
            theme,
        ))
}

pub fn render(
    app: &mut HardwareScopeApp,
    _window: &mut Window,
    cx: &mut Context<HardwareScopeApp>,
) -> AnyElement {
    let theme = app.theme;
    let severity_filter = app.ui.timeline_severity_filter;
    let reveal_serials = app.ui.reveal_serials;
    let compare_mins = if app.ui.history_window_mins <= 30 {
        30u32
    } else {
        60u32
    };

    let events = app
        .backend
        .timeline_events(None, Some(100))
        .unwrap_or_default();
    let inventory = app.backend.inventory_and_diffs().ok();

    let now_ms = Utc::now().timestamp_millis();
    let span_ms = (compare_mins as i64) * 60_000;
    let (label_prior, label_recent) = if compare_mins == 30 {
        ("Prior 30m", "Last 30m")
    } else {
        ("Prior 1h", "Last 1h")
    };
    let compare_req = SessionCompareRequest {
        label_a: label_prior.to_string(),
        start_a_ms: now_ms - span_ms * 2,
        end_a_ms: now_ms - span_ms,
        label_b: label_recent.to_string(),
        start_b_ms: now_ms - span_ms,
        end_b_ms: now_ms,
    };
    let comparison = app.backend.compare_sessions(&compare_req).ok();

    let mut page = div().flex().flex_col().gap_4().w_full();

    // 1. Chronological Timeline Events
    const SEV_FILTERS: &[(Option<Severity>, &str)] = &[
        (None, "All"),
        (Some(Severity::Info), "Info"),
        (Some(Severity::Attention), "Attention"),
        (Some(Severity::Warning), "Warning"),
    ];

    let filtered_events: Vec<_> = events
        .iter()
        .filter(|ev| match severity_filter {
            None => true,
            Some(Severity::Warning) => {
                matches!(ev.severity, Severity::Warning | Severity::Critical)
            }
            Some(target) => ev.severity == target,
        })
        .collect();

    let mut timeline_card = card(&theme).child(
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_3()
            .child(micro_heading(
                format!("TIMELINE EVENTS ({})", filtered_events.len()),
                &theme,
            ))
            .child(
                segmented_track(&theme).children(SEV_FILTERS.iter().enumerate().map(
                    |(idx, (sev, label))| {
                        let sev = *sev;
                        pill_button(
                            ("timeline-sev", idx),
                            *label,
                            severity_filter == sev,
                            &theme,
                        )
                        .on_click(cx.listener(
                            move |app, _ev, _window, cx| {
                                app.ui.timeline_severity_filter = sev;
                                cx.notify();
                            },
                        ))
                    },
                )),
            ),
    );

    if filtered_events.is_empty() {
        timeline_card = timeline_card.child(
            div()
                .py_2()
                .text_xs()
                .text_color(theme.text_muted)
                .child("No persisted timeline events match this filter yet."),
        );
    } else {
        for ev in filtered_events.iter().take(25) {
            let mut row = div()
                .flex()
                .flex_col()
                .gap_1()
                .py_2()
                .border_t_1()
                .border_color(theme.border)
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(severity_badge(ev.severity, &theme))
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(theme.text_primary)
                                        .child(ev.title.clone()),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .text_xs()
                                .text_color(theme.text_muted)
                                .child(ev.event_type.clone())
                                .child("·")
                                .child(format_relative_time(ev.timestamp_ms)),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.text_secondary)
                        .child(ev.details.clone()),
                );

            if !ev.evidence.is_empty() {
                let mut ev_list = div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .pl_3()
                    .border_l_2()
                    .border_color(theme.border_strong);
                for bullet in &ev.evidence {
                    ev_list = ev_list.child(
                        div()
                            .text_xs()
                            .text_color(theme.text_muted)
                            .child(bullet.clone()),
                    );
                }
                row = row.child(ev_list);
            }
            timeline_card = timeline_card.child(row);
        }
    }
    page = page.child(timeline_card);

    // 2. Hardware Inventory & Diffs (serials masked by default)
    let mut inv_card = card(&theme).child(
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_3()
            .child(micro_heading("HARDWARE INVENTORY & DIFFS", &theme))
            .child(
                action_button(
                    "timeline-toggle-serials",
                    if reveal_serials {
                        "Hide Serials"
                    } else {
                        "Reveal Serials"
                    },
                    false,
                    &theme,
                )
                .on_click(cx.listener(|app, _ev, _window, cx| {
                    app.ui.reveal_serials = !app.ui.reveal_serials;
                    cx.notify();
                })),
            ),
    );

    if let Some(report) = inventory {
        if !report.diffs.is_empty() {
            let mut diffs_box = div().flex().flex_col().gap_1().child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme.text_secondary)
                    .child(format!("Detected changes ({})", report.diffs.len())),
            );
            for diff in report.diffs.iter().take(12) {
                let (tag, fg, bg) = match diff.change_type {
                    InventoryChangeType::Added => {
                        ("Added", theme.status_normal, theme.status_normal_bg)
                    }
                    InventoryChangeType::Removed => {
                        ("Removed", theme.status_warning, theme.status_warning_bg)
                    }
                    InventoryChangeType::Changed => {
                        ("Changed", theme.status_attention, theme.status_attention_bg)
                    }
                };
                diffs_box = diffs_box.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .py_1()
                        .border_t_1()
                        .border_color(theme.border)
                        .text_xs()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .px_2()
                                        .py(px(1.0))
                                        .rounded_sm()
                                        .bg(bg)
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(fg)
                                        .child(tag),
                                )
                                .child(
                                    div()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(theme.text_primary)
                                        .child(format!(
                                            "{}: {}",
                                            component_name(diff.component),
                                            diff.item_name
                                        )),
                                )
                                .child(
                                    div()
                                        .text_color(theme.text_secondary)
                                        .child(diff.summary.clone()),
                                ),
                        )
                        .child(
                            div()
                                .text_color(theme.text_muted)
                                .child(format_relative_time(diff.timestamp_ms)),
                        ),
                );
            }
            inv_card = inv_card.child(diffs_box);
        }

        if !report.items.is_empty() {
            inv_card = inv_card.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .pt_2()
                    .pb_1()
                    .border_b_1()
                    .border_color(theme.border)
                    .text_xs()
                    .text_color(theme.text_muted)
                    .child(div().w(px(76.0)).child("Type"))
                    .child(div().flex_1().child("Component"))
                    .child(div().w(px(160.0)).child("Serial"))
                    .child(div().w(px(180.0)).child("Specs"))
                    .child(div().w(px(90.0)).text_right().child("Seen")),
            );

            for item in &report.items {
                let spec_summary = item
                    .specs
                    .iter()
                    .take(2)
                    .map(|(k, v)| format!("{k}: {v}"))
                    .collect::<Vec<_>>()
                    .join(" · ");
                inv_card = inv_card.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .py_1()
                        .border_b_1()
                        .border_color(theme.border)
                        .text_xs()
                        .child(
                            div()
                                .w(px(76.0))
                                .text_color(theme.text_secondary)
                                .child(component_name(item.component)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme.text_primary)
                                .truncate()
                                .child(item.name.clone()),
                        )
                        .child(
                            div()
                                .w(px(160.0))
                                .text_color(if reveal_serials && item.serial_number.is_some() {
                                    theme.text_primary
                                } else {
                                    theme.text_muted
                                })
                                .truncate()
                                .child(mask_serial(item.serial_number.as_deref(), reveal_serials)),
                        )
                        .child(
                            div()
                                .w(px(180.0))
                                .text_color(theme.text_secondary)
                                .truncate()
                                .child(if spec_summary.is_empty() {
                                    "—".to_string()
                                } else {
                                    spec_summary
                                }),
                        )
                        .child(
                            div()
                                .w(px(90.0))
                                .text_right()
                                .text_color(theme.text_muted)
                                .child(format_relative_time(item.last_seen_ms)),
                        ),
                );
            }
        }
        inv_card = inv_card.child(quiet_footnote(
            "Serial numbers remain masked on screen by default and are redacted from shared exports unless opted in.",
            &theme,
        ));
    } else {
        inv_card = inv_card.child(
            div()
                .text_xs()
                .text_color(theme.text_muted)
                .child("Hardware inventory is not yet captured."),
        );
    }
    page = page.child(inv_card);

    // 3. Session Comparison panel
    let mut cmp_card = card(&theme).child(
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_3()
            .child(micro_heading("SESSION COMPARISON", &theme))
            .child(
                segmented_track(&theme)
                    .child(
                        pill_button(
                            "cmp-preset-30m",
                            "Last 30m vs Prior 30m",
                            compare_mins == 30,
                            &theme,
                        )
                        .on_click(cx.listener(|app, _ev, _window, cx| {
                            app.ui.history_window_mins = 30;
                            cx.notify();
                        })),
                    )
                    .child(
                        pill_button(
                            "cmp-preset-60m",
                            "Last 1h vs Prior 1h",
                            compare_mins == 60,
                            &theme,
                        )
                        .on_click(cx.listener(|app, _ev, _window, cx| {
                            app.ui.history_window_mins = 60;
                            cx.notify();
                        })),
                    ),
            ),
    );

    if let Some(cmp) = comparison {
        cmp_card = cmp_card
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_3()
                    .w_full()
                    .child(render_session_column(&cmp.session_a, &theme))
                    .child(render_session_column(&cmp.session_b, &theme)),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_4()
                    .px_3()
                    .py_2()
                    .rounded_md()
                    .bg(theme.bg_surface_alt)
                    .border_1()
                    .border_color(theme.border)
                    .text_xs()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text_primary)
                            .child("Deltas (Recent − Prior)"),
                    )
                    .child(
                        div()
                            .text_color(theme.chart_cpu)
                            .child(format!("CPU {}", format_delta(cmp.cpu_delta_pct, "%"))),
                    )
                    .child(
                        div()
                            .text_color(theme.chart_ram)
                            .child(format!("RAM {}", format_delta(cmp.ram_delta_pct, "%"))),
                    )
                    .child(
                        div()
                            .text_color(theme.chart_gpu)
                            .child(format!("GPU {}", format_delta(cmp.gpu_delta_pct, "%"))),
                    )
                    .child(div().text_color(theme.chart_battery).child(format!(
                        "Draw {}",
                        format_delta(cmp.discharge_delta_w, " W")
                    ))),
            );

        if !cmp.notes.is_empty() {
            cmp_card = cmp_card.child(quiet_footnote(cmp.notes.join(" "), &theme));
        }
    } else {
        cmp_card = cmp_card.child(
            div()
                .text_xs()
                .text_color(theme.text_muted)
                .child("Session comparison requires persisted SQLite telemetry samples."),
        );
    }

    page = page.child(cmp_card);
    page.into_any_element()
}
