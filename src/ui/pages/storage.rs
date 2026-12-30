//! Storage & SSD Health dashboard page: honest wear disclaimer banner, physical drives selector
//! with 4-state health badges, live R/W throughput, SMART/NVMe counters, temperature history, and volumes.

use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, Window};

use crate::models::{Availability, ComponentType, HealthStatus};
use crate::ui::app::HardwareScopeApp;
use crate::ui::components::{
    availability_pill, format_bytes, format_bytes_opt, format_percent, format_reading, format_temp,
    format_throughput, history_chart, info_banner, metric_card_shell, progress_bar, section_header,
    status_badge,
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
        return loading_placeholder("Storage & SSD Health", &theme);
    };

    let mut page = div().flex().flex_col().gap_5().w_full();

    page = page.child(section_header(
        "Storage & SSD Health",
        format!(
            "{} physical drive(s) · {} mounted volume(s)",
            snap.drives.len(),
            snap.volumes.len()
        ),
        &theme,
    ));

    // Mandatory honest-data disclaimer banner
    page = page.child(info_banner(
        "Honest Storage Health Reporting",
        "Wear is a device-reported estimate; HardwareScope never invents a health percentage when data is unavailable, and a drive may fail without prior warning.",
        theme.status_info,
        theme.status_info_bg,
        &theme,
    ));

    // Physical drives selector / overview cards
    if snap.drives.is_empty() {
        page = page.child(info_banner(
            "No Physical Drives Enumerated",
            "Physical disk health descriptors could not be queried from Windows storage APIs. Mounted filesystem volumes are still listed below.",
            theme.status_unknown,
            theme.status_unknown_bg,
            &theme,
        ));
    } else {
        let selected_idx = app.ui.selected_drive_idx.min(snap.drives.len() - 1);
        let mut drive_cards = div().flex().flex_wrap().gap_3().w_full();

        for (idx, drive) in snap.drives.iter().enumerate() {
            let is_selected = idx == selected_idx;
            drive_cards = drive_cards.child(
                div()
                    .id(("storage-drive-card", idx))
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_4()
                    .flex_1()
                    .min_w(px(260.0))
                    .rounded_lg()
                    .cursor_pointer()
                    .bg(if is_selected {
                        theme.bg_surface_alt
                    } else {
                        theme.bg_surface
                    })
                    .border_1()
                    .border_color(if is_selected {
                        theme.accent
                    } else {
                        theme.border
                    })
                    .hover(move |s| s.border_color(theme.accent))
                    .on_click(cx.listener(move |app, _ev, _window, cx| {
                        app.ui.selected_drive_idx = idx;
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.text_primary)
                                    .truncate()
                                    .child(drive.model.clone()),
                            )
                            .child(status_badge(drive.health_status, None, &theme)),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .text_xs()
                            .text_color(theme.text_secondary)
                            .child(format!("{} · {}", drive.interface_type, drive.media_type))
                            .child(format_bytes_opt(
                                drive.capacity_bytes,
                                Availability::Unavailable,
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .text_xs()
                            .text_color(theme.text_muted)
                            .child(format!(
                                "Temp: {}",
                                format_temp(
                                    drive.temperature_c.value,
                                    drive.temperature_c.availability
                                )
                            ))
                            .child(format!(
                                "Wear: {}",
                                format_percent(drive.wear_pct.value, drive.wear_pct.availability)
                            )),
                    ),
            );
        }
        page = page.child(drive_cards);

        // Selected drive detail panel
        let drive = &snap.drives[selected_idx];
        let (health_fg, health_bg) = theme.health_colors(drive.health_status);

        let mut detail = card(&theme)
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
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .text_base()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.text_primary)
                                    .child(drive.model.clone()),
                            )
                            .child(status_badge(drive.health_status, None, &theme)),
                    )
                    .child(availability_pill(
                        drive.availability,
                        Some(&drive.source),
                        &theme,
                    )),
            )
            .child(info_banner(
                "4-State Health Classification",
                drive.health_reason.clone(),
                health_fg,
                health_bg,
                &theme,
            ));

        // Live R/W Throughput
        detail = detail.child(
            div()
                .flex()
                .flex_wrap()
                .gap_3()
                .w_full()
                .child(
                    metric_card_shell(
                        "Live Read Throughput",
                        format_throughput(
                            drive.read_bytes_per_sec.value,
                            drive.read_bytes_per_sec.availability,
                        ),
                        Some("Active disk read rate".to_string()),
                        None,
                        drive.read_bytes_per_sec.availability,
                        Some(&drive.read_bytes_per_sec.source),
                        theme.chart_cpu,
                        &theme,
                    )
                    .flex_1()
                    .min_w(px(220.0)),
                )
                .child(
                    metric_card_shell(
                        "Live Write Throughput",
                        format_throughput(
                            drive.write_bytes_per_sec.value,
                            drive.write_bytes_per_sec.availability,
                        ),
                        Some("Active disk write rate".to_string()),
                        None,
                        drive.write_bytes_per_sec.availability,
                        Some(&drive.write_bytes_per_sec.source),
                        theme.chart_storage,
                        &theme,
                    )
                    .flex_1()
                    .min_w(px(220.0)),
                ),
        );

        // SMART / NVMe Counters grid
        let (nvme_val, nvme_status) = match drive.nvme_warning {
            Some(true) => (
                "Critical Warning Active".to_string(),
                Some(HealthStatus::Warning),
            ),
            Some(false) => ("None".to_string(), Some(HealthStatus::Normal)),
            None => ("Unavailable".to_string(), Some(HealthStatus::Unknown)),
        };

        detail = detail.child(
            div()
                .flex()
                .flex_wrap()
                .gap_3()
                .w_full()
                .child(
                    metric_card_shell(
                        "Drive Temperature",
                        format_temp(drive.temperature_c.value, drive.temperature_c.availability),
                        Some(format!(
                            "Alert threshold: {:.0} °C",
                            alerts.drive_temp_high_c
                        )),
                        None,
                        drive.temperature_c.availability,
                        Some(&drive.temperature_c.source),
                        theme.status_attention,
                        &theme,
                    )
                    .flex_1()
                    .min_w(px(180.0)),
                )
                .child(
                    metric_card_shell(
                        "Reported Wear",
                        format_percent(drive.wear_pct.value, drive.wear_pct.availability),
                        Some("Device-reported percentage used".to_string()),
                        None,
                        drive.wear_pct.availability,
                        Some(&drive.wear_pct.source),
                        theme.chart_storage,
                        &theme,
                    )
                    .flex_1()
                    .min_w(px(180.0)),
                )
                .child(
                    metric_card_shell(
                        "Power-On Hours",
                        format_reading(&drive.power_on_hours),
                        None,
                        None,
                        drive.power_on_hours.availability,
                        Some(&drive.power_on_hours.source),
                        theme.accent,
                        &theme,
                    )
                    .flex_1()
                    .min_w(px(180.0)),
                )
                .child(
                    metric_card_shell(
                        "Media / SMART Errors",
                        format_reading(&drive.error_count),
                        None,
                        None,
                        drive.error_count.availability,
                        Some(&drive.error_count.source),
                        theme.status_warning,
                        &theme,
                    )
                    .flex_1()
                    .min_w(px(180.0)),
                )
                .child(
                    metric_card_shell(
                        "NVMe Critical Warning",
                        nvme_val,
                        Some("SMART / NVMe Log 0x02 byte".to_string()),
                        nvme_status,
                        if drive.nvme_warning.is_some() {
                            Availability::Available
                        } else {
                            Availability::Unavailable
                        },
                        Some(&drive.source),
                        theme.status_warning,
                        &theme,
                    )
                    .flex_1()
                    .min_w(px(200.0)),
                ),
        );

        // Drive temperature history chart
        let temp_history = query_history(
            &app.backend,
            ComponentType::Storage,
            Some(drive.id.clone()),
            "drive_temp",
            window_mins,
            "°C",
        );

        detail = detail.child(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.text_primary)
                                .child("Drive Temperature History"),
                        )
                        .child(history_window_selector("drive-win", window_mins, theme, cx)),
                )
                .child(history_chart(
                    format!("{} Temperature (°C)", drive.model),
                    &temp_history,
                    theme.chart_storage,
                    150.0,
                    Some(alerts.drive_temp_high_c),
                    &theme,
                )),
        );

        page = page.child(detail);
    }

    // Mounted Volumes list
    let mut vol_card = card(&theme).child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.text_primary)
                    .child("Mounted Volumes"),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(theme.text_muted)
                    .child(format!("{} volume(s)", snap.volumes.len())),
            ),
    );

    if snap.volumes.is_empty() {
        vol_card = vol_card.child(
            div()
                .text_xs()
                .text_color(theme.text_muted)
                .child("No mounted volumes detected."),
        );
    } else {
        for vol in &snap.volumes {
            let used_pct = if vol.total_bytes > 0 {
                (vol.used_bytes as f64 / vol.total_bytes as f64) * 100.0
            } else {
                0.0
            };
            let free_pct = (100.0 - used_pct).max(0.0);
            let (space_status, space_label, bar_color) = if free_pct < 10.0 {
                (HealthStatus::Warning, "Low Space", theme.status_warning)
            } else if free_pct < 15.0 {
                (
                    HealthStatus::Attention,
                    "Filling Up",
                    theme.status_attention,
                )
            } else {
                (HealthStatus::Normal, "Healthy Space", theme.chart_storage)
            };

            let title = if vol.label.trim().is_empty() {
                vol.mount_point.clone()
            } else {
                format!("{} ({})", vol.mount_point, vol.label)
            };

            vol_card = vol_card.child(
                subcard(&theme)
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
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(theme.text_primary)
                                            .child(title),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(theme.text_muted)
                                            .child(vol.file_system.clone()),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(div().text_xs().text_color(theme.text_secondary).child(
                                        format!(
                                            "{} free of {} ({used_pct:.1}% used)",
                                            format_bytes(vol.free_bytes),
                                            format_bytes(vol.total_bytes)
                                        ),
                                    ))
                                    .child(status_badge(space_status, Some(space_label), &theme)),
                            ),
                    )
                    .child(progress_bar(used_pct, bar_color, 7.0, &theme)),
            );
        }
    }
    page = page.child(vol_card);

    page.into_any_element()
}
