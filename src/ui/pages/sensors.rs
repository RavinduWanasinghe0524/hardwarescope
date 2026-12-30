//! Sensors & Hardware Capability Matrix page: read-only notice, category filter pills,
//! sensor readings table, and complete collector capability matrix.

use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, Window};

use crate::models::{Availability, ComponentType, SensorCategory};
use crate::ui::app::HardwareScopeApp;
use crate::ui::components::{
    availability_pill, format_relative_time, info_banner, section_header, unavailable_label,
};
use crate::ui::pages::{card, loading_placeholder, pill_button};

fn category_label(cat: SensorCategory) -> &'static str {
    match cat {
        SensorCategory::Temperature => "Temperature",
        SensorCategory::Fan => "Fan",
        SensorCategory::Power => "Power",
        SensorCategory::Voltage => "Voltage",
        SensorCategory::Clock => "Clock",
        SensorCategory::Other => "Other",
    }
}

fn component_label(comp: ComponentType) -> &'static str {
    match comp {
        ComponentType::Cpu => "CPU",
        ComponentType::Gpu => "GPU",
        ComponentType::Ram => "RAM",
        ComponentType::Storage => "Storage",
        ComponentType::Battery => "Battery",
        ComponentType::Sensor => "Sensors",
        ComponentType::Power => "Power",
        ComponentType::System => "System",
    }
}

fn format_sensor_value(value: Option<f64>, unit: &str, avail: Availability) -> String {
    if avail != Availability::Available {
        return unavailable_label(avail).to_string();
    }
    match value {
        Some(v) if v.is_finite() => {
            if unit.trim().is_empty() {
                format!("{v:.1}")
            } else {
                format!("{v:.1} {unit}")
            }
        }
        _ => unavailable_label(avail).to_string(),
    }
}

