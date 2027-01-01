//! Overview dashboard page: asymmetric native hardware instrument layout surfacing
//! Battery Health %, Storage Health/Temp/Wear, Thermals & Power, live CPU/GPU sparklines,
//! Memory DIMMs, Volumes, Top Processes, and quiet Explain My PC findings directly on launch.

use gpui::{div, prelude::*, px, AnyElement, Context, Div, FontWeight, Window};

use crate::models::{
    Availability, ComponentType, HardwareSnapshot, HealthStatus, InsightCategory, ViewProfile,
};
use crate::ui::app::HardwareScopeApp;
use crate::ui::components::{
    format_bytes, format_bytes_opt, format_clock_mhz, format_duration_mins, format_percent,
    format_reading, format_temp, format_watts, mini_sparkline, progress_bar, severity_badge,
    status_badge, unavailable_label,
};
use crate::ui::pages::{
    action_button, card, charging_state_label, format_dimm_summary, format_wh_pair,
    loading_placeholder, micro_heading, power_source_label, profile_label, query_history,
    stat_cell,
};
use crate::ui::state::NavRoute;
use crate::ui::theme::ThemePalette;

fn worst_drive_health(snap: &HardwareSnapshot) -> HealthStatus {
    if snap.drives.is_empty() {
        return HealthStatus::Unknown;
    }
    if snap
        .drives
        .iter()
        .any(|d| d.health_status == HealthStatus::Warning)
    {
        HealthStatus::Warning
    } else if snap
        .drives
        .iter()
        .any(|d| d.health_status == HealthStatus::Attention)
    {
        HealthStatus::Attention
    } else if snap
        .drives
        .iter()
        .all(|d| d.health_status == HealthStatus::Normal)
    {
        HealthStatus::Normal
    } else {
        HealthStatus::Unknown
    }
}

fn battery_health_status(snap: &HardwareSnapshot) -> HealthStatus {
    if !snap.battery.present {
        return HealthStatus::Unknown;
    }
    if snap.battery.inconsistent_reading {
        return HealthStatus::Warning;
    }
    match snap.battery.capacity_health_pct.value {
        Some(pct) if pct >= 80.0 => HealthStatus::Normal,
        Some(pct) if pct >= 60.0 => HealthStatus::Attention,
        Some(_) => HealthStatus::Warning,
        None => HealthStatus::Unknown,
    }
}

