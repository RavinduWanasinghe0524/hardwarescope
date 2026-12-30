//! Battery & Power dashboard page: clean desktop AC-only state, charge/capacity health (`full / design * 100`),
//! inconsistent-reading warning, discharge vs CPU/GPU observed correlation charts (non-causal wording),
//! and Power Summary panel with overlap disclaimer.

use gpui::{div, prelude::*, px, AnyElement, Context, Div, FontWeight, Window};

use crate::models::{Availability, ComponentType, HardwareSnapshot, HealthStatus};
use crate::ui::app::HardwareScopeApp;
use crate::ui::components::{
    availability_pill, format_duration_mins, format_percent, format_reading, format_watts,
    history_chart, info_banner, kv_row, metric_card_shell, progress_bar, section_header,
    status_badge, unavailable_label,
};
use crate::ui::pages::{
    card, charging_state_label, history_window_selector, loading_placeholder, power_source_label,
    query_history, subcard,
};
use crate::ui::theme::ThemePalette;

fn render_power_summary(snap: &HardwareSnapshot, theme: &ThemePalette) -> Div {
    let power = &snap.power;
    card(theme)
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
                        .child("Power Summary"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.text_muted)
                        .child(power_source_label(power.power_source)),
                ),
        )
        .child(kv_row(
            "Power Source",
            power_source_label(power.power_source),
            theme,
        ))
        .child(kv_row(
            "System Battery Discharge",
            format_watts(
                power.battery_discharge_w.value,
                power.battery_discharge_w.availability,
            ),
            theme,
        ))
        .child(kv_row(
            "CPU Package Power",
            format_watts(power.cpu_package_w.value, power.cpu_package_w.availability),
            theme,
        ))
        .child(kv_row(
            "GPU Total Power",
            format_watts(power.gpu_total_w.value, power.gpu_total_w.availability),
            theme,
        ))
        .child(info_banner(
            "Power Overlap Disclaimer",
            power.overlap_note.clone(),
            theme.status_info,
            theme.status_info_bg,
            theme,
        ))
}

