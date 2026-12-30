//! Overview dashboard page: profile-ordered 5 core telemetry cards, Explain My PC 60m strip,
//! top CPU/RAM processes, and degraded collector notices.

use gpui::{div, prelude::*, px, AnyElement, Context, Div, FontWeight, Window};

use crate::models::{Availability, HardwareSnapshot, HealthStatus, InsightCategory, ViewProfile};
use crate::ui::app::HardwareScopeApp;
use crate::ui::components::{
    format_bytes, format_bytes_opt, format_percent, format_temp, format_watts, info_banner,
    metric_card_shell, progress_bar, section_header, severity_badge, status_badge,
    unavailable_label,
};
use crate::ui::pages::{
    action_button, card, charging_state_label, loading_placeholder, pill_button,
    power_source_label, profile_description, profile_label, subcard,
};
use crate::ui::state::NavRoute;
use crate::ui::theme::ThemePalette;

#[derive(Clone, Copy)]
enum CoreCardKind {
    Cpu,
    Gpu,
    Ram,
    Storage,
    Battery,
}

fn card_order_for_profile(profile: ViewProfile) -> [CoreCardKind; 5] {
    match profile {
        ViewProfile::Everyday => [
            CoreCardKind::Cpu,
            CoreCardKind::Ram,
            CoreCardKind::Storage,
            CoreCardKind::Gpu,
            CoreCardKind::Battery,
        ],
        ViewProfile::Laptop => [
            CoreCardKind::Battery,
            CoreCardKind::Cpu,
            CoreCardKind::Ram,
            CoreCardKind::Storage,
            CoreCardKind::Gpu,
        ],
        ViewProfile::Gaming => [
            CoreCardKind::Gpu,
            CoreCardKind::Cpu,
            CoreCardKind::Ram,
            CoreCardKind::Storage,
            CoreCardKind::Battery,
        ],
        ViewProfile::Storage => [
            CoreCardKind::Storage,
            CoreCardKind::Ram,
            CoreCardKind::Cpu,
            CoreCardKind::Gpu,
            CoreCardKind::Battery,
        ],
        ViewProfile::Developer => [
            CoreCardKind::Cpu,
            CoreCardKind::Ram,
            CoreCardKind::Storage,
            CoreCardKind::Gpu,
            CoreCardKind::Battery,
        ],
    }
}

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