/// Top "System Health at a Glance" 4-tile summary strip — surfaces health directly with zero clicks.
fn render_health_glance_strip(
    snap: &HardwareSnapshot,
    profile: ViewProfile,
    theme: ThemePalette,
    cx: &mut Context<HardwareScopeApp>,
) -> Div {
    let hover_border = theme.accent;

    // 1. Battery Health Glance Tile
    let batt = &snap.battery;
    let batt_status = battery_health_status(snap);
    let (batt_primary, batt_sub, batt_badge) = if !batt.present {
        (
            "AC Desktop".to_string(),
            format!(
                "{} · No internal battery",
                power_source_label(snap.power.power_source)
            ),
            status_badge(HealthStatus::Normal, Some("AC Only"), &theme),
        )
    } else {
        let health_val = if batt.capacity_health_pct.availability == Availability::Available {
            match batt.capacity_health_pct.value {
                Some(pct) if pct.is_finite() => format!("{pct:.0}% Health"),
                _ => "Health Unavailable".to_string(),
            }
        } else {
            unavailable_label(batt.capacity_health_pct.availability).to_string()
        };
        let wh_pair = format_wh_pair(&batt.full_charge_capacity_mwh, &batt.design_capacity_mwh);
        let cycles = if batt.cycle_count.availability == Availability::Available {
            batt.cycle_count
                .value
                .map(|c| format!(" · {:.0} cycles", c))
                .unwrap_or_default()
        } else {
            String::new()
        };
        let charge = format_percent(batt.charge_pct.value, batt.charge_pct.availability);
        let draw = if batt.discharge_rate_w.availability == Availability::Available
            && batt.discharge_rate_w.value.is_some()
        {
            format!(
                " · {}",
                format_watts(
                    batt.discharge_rate_w.value,
                    batt.discharge_rate_w.availability
                )
            )
        } else {
            String::new()
        };
        (
            health_val,
            format!(
                "{wh_pair}{cycles} · {charge} {}{draw}",
                charging_state_label(batt.charging_state)
            ),
            status_badge(batt_status, None, &theme),
        )
    };

    let tile_battery = div()
        .id("glance-battery")
        .flex()
        .flex_col()
        .gap_1()
        .flex_1()
        .min_w(px(210.0))
        .p_3()
        .rounded_lg()
        .bg(theme.bg_surface)
        .border_1()
        .border_color(if profile == ViewProfile::Laptop {
            theme.accent
        } else {
            theme.border
        })
        .cursor_pointer()
        .hover(move |s| s.border_color(hover_border))
        .on_click(cx.listener(|app, _ev, _window, cx| {
            app.navigate(NavRoute::Battery, cx);
        }))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(micro_heading("BATTERY HEALTH", &theme))
                .child(batt_badge),
        )
        .child(
            div()
                .text_lg()
                .font_weight(FontWeight::BOLD)
                .text_color(theme.text_primary)
                .child(batt_primary),
        )
        .child(
            div()
                .text_xs()
                .text_color(theme.text_secondary)
                .truncate()
                .child(batt_sub),
        );

    // 2. Storage Health Glance Tile
    let worst_storage = worst_drive_health(snap);
    let primary_drive = snap.drives.first();
    let total_free: u64 = snap.volumes.iter().map(|v| v.free_bytes).sum();
    let storage_primary = match worst_storage {
        HealthStatus::Normal => "Healthy".to_string(),
        HealthStatus::Attention => "Attention".to_string(),
        HealthStatus::Warning => "Warning".to_string(),
        HealthStatus::Unknown => "Unreported".to_string(),
    };
    let storage_sub = if let Some(d) = primary_drive {
        let mut parts = Vec::new();
        if d.temperature_c.availability == Availability::Available
            && d.temperature_c.value.is_some()
        {
            parts.push(format_temp(
                d.temperature_c.value,
                d.temperature_c.availability,
            ));
        }
        if d.wear_pct.availability == Availability::Available && d.wear_pct.value.is_some() {
            parts.push(format!(
                "{} wear",
                format_percent(d.wear_pct.value, d.wear_pct.availability)
            ));
        }
        if total_free > 0 {
            parts.push(format!("{} free", format_bytes(total_free)));
        }
        if parts.is_empty() {
            format!("{} drive(s) detected", snap.drives.len())
        } else {
            parts.join(" · ")
        }
    } else if total_free > 0 {
        format!(
            "{} free across {} vol",
            format_bytes(total_free),
            snap.volumes.len()
        )
    } else {
        "No physical drives enumerated".to_string()
    };

    let tile_storage = div()
        .id("glance-storage")
        .flex()
        .flex_col()
        .gap_1()
        .flex_1()
        .min_w(px(210.0))
        .p_3()
        .rounded_lg()
        .bg(theme.bg_surface)
        .border_1()
        .border_color(if profile == ViewProfile::Storage {
            theme.accent
        } else {
            theme.border
        })
        .cursor_pointer()
        .hover(move |s| s.border_color(hover_border))
        .on_click(cx.listener(|app, _ev, _window, cx| {
            app.navigate(NavRoute::Storage, cx);
        }))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(micro_heading("STORAGE HEALTH", &theme))
                .child(status_badge(worst_storage, None, &theme)),
        )
        .child(
            div()
                .text_lg()
                .font_weight(FontWeight::BOLD)
                .text_color(theme.text_primary)
                .child(storage_primary),
        )
        .child(
            div()
                .text_xs()
                .text_color(theme.text_secondary)
                .truncate()
                .child(storage_sub),
        );

    // 3. Thermals & Power Glance Tile
    let gpu_temp = snap
        .gpus
        .iter()
        .filter_map(|g| {
            (g.temperature_c.availability == Availability::Available)
                .then_some(g.temperature_c.value)
                .flatten()
        })
        .fold(None::<f64>, |acc, v| Some(acc.map_or(v, |a| a.max(v))));
    let drive_temp = snap
        .drives
        .iter()
        .filter_map(|d| {
            (d.temperature_c.availability == Availability::Available)
                .then_some(d.temperature_c.value)
                .flatten()
        })
        .fold(None::<f64>, |acc, v| Some(acc.map_or(v, |a| a.max(v))));
    let cpu_temp = (snap.cpu.temperature_c.availability == Availability::Available)
        .then_some(snap.cpu.temperature_c.value)
        .flatten();

    let mut temp_parts = Vec::new();
    if let Some(t) = cpu_temp {
        temp_parts.push(format!("CPU {t:.0}°C"));
    }
    if let Some(t) = gpu_temp {
        temp_parts.push(format!("GPU {t:.0}°C"));
    }
    if let Some(t) = drive_temp {
        temp_parts.push(format!("SSD {t:.0}°C"));
    }
    let thermal_primary = if !temp_parts.is_empty() {
        temp_parts[0].clone()
    } else {
        "Sensors Idle".to_string()
    };

    let mut power_parts = Vec::new();
    if temp_parts.len() > 1 {
        power_parts.extend(temp_parts[1..].iter().cloned());
    }
    if snap.power.battery_discharge_w.availability == Availability::Available {
        if let Some(w) = snap.power.battery_discharge_w.value {
            power_parts.push(format!("Draw {w:.1}W"));
        }
    } else if snap.power.gpu_total_w.availability == Availability::Available {
        if let Some(w) = snap.power.gpu_total_w.value {
            power_parts.push(format!("GPU {w:.1}W"));
        }
    } else if snap.power.cpu_package_w.availability == Availability::Available {
        if let Some(w) = snap.power.cpu_package_w.value {
            power_parts.push(format!("CPU {w:.1}W"));
        }
    }
    let thermal_sub = if power_parts.is_empty() {
        format!(
            "{} · {} sensor channels",
            power_source_label(snap.power.power_source),
            snap.sensors.len()
        )
    } else {
        power_parts.join(" · ")
    };

    let max_temp = [cpu_temp, gpu_temp, drive_temp]
        .into_iter()
        .flatten()
        .fold(None::<f64>, |acc, v| Some(acc.map_or(v, |a| a.max(v))));
    let thermal_status = match max_temp {
        Some(t) if t >= 85.0 => HealthStatus::Warning,
        Some(t) if t >= 70.0 => HealthStatus::Attention,
        Some(_) => HealthStatus::Normal,
        None => HealthStatus::Unknown,
    };

    let tile_thermals = div()
        .id("glance-thermals")
        .flex()
        .flex_col()
        .gap_1()
        .flex_1()
        .min_w(px(210.0))
        .p_3()
        .rounded_lg()
        .bg(theme.bg_surface)
        .border_1()
        .border_color(if profile == ViewProfile::Gaming {
            theme.accent
        } else {
            theme.border
        })
        .cursor_pointer()
        .hover(move |s| s.border_color(hover_border))
        .on_click(cx.listener(|app, _ev, _window, cx| {
            app.navigate(NavRoute::Sensors, cx);
        }))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(micro_heading("THERMALS & POWER", &theme))
                .child(status_badge(thermal_status, None, &theme)),
        )
        .child(
            div()
                .text_lg()
                .font_weight(FontWeight::BOLD)
                .text_color(theme.text_primary)
                .child(thermal_primary),
        )
        .child(
            div()
                .text_xs()
                .text_color(theme.text_secondary)
                .truncate()
                .child(thermal_sub),
        );

    // 4. Hardware Status Glance Tile
    let active_collectors = snap
        .capabilities
        .iter()
        .filter(|c| c.availability == Availability::Available)
        .count();
    let total_collectors = snap.capabilities.len();
    let collector_status = if !snap.degraded_collectors.is_empty() {
        HealthStatus::Attention
    } else if total_collectors > 0 {
        HealthStatus::Normal
    } else {
        HealthStatus::Unknown
    };

    let tile_status = div()
        .id("glance-status")
        .flex()
        .flex_col()
        .gap_1()
        .flex_1()
        .min_w(px(210.0))
        .p_3()
        .rounded_lg()
        .bg(theme.bg_surface)
        .border_1()
        .border_color(theme.border)
        .cursor_pointer()
        .hover(move |s| s.border_color(hover_border))
        .on_click(cx.listener(|app, _ev, _window, cx| {
            app.navigate(NavRoute::Sensors, cx);
        }))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(micro_heading("HARDWARE STATUS", &theme))
                .child(status_badge(
                    collector_status,
                    Some(&format!("{active_collectors}/{total_collectors} active")),
                    &theme,
                )),
        )
        .child(
            div()
                .text_lg()
                .font_weight(FontWeight::BOLD)
                .text_color(theme.text_primary)
                .child(format!(
                    "{} / {}",
                    format_bytes(snap.ram.used_bytes),
                    format_bytes(snap.ram.total_bytes)
                )),
        )
        .child(
            div()
                .text_xs()
                .text_color(theme.text_secondary)
                .truncate()
                .child(format!(
                    "{} profile · {} RAM",
                    profile_label(profile),
                    format_percent(snap.ram.usage_pct.value, snap.ram.usage_pct.availability)
                )),
        );

    div()
        .flex()
        .flex_wrap()
        .gap_3()
        .w_full()
        .child(tile_battery)
        .child(tile_storage)
        .child(tile_thermals)
        .child(tile_status)
}

