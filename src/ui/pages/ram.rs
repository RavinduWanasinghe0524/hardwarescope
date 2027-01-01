//! Memory (RAM) dashboard page: crisp allocation & commit charge hero card, memory pressure badge,
//! live GPU history chart, installed SMBIOS DIMM table, and clean top memory users table.

use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, Window};

use crate::models::{Availability, ComponentType, HealthStatus};
use crate::ui::app::HardwareScopeApp;
use crate::ui::components::{
    format_bytes, format_bytes_opt, format_percent, history_chart, progress_bar, status_badge,
    unavailable_label,
};
use crate::ui::pages::{
    card, format_dimm_summary, history_window_selector, loading_placeholder, micro_heading,
    query_history, quiet_footnote, stat_cell,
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
        return loading_placeholder("Memory (RAM)", &theme);
    };

    let ram = &snap.ram;
    let history = query_history(
        &app.backend,
        ComponentType::Ram,
        Some("ram".to_string()),
        "ram_usage",
        window_mins,
        "%",
    );

    let (pressure_status, pressure_label) = match ram.usage_pct.value {
        Some(pct) if pct >= alerts.ram_high_pct => (HealthStatus::Warning, "High Pressure"),
        Some(pct) if pct >= 75.0 => (HealthStatus::Attention, "Moderate Pressure"),
        Some(_) => (HealthStatus::Normal, "Low Pressure"),
        None => (HealthStatus::Unknown, "Unknown"),
    };

    let phys_pct = ram.usage_pct.value.unwrap_or(0.0);
    let commit_pct = match (
        ram.committed_bytes.availability,
        ram.committed_bytes.value,
        ram.commit_limit_bytes.availability,
        ram.commit_limit_bytes.value,
    ) {
        (Availability::Available, Some(used), Availability::Available, Some(limit))
            if limit > 0.0 =>
        {
            Some(((used / limit) * 100.0).clamp(0.0, 100.0))
        }
        _ => None,
    };

    let commit_str = match (
        ram.committed_bytes.availability,
        ram.committed_bytes.value,
        ram.commit_limit_bytes.availability,
        ram.commit_limit_bytes.value,
        commit_pct,
    ) {
        (Availability::Available, Some(u), Availability::Available, Some(l), Some(pct)) => format!(
            "{} / {} ({pct:.1}%)",
            format_bytes(u.max(0.0) as u64),
            format_bytes(l.max(0.0) as u64)
        ),
        _ => unavailable_label(ram.committed_bytes.availability).to_string(),
    };

    let dimm_subtitle = format_dimm_summary(&ram.modules)
        .map(|s| {
            format!(
                "{} installed · {s} · {}",
                format_bytes(ram.total_bytes),
                ram.source
            )
        })
        .unwrap_or_else(|| {
            format!(
                "{} installed · {}",
                format_bytes(ram.total_bytes),
                ram.source
            )
        });

    let mut page = div().flex().flex_col().gap_4().w_full();

    // Primary Memory Hero Card
    let mut hero = card(&theme)
        .child(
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
                        .child(micro_heading("SYSTEM MEMORY", &theme))
                        .child(
                            div()
                                .text_base()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.text_primary)
                                .child(format!(
                                    "{} used of {}",
                                    format_bytes(ram.used_bytes),
                                    format_bytes(ram.total_bytes)
                                )),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.text_muted)
                                .child(dimm_subtitle),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(status_badge(pressure_status, Some(pressure_label), &theme))
                        .child(
                            div()
                                .text_3xl()
                                .font_weight(FontWeight::BOLD)
                                .text_color(theme.text_primary)
                                .child(format_percent(
                                    ram.usage_pct.value,
                                    ram.usage_pct.availability,
                                )),
                        ),
                ),
        )
        .child(progress_bar(phys_pct, theme.chart_ram, 6.0, &theme))
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap_6()
                .py_2()
                .border_t_1()
                .border_b_1()
                .border_color(theme.border)
                .child(stat_cell(
                    "In Use",
                    format_bytes(ram.used_bytes),
                    theme.text_primary,
                    &theme,
                ))
                .child(stat_cell(
                    "Available",
                    format_bytes(ram.available_bytes),
                    theme.status_normal,
                    &theme,
                ))
                .child(stat_cell(
                    "Total Installed",
                    format_bytes(ram.total_bytes),
                    theme.text_primary,
                    &theme,
                ))
                .child(stat_cell(
                    "Commit Charge",
                    commit_str.clone(),
                    if commit_pct.is_some() {
                        theme.text_primary
                    } else {
                        theme.text_muted
                    },
                    &theme,
                )),
        );

    if let Some(pct) = commit_pct {
        hero = hero.child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .text_xs()
                        .child(micro_heading("COMMITTED VIRTUAL MEMORY", &theme))
                        .child(div().text_color(theme.text_secondary).child(commit_str)),
                )
                .child(progress_bar(pct, theme.chart_gpu, 5.0, &theme)),
        );
    }

    page = page.child(hero);

    // Smooth GPU memory history chart (no double-card wrapping)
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
                    .child(micro_heading("MEMORY USAGE HISTORY", &theme))
                    .child(history_window_selector("ram-win", window_mins, theme, cx)),
            )
            .child(history_chart(
                "RAM Utilization (%)",
                &history,
                theme.chart_ram,
                155.0,
                Some(alerts.ram_high_pct),
                &theme,
            )),
    );

    // Installed DIMM Modules (directly shown!)
    let mut dimm_card = card(&theme).child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .child(micro_heading("INSTALLED DIMM MODULES", &theme))
            .child(
                div()
                    .text_xs()
                    .text_color(theme.text_muted)
                    .child(format!("{} slot(s) populated", ram.modules.len())),
            ),
    );

    if ram.modules.is_empty() {
        dimm_card = dimm_card.child(quiet_footnote(
            "Per-slot SMBIOS DIMM metadata was not exposed by firmware/OS; total installed and available RAM above remain exact.",
            &theme,
        ));
    } else {
        dimm_card = dimm_card.child(
            div()
                .flex()
                .items_center()
                .pb_1()
                .border_b_1()
                .border_color(theme.border)
                .text_xs()
                .text_color(theme.text_muted)
                .child(div().w(px(110.0)).child("Slot"))
                .child(div().flex_1().child("Manufacturer / Part"))
                .child(div().w(px(90.0)).text_right().child("Capacity"))
                .child(div().w(px(95.0)).text_right().child("Speed"))
                .child(div().w(px(76.0)).text_right().child("Type")),
        );
        for m in &ram.modules {
            let mfg_part = match (m.manufacturer.as_deref(), m.part_number.as_deref()) {
                (Some(mfg), Some(part)) => format!("{mfg} · {part}"),
                (Some(mfg), None) => mfg.to_string(),
                (None, Some(part)) => part.to_string(),
                (None, None) => "Not reported".to_string(),
            };
            dimm_card = dimm_card.child(
                div()
                    .flex()
                    .items_center()
                    .py_1()
                    .border_b_1()
                    .border_color(theme.border)
                    .text_xs()
                    .child(
                        div()
                            .w(px(110.0))
                            .text_color(theme.text_secondary)
                            .truncate()
                            .child(m.slot.clone().unwrap_or_else(|| "—".to_string())),
                    )
                    .child(
                        div()
                            .flex_1()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme.text_primary)
                            .truncate()
                            .child(mfg_part),
                    )
                    .child(
                        div()
                            .w(px(90.0))
                            .text_right()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text_primary)
                            .child(format_bytes_opt(
                                m.capacity_bytes,
                                if m.capacity_bytes.is_some() {
                                    Availability::Available
                                } else {
                                    Availability::Unavailable
                                },
                            )),
                    )
                    .child(
                        div()
                            .w(px(95.0))
                            .text_right()
                            .text_color(theme.text_secondary)
                            .child(
                                m.speed_mhz
                                    .map(|s| format!("{s} MT/s"))
                                    .unwrap_or_else(|| "—".to_string()),
                            ),
                    )
                    .child(
                        div()
                            .w(px(76.0))
                            .text_right()
                            .text_color(theme.text_muted)
                            .child(m.memory_type.clone().unwrap_or_else(|| "—".to_string())),
                    ),
            );
        }
    }
    page = page.child(dimm_card);

    // Top Memory Users table
    let mut proc_card = card(&theme)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(micro_heading("TOP MEMORY CONSUMERS", &theme))
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.text_muted)
                        .child(format!("Top {}", ram.top_processes.len())),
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
                .child(div().w(px(110.0)).text_right().child("Memory"))
                .child(div().w(px(86.0)).text_right().child("CPU")),
        );

    for p in &ram.top_processes {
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
                        .w(px(110.0))
                        .text_right()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.chart_ram)
                        .child(format_bytes_opt(p.memory_bytes, Availability::Available)),
                )
                .child(
                    div()
                        .w(px(86.0))
                        .text_right()
                        .text_color(theme.text_secondary)
                        .child(
                            p.cpu_usage_pct
                                .map(|v| format!("{v:.1}%"))
                                .unwrap_or_else(|| "—".to_string()),
                        ),
                ),
        );
    }
    page = page.child(proc_card);

    page.into_any_element()
}
