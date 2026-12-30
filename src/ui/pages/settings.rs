//! Settings page: Theme selector, default View Profile, polling interval step controls,
//! SQLite retention tiers, alert thresholds & cooldowns, Mini Widget customization (all 7 canonical metrics),
//! opt-in Start with Windows toggle, and Local-Only / Offline Privacy box.

use gpui::{div, prelude::*, px, AnyElement, Context, Div, FontWeight, SharedString, Window};

use crate::models::{AppSettings, ThemeMode, ViewProfile};
use crate::ui::app::HardwareScopeApp;
use crate::ui::components::{info_banner, section_header};
use crate::ui::pages::{action_button, card, pill_button, profile_label, subcard};
use crate::ui::theme::ThemePalette;

const CANONICAL_WIDGET_METRICS: &[(&str, &str)] = &[
    ("cpu_usage", "CPU Usage"),
    ("ram_usage", "RAM Usage"),
    ("gpu_usage", "GPU Usage"),
    ("gpu_temp", "GPU Temp"),
    ("drive_temp", "Drive Temp"),
    ("battery_charge", "Battery %"),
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
                .min_w(px(200.0))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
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
                .gap_2()
                .child(
                    div()
                        .id((id_prefix, 0usize))
                        .w(px(28.0))
                        .h(px(26.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_md()
                        .cursor_pointer()
                        .bg(theme.bg_surface_alt)
                        .border_1()
                        .border_color(theme.border_strong)
                        .hover(move |s| s.bg(hover_bg))
                        .text_sm()
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme.text_primary)
                        .child("−")
                        .on_click(cx.listener(move |app, _ev, _window, cx| {
                            let mut next = app.settings.clone();
                            on_dec(&mut next);
                            app.update_settings(next, cx);
                        })),
                )
                .child(
                    div()
                        .w(px(86.0))
                        .text_center()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.accent)
                        .child(value_text.into()),
                )
                .child(
                    div()
                        .id((id_prefix, 1usize))
                        .w(px(28.0))
                        .h(px(26.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_md()
                        .cursor_pointer()
                        .bg(theme.bg_surface_alt)
                        .border_1()
                        .border_color(theme.border_strong)
                        .hover(move |s| s.bg(hover_bg))
                        .text_sm()
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme.text_primary)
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
                        .font_weight(FontWeight::SEMIBOLD)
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
            pill_button(
                id,
                if enabled { "Enabled" } else { "Disabled" },
                enabled,
                &theme,
            )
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

    let mut page = div().flex().flex_col().gap_5().w_full();

    page = page.child(
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_3()
            .child(section_header(
                "Settings",
                "All preferences are saved immediately to your local SQLite database",
                &theme,
            ))
            .child(
                action_button("settings-reset-defaults", "Reset Defaults", false, &theme).on_click(
                    cx.listener(|app, _ev, _window, cx| {
                        app.update_settings(AppSettings::default(), cx);
                    }),
                ),
            ),
    );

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

    page =
        page.child(
            card(&theme)
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text_primary)
                        .child("Appearance & View Profile"),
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
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(theme.text_primary)
                                        .child("Theme"),
                                )
                                .child(div().text_xs().text_color(theme.text_muted).child(
                                    "Dark slate, Light alabaster, or follow Windows system theme",
                                )),
                        )
                        .child(div().flex().items_center().gap_1().children(
                            THEMES.iter().enumerate().map(|(idx, (mode, label))| {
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
                            }),
                        )),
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
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(theme.text_primary)
                                        .child("Default View Profile"),
                                )
                                .child(div().text_xs().text_color(theme.text_muted).child(
                                    "Controls Overview card priority and telemetry emphasis",
                                )),
                        )
                        .child(div().flex().flex_wrap().items_center().gap_1().children(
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
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.text_primary)
                    .child("Polling Intervals"),
            )
            .child(step_control_row(
                "poll-cpu-ram",
                "CPU & RAM Polling Interval",
                "Fast core metrics & disk throughput interval (default 2s)",
                format!("{} s", settings.polling.cpu_ram_secs),
                theme,
                |s| s.polling.cpu_ram_secs = s.polling.cpu_ram_secs.saturating_sub(1).max(1),
                |s| s.polling.cpu_ram_secs = (s.polling.cpu_ram_secs + 1).min(60),
                cx,
            ))
            .child(step_control_row(
                "poll-gpu",
                "GPU Polling Interval",
                "DXGI / NVML adapter telemetry interval (default 5s)",
                format!("{} s", settings.polling.gpu_secs),
                theme,
                |s| s.polling.gpu_secs = s.polling.gpu_secs.saturating_sub(1).max(1),
                |s| s.polling.gpu_secs = (s.polling.gpu_secs + 1).min(60),
                cx,
            ))
            .child(step_control_row(
                "poll-battery",
                "Battery Polling Interval",
                "Win32 battery charge, capacity, and discharge rate (default 15s)",
                format!("{} s", settings.polling.battery_secs),
                theme,
                |s| s.polling.battery_secs = s.polling.battery_secs.saturating_sub(5).max(5),
                |s| s.polling.battery_secs = (s.polling.battery_secs + 5).min(300),
                cx,
            ))
            .child(step_control_row(
                "poll-storage-health",
                "Storage SMART / NVMe Health Interval",
                "Low-overhead drive health probe frequency (default 15 min)",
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
                "Automatically slows background polling by 3x when dashboard and mini widget are hidden",
                settings.polling.reduce_when_hidden,
                theme,
                |s| s.polling.reduce_when_hidden = !s.polling.reduce_when_hidden,
                cx,
            )),
    );

    // 3. SQLite Retention Tiers
    page = page.child(
        card(&theme)
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.text_primary)
                    .child("SQLite History Retention Tiers"),
            )
            .child(step_control_row(
                "ret-raw",
                "Raw Samples Retention",
                "High-resolution per-poll telemetry rows (default 24 hours)",
                format!("{} h", settings.retention.raw_hours),
                theme,
                |s| s.retention.raw_hours = s.retention.raw_hours.saturating_sub(6).max(6),
                |s| s.retention.raw_hours = (s.retention.raw_hours + 6).min(168),
                cx,
            ))
            .child(step_control_row(
                "ret-1m",
                "1-Minute Rollup Retention",
                "Medium-term aggregated min/avg/max series (default 7 days)",
                format!("{} d", settings.retention.minute_days),
                theme,
                |s| s.retention.minute_days = s.retention.minute_days.saturating_sub(1).max(1),
                |s| s.retention.minute_days = (s.retention.minute_days + 1).min(90),
                cx,
            ))
            .child(step_control_row(
                "ret-1h",
                "Hourly Rollup Retention",
                "Long-term trend and session comparison archive (default 90 days)",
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
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.text_primary)
                    .child("Alert Thresholds & Cooldowns"),
            )
            .child(step_control_row(
                "alert-cpu-pct",
                "Sustained CPU High Threshold",
                "Trigger workload insight when CPU stays above this percentage",
                format!("{:.0}%", settings.alerts.cpu_high_pct),
                theme,
                |s| s.alerts.cpu_high_pct = (s.alerts.cpu_high_pct - 5.0).max(50.0),
                |s| s.alerts.cpu_high_pct = (s.alerts.cpu_high_pct + 5.0).min(100.0),
                cx,
            ))
            .child(step_control_row(
                "alert-cpu-dur",
                "Sustained CPU Duration",
                "Minimum continuous high-CPU duration before alerting",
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
                "Sustained RAM High Threshold",
                "Trigger memory pressure alert when RAM stays above this percentage",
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
                "GPU High Temperature Threshold",
                "Alert when sustained GPU temperature reaches this level",
                format!("{:.0} °C", settings.alerts.gpu_temp_high_c),
                theme,
                |s| s.alerts.gpu_temp_high_c = (s.alerts.gpu_temp_high_c - 5.0).max(60.0),
                |s| s.alerts.gpu_temp_high_c = (s.alerts.gpu_temp_high_c + 5.0).min(105.0),
                cx,
            ))
            .child(step_control_row(
                "alert-drive-temp",
                "Drive High Temperature Threshold",
                "Alert when SSD/NVMe temperature reaches this level",
                format!("{:.0} °C", settings.alerts.drive_temp_high_c),
                theme,
                |s| s.alerts.drive_temp_high_c = (s.alerts.drive_temp_high_c - 5.0).max(40.0),
                |s| s.alerts.drive_temp_high_c = (s.alerts.drive_temp_high_c + 5.0).min(85.0),
                cx,
            ))
            .child(step_control_row(
                "alert-batt-drain",
                "High Battery Discharge Threshold",
                "Observed high-drain threshold while running on battery power",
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
                "Minimum time before the same alert rule can fire again",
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
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.text_primary)
                                    .child("Desktop Mini Widget"),
                            )
                            .child(div().text_xs().text_color(theme.text_secondary).child(
                                "Compact floating overlay displaying live selected telemetry",
                            )),
                    )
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
                subcard(&theme)
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text_primary)
                            .child("Visible Widget Metrics (7 Canonical Telemetry Channels)"),
                    )
                    .child(div().flex().flex_wrap().gap_2().children(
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
                "Keep the floating mini widget above other desktop windows",
                settings.widget.always_on_top,
                theme,
                |s| s.widget.always_on_top = !s.widget.always_on_top,
                cx,
            ))
            .child(toggle_row(
                "widget-lock",
                "Lock Position",
                "Prevent accidental dragging of the mini widget window",
                settings.widget.locked,
                theme,
                |s| s.widget.locked = !s.widget.locked,
                cx,
            ))
            .child(step_control_row(
                "widget-opacity",
                "Widget Opacity",
                "Background transparency level (25% – 100%)",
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

    // 6. System Startup (Opt-In)
    page = page.child(
        card(&theme)
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.text_primary)
                    .child("Windows Startup"),
            )
            .child(toggle_row(
                "settings-autostart",
                "Start with Windows (Opt-In)",
                "Registers HardwareScope in HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run (per-user, no administrator privileges required). Disabled by default.",
                settings.start_with_windows,
                theme,
                |s| s.start_with_windows = !s.start_with_windows,
                cx,
            )),
    );

    // 7. Local-Only / Offline Privacy Box
    page = page.child(
        card(&theme)
            .child(info_banner(
                "Local-Only & Offline Privacy Guarantee",
                "HardwareScope runs 100% locally with zero network requests, zero cloud accounts, and zero third-party telemetry. All metrics, events, and inventory snapshots are stored solely in your local SQLite database, and shared report exports redact hardware serial numbers and hostnames by default.",
                theme.status_normal,
                theme.status_normal_bg,
                &theme,
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.text_secondary)
                            .child("Need to share diagnostics with support or inspect a snapshot?"),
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
