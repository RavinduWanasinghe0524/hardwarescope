//! Settings page: clean native preferences layout with segmented Theme & View Profile controls,
//! polling intervals, SQLite retention tiers, alert thresholds, Mini Widget controls (all 7 canonical metrics),
//! opt-in Start with Windows toggle, and local-only offline privacy box.

use gpui::{div, prelude::*, px, AnyElement, Context, Div, FontWeight, SharedString, Window};

use crate::models::{AppSettings, HealthStatus, ThemeMode, ViewProfile};
use crate::ui::app::HardwareScopeApp;
use crate::ui::components::status_badge;
use crate::ui::pages::{
    action_button, card, micro_heading, pill_button, profile_label, quiet_footnote, segmented_track,
};
use crate::ui::theme::ThemePalette;

const CANONICAL_WIDGET_METRICS: &[(&str, &str)] = &[
    ("cpu_usage", "CPU Usage"),
    ("ram_usage", "RAM Usage"),
    ("gpu_usage", "GPU Usage"),
    ("gpu_temp", "GPU Temp"),
    ("drive_temp", "Drive Temp"),
    ("battery_charge", "Battery %"),
    ("battery_health", "Battery Health"),
    ("battery_discharge", "Battery Draw"),
];

fn step_control_row(
    id_prefix: &'static str,
    label: impl Into<SharedString>,
    description: impl Into<SharedString>,
    value_text: impl Into<SharedString>,
    theme: ThemePalette,
    on_dec: impl Fn(&mut AppSettings) + 'static,
    on_inc: impl Fn(&mut AppSettings) + 'static,
    cx: &mut Context<HardwareScopeApp>,
) -> Div {
    let hover_bg = theme.bg_hover;
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_3()
        .py_2()
        .border_b_1()
        .border_color(theme.border)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .flex_1()
                .min_w(px(220.0))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.text_primary)
                        .child(label.into()),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.text_muted)
                        .child(description.into()),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .p(px(2.0))
                .rounded_md()
                .bg(theme.bg_surface_alt)
                .border_1()
                .border_color(theme.border)
                .child(
                    div()
                        .id((id_prefix, 0usize))
                        .w(px(24.0))
                        .h(px(22.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_sm()
                        .cursor_pointer()
                        .hover(move |s| s.bg(hover_bg))
                        .text_xs()
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme.text_secondary)
                        .child("−")
                        .on_click(cx.listener(move |app, _ev, _window, cx| {
                            let mut next = app.settings.clone();
                            on_dec(&mut next);
                            app.update_settings(next, cx);
                        })),
                )
                .child(
                    div()
                        .w(px(74.0))
                        .text_center()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text_primary)
                        .child(value_text.into()),
                )
                .child(
                    div()
                        .id((id_prefix, 1usize))
                        .w(px(24.0))
                        .h(px(22.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_sm()
                        .cursor_pointer()
                        .hover(move |s| s.bg(hover_bg))
                        .text_xs()
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme.text_secondary)
                        .child("+")
                        .on_click(cx.listener(move |app, _ev, _window, cx| {
                            let mut next = app.settings.clone();
                            on_inc(&mut next);
                            app.update_settings(next, cx);
                        })),
                ),
        )
}

fn toggle_row(
    id: &'static str,
    label: impl Into<SharedString>,
    description: impl Into<SharedString>,
    enabled: bool,
    theme: ThemePalette,
    on_toggle: impl Fn(&mut AppSettings) + 'static,
    cx: &mut Context<HardwareScopeApp>,
) -> Div {
    let hover_bg = if enabled {
        theme.accent_hover
    } else {
        theme.bg_hover
    };
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_3()
        .py_2()
        .border_b_1()
        .border_color(theme.border)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .flex_1()
                .min_w(px(220.0))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.text_primary)
                        .child(label.into()),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.text_muted)
                        .child(description.into()),
                ),
        )
        .child(
            div()
                .id(id)
                .px_3()
                .py(px(4.0))
                .rounded_md()
                .cursor_pointer()
                .border_1()
                .border_color(if enabled {
                    theme.accent
                } else {
                    theme.border_strong
                })
                .bg(if enabled {
                    theme.accent
                } else {
                    theme.bg_surface_alt
                })
                .hover(move |s| s.bg(hover_bg))
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(if enabled {
                    theme.text_on_accent
                } else {
                    theme.text_secondary
                })
                .child(if enabled { "On" } else { "Off" })
                .on_click(cx.listener(move |app, _ev, _window, cx| {
                    let mut next = app.settings.clone();
                    on_toggle(&mut next);
                    app.update_settings(next, cx);
                })),
        )
}

