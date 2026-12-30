//! CPU dashboard page: model, core counts, live history chart, per-core grid,
//! clocks/temp/power with explicit availability, top CPU processes, and sustained threshold note.

use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, Window};

use crate::models::{Availability, ComponentType};
use crate::ui::app::HardwareScopeApp;
use crate::ui::components::{
    availability_pill, format_bytes, format_clock_mhz, format_percent, format_temp, format_watts,
    history_chart, info_banner, metric_card_shell, progress_bar, section_header,
};
use crate::ui::pages::{
    card, history_window_selector, loading_placeholder, query_history, subcard,
};

pub fn render(
    app: &mut HardwareScopeApp,
    _window: &mut Window,
    cx: &mut Context<HardwareScopeApp>,
) -> AnyElement {
    let theme = app.theme;
    let window_mins = app.ui.history_window_mins;
    let alerts = app.settings.alerts.clone();
    let Some(snap) = app.snapshot.clone() else {
        return loading_placeholder("CPU Telemetry", &theme);
    };

    let cpu = &snap.cpu;
    let history = query_history(
        &app.backend,
        ComponentType::Cpu,
        Some("cpu".to_string()),
        "cpu_usage",
        window_mins,
        "%",
    );

    let mut page = div().flex().flex_col().gap_5().w_full();

    // Header
    page = page.child(
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_3()
            .child(section_header(
                "CPU Telemetry",
                format!(
                    "{} — {} physical cores / {} logical processors",
                    cpu.model, cpu.cores, cpu.logical_processors
                ),
                &theme,
            ))
            .child(availability_pill(
                cpu.availability,
                Some(&cpu.source),
                &theme,
            )),
    );

    // Core KPI cards
    let mut kpis = div().flex().flex_wrap().gap_4().w_full();

    let mut util_card = metric_card_shell(
        "Total Utilization",
        format_percent(cpu.total_usage_pct.value, cpu.total_usage_pct.availability),
        Some(format!(
            "{}C / {}T active",
            cpu.cores, cpu.logical_processors
        )),
        None,
        cpu.total_usage_pct.availability,
        Some(&cpu.total_usage_pct.source),
        theme.chart_cpu,
        &theme,
    )
    .flex_1()
    .min_w(px(200.0));
    if cpu.total_usage_pct.availability == Availability::Available
        && cpu.total_usage_pct.value.is_some()
    {
        util_card = util_card.child(progress_bar(
            cpu.total_usage_pct.value.unwrap_or(0.0),
            theme.chart_cpu,
            6.0,
            &theme,
        ));
    }
    kpis = kpis.child(util_card);

    kpis = kpis.child(
        metric_card_shell(
            "Clock Speed",
            format_clock_mhz(cpu.clock_mhz.value, cpu.clock_mhz.availability),
            cpu.clock_mhz.note.clone(),
            None,
            cpu.clock_mhz.availability,
            Some(&cpu.clock_mhz.source),
            theme.accent,
            &theme,
        )
        .flex_1()
        .min_w(px(200.0)),
    );

    kpis = kpis.child(
        metric_card_shell(
            "CPU Temperature",
            format_temp(cpu.temperature_c.value, cpu.temperature_c.availability),
            cpu.temperature_c.note.clone().or_else(|| {
                if cpu.temperature_c.availability != Availability::Available {
                    Some("Optional hardware thermal provider required on some systems".to_string())
                } else {
                    None
                }
            }),
            None,
            cpu.temperature_c.availability,
            Some(&cpu.temperature_c.source),
            theme.status_attention,
            &theme,
        )
        .flex_1()
        .min_w(px(200.0)),
    );

    kpis = kpis.child(
        metric_card_shell(
            "Package Power",
            format_watts(cpu.package_power_w.value, cpu.package_power_w.availability),
            cpu.package_power_w.note.clone().or_else(|| {
                if cpu.package_power_w.availability != Availability::Available {
                    Some("RAPL / package power omitted when unavailable without admin".to_string())
                } else {
                    None
                }
            }),
            None,
            cpu.package_power_w.availability,
            Some(&cpu.package_power_w.source),
            theme.chart_battery,
            &theme,
        )
        .flex_1()
        .min_w(px(200.0)),
    );

    page = page.child(kpis);

    // History chart with 15m / 1h / 6h selector
    page = page.child(
        card(&theme)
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
                            .child("CPU Utilization History"),
                    )
                    .child(history_window_selector("cpu-win", window_mins, theme, cx)),
            )
            .child(history_chart(
                "Total CPU Load (%)",
                &history,
                theme.chart_cpu,
                160.0,
                Some(alerts.cpu_high_pct),
                &theme,
            )),
    );

    // Per-core utilization grid
    let mut cores_card = card(&theme).child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.text_primary)
                    .child(format!(
                        "Per-Core Utilization ({} logical processors)",
                        cpu.per_core_usage_pct.len()
                    )),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(theme.text_muted)
                    .child("Live per-thread load"),
            ),
    );

    if cpu.per_core_usage_pct.is_empty() {
        cores_card = cores_card.child(
            div()
                .text_xs()
                .text_color(theme.text_muted)
                .child("Per-core utilization readings are currently unavailable."),
        );
    } else {
        let mut grid = div().flex().flex_wrap().gap_2().w_full();
        for (idx, reading) in cpu.per_core_usage_pct.iter().enumerate() {
            let pct_val = reading.value.unwrap_or(0.0);
            let bar_color = if pct_val >= alerts.cpu_high_pct {
                theme.status_warning
            } else if pct_val >= 70.0 {
                theme.status_attention
            } else {
                theme.chart_cpu
            };

            let mut tile = subcard(&theme).w(px(148.0)).child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.text_muted)
                            .child(format!("Core {idx}")),
                    )
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text_primary)
                            .child(format_percent(reading.value, reading.availability)),
                    ),
            );
            if reading.availability == Availability::Available && reading.value.is_some() {
                tile = tile.child(progress_bar(pct_val, bar_color, 5.0, &theme));
            }
            grid = grid.child(tile);
        }
        cores_card = cores_card.child(grid);
    }
    page = page.child(cores_card);

    // Top processes by CPU table
    let mut proc_card = card(&theme).child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.text_primary)
                    .child("Top Processes by CPU Time"),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(theme.text_muted)
                    .child(format!("Showing top {}", cpu.top_processes.len())),
            ),
    );

    proc_card = proc_card.child(
        div()
            .flex()
            .items_center()
            .pb_1()
            .border_b_1()
            .border_color(theme.border_strong)
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(theme.text_muted)
            .child(div().flex_1().child("Process"))
            .child(div().w(px(80.0)).text_right().child("PID"))
            .child(div().w(px(100.0)).text_right().child("CPU %"))
            .child(div().w(px(110.0)).text_right().child("Memory")),
    );

    if cpu.top_processes.is_empty() {
        proc_card = proc_card.child(
            div()
                .text_xs()
                .text_color(theme.text_muted)
                .py_2()
                .child("No active process samples reported."),
        );
    } else {
        for p in &cpu.top_processes {
            proc_card = proc_card.child(
                div()
                    .flex()
                    .items_center()
                    .py_1()
                    .border_b_1()
                    .border_color(theme.border)
                    .text_xs()
                    .child(
                        div()
                            .flex_1()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme.text_primary)
                            .truncate()
                            .child(p.name.clone()),
                    )
                    .child(
                        div()
                            .w(px(80.0))
                            .text_right()
                            .text_color(theme.text_muted)
                            .child(format!("{}", p.pid)),
                    )
                    .child(
                        div()
                            .w(px(100.0))
                            .text_right()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.chart_cpu)
                            .child(
                                p.cpu_usage_pct
                                    .map(|v| format!("{v:.1}%"))
                                    .unwrap_or_else(|| "—".to_string()),
                            ),
                    )
                    .child(
                        div()
                            .w(px(110.0))
                            .text_right()
                            .text_color(theme.text_secondary)
                            .child(
                                p.memory_bytes
                                    .map(format_bytes)
                                    .unwrap_or_else(|| "—".to_string()),
                            ),
                    ),
            );
        }
    }
    page = page.child(proc_card);

    // Sustained load threshold note
    page = page.child(info_banner(
        "Sustained CPU Load Threshold",
        format!(
            "HardwareScope ignores brief single-sample CPU spikes. A sustained high-CPU insight or timeline event is emitted only when CPU load stays at or above {:.0}% continuously for at least {}s (cooldown {}s). Adjust thresholds in Settings.",
            alerts.cpu_high_pct, alerts.cpu_high_duration_secs, alerts.cooldown_secs
        ),
        theme.status_info,
        theme.status_info_bg,
        &theme,
    ));

    page.into_any_element()
}
