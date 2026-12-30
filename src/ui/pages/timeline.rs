//! Timeline, Hardware Inventory & Diffs, and Session Comparison page.

use chrono::Utc;
use gpui::{div, prelude::*, px, AnyElement, Context, Div, FontWeight, Window};

use crate::models::{
    ComponentType, InventoryChangeType, SessionCompareRequest, SessionSummary, Severity,
};
use crate::ui::app::HardwareScopeApp;
use crate::ui::components::{
    format_relative_time, info_banner, kv_row, section_header, severity_badge,
};
use crate::ui::pages::{action_button, card, mask_serial, pill_button, subcard};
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
                .child(
                    div()
                        .text_sm()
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

    let mut page = div().flex().flex_col().gap_5().w_full();

    page = page.child(section_header(
        "Timeline, Inventory Diffs & Session Comparison",
        "Persisted local alerts, hardware change detection, and side-by-side window metrics",
        &theme,
    ));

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
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.text_primary)
                    .child(format!(
                        "Chronological Timeline Events ({})",
                        filtered_events.len()
                    )),
            )
            .child(div().flex().flex_wrap().items_center().gap_1().children(
                SEV_FILTERS.iter().enumerate().map(|(idx, (sev, label))| {
                    let sev = *sev;
                    pill_button(
                        ("timeline-sev", idx),
                        *label,
                        severity_filter == sev,
                        &theme,
                    )
                    .on_click(cx.listener(move |app, _ev, _window, cx| {
                        app.ui.timeline_severity_filter = sev;
                        cx.notify();
                    }))
                }),
            )),
    );

    if filtered_events.is_empty() {
        timeline_card = timeline_card.child(
            subcard(&theme).child(
                div()
                    .text_xs()
                    .text_color(theme.text_muted)
                    .child("No timeline events match this severity filter yet."),
            ),
        );
    } else {
        for ev in filtered_events.iter().take(25) {
            let mut row = subcard(&theme)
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
                                        .text_sm()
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
                let mut ev_list = div().flex().flex_col().gap_1().pt_1();
                for bullet in &ev.evidence {
                    ev_list = ev_list.child(
                        div()
                            .text_xs()
                            .text_color(theme.text_muted)
                            .child(format!("• {bullet}")),
                    );
                }
                row = row.child(ev_list);
            }
            timeline_card = timeline_card.child(row);
        }
    }
    page = page.child(timeline_card);

    // 2. Hardware Inventory & Diffs (serial numbers masked by default with Reveal toggle)
    let mut inv_card = card(&theme).child(
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_3()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text_primary)
                            .child("Hardware Inventory & Diffs"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.text_secondary)
                            .child("Serial numbers are masked by default and excluded from shared exports unless enabled."),
                    ),
            )
            .child(
                action_button(
                    "timeline-toggle-serials",
                    if reveal_serials {
                        "Hide Serial Numbers"
                    } else {
                        "Reveal Serial Numbers"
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
            let mut diffs_box = div().flex().flex_col().gap_2().child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.text_primary)
                    .child(format!(
                        "Detected Hardware Changes ({})",
                        report.diffs.len()
                    )),
            );

            for diff in report.diffs.iter().take(15) {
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
                    subcard(&theme)
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .child(
                                            div()
                                                .px_2()
                                                .py(px(2.0))
                                                .rounded_sm()
                                                .bg(bg)
                                                .text_xs()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(fg)
                                                .child(tag),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(theme.text_primary)
                                                .child(format!(
                                                    "{}: {}",
                                                    component_name(diff.component),
                                                    diff.item_name
                                                )),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(theme.text_muted)
                                        .child(format_relative_time(diff.timestamp_ms)),
                                ),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.text_secondary)
                                .child(diff.summary.clone()),
                        ),
                );
            }
            inv_card = inv_card.child(diffs_box);
        } else {
            inv_card = inv_card.child(div().text_xs().text_color(theme.text_muted).child(
                "No hardware additions, removals, or spec changes detected since baseline capture.",
            ));
        }

        // Inventory table
        if !report.items.is_empty() {
            inv_card = inv_card.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .pt_2()
                    .pb_1()
                    .border_b_1()
                    .border_color(theme.border_strong)
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.text_muted)
                    .child(div().w(px(80.0)).child("Type"))
                    .child(div().flex_1().child("Device / Component"))
                    .child(div().w(px(170.0)).child("Serial Number"))
                    .child(div().w(px(180.0)).child("Key Specs"))
                    .child(div().w(px(95.0)).text_right().child("Last Seen")),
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
                                .w(px(80.0))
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
                                .w(px(170.0))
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
                                .w(px(95.0))
                                .text_right()
                                .text_color(theme.text_muted)
                                .child(format_relative_time(item.last_seen_ms)),
                        ),
                );
            }
        }
    } else {
        inv_card = inv_card.child(
            div()
                .text_xs()
                .text_color(theme.text_muted)
                .child("Hardware inventory is not yet captured."),
        );
    }
    page = page.child(inv_card);

    // 3. Session Comparison panel with presets (Last 30m vs Prior 30m, Last 1h vs Prior 1h)
    let mut cmp_card = card(&theme).child(
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_3()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text_primary)
                            .child("Session Comparison"),
                    )
                    .child(div().text_xs().text_color(theme.text_secondary).child(
                        "Side-by-side average readings, deltas, and power/workload condition notes",
                    )),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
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
                subcard(&theme).child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap_4()
                        .text_xs()
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.text_primary)
                                .child("Window Deltas (Recent − Prior):"),
                        )
                        .child(
                            div()
                                .text_color(theme.chart_cpu)
                                .child(format!("CPU: {}", format_delta(cmp.cpu_delta_pct, "%"))),
                        )
                        .child(
                            div()
                                .text_color(theme.chart_ram)
                                .child(format!("RAM: {}", format_delta(cmp.ram_delta_pct, "%"))),
                        )
                        .child(
                            div()
                                .text_color(theme.chart_gpu)
                                .child(format!("GPU: {}", format_delta(cmp.gpu_delta_pct, "%"))),
                        )
                        .child(div().text_color(theme.chart_battery).child(format!(
                            "Discharge: {}",
                            format_delta(cmp.discharge_delta_w, " W")
                        ))),
                ),
            );

        if !cmp.notes.is_empty() {
            cmp_card = cmp_card.child(info_banner(
                "Power & Workload Comparison Notes",
                cmp.notes.join(" "),
                theme.status_info,
                theme.status_info_bg,
                &theme,
            ));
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