/// Hero CPU instrument card (clickable -> Cpu) with direct clocks/temp + live sparkline.
fn render_cpu_hero_card(
    snap: &HardwareSnapshot,
    cpu_history: &crate::models::HistorySeries,
    theme: ThemePalette,
    cx: &mut Context<HardwareScopeApp>,
) -> AnyElement {
    let cpu = &snap.cpu;
    let util_val = format_percent(cpu.total_usage_pct.value, cpu.total_usage_pct.availability);
    let hover_border = theme.accent;

    let mut el = card(&theme).flex_1().min_w(px(360.0)).child(
        div()
            .flex()
            .items_start()
            .justify_between()
            .gap_3()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .min_w(px(0.0))
                    .flex_1()
                    .child(micro_heading("CPU", &theme))
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text_primary)
                            .truncate()
                            .child(cpu.model.clone()),
                    )
                    .child(div().text_xs().text_color(theme.text_muted).child(format!(
                        "{} cores / {} threads",
                        cpu.cores, cpu.logical_processors
                    ))),
            )
            .child(
                div()
                    .text_2xl()
                    .font_weight(FontWeight::BOLD)
                    .text_color(theme.text_primary)
                    .child(util_val),
            ),
    );

    if cpu.total_usage_pct.availability == Availability::Available
        && cpu.total_usage_pct.value.is_some()
    {
        el = el.child(progress_bar(
            cpu.total_usage_pct.value.unwrap_or(0.0),
            theme.chart_cpu,
            5.0,
            &theme,
        ));
    }

    el = el
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap_5()
                .pt_1()
                .child(stat_cell(
                    "Clock",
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
                )),
        )
        .child(mini_sparkline(cpu_history, theme.chart_cpu, 72.0, &theme));

    el.id("overview-card-cpu")
        .cursor_pointer()
        .hover(move |s| s.border_color(hover_border))
        .on_click(cx.listener(|app, _ev, _window, cx| {
            app.navigate(NavRoute::Cpu, cx);
        }))
        .into_any_element()
}