pub fn render(
    app: &mut HardwareScopeApp,
    _window: &mut Window,
    cx: &mut Context<HardwareScopeApp>,
) -> AnyElement {
    let theme = app.theme;
    let active_cat = app.ui.sensor_category_filter;
    let Some(snap) = app.snapshot.clone() else {
        return loading_placeholder("Sensors & Hardware Capabilities", &theme);
    };

    let mut page = div().flex().flex_col().gap_5().w_full();

    page = page.child(section_header(
        "Sensors & Hardware Capabilities",
        format!(
            "{} sensor channel(s) · {} registered collector(s)",
            snap.sensors.len(),
            snap.capabilities.len()
        ),
        &theme,
    ));

    // Read-only notice
    page = page.child(info_banner(
        "Read-Only Telemetry (No Fan Control in v1)",
        "HardwareScope is strictly read-only and never installs kernel drivers or alters fan curves, voltages, or clocks. Fan control is out of scope for v1, and optional hardware providers may be required for unsupported motherboard or fan tachometer sensors.",
        theme.status_info,
        theme.status_info_bg,
        &theme,
    ));

    // Category filter pills
    const FILTERS: &[(Option<SensorCategory>, &str)] = &[
        (None, "All"),
        (Some(SensorCategory::Temperature), "Temperature"),
        (Some(SensorCategory::Fan), "Fan"),
        (Some(SensorCategory::Power), "Power"),
        (Some(SensorCategory::Voltage), "Voltage"),
    ];

    let filtered: Vec<_> = snap
        .sensors
        .iter()
        .filter(|s| active_cat.is_none() || Some(s.category) == active_cat)
        .collect();

    let mut sensor_card = card(&theme).child(
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_3()
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.text_primary)
                    .child(format!("Live Sensor Readings ({})", filtered.len())),
            )
            .child(div().flex().flex_wrap().items_center().gap_1().children(
                FILTERS.iter().enumerate().map(|(idx, (cat, label))| {
                    let cat = *cat;
                    pill_button(("sensor-cat", idx), *label, active_cat == cat, &theme).on_click(
                        cx.listener(move |app, _ev, _window, cx| {
                            app.ui.sensor_category_filter = cat;
                            cx.notify();
                        }),
                    )
                }),
            )),
    );

    // Table header
    sensor_card = sensor_card.child(
        div()
            .flex()
            .items_center()
            .gap_2()
            .pb_1()
            .border_b_1()
            .border_color(theme.border_strong)
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(theme.text_muted)
            .child(div().flex_1().min_w(px(160.0)).child("Sensor"))
            .child(div().w(px(90.0)).child("Category"))
            .child(div().w(px(105.0)).text_right().child("Value"))
            .child(div().w(px(90.0)).text_right().child("Limit"))
            .child(div().w(px(150.0)).child("Availability"))
            .child(div().w(px(120.0)).child("Source"))
            .child(div().w(px(90.0)).text_right().child("Updated")),
    );

    if filtered.is_empty() {
        sensor_card = sensor_card.child(
            div()
                .py_3()
                .text_xs()
                .text_color(theme.text_muted)
                .child(match active_cat {
                    Some(cat) => format!(
                        "No {} sensors were exposed by the current OS/hardware providers.",
                        category_label(cat)
                    ),
                    None => "No generic sensors were exposed by the current OS/hardware providers."
                        .to_string(),
                }),
        );
    } else {
        for s in filtered {
            let val_str = format_sensor_value(s.value, &s.unit, s.availability);
            let limit_str = s
                .limit_value
                .filter(|v| v.is_finite())
                .map(|v| format!("{v:.1} {}", s.unit))
                .unwrap_or_else(|| "—".to_string());

            sensor_card = sensor_card.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .py_1()
                    .border_b_1()
                    .border_color(theme.border)
                    .text_xs()
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(160.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme.text_primary)
                            .truncate()
                            .child(s.name.clone()),
                    )
                    .child(
                        div()
                            .w(px(90.0))
                            .text_color(theme.text_secondary)
                            .child(category_label(s.category)),
                    )
                    .child(
                        div()
                            .w(px(105.0))
                            .text_right()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(if s.availability == Availability::Available {
                                theme.text_primary
                            } else {
                                theme.text_muted
                            })
                            .child(val_str),
                    )
                    .child(
                        div()
                            .w(px(90.0))
                            .text_right()
                            .text_color(theme.text_muted)
                            .child(limit_str),
                    )
                    .child(div().w(px(150.0)).child(availability_pill(
                        s.availability,
                        None,
                        &theme,
                    )))
                    .child(
                        div()
                            .w(px(120.0))
                            .text_color(theme.text_secondary)
                            .truncate()
                            .child(s.source.clone()),
                    )
                    .child(
                        div()
                            .w(px(90.0))
                            .text_right()
                            .text_color(theme.text_muted)
                            .child(format_relative_time(s.timestamp_ms)),
                    ),
            );
        }
    }
    page = page.child(sensor_card);

    // Full Hardware Capability Matrix
    let mut cap_card = card(&theme)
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
                        .child("Hardware Capability Matrix"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.text_muted)
                        .child("Self-reported per-collector status & permissions"),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .pb_1()
                .border_b_1()
                .border_color(theme.border_strong)
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.text_muted)
                .child(div().w(px(160.0)).child("Collector"))
                .child(div().w(px(75.0)).child("Domain"))
                .child(div().w(px(75.0)).child("Supported"))
                .child(div().w(px(150.0)).child("Availability"))
                .child(div().w(px(60.0)).text_right().child("Poll"))
                .child(div().w(px(75.0)).child("Admin?"))
                .child(div().w(px(95.0)).text_right().child("Last OK"))
                .child(div().flex_1().child("Source / Notes")),
        );

    for cap in &snap.capabilities {
        let notes_text = match (&cap.last_error, &cap.notes) {
            (Some(err), _) => format!("{} — Error: {}", cap.source, err),
            (None, Some(note)) => format!("{} — {}", cap.source, note),
            (None, None) => cap.source.clone(),
        };
        let last_ok = cap
            .last_success_ms
            .map(format_relative_time)
            .unwrap_or_else(|| "Never".to_string());

        cap_card = cap_card.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .py_1()
                .border_b_1()
                .border_color(theme.border)
                .text_xs()
                .child(
                    div()
                        .w(px(160.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.text_primary)
                        .truncate()
                        .child(cap.name.clone()),
                )
                .child(
                    div()
                        .w(px(75.0))
                        .text_color(theme.text_secondary)
                        .child(component_label(cap.component)),
                )
                .child(
                    div()
                        .w(px(75.0))
                        .text_color(if cap.supported {
                            theme.status_normal
                        } else {
                            theme.text_muted
                        })
                        .child(if cap.supported { "Yes" } else { "No" }),
                )
                .child(
                    div()
                        .w(px(150.0))
                        .child(availability_pill(cap.availability, None, &theme)),
                )
                .child(
                    div()
                        .w(px(60.0))
                        .text_right()
                        .text_color(theme.text_secondary)
                        .child(format!("{}s", cap.poll_interval_secs)),
                )
                .child(
                    div()
                        .w(px(75.0))
                        .text_color(if cap.requires_elevation {
                            theme.status_attention
                        } else {
                            theme.text_muted
                        })
                        .child(if cap.requires_elevation {
                            "Optional"
                        } else {
                            "No"
                        }),
                )
                .child(
                    div()
                        .w(px(95.0))
                        .text_right()
                        .text_color(theme.text_muted)
                        .child(last_ok),
                )
                .child(
                    div()
                        .flex_1()
                        .text_color(theme.text_secondary)
                        .truncate()
                        .child(notes_text),
                ),
        );
    }

    page = page.child(cap_card);
    page.into_any_element()
}