fn render_core_card(
    kind: CoreCardKind,
    snap: &HardwareSnapshot,
    profile: ViewProfile,
    theme: ThemePalette,
    cx: &mut Context<HardwareScopeApp>,
) -> AnyElement {
    match kind {
        CoreCardKind::Cpu => {
            let val = format_percent(
                snap.cpu.total_usage_pct.value,
                snap.cpu.total_usage_pct.availability,
            );
            let sub = match profile {
                ViewProfile::Developer => format!(
                    "{} ({}C / {}T) · Temp: {}",
                    snap.cpu.model,
                    snap.cpu.cores,
                    snap.cpu.logical_processors,
                    format_temp(
                        snap.cpu.temperature_c.value,
                        snap.cpu.temperature_c.availability
                    )
                ),
                _ => format!(
                    "{} · {}C / {}T",
                    snap.cpu.model, snap.cpu.cores, snap.cpu.logical_processors
                ),
            };
            let pct = snap.cpu.total_usage_pct.value.unwrap_or(0.0);
            let mut el = metric_card_shell(
                "CPU",
                val,
                Some(sub),
                None,
                snap.cpu.total_usage_pct.availability,
                Some(&snap.cpu.source),
                theme.chart_cpu,
                &theme,
            );
            if snap.cpu.total_usage_pct.availability == Availability::Available
                && snap.cpu.total_usage_pct.value.is_some()
            {
                el = el.child(progress_bar(pct, theme.chart_cpu, 6.0, &theme));
            }
            el.id("overview-card-cpu")
                .flex_1()
                .min_w(px(230.0))
                .cursor_pointer()
                .hover(move |s| s.border_color(theme.accent))
                .on_click(cx.listener(|app, _ev, _window, cx| {
                    app.navigate(NavRoute::Cpu, cx);
                }))
                .into_any_element()
        }
        CoreCardKind::Gpu => {
            let primary_gpu = snap
                .gpus
                .iter()
                .find(|g| !g.is_integrated)
                .or_else(|| snap.gpus.first());

            let mut el = if let Some(gpu) = primary_gpu {
                let val =
                    format_percent(gpu.utilization_pct.value, gpu.utilization_pct.availability);
                let temp_str = format_temp(gpu.temperature_c.value, gpu.temperature_c.availability);
                let sub = if snap.gpus.len() > 1 {
                    format!(
                        "{} (+{} more) · Temp: {}",
                        gpu.name,
                        snap.gpus.len() - 1,
                        temp_str
                    )
                } else {
                    format!("{} · Temp: {}", gpu.name, temp_str)
                };
                let mut shell = metric_card_shell(
                    "GPU",
                    val,
                    Some(sub),
                    None,
                    gpu.utilization_pct.availability,
                    Some(&gpu.source),
                    theme.chart_gpu,
                    &theme,
                );
                if gpu.utilization_pct.availability == Availability::Available
                    && gpu.utilization_pct.value.is_some()
                {
                    shell = shell.child(progress_bar(
                        gpu.utilization_pct.value.unwrap_or(0.0),
                        theme.chart_gpu,
                        6.0,
                        &theme,
                    ));
                }
                shell
            } else {
                metric_card_shell(
                    "GPU",
                    unavailable_label(Availability::Unavailable),
                    Some("No GPU adapters reported".to_string()),
                    None,
                    Availability::Unavailable,
                    None,
                    theme.chart_gpu,
                    &theme,
                )
            };

            el = el.flex_1().min_w(px(230.0));
            el.id("overview-card-gpu")
                .cursor_pointer()
                .hover(move |s| s.border_color(theme.accent))
                .on_click(cx.listener(|app, _ev, _window, cx| {
                    app.navigate(NavRoute::Gpu, cx);
                }))
                .into_any_element()
        }
        CoreCardKind::Ram => {
            let val = format_percent(snap.ram.usage_pct.value, snap.ram.usage_pct.availability);
            let sub = format!(
                "{} used / {} total ({} avail)",
                format_bytes(snap.ram.used_bytes),
                format_bytes(snap.ram.total_bytes),
                format_bytes(snap.ram.available_bytes)
            );
            let mut el = metric_card_shell(
                "Memory (RAM)",
                val,
                Some(sub),
                None,
                snap.ram.usage_pct.availability,
                Some(&snap.ram.source),
                theme.chart_ram,
                &theme,
            );
            if snap.ram.usage_pct.availability == Availability::Available
                && snap.ram.usage_pct.value.is_some()
            {
                el = el.child(progress_bar(
                    snap.ram.usage_pct.value.unwrap_or(0.0),
                    theme.chart_ram,
                    6.0,
                    &theme,
                ));
            }
            el.id("overview-card-ram")
                .flex_1()
                .min_w(px(230.0))
                .cursor_pointer()
                .hover(move |s| s.border_color(theme.accent))
                .on_click(cx.listener(|app, _ev, _window, cx| {
                    app.navigate(NavRoute::Ram, cx);
                }))
                .into_any_element()
        }
        CoreCardKind::Storage => {
            let worst = worst_drive_health(snap);
            let drive_count = snap.drives.len();
            let vol_count = snap.volumes.len();
            let hottest = snap
                .drives
                .iter()
                .filter_map(|d| d.temperature_c.value)
                .fold(None::<f64>, |acc, v| Some(acc.map_or(v, |a| a.max(v))));
            let val = if drive_count == 0 {
                "No Drives".to_string()
            } else {
                format!(
                    "{drive_count} Drive{}",
                    if drive_count == 1 { "" } else { "s" }
                )
            };
            let temp_note = hottest
                .map(|t| format!("Peak {:.0} °C", t))
                .unwrap_or_else(|| "Temp unavailable".to_string());
            let sub = format!("{vol_count} mounted volume(s) · {temp_note}");
            let source = snap.drives.first().map(|d| d.source.as_str());
            let avail = snap
                .drives
                .first()
                .map(|d| d.availability)
                .unwrap_or(Availability::Unavailable);

            metric_card_shell(
                "Storage & SSD Health",
                val,
                Some(sub),
                Some(worst),
                avail,
                source,
                theme.chart_storage,
                &theme,
            )
            .id("overview-card-storage")
            .flex_1()
            .min_w(px(230.0))
            .cursor_pointer()
            .hover(move |s| s.border_color(theme.accent))
            .on_click(cx.listener(|app, _ev, _window, cx| {
                app.navigate(NavRoute::Storage, cx);
            }))
            .into_any_element()
        }
        CoreCardKind::Battery => {
            let mut el = if !snap.battery.present {
                metric_card_shell(
                    "Battery & Power",
                    "AC Only",
                    Some(format!(
                        "No battery detected · {}",
                        power_source_label(snap.power.power_source)
                    )),
                    None,
                    Availability::Unsupported,
                    Some(&snap.battery.source),
                    theme.chart_battery,
                    &theme,
                )
            } else {
                let val = format_percent(
                    snap.battery.charge_pct.value,
                    snap.battery.charge_pct.availability,
                );
                let drain = format_watts(
                    snap.battery.discharge_rate_w.value,
                    snap.battery.discharge_rate_w.availability,
                );
                let sub = format!(
                    "{} · {} · Draw: {}",
                    power_source_label(snap.battery.power_source),
                    charging_state_label(snap.battery.charging_state),
                    drain
                );
                let mut shell = metric_card_shell(
                    "Battery & Power",
                    val,
                    Some(sub),
                    None,
                    snap.battery.charge_pct.availability,
                    Some(&snap.battery.source),
                    theme.chart_battery,
                    &theme,
                );
                if snap.battery.charge_pct.availability == Availability::Available
                    && snap.battery.charge_pct.value.is_some()
                {
                    shell = shell.child(progress_bar(
                        snap.battery.charge_pct.value.unwrap_or(0.0),
                        theme.chart_battery,
                        6.0,
                        &theme,
                    ));
                }
                shell
            };

            el = el.flex_1().min_w(px(230.0));
            el.id("overview-card-battery")
                .cursor_pointer()
                .hover(move |s| s.border_color(theme.accent))
                .on_click(cx.listener(|app, _ev, _window, cx| {
                    app.navigate(NavRoute::Battery, cx);
                }))
                .into_any_element()
        }
    }
}