/// Hero GPU instrument card (clickable -> Gpu) with direct temp/VRAM/power/clock + live sparkline.
fn render_gpu_hero_card(
    snap: &HardwareSnapshot,
    gpu_history: &crate::models::HistorySeries,
    theme: ThemePalette,
    cx: &mut Context<HardwareScopeApp>,
) -> AnyElement {
    let primary_gpu = snap
        .gpus
        .iter()
        .find(|g| !g.is_integrated)
        .or_else(|| snap.gpus.first());
    let hover_border = theme.accent;

    let mut el = card(&theme).flex_1().min_w(px(360.0));

    if let Some(gpu) = primary_gpu {
        let extra = if snap.gpus.len() > 1 {
            let igpu_note = snap
                .gpus
                .iter()
                .filter(|g| g.id != gpu.id)
                .map(|g| if g.is_integrated { "iGPU" } else { "GPU" })
                .next()
                .unwrap_or("adapter");
            format!("{} · +{} {igpu_note}", gpu.vendor, snap.gpus.len() - 1)
        } else {
            format!(
                "{} · {}",
                gpu.vendor,
                if gpu.is_integrated {
                    "Integrated"
                } else {
                    "Dedicated"
                }
            )
        };

        let util_val = format_percent(gpu.utilization_pct.value, gpu.utilization_pct.availability);

        let vram_pct = match (
            gpu.vram_used_mb.availability,
            gpu.vram_used_mb.value,
            gpu.vram_total_mb.availability,
            gpu.vram_total_mb.value,
        ) {
            (Availability::Available, Some(u), Availability::Available, Some(t)) if t > 0.0 => {
                Some(((u / t) * 100.0).clamp(0.0, 100.0))
            }
            _ => None,
        };
        let vram_str = match (
            gpu.vram_used_mb.availability,
            gpu.vram_used_mb.value,
            gpu.vram_total_mb.availability,
            gpu.vram_total_mb.value,
        ) {
            (Availability::Available, Some(u), Availability::Available, Some(t)) if t > 0.0 => {
                format!("{:.1} / {:.1} GB", u / 1024.0, t / 1024.0)
            }
            (_, None, Availability::Available, Some(t)) if t > 0.0 => {
                format!("{:.1} GB total", t / 1024.0)
            }
            _ => unavailable_label(gpu.vram_used_mb.availability).to_string(),
        };

        el = el.child(
            div()
                .flex()
                .items_start()
                .justify_between()
                .gap_3()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .min_w(px(0.0))
                        .flex_1()
                        .child(micro_heading("GPU", &theme))
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.text_primary)
                                .truncate()
                                .child(gpu.name.clone()),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.text_muted)
                                .child(format!("{extra} · {}", gpu.source)),
                        ),
                )
                .child(
                    div()
                        .text_2xl()
                        .font_weight(FontWeight::BOLD)
                        .text_color(
                            if gpu.utilization_pct.availability == Availability::Available {
                                theme.text_primary
                            } else {
                                theme.text_muted
                            },
                        )
                        .child(util_val),
                ),
        );

        if let Some(pct) = vram_pct {
            el = el.child(progress_bar(pct, theme.chart_gpu, 5.0, &theme));
        } else if gpu.utilization_pct.availability == Availability::Available
            && gpu.utilization_pct.value.is_some()
        {
            el = el.child(progress_bar(
                gpu.utilization_pct.value.unwrap_or(0.0),
                theme.chart_gpu,
                5.0,
                &theme,
            ));
        }

        el = el
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_4()
                    .pt_1()
                    .child(stat_cell(
                        "Temp",
                        format_temp(gpu.temperature_c.value, gpu.temperature_c.availability),
                        if gpu.temperature_c.availability == Availability::Available {
                            theme.text_primary
                        } else {
                            theme.text_muted
                        },
                        &theme,
                    ))
                    .child(stat_cell(
                        "VRAM",
                        vram_str,
                        if gpu.vram_used_mb.availability == Availability::Available
                            || gpu.vram_total_mb.availability == Availability::Available
                        {
                            theme.text_primary
                        } else {
                            theme.text_muted
                        },
                        &theme,
                    ))
                    .child(stat_cell(
                        "Power",
                        format_watts(gpu.power_w.value, gpu.power_w.availability),
                        if gpu.power_w.availability == Availability::Available {
                            theme.text_primary
                        } else {
                            theme.text_muted
                        },
                        &theme,
                    ))
                    .child(stat_cell(
                        "Clock",
                        format_clock_mhz(gpu.clock_mhz.value, gpu.clock_mhz.availability),
                        if gpu.clock_mhz.availability == Availability::Available {
                            theme.text_primary
                        } else {
                            theme.text_muted
                        },
                        &theme,
                    )),
            )
            .child(mini_sparkline(gpu_history, theme.chart_gpu, 72.0, &theme));
    } else {
        el = el.child(micro_heading("GPU", &theme)).child(
            div()
                .text_sm()
                .text_color(theme.text_muted)
                .child("No graphics adapters reported."),
        );
    }

    el.id("overview-card-gpu")
        .cursor_pointer()
        .hover(move |s| s.border_color(hover_border))
        .on_click(cx.listener(|app, _ev, _window, cx| {
            app.navigate(NavRoute::Gpu, cx);
        }))
        .into_any_element()
}

