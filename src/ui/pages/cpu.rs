//! CPU dashboard page: crisp hero metric card + live GPU chart, compact per-core utilization grid,
//! clean top CPU processes table, and understated sustained threshold footnote.

use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, Window};

use crate::models::{Availability, ComponentType};
use crate::ui::app::HardwareScopeApp;
use crate::ui::components::{
    format_bytes, format_clock_mhz, format_percent, format_temp, format_watts, history_chart,
    progress_bar,
};
use crate::ui::pages::{
    card, history_window_selector, loading_placeholder, micro_heading, query_history,
    quiet_footnote, stat_cell,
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
        return loading_placeholder("CPU", &theme);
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

    let mut page = div().flex().flex_col().gap_4().w_full();

    // Primary CPU hero card: big utilization % + inline clock/temp/power + live chart
    let mut hero = card(&theme).child(
        div()
            .flex()
            .flex_wrap()
            .items_start()
            .justify_between()
            .gap_3()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(micro_heading("PROCESSOR", &theme))
                    .child(
                        div()
                            .text_base()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text_primary)
                            .child(cpu.model.clone()),
                    )
                    .child(div().text_xs().text_color(theme.text_muted).child(format!(
                        "{} physical cores · {} logical processors · {}",
                        cpu.cores, cpu.logical_processors, cpu.source
                    ))),
            )
            .child(
                div()
                    .text_3xl()
                    .font_weight(FontWeight::BOLD)
                    .text_color(theme.text_primary)
                    .child(format_percent(
                        cpu.total_usage_pct.value,
                        cpu.total_usage_pct.availability,
                    )),
            ),
    );

    if cpu.total_usage_pct.availability == Availability::Available
        && cpu.total_usage_pct.value.is_some()
    {
        hero = hero.child(progress_bar(
            cpu.total_usage_pct.value.unwrap_or(0.0),
            theme.chart_cpu,
            6.0,
            &theme,
        ));
    }

    hero = hero.child(
        div()
            .flex()
            .flex_wrap()
            .gap_6()
            .py_2()
            .border_t_1()
            .border_b_1()
            .border_color(theme.border)
            .child(stat_cell(
                "Clock Speed",
                format_clock_mhz(cpu.clock_mhz.value, cpu.clock_mhz.availability),
                if cpu.clock_mhz.availability == Availability::Available {
                    theme.text_primary
                } else {
                    theme.text_muted
                },
                &theme,
            ))
            .child(stat_cell(
                "Temperature",
                format_temp(cpu.temperature_c.value, cpu.temperature_c.availability),
                if cpu.temperature_c.availability == Availability::Available {
                    theme.text_primary
                } else {
                    theme.text_muted
                },
                &theme,
            ))
            .child(stat_cell(
                "Package Power",
                format_watts(cpu.package_power_w.value, cpu.package_power_w.availability),
                if cpu.package_power_w.availability == Availability::Available {
                    theme.text_primary
                } else {
                    theme.text_muted
                },
                &theme,
            ))
            .child(stat_cell(
                "Alert Threshold",
                format!(
                    "{:.0}% for {}s",
                    alerts.cpu_high_pct, alerts.cpu_high_duration_secs
                ),
                theme.text_secondary,
                &theme,
            )),
    );

    page = page.child(hero);

    // Smooth GPU history chart section (no double-card wrapping)
    page = page.child(
        div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .px_1()
                    .child(micro_heading("UTILIZATION HISTORY", &theme))
                    .child(history_window_selector("cpu-win", window_mins, theme, cx)),
            )
            .child(history_chart(
                "CPU Load (%)",
                &history,
                theme.chart_cpu,
                165.0,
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
            .child(micro_heading(
                format!(
                    "PER-CORE UTILIZATION ({} THREADS)",
                    cpu.per_core_usage_pct.len()
                ),
                &theme,
            ))
            .child(
                div()
                    .text_xs()
                    .text_color(theme.text_muted)
                    .child("Live per-logical-processor load"),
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

            let mut tile = div()
                .flex()
                .flex_col()
                .gap_1()
                .p_2()
                .w(px(136.0))
                .rounded_md()
                .bg(theme.bg_surface_alt)
                .border_1()
                .border_color(theme.border)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.text_muted)
                                .child(format!("C{idx}")),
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
                tile = tile.child(progress_bar(pct_val, bar_color, 4.0, &theme));
            }
            grid = grid.child(tile);
        }
        cores_card = cores_card.child(grid);
    }
    page = page.child(cores_card);

    // Top processes by CPU table
    let mut proc_card = card(&theme)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(micro_heading("TOP PROCESSES BY CPU", &theme))
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.text_muted)
                        .child(format!("Top {}", cpu.top_processes.len())),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .pb_1()
                .border_b_1()
                .border_color(theme.border)
                .text_xs()
                .text_color(theme.text_muted)
                .child(div().flex_1().child("Process"))
                .child(div().w(px(76.0)).text_right().child("PID"))
                .child(div().w(px(90.0)).text_right().child("CPU"))
                .child(div().w(px(105.0)).text_right().child("Memory")),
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
                            .w(px(76.0))
                            .text_right()
                            .text_color(theme.text_muted)
                            .child(format!("{}", p.pid)),
                    )
                    .child(
                        div()
                            .w(px(90.0))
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
                            .w(px(105.0))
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

    page = page.child(quiet_footnote(
        format!(
            "Brief single-sample CPU spikes are ignored. Sustained high-CPU insights trigger only above {:.0}% continuously for {}s (cooldown {}s).",
            alerts.cpu_high_pct, alerts.cpu_high_duration_secs, alerts.cooldown_secs
        ),
        &theme,
    ));

    page.into_any_element()
}
