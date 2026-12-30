//! RAM dashboard page: physical used/available/total, committed vs commit limit bars,
//! computed memory pressure indicator, live history chart, top memory users, and DIMM modules.

use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, Window};

use crate::models::{Availability, ComponentType, HealthStatus};
use crate::ui::app::HardwareScopeApp;
use crate::ui::components::{
    availability_pill, format_bytes, format_bytes_opt, format_percent, history_chart, info_banner,
    metric_card_shell, progress_bar, section_header, status_badge, unavailable_label,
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

    // Computed memory pressure status
    let (pressure_status, pressure_label) = match ram.usage_pct.value {
        Some(pct) if pct >= alerts.ram_high_pct => (HealthStatus::Warning, "High Memory Pressure"),
        Some(pct) if pct >= 75.0 => (HealthStatus::Attention, "Moderate Memory Pressure"),
        Some(_) => (HealthStatus::Normal, "Low Memory Pressure"),
        None => (HealthStatus::Unknown, "Pressure Unknown"),
    };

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
                "Memory (RAM)",
                format!(
                    "{} installed · {} used · {} available",
                    format_bytes(ram.total_bytes),
                    format_bytes(ram.used_bytes),
                    format_bytes(ram.available_bytes)
                ),
                &theme,
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(status_badge(pressure_status, Some(pressure_label), &theme))
                    .child(availability_pill(
                        ram.availability,
                        Some(&ram.source),
                        &theme,
                    )),
            ),
    );

    // KPI row
    let mut kpis = div().flex().flex_wrap().gap_4().w_full();

    kpis = kpis.child(
        metric_card_shell(
            "Physical Used",
            format_bytes(ram.used_bytes),
            Some(format_percent(
                ram.usage_pct.value,
                ram.usage_pct.availability,
            )),
            None,
            ram.usage_pct.availability,
            Some(&ram.source),
            theme.chart_ram,
            &theme,
        )
        .flex_1()
        .min_w(px(200.0)),
    );

    kpis = kpis.child(
        metric_card_shell(
            "Available RAM",
            format_bytes(ram.available_bytes),
            Some("Immediately free + standby cache".to_string()),
            None,
            ram.availability,
            Some(&ram.source),
            theme.status_normal,
            &theme,
        )
        .flex_1()
        .min_w(px(200.0)),
    );

    kpis = kpis.child(
        metric_card_shell(
            "Total Installed",
            format_bytes(ram.total_bytes),
            Some(format!("{} DIMM slot(s) reported", ram.modules.len())),
            None,
            ram.availability,
            Some(&ram.source),
            theme.accent,
            &theme,
        )
        .flex_1()
        .min_w(px(200.0)),
    );

    let commit_display = match (
        ram.committed_bytes.availability,
        ram.committed_bytes.value,
        ram.commit_limit_bytes.availability,
        ram.commit_limit_bytes.value,
    ) {
        (Availability::Available, Some(used), Availability::Available, Some(limit))
            if limit > 0.0 =>
        {
            format!(
                "{} / {}",
                format_bytes(used.max(0.0) as u64),
                format_bytes(limit.max(0.0) as u64)
            )
        }
        _ => unavailable_label(ram.committed_bytes.availability).to_string(),
    };
    kpis = kpis.child(
        metric_card_shell(
            "Commit Charge",
            commit_display,
            Some("Virtual memory committed vs limit".to_string()),
            None,
            ram.committed_bytes.availability,
            Some(&ram.committed_bytes.source),
            theme.chart_gpu,
            &theme,
        )
        .flex_1()
        .min_w(px(200.0)),
    );
    page = page.child(kpis);

    // Physical & Commit bars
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

    let mut bars_card = card(&theme).child(
        div()
            .text_sm()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(theme.text_primary)
            .child("Memory Allocation & Commit Charge"),
    );

    bars_card = bars_card.child(
        subcard(&theme)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .text_xs()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text_primary)
                            .child("Physical RAM"),
                    )
                    .child(div().text_color(theme.text_secondary).child(format!(
                        "{} / {} ({})",
                        format_bytes(ram.used_bytes),
                        format_bytes(ram.total_bytes),
                        format_percent(ram.usage_pct.value, ram.usage_pct.availability)
                    ))),
            )
            .child(progress_bar(phys_pct, theme.chart_ram, 8.0, &theme)),
    );

    let mut commit_sub = subcard(&theme).child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .text_xs()
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.text_primary)
                    .child("Committed Virtual Memory"),
            )
            .child(
                div()
                    .text_color(theme.text_secondary)
                    .child(match commit_pct {
                        Some(pct) => format!(
                            "{} / {} ({pct:.1}%)",
                            format_bytes(ram.committed_bytes.value.unwrap_or(0.0).max(0.0) as u64),
                            format_bytes(
                                ram.commit_limit_bytes.value.unwrap_or(0.0).max(0.0) as u64
                            )
                        ),
                        None => unavailable_label(ram.committed_bytes.availability).to_string(),
                    }),
            ),
    );
    if let Some(pct) = commit_pct {
        commit_sub = commit_sub.child(progress_bar(pct, theme.chart_gpu, 8.0, &theme));
    }
    bars_card = bars_card.child(commit_sub);
    page = page.child(bars_card);

    // Live RAM history chart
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
                            .child("Memory Usage History"),
                    )
                    .child(history_window_selector("ram-win", window_mins, theme, cx)),
            )
            .child(history_chart(
                "RAM Utilization (%)",
                &history,
                theme.chart_ram,
                160.0,
                Some(alerts.ram_high_pct),
                &theme,
            )),
    );

    // Top memory users table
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
                    .child("Top Memory Users"),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(theme.text_muted)
                    .child(format!("Top {} processes", ram.top_processes.len())),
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
            .child(div().w(px(120.0)).text_right().child("Memory"))
            .child(div().w(px(90.0)).text_right().child("CPU %")),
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
                        .w(px(80.0))
                        .text_right()
                        .text_color(theme.text_muted)
                        .child(format!("{}", p.pid)),
                )
                .child(
                    div()
                        .w(px(120.0))
                        .text_right()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.chart_ram)
                        .child(format_bytes_opt(p.memory_bytes, Availability::Available)),
                )
                .child(
                    div()
                        .w(px(90.0))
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

    // Installed DIMM Modules section
    let mut dimm_card = card(&theme).child(
        div()
            .text_sm()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(theme.text_primary)
            .child("Installed DIMM Modules"),
    );

    if ram.modules.is_empty() {
        dimm_card = dimm_card.child(info_banner(
            "SMBIOS DIMM Metadata Not Exposed",
            "The operating system did not expose per-slot SMBIOS DIMM details (speed, manufacturer, or slot layout) under standard user permissions. Total installed and available memory above remain accurate.",
            theme.status_unknown,
            theme.status_unknown_bg,
            &theme,
        ));
    } else {
        dimm_card = dimm_card.child(
            div()
                .flex()
                .items_center()
                .pb_1()
                .border_b_1()
                .border_color(theme.border_strong)
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.text_muted)
                .child(div().w(px(110.0)).child("Slot"))
                .child(div().flex_1().child("Manufacturer / Part"))
                .child(div().w(px(95.0)).text_right().child("Capacity"))
                .child(div().w(px(95.0)).text_right().child("Speed"))
                .child(div().w(px(80.0)).text_right().child("Type")),
        );
        for m in &ram.modules {
            let mfg_part = match (m.manufacturer.as_deref(), m.part_number.as_deref()) {
                (Some(mfg), Some(part)) => format!("{mfg} · {part}"),
                (Some(mfg), None) => mfg.to_string(),
                (None, Some(part)) => part.to_string(),
                (None, None) => "Unavailable".to_string(),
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
                            .child(m.slot.clone().unwrap_or_else(|| "—".to_string())),
                    )
                    .child(
                        div()
                            .flex_1()
                            .text_color(theme.text_primary)
                            .truncate()
                            .child(mfg_part),
                    )
                    .child(
                        div()
                            .w(px(95.0))
                            .text_right()
                            .text_color(theme.text_primary)
                            .child(format_bytes_opt(
                                m.capacity_bytes,
                                Availability::Unavailable,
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
                                    .unwrap_or_else(|| "Unavailable".to_string()),
                            ),
                    )
                    .child(
                        div()
                            .w(px(80.0))
                            .text_right()
                            .text_color(theme.text_muted)
                            .child(m.memory_type.clone().unwrap_or_else(|| "—".to_string())),
                    ),
            );
        }
    }
    page = page.child(dimm_card);

    page.into_any_element()
}
