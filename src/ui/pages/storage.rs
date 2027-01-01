//! Storage & SSD Health page: clean drive tabs, direct 2-row Health/Temp/Wear/POH/Errors/NVMe/Throughput
//! strip, smooth temperature history, mounted volumes with slim capacity bars, and quiet honesty footnote.

use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, Window};

use crate::models::{Availability, ComponentType, HealthStatus};
use crate::ui::app::HardwareScopeApp;
use crate::ui::components::{
    format_bytes, format_bytes_opt, format_percent, format_reading, format_temp, format_throughput,
    history_chart, progress_bar, status_badge,
};
use crate::ui::pages::{
    card, history_window_selector, loading_placeholder, micro_heading, pill_button, query_history,
    quiet_footnote, segmented_track, stat_cell,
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

    let mut page = div().flex().flex_col().gap_4().w_full();

    // Physical Drives Section
    if snap.drives.is_empty() {
        page = page.child(
            card(&theme)
                .child(micro_heading("PHYSICAL DRIVES", &theme))
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.text_secondary)
                        .child("No physical disk descriptors were returned by Windows storage APIs. Mounted filesystem volumes are listed below."),
                ),
        );
    } else {
        let selected_idx = app.ui.selected_drive_idx.min(snap.drives.len() - 1);

        // Clean segmented drive tabs when multiple drives exist
        if snap.drives.len() > 1 {
            let mut tabs = segmented_track(&theme).flex_wrap();
            for (idx, d) in snap.drives.iter().enumerate() {
                let label = format!("{} ({})", d.model, d.interface_type);
                tabs = tabs.child(
                    pill_button(
                        ("storage-drive-tab", idx),
                        label,
                        idx == selected_idx,
                        &theme,
                    )
                    .on_click(cx.listener(move |app, _ev, _window, cx| {
                        app.ui.selected_drive_idx = idx;
                        cx.notify();
                    })),
                );
            }
            page = page.child(tabs);
        }

        let drive = &snap.drives[selected_idx];
        let (nvme_val, nvme_color) = match drive.nvme_warning {
            Some(true) => ("Active Warning", theme.status_warning),
            Some(false) => ("None", theme.status_normal),
            None => ("Unavailable", theme.text_muted),
        };

        let mut drive_card = card(&theme)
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
                            .child(micro_heading("PHYSICAL DRIVE", &theme))
                            .child(
                                div()
                                    .text_base()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.text_primary)
                                    .child(drive.model.clone()),
                            )
                            .child(div().text_xs().text_color(theme.text_muted).child(format!(
                                "{} · {} · {} · {}",
                                drive.interface_type,
                                drive.media_type,
                                format_bytes_opt(
                                    drive.capacity_bytes,
                                    if drive.capacity_bytes.is_some() {
                                        Availability::Available
                                    } else {
                                        Availability::Unavailable
                                    },
                                ),
                                drive.source
                            ))),
                    )
                    .child(status_badge(drive.health_status, None, &theme)),
            )
            // Health reason subtle line
            .child(
                div()
                    .text_xs()
                    .text_color(theme.text_secondary)
                    .child(drive.health_reason.clone()),
            );

        // Row 1: Primary Health & SMART / NVMe counters
        let wear_available = drive.wear_pct.availability == Availability::Available
            && drive.wear_pct.value.is_some();
        let mut wear_cell = stat_cell(
            "Wear Estimate",
            format_percent(drive.wear_pct.value, drive.wear_pct.availability),
            if wear_available {
                theme.text_primary
            } else {
                theme.text_muted
            },
            &theme,
        )
        .w(px(130.0));
        if wear_available {
            let wear_v = drive.wear_pct.value.unwrap_or(0.0);
            let wear_color = if wear_v >= 90.0 {
                theme.status_warning
            } else if wear_v >= 70.0 {
                theme.status_attention
            } else {
                theme.chart_storage
            };
            wear_cell = wear_cell.child(progress_bar(wear_v, wear_color, 4.0, &theme));
        }

        drive_card = drive_card.child(
            div()
                .flex()
                .flex_wrap()
                .gap_6()
                .py_2()
                .border_t_1()
                .border_b_1()
                .border_color(theme.border)
                .child(stat_cell(
                    "Temperature",
                    format_temp(drive.temperature_c.value, drive.temperature_c.availability),
                    if drive.temperature_c.availability == Availability::Available {
                        theme.text_primary
                    } else {
                        theme.text_muted
                    },
                    &theme,
                ))
                .child(wear_cell)
                .child(stat_cell(
                    "Power-On Hours",
                    format_reading(&drive.power_on_hours),
                    if drive.power_on_hours.availability == Availability::Available {
                        theme.text_primary
                    } else {
                        theme.text_muted
                    },
                    &theme,
                ))
                .child(stat_cell(
                    "Error Count",
                    format_reading(&drive.error_count),
                    if drive.error_count.availability == Availability::Available {
                        theme.text_primary
                    } else {
                        theme.text_muted
                    },
                    &theme,
                ))
                .child(stat_cell("NVMe Warning", nvme_val, nvme_color, &theme)),
        );

        // Row 2: Live Read / Write Throughput
        drive_card = drive_card.child(
            div()
                .flex()
                .flex_wrap()
                .gap_6()
                .child(stat_cell(
                    "Live Read Throughput",
                    format_throughput(
                        drive.read_bytes_per_sec.value,
                        drive.read_bytes_per_sec.availability,
                    ),
                    if drive.read_bytes_per_sec.availability == Availability::Available {
                        theme.chart_cpu
                    } else {
                        theme.text_muted
                    },
                    &theme,
                ))
                .child(stat_cell(
                    "Live Write Throughput",
                    format_throughput(
                        drive.write_bytes_per_sec.value,
                        drive.write_bytes_per_sec.availability,
                    ),
                    if drive.write_bytes_per_sec.availability == Availability::Available {
                        theme.chart_storage
                    } else {
                        theme.text_muted
                    },
                    &theme,
                )),
        );

        // Drive temperature history chart (clean frameless section above chart card)
        let temp_history = query_history(
            &app.backend,
            ComponentType::Storage,
            Some(drive.id.clone()),
            "drive_temp",
            window_mins,
            "°C",
        );

        page = page
            .child(drive_card)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .w_full()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .px_1()
                            .child(micro_heading("DRIVE TEMPERATURE HISTORY", &theme))
                            .child(history_window_selector("drive-win", window_mins, theme, cx)),
                    )
                    .child(history_chart(
                        format!("{} (°C)", drive.model),
                        &temp_history,
                        theme.chart_storage,
                        140.0,
                        Some(alerts.drive_temp_high_c),
                        &theme,
                    )),
            )
            .child(quiet_footnote(
                "Wear is a device-reported estimate; HardwareScope never invents health percentages or failure dates, and a drive may fail without prior warning.",
                &theme,
            ));
    }

    // Mounted Volumes table/list with crisp slim usage bars
    let mut vol_card = card(&theme).child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .child(micro_heading("MOUNTED VOLUMES", &theme))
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
                (
                    HealthStatus::Warning,
                    Some("Low Space"),
                    theme.status_warning,
                )
            } else if free_pct < 15.0 {
                (
                    HealthStatus::Attention,
                    Some("Filling Up"),
                    theme.status_attention,
                )
            } else {
                (HealthStatus::Normal, None, theme.chart_storage)
            };

            let title = if vol.label.trim().is_empty() {
                vol.mount_point.clone()
            } else {
                format!("{}  {}", vol.mount_point, vol.label)
            };

            let mut row_top = div()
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
                                .text_xs()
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
                );

            let mut right_meta = div().flex().items_center().gap_2().child(
                div()
                    .text_xs()
                    .text_color(theme.text_secondary)
                    .child(format!(
                        "{} free of {} ({used_pct:.1}% used)",
                        format_bytes(vol.free_bytes),
                        format_bytes(vol.total_bytes)
                    )),
            );
            if let Some(lbl) = space_label {
                right_meta = right_meta.child(status_badge(space_status, Some(lbl), &theme));
            }
            row_top = row_top.child(right_meta);

            vol_card = vol_card.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .py_2()
                    .border_b_1()
                    .border_color(theme.border)
                    .child(row_top)
                    .child(progress_bar(used_pct, bar_color, 5.0, &theme)),
            );
        }
    }

    page = page.child(vol_card);
    page.into_any_element()
}