pub fn render(
    app: &mut HardwareScopeApp,
    _window: &mut Window,
    cx: &mut Context<HardwareScopeApp>,
) -> AnyElement {
    let theme = app.theme;
    let settings = app.settings.clone();
    let widget_open = app.ui.widget_open;

    let mut page = div().flex().flex_col().gap_4().w_full();

    // 1. Appearance & Default Profile
    const THEMES: &[(ThemeMode, &str)] = &[
        (ThemeMode::Dark, "Dark"),
        (ThemeMode::Light, "Light"),
        (ThemeMode::System, "System"),
    ];
    const PROFILES: &[ViewProfile] = &[
        ViewProfile::Everyday,
        ViewProfile::Laptop,
        ViewProfile::Gaming,
        ViewProfile::Storage,
        ViewProfile::Developer,
    ];

    page = page.child(
        card(&theme)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(micro_heading("APPEARANCE & PROFILE", &theme))
                    .child(
                        action_button("settings-reset-defaults", "Reset Defaults", false, &theme)
                            .on_click(cx.listener(|app, _ev, _window, cx| {
                                app.update_settings(AppSettings::default(), cx);
                            })),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .py_2()
                    .border_b_1()
                    .border_color(theme.border)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(theme.text_primary)
                                    .child("Theme"),
                            )
                            .child(div().text_xs().text_color(theme.text_muted).child(
                                "Obsidian dark, alabaster light, or follow Windows system theme",
                            )),
                    )
                    .child(
                        segmented_track(&theme).children(THEMES.iter().enumerate().map(
                            |(idx, (mode, label))| {
                                let mode = *mode;
                                pill_button(
                                    ("settings-theme", idx),
                                    *label,
                                    settings.theme == mode,
                                    &theme,
                                )
                                .on_click(cx.listener(
                                    move |app, _ev, _window, cx| {
                                        let mut next = app.settings.clone();
                                        next.theme = mode;
                                        app.update_settings(next, cx);
                                    },
                                ))
                            },
                        )),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .py_2()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(theme.text_primary)
                                    .child("Default View Profile"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.text_muted)
                                    .child("Sets Overview emphasis and card priority"),
                            ),
                    )
                    .child(segmented_track(&theme).flex_wrap().children(
                        PROFILES.iter().copied().enumerate().map(|(idx, p)| {
                            pill_button(
                                ("settings-profile", idx),
                                profile_label(p),
                                settings.active_profile == p,
                                &theme,
                            )
                            .on_click(cx.listener(
                                move |app, _ev, _window, cx| {
                                    app.set_profile(p, cx);
                                },
                            ))
                        }),
                    )),
            ),
    );

    // 2. Polling Intervals
    page = page.child(
        card(&theme)
            .child(micro_heading("POLLING INTERVALS", &theme))
            .child(step_control_row(
                "poll-cpu-ram",
                "CPU & RAM Polling",
                "Core telemetry & disk throughput interval (default 2s)",
                format!("{} s", settings.polling.cpu_ram_secs),
                theme,
                |s| s.polling.cpu_ram_secs = s.polling.cpu_ram_secs.saturating_sub(1).max(1),
                |s| s.polling.cpu_ram_secs = (s.polling.cpu_ram_secs + 1).min(60),
                cx,
            ))
            .child(step_control_row(
                "poll-gpu",
                "GPU Polling",
                "DXGI / NVML adapter telemetry interval (default 5s)",
                format!("{} s", settings.polling.gpu_secs),
                theme,
                |s| s.polling.gpu_secs = s.polling.gpu_secs.saturating_sub(1).max(1),
                |s| s.polling.gpu_secs = (s.polling.gpu_secs + 1).min(60),
                cx,
            ))
            .child(step_control_row(
                "poll-battery",
                "Battery Polling",
                "Charge, capacity, and discharge rate interval (default 15s)",
                format!("{} s", settings.polling.battery_secs),
                theme,
                |s| s.polling.battery_secs = s.polling.battery_secs.saturating_sub(5).max(5),
                |s| s.polling.battery_secs = (s.polling.battery_secs + 5).min(300),
                cx,
            ))
            .child(step_control_row(
                "poll-storage-health",
                "Storage SMART / NVMe Health",
                "Low-overhead drive health probe interval (default 15 min)",
                format!("{} min", settings.polling.storage_health_mins),
                theme,
                |s| {
                    s.polling.storage_health_mins =
                        s.polling.storage_health_mins.saturating_sub(5).max(5)
                },
                |s| s.polling.storage_health_mins = (s.polling.storage_health_mins + 5).min(120),
                cx,
            ))
            .child(toggle_row(
                "poll-reduce-hidden",
                "Reduce Polling When Hidden",
                "Slows background polling 3× when dashboard and mini widget are hidden",
                settings.polling.reduce_when_hidden,
                theme,
                |s| s.polling.reduce_when_hidden = !s.polling.reduce_when_hidden,
                cx,
            )),
    );

    // 3. SQLite Retention Tiers
    page = page.child(
        card(&theme)
            .child(micro_heading("SQLITE RETENTION TIERS", &theme))
            .child(step_control_row(
                "ret-raw",
                "Raw Samples",
                "High-resolution per-poll telemetry rows (default 24h)",
                format!("{} h", settings.retention.raw_hours),
                theme,
                |s| s.retention.raw_hours = s.retention.raw_hours.saturating_sub(6).max(6),
                |s| s.retention.raw_hours = (s.retention.raw_hours + 6).min(168),
                cx,
            ))
            .child(step_control_row(
                "ret-1m",
                "1-Minute Rollups",
                "Aggregated min/avg/max series (default 7d)",
                format!("{} d", settings.retention.minute_days),
                theme,
                |s| s.retention.minute_days = s.retention.minute_days.saturating_sub(1).max(1),
                |s| s.retention.minute_days = (s.retention.minute_days + 1).min(90),
                cx,
            ))
            .child(step_control_row(
                "ret-1h",
                "Hourly Rollups",
                "Long-term trend & session comparison archive (default 90d)",
                format!("{} d", settings.retention.hourly_days),
                theme,
                |s| s.retention.hourly_days = s.retention.hourly_days.saturating_sub(15).max(15),
                |s| s.retention.hourly_days = (s.retention.hourly_days + 15).min(365),
                cx,
            )),
    );

    // 4. Alert Thresholds & Cooldowns
    page = page.child(
        card(&theme)
            .child(micro_heading("ALERT THRESHOLDS & COOLDOWNS", &theme))
            .child(step_control_row(
                "alert-cpu-pct",
                "Sustained CPU High",
                "Alert when CPU load stays at or above this percentage",
                format!("{:.0}%", settings.alerts.cpu_high_pct),
                theme,
                |s| s.alerts.cpu_high_pct = (s.alerts.cpu_high_pct - 5.0).max(50.0),
                |s| s.alerts.cpu_high_pct = (s.alerts.cpu_high_pct + 5.0).min(100.0),
                cx,
            ))
            .child(step_control_row(
                "alert-cpu-dur",
                "Sustained CPU Duration",
                "Minimum continuous duration before firing alert",
                format!("{} s", settings.alerts.cpu_high_duration_secs),
                theme,
                |s| {
                    s.alerts.cpu_high_duration_secs =
                        s.alerts.cpu_high_duration_secs.saturating_sub(15).max(15)
                },
                |s| {
                    s.alerts.cpu_high_duration_secs =
                        (s.alerts.cpu_high_duration_secs + 15).min(600)
                },
                cx,
            ))
            .child(step_control_row(
                "alert-ram-pct",
                "Sustained RAM High",
                "Alert when physical RAM pressure stays at or above this level",
                format!("{:.0}%", settings.alerts.ram_high_pct),
                theme,
                |s| s.alerts.ram_high_pct = (s.alerts.ram_high_pct - 2.0).max(50.0),
                |s| s.alerts.ram_high_pct = (s.alerts.ram_high_pct + 2.0).min(98.0),
                cx,
            ))
            .child(step_control_row(
                "alert-ram-dur",
                "Sustained RAM Duration",
                "Minimum continuous high-RAM duration before alerting",
                format!("{} s", settings.alerts.ram_high_duration_secs),
                theme,
                |s| {
                    s.alerts.ram_high_duration_secs =
                        s.alerts.ram_high_duration_secs.saturating_sub(15).max(15)
                },
                |s| {
                    s.alerts.ram_high_duration_secs =
                        (s.alerts.ram_high_duration_secs + 15).min(600)
                },
                cx,
            ))
            .child(step_control_row(
                "alert-gpu-temp",
                "GPU High Temperature",
                "Sustained GPU thermal alert threshold",
                format!("{:.0} °C", settings.alerts.gpu_temp_high_c),
                theme,
                |s| s.alerts.gpu_temp_high_c = (s.alerts.gpu_temp_high_c - 5.0).max(60.0),
                |s| s.alerts.gpu_temp_high_c = (s.alerts.gpu_temp_high_c + 5.0).min(105.0),
                cx,
            ))
            .child(step_control_row(
                "alert-drive-temp",
                "Drive High Temperature",
                "SSD/NVMe thermal alert threshold",
                format!("{:.0} °C", settings.alerts.drive_temp_high_c),
                theme,
                |s| s.alerts.drive_temp_high_c = (s.alerts.drive_temp_high_c - 5.0).max(40.0),
                |s| s.alerts.drive_temp_high_c = (s.alerts.drive_temp_high_c + 5.0).min(85.0),
                cx,
            ))
            .child(step_control_row(
                "alert-batt-drain",
                "High Battery Discharge",
                "Observed battery discharge alert threshold",
                format!("{:.0} W", settings.alerts.battery_drain_high_w),
                theme,
                |s| s.alerts.battery_drain_high_w = (s.alerts.battery_drain_high_w - 5.0).max(10.0),
                |s| {
                    s.alerts.battery_drain_high_w = (s.alerts.battery_drain_high_w + 5.0).min(120.0)
                },
                cx,
            ))
            .child(step_control_row(
                "alert-cooldown",
                "Alert Cooldown",
                "Minimum time before the same alert rule fires again",
                format!("{} s", settings.alerts.cooldown_secs),
                theme,
                |s| s.alerts.cooldown_secs = s.alerts.cooldown_secs.saturating_sub(60).max(60),
                |s| s.alerts.cooldown_secs = (s.alerts.cooldown_secs + 60).min(3600),
                cx,
            )),
    );

    // 5. Desktop Mini Widget controls (all 7 canonical metrics)
    let widget_card =
        card(&theme)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child(micro_heading("DESKTOP MINI WIDGET", &theme))
                    .child(
                        action_button(
                            "settings-toggle-widget",
                            if widget_open {
                                "Close Mini Widget"
                            } else {
                                "Open Mini Widget"
                            },
                            !widget_open,
                            &theme,
                        )
                        .on_click(cx.listener(|app, _ev, _window, cx| {
                            app.toggle_mini_widget(cx);
                        })),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .py_2()
                    .border_b_1()
                    .border_color(theme.border)
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme.text_primary)
                            .child("Visible Widget Metrics"),
                    )
                    .child(div().flex().flex_wrap().gap_1().children(
                        CANONICAL_WIDGET_METRICS.iter().enumerate().map(
                            |(idx, (metric_id, label))| {
                                let metric_id_str = (*metric_id).to_string();
                                let active = settings.widget.metrics.iter().any(|m| m == metric_id);
                                pill_button(("widget-metric", idx), *label, active, &theme)
                                    .on_click(cx.listener(move |app, _ev, _window, cx| {
                                        let mut next = app.settings.clone();
                                        if let Some(pos) = next
                                            .widget
                                            .metrics
                                            .iter()
                                            .position(|m| m == &metric_id_str)
                                        {
                                            next.widget.metrics.remove(pos);
                                        } else {
                                            next.widget.metrics.push(metric_id_str.clone());
                                        }
                                        app.update_settings(next, cx);
                                    }))
                            },
                        ),
                    )),
            )
            .child(toggle_row(
                "widget-aot",
                "Always on Top",
                "Keep the floating mini widget above other windows",
                settings.widget.always_on_top,
                theme,
                |s| s.widget.always_on_top = !s.widget.always_on_top,
                cx,
            ))
            .child(toggle_row(
                "widget-lock",
                "Lock Position",
                "Prevent accidental dragging of the mini widget",
                settings.widget.locked,
                theme,
                |s| s.widget.locked = !s.widget.locked,
                cx,
            ))
            .child(step_control_row(
                "widget-opacity",
                "Widget Opacity",
                "Window transparency level (25% – 100%)",
                format!("{:.0}%", settings.widget.opacity * 100.0),
                theme,
                |s| {
                    s.widget.opacity =
                        (((s.widget.opacity - 0.05) * 100.0).round() / 100.0).clamp(0.25, 1.0)
                },
                |s| {
                    s.widget.opacity =
                        (((s.widget.opacity + 0.05) * 100.0).round() / 100.0).clamp(0.25, 1.0)
                },
                cx,
            ));
    page = page.child(widget_card);

    // 6. Windows Startup (Opt-in) & Local-Only Privacy Box
    page = page.child(
        card(&theme)
            .child(micro_heading("WINDOWS STARTUP & PRIVACY", &theme))
            .child(toggle_row(
                "settings-autostart",
                "Start with Windows (Opt-In)",
                "Writes only to HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run (no admin privileges). Off by default.",
                settings.start_with_windows,
                theme,
                |s| s.start_with_windows = !s.start_with_windows,
                cx,
            ))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .pt_2()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(3.0))
                            .flex_1()
                            .min_w(px(260.0))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(theme.text_primary)
                                            .child("Local-Only & Offline"),
                                    )
                                    .child(status_badge(
                                        HealthStatus::Normal,
                                        Some("Offline SQLite"),
                                        &theme,
                                    )),
                            )
                            .child(quiet_footnote(
                                "Zero network requests, zero cloud accounts, zero telemetry upload. Shared reports redact serial numbers and hostnames by default.",
                                &theme,
                            )),
                    )
                    .child(
                        action_button(
                            "settings-open-export",
                            "Export Redacted Report",
                            true,
                            &theme,
                        )
                        .on_click(cx.listener(|app, _ev, _window, cx| {
                            app.open_export_modal(cx);
                        })),
                    ),
            ),
    );

    page.into_any_element()
}