fn render_top_processes_column(
    title: &str,
    procs: &[crate::models::ProcessUsage],
    show_cpu_primary: bool,
    theme: &ThemePalette,
) -> Div {
    let mut box_div = card(theme).flex_1().min_w(px(300.0)).child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.text_primary)
                    .child(title.to_string()),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(theme.text_muted)
                    .child(if show_cpu_primary { "CPU %" } else { "Memory" }),
            ),
    );

    if procs.is_empty() {
        box_div = box_div.child(
            div()
                .text_xs()
                .text_color(theme.text_muted)
                .py_2()
                .child("No process telemetry available."),
        );
    } else {
        for p in procs.iter().take(6) {
            let primary_str = if show_cpu_primary {
                p.cpu_usage_pct
                    .map(|v| format!("{v:.1}%"))
                    .unwrap_or_else(|| "—".to_string())
            } else {
                format_bytes_opt(p.memory_bytes, Availability::Available)
            };
            let secondary_str = if show_cpu_primary {
                p.memory_bytes
                    .map(format_bytes)
                    .unwrap_or_else(|| "—".to_string())
            } else {
                p.cpu_usage_pct
                    .map(|v| format!("{v:.1}% CPU"))
                    .unwrap_or_else(|| "—".to_string())
            };

            box_div = box_div.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .py_1()
                    .border_b_1()
                    .border_color(theme.border)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .min_w(px(0.0))
                            .flex_1()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(theme.text_primary)
                                    .truncate()
                                    .child(p.name.clone()),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.text_muted)
                                    .child(format!("PID {}", p.pid)),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.text_muted)
                                    .child(secondary_str),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(if show_cpu_primary {
                                        theme.chart_cpu
                                    } else {
                                        theme.chart_ram
                                    })
                                    .child(primary_str),
                            ),
                    ),
            );
        }
    }

    box_div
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
    let order = card_order_for_profile(profile);

    let degraded_caps: Vec<String> = snap
        .capabilities
        .iter()
        .filter(|c| {
            matches!(
                c.availability,
                Availability::Error | Availability::PermissionRequired | Availability::Unsupported
            )
        })
        .map(|c| format!("{} ({})", c.name, unavailable_label(c.availability)))
        .collect();

    let mut page = div().flex().flex_col().gap_5().w_full();

    // Header + quick profile switcher
    const PROFILES: &[ViewProfile] = &[
        ViewProfile::Everyday,
        ViewProfile::Laptop,
        ViewProfile::Gaming,
        ViewProfile::Storage,
        ViewProfile::Developer,
    ];
    page = page.child(
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_3()
            .child(section_header(
                "System Overview",
                profile_description(profile),
                &theme,
            ))
            .child(div().flex().flex_wrap().items_center().gap_1().children(
                PROFILES.iter().copied().enumerate().map(|(idx, p)| {
                    pill_button(
                        ("overview-profile", idx),
                        profile_label(p),
                        p == profile,
                        &theme,
                    )
                    .on_click(cx.listener(move |app, _ev, _window, cx| {
                        app.set_profile(p, cx);
                    }))
                }),
            )),
    );

    // Degraded / unsupported collector notice
    if !snap.degraded_collectors.is_empty() || !degraded_caps.is_empty() {
        let body = if !snap.degraded_collectors.is_empty() {
            format!(
                "Some collectors are degraded or require optional permissions: {}. Affected readings are explicitly marked unavailable and never replaced with 0.",
                snap.degraded_collectors.join(", ")
            )
        } else {
            format!(
                "Partial hardware telemetry: {}. Click Sensors to inspect the full Hardware Capability Matrix.",
                degraded_caps.join(", ")
            )
        };
        page = page.child(
            div()
                .id("overview-degraded-notice")
                .cursor_pointer()
                .on_click(cx.listener(|app, _ev, _window, cx| {
                    app.navigate(NavRoute::Sensors, cx);
                }))
                .child(info_banner(
                    "Collector Capability Notice",
                    body,
                    theme.status_attention,
                    theme.status_attention_bg,
                    &theme,
                )),
        );
    }

    // Core 5 telemetry cards ordered by active profile
    let mut cards_grid = div().flex().flex_wrap().gap_4().w_full();
    for kind in order {
        cards_grid = cards_grid.child(render_core_card(kind, &snap, profile, theme, cx));
    }
    page = page.child(cards_grid);

    // Explain My PC 60-min highlight strip
    let mut explain_card = card(&theme).child(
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
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .text_base()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.text_primary)
                                    .child("Explain My PC — Last 60 Minutes"),
                            )
                            .child(status_badge(
                                if explain.insights.is_empty() {
                                    HealthStatus::Normal
                                } else {
                                    HealthStatus::Attention
                                },
                                Some(&format!("{} insight(s)", explain.insights.len())),
                                &theme,
                            )),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.text_secondary)
                            .child(explain.summary.clone()),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        action_button("overview-open-explain", "Full Report", false, &theme)
                            .on_click(cx.listener(|app, _ev, _window, cx| {
                                app.navigate(NavRoute::Explain, cx);
                            })),
                    )
                    .child(
                        action_button("overview-open-export", "Export Report", true, &theme)
                            .on_click(cx.listener(|app, _ev, _window, cx| {
                                app.open_export_modal(cx);
                            })),
                    ),
            ),
    );

    if explain.insights.is_empty() {
        explain_card = explain_card.child(
            subcard(&theme).child(
                div()
                    .text_xs()
                    .text_color(theme.text_secondary)
                    .child("System telemetry stayed within normal thresholds over the last 60 minutes. No sustained workload or hardware alerts were triggered."),
            ),
        );
    } else {
        let mut strip = div().flex().flex_wrap().gap_3().w_full();
        for insight in explain.insights.iter().take(3) {
            let cat_tag = match insight.category {
                InsightCategory::Workload => "Workload",
                InsightCategory::HardwareHealth => "Hardware Health",
            };
            strip = strip.child(
                subcard(&theme)
                    .flex_1()
                    .min_w(px(260.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(severity_badge(insight.severity, &theme))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.text_muted)
                                    .child(format!("{cat_tag} · {}", insight.time_range)),
                            ),
                    )
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text_primary)
                            .child(insight.title.clone()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.text_secondary)
                            .child(insight.explanation.clone()),
                    ),
            );
        }
        explain_card = explain_card.child(strip);
    }
    page = page.child(explain_card);

    // Top CPU & RAM processes summary
    page = page.child(
        div()
            .flex()
            .flex_wrap()
            .gap_4()
            .w_full()
            .child(render_top_processes_column(
                "Top CPU Consumers",
                &snap.cpu.top_processes,
                true,
                &theme,
            ))
            .child(render_top_processes_column(
                "Top Memory Consumers",
                &snap.ram.top_processes,
                false,
                &theme,
            )),
    );

    page.into_any_element()
}
