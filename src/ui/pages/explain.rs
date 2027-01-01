//! Explain My PC page: calm deterministic report with segmented 15m/1h/6h/24h selector,
//! clearly separated Workload Insights vs Hardware Health Insights, structured evidence,
//! and Export Redacted Report action.

use gpui::{div, prelude::*, px, AnyElement, Context, Div, FontWeight, Window};

use crate::models::{HealthStatus, InsightCategory, InsightItem};
use crate::ui::app::HardwareScopeApp;
use crate::ui::components::{format_relative_time, severity_badge, status_badge};
use crate::ui::pages::{
    action_button, card, micro_heading, pill_button, quiet_footnote, segmented_track,
};
use crate::ui::theme::ThemePalette;

fn render_insight_section(
    heading: &str,
    empty_msg: &str,
    items: &[&InsightItem],
    theme: &ThemePalette,
) -> Div {
    let mut section = card(theme).child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .child(micro_heading(format!("{heading} ({})", items.len()), theme)),
    );

    if items.is_empty() {
        section = section.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .py_1()
                .child(status_badge(HealthStatus::Normal, Some("Clear"), theme))
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.text_secondary)
                        .child(empty_msg.to_string()),
                ),
        );
    } else {
        for item in items {
            let mut item_row = div()
                .flex()
                .flex_col()
                .gap_2()
                .py_3()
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
                                .child(severity_badge(item.severity, theme))
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(theme.text_primary)
                                        .child(item.title.clone()),
                                ),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.text_muted)
                                .child(item.time_range.clone()),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.text_secondary)
                        .child(item.explanation.clone()),
                );

            if !item.evidence.is_empty() {
                let mut evidence_list = div()
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .pl_3()
                    .border_l_2()
                    .border_color(theme.border_strong);
                for bullet in &item.evidence {
                    evidence_list = evidence_list.child(
                        div()
                            .text_xs()
                            .text_color(theme.text_primary)
                            .child(bullet.clone()),
                    );
                }
                item_row = item_row.child(evidence_list);
            }

            section = section.child(item_row);
        }
    }

    section
}

pub fn render(
    app: &mut HardwareScopeApp,
    _window: &mut Window,
    cx: &mut Context<HardwareScopeApp>,
) -> AnyElement {
    let theme = app.theme;
    let window_mins = app.ui.explain_window_mins;
    let report = app.backend.explain_report(window_mins);

    let workload_insights: Vec<&InsightItem> = report
        .insights
        .iter()
        .filter(|i| i.category == InsightCategory::Workload)
        .collect();
    let health_insights: Vec<&InsightItem> = report
        .insights
        .iter()
        .filter(|i| i.category == InsightCategory::HardwareHealth)
        .collect();

    const WINDOWS: &[(u32, &str)] = &[(15, "15m"), (60, "1h"), (360, "6h"), (1440, "24h")];

    let mut page = div().flex().flex_col().gap_4().w_full();

    // Summary & window controls card
    let mut summary_card =
        card(&theme)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(micro_heading(
                                format!("REPORT SUMMARY · LAST {} MIN", report.window_minutes),
                                &theme,
                            ))
                            .child(div().text_xs().text_color(theme.text_muted).child(format!(
                                "· updated {}",
                                format_relative_time(report.generated_at_ms)
                            ))),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap_2()
                            .child(segmented_track(&theme).children(
                                WINDOWS.iter().enumerate().map(|(idx, (mins, label))| {
                                    let mins = *mins;
                                    pill_button(
                                        ("explain-win", idx),
                                        *label,
                                        window_mins == mins,
                                        &theme,
                                    )
                                    .on_click(cx.listener(
                                        move |app, _ev, _window, cx| {
                                            app.ui.explain_window_mins = mins;
                                            cx.notify();
                                        },
                                    ))
                                }),
                            ))
                            .child(
                                action_button(
                                    "explain-export-btn",
                                    "Export Redacted Report",
                                    true,
                                    &theme,
                                )
                                .on_click(cx.listener(
                                    |app, _ev, _window, cx| {
                                        app.open_export_modal(cx);
                                    },
                                )),
                            ),
                    ),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(theme.text_primary)
                    .child(report.summary.clone()),
            );

    if !report.notes.is_empty() {
        let mut notes_box = div().flex().flex_col().gap(px(2.0)).pt_1();
        for note in &report.notes {
            notes_box = notes_box.child(
                div()
                    .text_xs()
                    .text_color(theme.text_muted)
                    .child(note.clone()),
            );
        }
        summary_card = summary_card.child(notes_box);
    }
    page = page.child(summary_card);

    // Clearly separated Workload Insights vs Hardware Health Insights
    page = page.child(render_insight_section(
        "WORKLOAD INSIGHTS",
        "No sustained CPU, RAM, thermal, or battery discharge workload anomalies in this window.",
        &workload_insights,
        &theme,
    ));

    page = page.child(render_insight_section(
        "HARDWARE HEALTH INSIGHTS",
        "No drive SMART/NVMe warnings, low volume space alerts, or battery capacity health issues in this window.",
        &health_insights,
        &theme,
    ));

    page = page.child(quiet_footnote(
        "Deterministic local rules engine backed strictly by SQLite telemetry — zero cloud LLMs, zero network traffic, and zero fabricated root causes.",
        &theme,
    ));

    page.into_any_element()
}