/// Secondary Memory instrument card (clickable -> Ram) with DIMMs & top consumer directly shown.
fn render_memory_card(
    snap: &HardwareSnapshot,
    theme: ThemePalette,
    cx: &mut Context<HardwareScopeApp>,
) -> AnyElement {
    let ram = &snap.ram;
    let hover_border = theme.accent;
    let pct = ram.usage_pct.value.unwrap_or(0.0);
    let dimm_summary = format_dimm_summary(&ram.modules);
    let top_app = ram.top_processes.first().map(|p| {
        let mem = p
            .memory_bytes
            .map(format_bytes)
            .unwrap_or_else(|| "—".to_string());
        format!("{} ({mem})", p.name)
    });

    let commit_str = match (
        ram.committed_bytes.availability,
        ram.committed_bytes.value,
        ram.commit_limit_bytes.availability,
        ram.commit_limit_bytes.value,
    ) {
        (Availability::Available, Some(u), Availability::Available, Some(l)) if l > 0.0 => {
            format!(
                "{} / {}",
                format_bytes(u.max(0.0) as u64),
                format_bytes(l.max(0.0) as u64)
            )
        }
        _ => unavailable_label(ram.committed_bytes.availability).to_string(),
    };

    let mut el =
        card(&theme)
            .flex_1()
            .min_w(px(260.0))
            .child(
                div()
                    .flex()
                    .items_start()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(micro_heading("MEMORY", &theme))
                            .child(div().text_xs().text_color(theme.text_secondary).child(
                                format!(
                                    "{} / {}",
                                    format_bytes(ram.used_bytes),
                                    format_bytes(ram.total_bytes)
                                ),
                            )),
                    )
                    .child(
                        div()
                            .text_2xl()
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme.text_primary)
                            .child(format_percent(
                                ram.usage_pct.value,
                                ram.usage_pct.availability,
                            )),
                    ),
            )
            .child(progress_bar(pct, theme.chart_ram, 5.0, &theme))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .pt_1()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .text_xs()
                            .child(div().text_color(theme.text_muted).child("Available"))
                            .child(
                                div()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(theme.text_primary)
                                    .child(format_bytes(ram.available_bytes)),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .text_xs()
                            .child(div().text_color(theme.text_muted).child("Committed"))
                            .child(
                                div()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(theme.text_secondary)
                                    .child(commit_str),
                            ),
                    ),
            );

    if let Some(dimms) = dimm_summary {
        el = el.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .text_xs()
                .child(div().text_color(theme.text_muted).child("Hardware"))
                .child(
                    div()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.text_primary)
                        .child(dimms),
                ),
        );
    }

    if let Some(app_line) = top_app {
        el = el.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .pt_1()
                .border_t_1()
                .border_color(theme.border)
                .text_xs()
                .child(div().text_color(theme.text_muted).child("Top app"))
                .child(
                    div()
                        .text_color(theme.text_secondary)
                        .truncate()
                        .child(app_line),
                ),
        );
    }

    el.id("overview-card-ram")
        .cursor_pointer()
        .hover(move |s| s.border_color(hover_border))
        .on_click(cx.listener(|app, _ev, _window, cx| {
            app.navigate(NavRoute::Ram, cx);
        }))
        .into_any_element()
}

