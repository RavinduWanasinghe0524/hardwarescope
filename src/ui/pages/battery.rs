//! Battery & Power dashboard page: front-and-center Charge & Power + Battery Health & Capacity
//! hero cards (with Wh & mWh, estimated capacity lost, cycle count), smooth GPU correlation charts,
//! quiet non-causal footnote, and Power Summary.

use gpui::{div, prelude::*, px, AnyElement, Context, Div, FontWeight, Window};

use crate::models::{Availability, ComponentType, HardwareSnapshot, HealthStatus};
use crate::ui::app::HardwareScopeApp;
use crate::ui::components::{
    format_duration_mins, format_percent, format_reading, format_watts, history_chart, info_banner,
    kv_row, progress_bar, status_badge, unavailable_label,
};
use crate::ui::pages::{
    card, charging_state_label, format_mwh_detailed, history_window_selector, loading_placeholder,
    micro_heading, power_source_label, query_history, quiet_footnote, stat_cell,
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
                .child(micro_heading("POWER SUMMARY", theme))
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.text_muted)
                        .child(power_source_label(power.power_source)),
                ),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap_6()
                .pt_1()
                .child(stat_cell(
                    "System Battery Draw",
                    format_watts(
                        power.battery_discharge_w.value,
                        power.battery_discharge_w.availability,
                    ),
                    if power.battery_discharge_w.availability == Availability::Available {
                        theme.text_primary
                    } else {
                        theme.text_muted
                    },
                    theme,
                ))
                .child(stat_cell(
                    "CPU Package Power",
                    format_watts(power.cpu_package_w.value, power.cpu_package_w.availability),
                    if power.cpu_package_w.availability == Availability::Available {
                        theme.text_primary
                    } else {
                        theme.text_muted
                    },
                    theme,
                ))
                .child(stat_cell(
                    "GPU Total Power",
                    format_watts(power.gpu_total_w.value, power.gpu_total_w.availability),
                    if power.gpu_total_w.availability == Availability::Available {
                        theme.text_primary
                    } else {
                        theme.text_muted
                    },
                    theme,
                )),
        )
        .child(quiet_footnote(power.overlap_note.clone(), theme))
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
    let mut page = div().flex().flex_col().gap_4().w_full();

    // Clean desktop / AC-only state when no battery is detected
    if !batt.present {
        page = page
            .child(
                card(&theme)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(micro_heading("BATTERY", &theme))
                            .child(status_badge(HealthStatus::Normal, Some("AC Desktop"), &theme)),
                    )
                    .child(
                        div()
                            .text_xl()
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme.text_primary)
                            .child("No Battery Detected"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.text_secondary)
                            .child("Desktop / AC-only system. Battery charge, cycle count, and capacity health are omitted rather than fabricated."),
                    ),
            )
            .child(render_power_summary(&snap, &theme));
        return page.into_any_element();
    }

    // Only show warning banner when firmware reports an inconsistent capacity reading
    if batt.inconsistent_reading {
        let note = batt.note.clone().unwrap_or_else(|| {
            "Battery firmware reported inconsistent design vs full-charge capacity values; capacity health has been omitted."
                .to_string()
        });
        page = page.child(info_banner(
            "Inconsistent Battery Firmware Reading",
            note,
            theme.status_warning,
            theme.status_warning_bg,
            &theme,
        ));
    }

    // Top Hero Section: 2 side-by-side crisp cards (Charge & Power | Battery Health & Capacity)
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

    let mut charge_card = card(&theme)
        .flex_1()
        .min_w(px(340.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(micro_heading("CHARGE & POWER", &theme))
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.text_muted)
                        .child(batt.source.clone()),
                ),
        )
        .child(
            div()
                .flex()
                .items_end()
                .justify_between()
                .gap_3()
                .child(
                    div()
                        .text_3xl()
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme.text_primary)
                        .child(format_percent(
                            batt.charge_pct.value,
                            batt.charge_pct.availability,
                        )),
                )
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.text_secondary)
                        .child(format!(
                            "{} · {}",
                            power_source_label(batt.power_source),
                            charging_state_label(batt.charging_state)
                        )),
                ),
        );

    if batt.charge_pct.availability == Availability::Available && batt.charge_pct.value.is_some() {
        charge_card = charge_card.child(progress_bar(
            batt.charge_pct.value.unwrap_or(0.0),
            theme.chart_battery,
            6.0,
            &theme,
        ));
    }

    charge_card = charge_card.child(
        div()
            .flex()
            .flex_col()
            .gap_1()
            .pt_1()
            .child(kv_row(
                "Power Source",
                power_source_label(batt.power_source),
                &theme,
            ))
            .child(kv_row(
                "Charging State",
                charging_state_label(batt.charging_state),
                &theme,
            ))
            .child(kv_row(
                "Discharge Rate",
                format_watts(
                    batt.discharge_rate_w.value,
                    batt.discharge_rate_w.availability,
                ),
                &theme,
            ))
            .child(kv_row("Time Remaining", remaining_str, &theme)),
    );

    // Battery Health & Capacity Hero Card
    let cap_status = match batt.capacity_health_pct.value {
        Some(pct) if pct >= 80.0 => HealthStatus::Normal,
        Some(pct) if pct >= 60.0 => HealthStatus::Attention,
        Some(_) => HealthStatus::Warning,
        None => HealthStatus::Unknown,
    };
    let health_bar_color = match cap_status {
        HealthStatus::Normal => theme.status_normal,
        HealthStatus::Attention => theme.status_attention,
        HealthStatus::Warning => theme.status_warning,
        HealthStatus::Unknown => theme.status_unknown,
    };

    let capacity_lost_str = if !batt.inconsistent_reading {
        match (
            batt.design_capacity_mwh.availability,
            batt.design_capacity_mwh.value,
            batt.full_charge_capacity_mwh.availability,
            batt.full_charge_capacity_mwh.value,
        ) {
            (Availability::Available, Some(design), Availability::Available, Some(full))
                if design.is_finite() && full.is_finite() && design > 0.0 && full > 0.0 =>
            {
                let lost_mwh = (design - full).max(0.0);
                let lost_pct = ((lost_mwh / design) * 100.0).max(0.0);
                format!("{:.1} Wh ({lost_pct:.1}%)", lost_mwh / 1000.0)
            }
            _ => unavailable_label(batt.capacity_health_pct.availability).to_string(),
        }
    } else {
        "Omitted (inconsistent)".to_string()
    };

    let mut health_card = card(&theme)
        .flex_1()
        .min_w(px(340.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(micro_heading("BATTERY HEALTH & CAPACITY", &theme))
                .child(status_badge(cap_status, None, &theme)),
        )
        .child(
            div()
                .flex()
                .items_end()
                .justify_between()
                .gap_3()
                .child(
                    div()
                        .text_3xl()
                        .font_weight(FontWeight::BOLD)
                        .text_color(
                            if batt.capacity_health_pct.availability == Availability::Available
                                && batt.capacity_health_pct.value.is_some()
                            {
                                health_bar_color
                            } else {
                                theme.text_muted
                            },
                        )
                        .child(format_percent(
                            batt.capacity_health_pct.value,
                            batt.capacity_health_pct.availability,
                        )),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.text_muted)
                        .child("Full ÷ Design × 100%"),
                ),
        );

    if batt.capacity_health_pct.availability == Availability::Available
        && batt.capacity_health_pct.value.is_some()
    {
        health_card = health_card.child(progress_bar(
            batt.capacity_health_pct.value.unwrap_or(0.0),
            health_bar_color,
            6.0,
            &theme,
        ));
    }

    health_card = health_card.child(
        div()
            .flex()
            .flex_col()
            .gap_1()
            .pt_1()
            .child(kv_row(
                "Full Charge Capacity",
                format_mwh_detailed(&batt.full_charge_capacity_mwh),
                &theme,
            ))
            .child(kv_row(
                "Design Capacity",
                format_mwh_detailed(&batt.design_capacity_mwh),
                &theme,
            ))
            .child(kv_row("Estimated Capacity Lost", capacity_lost_str, &theme))
            .child(kv_row(
                "Cycle Count",
                format_reading(&batt.cycle_count),
                &theme,
            )),
    );

    if let Some(note) = &batt.note {
        if !batt.inconsistent_reading {
            health_card = health_card.child(quiet_footnote(note.clone(), &theme));
        }
    }

    page = page.child(
        div()
            .flex()
            .flex_wrap()
            .gap_4()
            .w_full()
            .child(charge_card)
            .child(health_card),
    );

    // Smooth GPU Correlation Charts (Discharge vs CPU & GPU load)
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
        div()
            .flex()
            .flex_col()
            .gap_3()
            .w_full()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .px_1()
                    .child(micro_heading("DISCHARGE & WORKLOAD CORRELATION", &theme))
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
                                "Concurrent CPU Load (%)",
                                &cpu_history,
                                theme.chart_cpu,
                                115.0,
                                Some(100.0),
                                &theme,
                            )),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(280.0))
                            .child(history_chart(
                                "Concurrent GPU Load (%)",
                                &gpu_history,
                                theme.chart_gpu,
                                115.0,
                                Some(100.0),
                                &theme,
                            )),
                    ),
            )
            .child(quiet_footnote(
                "Observed correlation over the selected window; app or CPU/GPU activity does not prove battery drain causation (display brightness, radios, and peripherals also draw power).",
                &theme,
            )),
    );

    page = page.child(render_power_summary(&snap, &theme));
    page.into_any_element()
}
