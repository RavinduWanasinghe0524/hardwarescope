//! Explain My PC page: local deterministic insights report with 15m/1h/6h/24h window selector,
//! clearly separated Workload Insights vs Hardware Health Insights, structured evidence,
//! and Export Redacted Report action.

use gpui::{div, prelude::*, AnyElement, Context, Div, FontWeight, Window};

use crate::models::{InsightCategory, InsightItem};
use crate::ui::app::HardwareScopeApp;
use crate::ui::components::{format_relative_time, info_banner, section_header, severity_badge};
use crate::ui::pages::{action_button, card, pill_button, subcard};
use crate::ui::theme::ThemePalette;

fn render_insight_section(
    title: &str,
    subtitle: &str,
    empty_msg: &str,
    items: &[&InsightItem],
    theme: &ThemePalette,
) -> Div {
    let mut section = card(theme).child(
        div().flex().items_center().justify_between().gap_2().child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .text_base()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text_primary)
                        .child(format!("{title} ({})", items.len())),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.text_secondary)
                        .child(subtitle.to_string()),
                ),
        ),
    );

    if items.is_empty() {
        section = section.child(
            subcard(theme).child(
                div()
                    .text_xs()
                    .text_color(theme.text_muted)
                    .child(empty_msg.to_string()),
            ),
        );
    } else {
        for item in items {
            let mut item_card = subcard(theme)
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
                                .px_2()
                                .py_1()
                                .rounded_sm()
                                .bg(theme.bg_surface)
                                .border_1()
                                .border_color(theme.border)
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
                    .gap_1()
                    .pt_2()
                    .border_t_1()
                    .border_color(theme.border)
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text_muted)
                            .child("Observed Evidence"),
                    );
                for bullet in &item.evidence {
                    evidence_list = evidence_list.child(
                        div()
                            .text_xs()
                            .text_color(theme.text_primary)
                            .child(format!("• {bullet}")),
                    );
                }
                item_card = item_card.child(evidence_list);
            }

            section = section.child(item_card);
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

    let mut page = div().flex().flex_col().gap_5().w_full();

    // Header + window selector + Export Redacted Report button
    page = page.child(
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_3()
            .child(section_header(
                "Explain My PC",
                "Local deterministic rules engine backed strictly by observed telemetry evidence",
                &theme,
            ))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .children(WINDOWS.iter().enumerate().map(|(idx, (mins, label))| {
                        let mins = *mins;
                        pill_button(("explain-win", idx), *label, window_mins == mins, &theme)
                            .on_click(cx.listener(move |app, _ev, _window, cx| {
                                app.ui.explain_window_mins = mins;
                                cx.notify();
                            }))
                    }))
                    .child(
                        action_button("explain-export-btn", "Export Redacted Report", true, &theme)
                            .on_click(cx.listener(|app, _ev, _window, cx| {
                                app.open_export_modal(cx);
                            })),
                    ),
            ),
    );

    // Report summary banner
    let mut summary_card = card(&theme)
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text_primary)
                        .child(format!(
                            "Summary (Last {} min · {} workload, {} hardware health)",
                            report.window_minutes,
                            workload_insights.len(),
                            health_insights.len()
                        )),
                )
                .child(div().text_xs().text_color(theme.text_muted).child(format!(
                    "Generated {}",
                    format_relative_time(report.generated_at_ms)
                ))),
        )
        .child(
            div()
                .text_sm()
                .text_color(theme.text_primary)
                .child(report.summary.clone()),
        );

    if !report.notes.is_empty() {
        let mut notes_box = div()
            .flex()
            .flex_col()
            .gap_1()
            .pt_2()
            .border_t_1()
            .border_color(theme.border);
        for note in &report.notes {
            notes_box = notes_box.child(
                div()
                    .text_xs()
                    .text_color(theme.text_secondary)
                    .child(format!("Note: {note}")),
            );
        }
        summary_card = summary_card.child(notes_box);
    }
    page = page.child(summary_card);

    // Clearly separated Workload Insights vs Hardware Health Insights
    page = page.child(render_insight_section(
        "Workload Insights",
        "Sustained CPU/RAM pressure, thermal load, and observed battery discharge co-occurrence",
        "No sustained workload anomalies detected in this time window.",
        &workload_insights,
        &theme,
    ));

    page = page.child(render_insight_section(
        "Hardware Health Insights",
        "Physical drive SMART/NVMe status, wear estimates, low volume space, and battery capacity health",
        "No hardware health warnings or capacity concerns detected in this time window.",
        &health_insights,
        &theme,
    ));

    // Offline deterministic guarantee
    page = page.child(info_banner(
        "100% Local & Deterministic Analysis",
        "Every insight above is computed locally from persisted SQLite samples and live collectors using transparent rules — zero cloud LLMs, zero telemetry uploads, and zero guessed root causes.",
        theme.accent,
        theme.accent_subtle,
        &theme,
    ));

    page.into_any_element()
}