/// Secondary Battery instrument card (clickable -> Battery) with Charge % AND Battery Health % side-by-side.
fn render_battery_card(
    snap: &HardwareSnapshot,
    theme: ThemePalette,
    cx: &mut Context<HardwareScopeApp>,
) -> AnyElement {
    let batt = &snap.battery;
    let hover_border = theme.accent;
    let health_status = battery_health_status(snap);

    let mut el = card(&theme).flex_1().min_w(px(260.0));

    if !batt.present {
        el = el
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(micro_heading("BATTERY & POWER", &theme))
                    .child(status_badge(
                        HealthStatus::Normal,
                        Some("AC Desktop"),
                        &theme,
                    )),
            )
            .child(
                div()
                    .text_xl()
                    .font_weight(FontWeight::BOLD)
                    .text_color(theme.text_primary)
                    .child("AC Only"),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(theme.text_secondary)
                    .child("No internal battery detected on this system."),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .pt_2()
                    .border_t_1()
                    .border_color(theme.border)
                    .text_xs()
                    .child(div().text_color(theme.text_muted).child("Power source"))
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme.text_primary)
                            .child(power_source_label(snap.power.power_source)),
                    ),
            );
    } else {
        let charge_str = format_percent(batt.charge_pct.value, batt.charge_pct.availability);
        let health_label = if batt.capacity_health_pct.availability == Availability::Available {
            match batt.capacity_health_pct.value {
                Some(pct) if pct.is_finite() => format!("{pct:.0}% Health"),
                _ => "Health N/A".to_string(),
            }
        } else {
            unavailable_label(batt.capacity_health_pct.availability).to_string()
        };
        let remaining = if batt.remaining_minutes.availability == Availability::Available {
            format_duration_mins(
                batt.remaining_minutes
                    .value
                    .filter(|v| v.is_finite() && *v >= 0.0)
                    .map(|v| v.round() as u32),
            )
        } else {
            "—".to_string()
        };

        el =
            el.child(
                div()
                    .flex()
                    .items_start()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(micro_heading("BATTERY", &theme))
                            .child(div().text_xs().text_color(theme.text_secondary).child(
                                format!(
                                    "{} · {}",
                                    power_source_label(batt.power_source),
                                    charging_state_label(batt.charging_state)
                                ),
                            )),
                    )
                    .child(status_badge(health_status, Some(&health_label), &theme)),
            );

        el = el.child(
            div()
                .flex()
                .items_end()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .text_2xl()
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme.text_primary)
                        .child(charge_str),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.text_secondary)
                        .child(format!(
                            "Draw: {}",
                            format_watts(
                                batt.discharge_rate_w.value,
                                batt.discharge_rate_w.availability
                            )
                        )),
                ),
        );

        if batt.charge_pct.availability == Availability::Available
            && batt.charge_pct.value.is_some()
        {
            el = el.child(progress_bar(
                batt.charge_pct.value.unwrap_or(0.0),
                theme.chart_battery,
                5.0,
                &theme,
            ));
        }

        el = el.child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .pt_1()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .text_xs()
                        .child(div().text_color(theme.text_muted).child("Full / Design"))
                        .child(
                            div()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme.text_primary)
                                .child(format_wh_pair(
                                    &batt.full_charge_capacity_mwh,
                                    &batt.design_capacity_mwh,
                                )),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .text_xs()
                        .child(div().text_color(theme.text_muted).child("Cycle count"))
                        .child(
                            div()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme.text_primary)
                                .child(format_reading(&batt.cycle_count)),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .text_xs()
                        .child(div().text_color(theme.text_muted).child("Time remaining"))
                        .child(
                            div()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme.text_secondary)
                                .child(remaining),
                        ),
                ),
        );
    }

    el.id("overview-card-battery")
        .cursor_pointer()
        .hover(move |s| s.border_color(hover_border))
        .on_click(cx.listener(|app, _ev, _window, cx| {
            app.navigate(NavRoute::Battery, cx);
        }))
        .into_any_element()
}