pub fn render(
    app: &mut HardwareScopeApp,
    _window: &mut Window,
    cx: &mut Context<HardwareScopeApp>,
) -> AnyElement {
    let theme = app.theme;
    let window_mins = app.ui.history_window_mins;
    let alerts = app.settings.alerts.clone();
    let Some(snap) = app.snapshot.clone() else {
        return loading_placeholder("Battery & Power", &theme);
    };

    let batt = &snap.battery;
    let mut page = div().flex().flex_col().gap_5().w_full();

    // Clean desktop / AC-only state when no battery is detected
    if !batt.present {
        page = page
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child(section_header(
                        "Battery & Power",
                        "No battery detected — desktop / AC-only system",
                        &theme,
                    ))
                    .child(availability_pill(
                        batt.availability,
                        Some(&batt.source),
                        &theme,
                    )),
            )
            .child(info_banner(
                "No Battery Detected — Desktop / AC-Only System",
                "This PC does not report an internal battery via Windows power management APIs. Battery charge, cycle count, and capacity health metrics are omitted rather than fabricated.",
                theme.status_info,
                theme.status_info_bg,
                &theme,
            ))
            .child(render_power_summary(&snap, &theme));

        return page.into_any_element();
    }

    // Laptop / battery-present header
    page = page.child(
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_3()
            .child(section_header(
                "Battery & Power",
                format!(
                    "{} · {}",
                    power_source_label(batt.power_source),
                    charging_state_label(batt.charging_state)
                ),
                &theme,
            ))
            .child(availability_pill(
                batt.availability,
                Some(&batt.source),
                &theme,
            )),
    );

    // Inconsistent firmware reading warning banner
    if batt.inconsistent_reading {
        let note = batt.note.clone().unwrap_or_else(|| {
            "Battery firmware reported inconsistent design vs full-charge capacity values; computed capacity health has been omitted.".to_string()
        });
        page = page.child(info_banner(
            "Inconsistent Battery Firmware Reading Flagged",
            note,
            theme.status_warning,
            theme.status_warning_bg,
            &theme,
        ));
    } else if let Some(note) = &batt.note {
        page = page.child(info_banner(
            "Battery Telemetry Note",
            note.clone(),
            theme.status_info,
            theme.status_info_bg,
            &theme,
        ));
    }

    // Top KPIs
    let remaining_str = if batt.remaining_minutes.availability == Availability::Available {
        format_duration_mins(
            batt.remaining_minutes
                .value
                .filter(|v| v.is_finite() && *v >= 0.0)
                .map(|v| v.round() as u32),
        )
    } else {
        unavailable_label(batt.remaining_minutes.availability).to_string()
    };

    let mut kpis = div().flex().flex_wrap().gap_4().w_full();

    let mut charge_card = metric_card_shell(
        "Charge Level",
        format_percent(batt.charge_pct.value, batt.charge_pct.availability),
        Some(format!(
            "{} · {}",
            power_source_label(batt.power_source),
            charging_state_label(batt.charging_state)
        )),
        None,
        batt.charge_pct.availability,
        Some(&batt.charge_pct.source),
        theme.chart_battery,
        &theme,
    )
    .flex_1()
    .min_w(px(200.0));
    if batt.charge_pct.availability == Availability::Available && batt.charge_pct.value.is_some() {
        charge_card = charge_card.child(progress_bar(
            batt.charge_pct.value.unwrap_or(0.0),
            theme.chart_battery,
            6.0,
            &theme,
        ));
    }
    kpis = kpis.child(charge_card);

    kpis = kpis.child(
        metric_card_shell(
            "Remaining Time",
            remaining_str,
            Some("OS estimated runtime".to_string()),
            None,
            batt.remaining_minutes.availability,
            Some(&batt.remaining_minutes.source),
            theme.accent,
            &theme,
        )
        .flex_1()
        .min_w(px(190.0)),
    );

    kpis = kpis.child(
        metric_card_shell(
            "Discharge Rate",
            format_watts(
                batt.discharge_rate_w.value,
                batt.discharge_rate_w.availability,
            ),
            Some(format!(
                "High drain alert: {:.0} W",
                alerts.battery_drain_high_w
            )),
            None,
            batt.discharge_rate_w.availability,
            Some(&batt.discharge_rate_w.source),
            theme.status_attention,
            &theme,
        )
        .flex_1()
        .min_w(px(190.0)),
    );

    kpis = kpis.child(
        metric_card_shell(
            "Cycle Count",
            format_reading(&batt.cycle_count),
            Some("Firmware charge cycles".to_string()),
            None,
            batt.cycle_count.availability,
            Some(&batt.cycle_count.source),
            theme.chart_ram,
            &theme,
        )
        .flex_1()
        .min_w(px(180.0)),
    );
    page = page.child(kpis);

    // Capacity Health card: design vs full charge mWh and `full / design * 100`
    let cap_status = match batt.capacity_health_pct.value {
        Some(pct) if pct >= 80.0 => HealthStatus::Normal,
        Some(pct) if pct >= 60.0 => HealthStatus::Attention,
        Some(_) => HealthStatus::Warning,
        None => HealthStatus::Unknown,
    };

    let mut cap_card = card(&theme)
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
                        .child("Battery Capacity Health"),
                )
                .child(status_badge(
                    cap_status,
                    Some(&format!(
                        "Capacity: {}",
                        format_percent(
                            batt.capacity_health_pct.value,
                            batt.capacity_health_pct.availability
                        )
                    )),
                    &theme,
                )),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap_3()
                .w_full()
                .child(
                    subcard(&theme)
                        .flex_1()
                        .min_w(px(190.0))
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.text_muted)
                                .child("Design Capacity"),
                        )
                        .child(
                            div()
                                .text_base()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.text_primary)
                                .child(format_reading(&batt.design_capacity_mwh)),
                        ),
                )
                .child(
                    subcard(&theme)
                        .flex_1()
                        .min_w(px(190.0))
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.text_muted)
                                .child("Full Charge Capacity"),
                        )
                        .child(
                            div()
                                .text_base()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.text_primary)
                                .child(format_reading(&batt.full_charge_capacity_mwh)),
                        ),
                )
                .child(
                    subcard(&theme)
                        .flex_1()
                        .min_w(px(190.0))
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.text_muted)
                                .child("Computed Capacity Ratio"),
                        )
                        .child(
                            div()
                                .text_base()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.chart_battery)
                                .child(format_percent(
                                    batt.capacity_health_pct.value,
                                    batt.capacity_health_pct.availability,
                                )),
                        ),
                ),
        );

    if batt.capacity_health_pct.availability == Availability::Available
        && batt.capacity_health_pct.value.is_some()
    {
        cap_card = cap_card.child(progress_bar(
            batt.capacity_health_pct.value.unwrap_or(0.0),
            theme.chart_battery,
            8.0,
            &theme,
        ));
    }
    cap_card = cap_card.child(
        div()
            .text_xs()
            .text_color(theme.text_muted)
            .child("Computed strictly as (Full Charge Capacity / Design Capacity) × 100% only when both firmware values are present and consistent."),
    );
    page = page.child(cap_card);

    // Observed Discharge vs CPU/GPU Correlation Charts (strictly non-causal wording!)
    let discharge_history = query_history(
        &app.backend,
        ComponentType::Battery,
        Some("battery".to_string()),
        "battery_discharge",
        window_mins,
        "W",
    );
    let cpu_history = query_history(
        &app.backend,
        ComponentType::Cpu,
        Some("cpu".to_string()),
        "cpu_usage",
        window_mins,
        "%",
    );
    let primary_gpu_id = snap
        .gpus
        .iter()
        .find(|g| !g.is_integrated)
        .or_else(|| snap.gpus.first())
        .map(|g| g.id.clone());
    let gpu_history = query_history(
        &app.backend,
        ComponentType::Gpu,
        primary_gpu_id,
        "gpu_usage",
        window_mins,
        "%",
    );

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
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.text_primary)
                                    .child("Discharge & Workload Observed Correlation"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.text_secondary)
                                    .child("Shown side-by-side as observed co-occurrence over time — elevated CPU or GPU activity correlates with discharge rate but does not prove sole causation (display brightness, radios, and peripherals also draw power)."),
                            ),
                    )
                    .child(history_window_selector("batt-win", window_mins, theme, cx)),
            )
            .child(history_chart(
                "Battery Discharge Rate (W)",
                &discharge_history,
                theme.chart_battery,
                140.0,
                Some(alerts.battery_drain_high_w),
                &theme,
            ))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_4()
                    .w_full()
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(280.0))
                            .child(history_chart(
                                "Concurrent CPU Utilization (%)",
                                &cpu_history,
                                theme.chart_cpu,
                                120.0,
                                Some(100.0),
                                &theme,
                            )),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(280.0))
                            .child(history_chart(
                                "Concurrent GPU Utilization (%)",
                                &gpu_history,
                                theme.chart_gpu,
                                120.0,
                                Some(100.0),
                                &theme,
                            )),
                    ),
            ),
    );

    // Power Summary panel with overlap disclaimer
    page = page.child(render_power_summary(&snap, &theme));

    page.into_any_element()
}