/// Secondary Storage instrument card (clickable -> Storage) with drive health/temp/wear + live volume bars.
fn render_storage_card(
    snap: &HardwareSnapshot,
    theme: ThemePalette,
    cx: &mut Context<HardwareScopeApp>,
) -> AnyElement {
    let hover_border = theme.accent;
    let worst = worst_drive_health(snap);
    let primary = snap.drives.first();

    let mut el = card(&theme).flex_1().min_w(px(260.0)).child(
        div()
            .flex()
            .items_start()
            .justify_between()
            .gap_2()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .min_w(px(0.0))
                    .flex_1()
                    .child(micro_heading("STORAGE", &theme))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text_primary)
                            .truncate()
                            .child(
                                primary
                                    .map(|d| d.model.clone())
                                    .unwrap_or_else(|| "Mounted Volumes".to_string()),
                            ),
                    ),
            )
            .child(status_badge(worst, None, &theme)),
    );

    if let Some(d) = primary {
        el = el.child(
            div()
                .flex()
                .items_center()
                .gap_4()
                .child(stat_cell(
                    "Temp",
                    format_temp(d.temperature_c.value, d.temperature_c.availability),
                    if d.temperature_c.availability == Availability::Available {
                        theme.text_primary
                    } else {
                        theme.text_muted
                    },
                    &theme,
                ))
                .child(stat_cell(
                    "Wear",
                    format_percent(d.wear_pct.value, d.wear_pct.availability),
                    if d.wear_pct.availability == Availability::Available {
                        theme.text_primary
                    } else {
                        theme.text_muted
                    },
                    &theme,
                ))
                .child(stat_cell(
                    "Drives",
                    format!("{}", snap.drives.len()),
                    theme.text_secondary,
                    &theme,
                )),
        );
    }

    // Mounted volume usage bars directly visible on Overview
    if !snap.volumes.is_empty() {
        let mut vol_list = div()
            .flex()
            .flex_col()
            .gap_2()
            .pt_2()
            .border_t_1()
            .border_color(theme.border);
        for vol in snap.volumes.iter().take(4) {
            let used_pct = if vol.total_bytes > 0 {
                (vol.used_bytes as f64 / vol.total_bytes as f64) * 100.0
            } else {
                0.0
            };
            let free_pct = (100.0 - used_pct).max(0.0);
            let bar_color = if free_pct < 10.0 {
                theme.status_warning
            } else if free_pct < 15.0 {
                theme.status_attention
            } else {
                theme.chart_storage
            };
            vol_list = vol_list.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .text_xs()
                            .child(
                                div()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(theme.text_primary)
                                    .child(vol.mount_point.clone()),
                            )
                            .child(div().text_color(theme.text_secondary).child(format!(
                                "{} free / {}",
                                format_bytes(vol.free_bytes),
                                format_bytes(vol.total_bytes)
                            ))),
                    )
                    .child(progress_bar(used_pct, bar_color, 4.0, &theme)),
            );
        }
        el = el.child(vol_list);
    }

    el.id("overview-card-storage")
        .cursor_pointer()
        .hover(move |s| s.border_color(hover_border))
        .on_click(cx.listener(|app, _ev, _window, cx| {
            app.navigate(NavRoute::Storage, cx);
        }))
        .into_any_element()
}

pub fn render(
    app: &mut HardwareScopeApp,
    _window: &mut Window,
    cx: &mut Context<HardwareScopeApp>,
) -> AnyElement {
    let theme = app.theme;
    let profile = app.ui.active_profile;
    let Some(snap) = app.snapshot.clone() else {
        return loading_placeholder("System Overview", &theme);
    };

    let explain = app.backend.explain_report(60);

    // Compact 15m live sparklines for Hero CPU & GPU cards
    let cpu_history = query_history(
        &app.backend,
        ComponentType::Cpu,
        Some("cpu".to_string()),
        "cpu_usage",
        15,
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
        15,
        "%",
    );

    let mut page = div().flex().flex_col().gap_4().w_full();

    // 1. Top "System Health at a Glance" Strip (ZERO clicks required!)
    page = page.child(render_health_glance_strip(&snap, profile, theme, cx));

    // 2. Hero Row (2-column asymmetric split: CPU & GPU — Gaming puts GPU first)
    let cpu_hero = render_cpu_hero_card(&snap, &cpu_history, theme, cx);
    let gpu_hero = render_gpu_hero_card(&snap, &gpu_history, theme, cx);
    let hero_row = if profile == ViewProfile::Gaming {
        div()
            .flex()
            .flex_wrap()
            .gap_4()
            .w_full()
            .child(gpu_hero)
            .child(cpu_hero)
    } else {
        div()
            .flex()
            .flex_wrap()
            .gap_4()
            .w_full()
            .child(cpu_hero)
            .child(gpu_hero)
    };
    page = page.child(hero_row);

    // 3. Secondary Row (3-column instrument cards: Memory, Battery, Storage — profile-aware priority)
    let mem_card = render_memory_card(&snap, theme, cx);
    let batt_card = render_battery_card(&snap, theme, cx);
    let stor_card = render_storage_card(&snap, theme, cx);
    let secondary_row = match profile {
        ViewProfile::Laptop => div()
            .flex()
            .flex_wrap()
            .gap_4()
            .w_full()
            .child(batt_card)
            .child(mem_card)
            .child(stor_card),
        ViewProfile::Storage => div()
            .flex()
            .flex_wrap()
            .gap_4()
            .w_full()
            .child(stor_card)
            .child(mem_card)
            .child(batt_card),
        _ => div()
            .flex()
            .flex_wrap()
            .gap_4()
            .w_full()
            .child(mem_card)
            .child(batt_card)
            .child(stor_card),
    };
    page = page.child(secondary_row);

    // 4. Bottom Row (2-column compact split: Top Processes + Concise Explain My PC)
    let mut top_procs_card = card(&theme)
        .flex_1()
        .min_w(px(340.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(micro_heading("TOP PROCESSES", &theme))
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.text_muted)
                        .child("CPU & Memory"),
                ),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap_5()
                .w_full()
                .child({
                    let mut col = div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .flex_1()
                        .min_w(px(150.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .pb_1()
                                .border_b_1()
                                .border_color(theme.border)
                                .text_xs()
                                .text_color(theme.text_muted)
                                .child("By CPU")
                                .child("CPU"),
                        );
                    for p in snap.cpu.top_processes.iter().take(5) {
                        col = col.child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .py(px(2.0))
                                .text_xs()
                                .child(
                                    div()
                                        .flex_1()
                                        .text_color(theme.text_primary)
                                        .truncate()
                                        .child(p.name.clone()),
                                )
                                .child(
                                    div()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(theme.chart_cpu)
                                        .child(
                                            p.cpu_usage_pct
                                                .map(|v| format!("{v:.1}%"))
                                                .unwrap_or_else(|| "—".to_string()),
                                        ),
                                ),
                        );
                    }
                    col
                })
                .child({
                    let mut col = div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .flex_1()
                        .min_w(px(150.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .pb_1()
                                .border_b_1()
                                .border_color(theme.border)
                                .text_xs()
                                .text_color(theme.text_muted)
                                .child("By Memory")
                                .child("RAM"),
                        );
                    for p in snap.ram.top_processes.iter().take(5) {
                        col = col.child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .py(px(2.0))
                                .text_xs()
                                .child(
                                    div()
                                        .flex_1()
                                        .text_color(theme.text_primary)
                                        .truncate()
                                        .child(p.name.clone()),
                                )
                                .child(
                                    div()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(theme.chart_ram)
                                        .child(format_bytes_opt(
                                            p.memory_bytes,
                                            Availability::Available,
                                        )),
                                ),
                        );
                    }
                    col
                }),
        );

    if snap.cpu.top_processes.is_empty() && snap.ram.top_processes.is_empty() {
        top_procs_card = top_procs_card.child(
            div()
                .text_xs()
                .text_color(theme.text_muted)
                .child("No process telemetry available."),
        );
    }

    // Concise Explain My PC panel (calm single line when healthy, clean findings list when present)
    let mut explain_panel =
        card(&theme).flex_1().min_w(px(320.0)).child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(micro_heading("EXPLAIN MY PC · 60M", &theme))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            action_button("overview-open-explain", "Details", false, &theme)
                                .on_click(cx.listener(|app, _ev, _window, cx| {
                                    app.navigate(NavRoute::Explain, cx);
                                })),
                        )
                        .child(
                            action_button("overview-open-export", "Export", false, &theme)
                                .on_click(cx.listener(|app, _ev, _window, cx| {
                                    app.open_export_modal(cx);
                                })),
                        ),
                ),
        );

    if explain.insights.is_empty() {
        explain_panel = explain_panel.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .py_2()
                .child(status_badge(HealthStatus::Normal, Some("Quiet"), &theme))
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.text_secondary)
                        .child("All readings within normal ranges over the last 60 minutes."),
                ),
        );
    } else {
        for insight in explain.insights.iter().take(4) {
            let cat = match insight.category {
                InsightCategory::Workload => "Workload",
                InsightCategory::HardwareHealth => "Health",
            };
            explain_panel = explain_panel.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .py_2()
                    .border_b_1()
                    .border_color(theme.border)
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
                                    .child(severity_badge(insight.severity, &theme))
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(theme.text_primary)
                                            .child(insight.title.clone()),
                                    ),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.text_muted)
                                    .child(format!("{cat} · {}", insight.time_range)),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.text_secondary)
                            .child(insight.explanation.clone()),
                    ),
            );
        }
    }

    page = page.child(
        div()
            .flex()
            .flex_wrap()
            .gap_4()
            .w_full()
            .child(top_procs_card)
            .child(explain_panel),
    );

    page.into_any_element()
}
