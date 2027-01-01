//! Sleek compact floating desktop HUD widget directly surfacing live metrics and battery health.

use std::sync::Arc;
use std::time::Duration;

use gpui::{div, prelude::*, px, Context, FontWeight, Render, Rgba, Window};

use crate::models::{AppSettings, Availability, HardwareSnapshot};
use crate::ui::app::HardwareScopeApp;
use crate::ui::components::formatters::{
    format_percent, format_temp, format_watts, unavailable_label,
};
use crate::ui::state::SharedBackend;
use crate::ui::theme::ThemePalette;

/// Canonical selectable telemetry metrics for the floating mini widget.
pub const CANONICAL_WIDGET_METRICS: &[(&str, &str)] = &[
    ("cpu_usage", "CPU"),
    ("ram_usage", "RAM"),
    ("gpu_usage", "GPU"),
    ("gpu_temp", "GPU °C"),
    ("drive_temp", "SSD °C"),
    ("battery_charge", "Battery"),
    ("battery_health", "Bat Hlth"),
    ("battery_discharge", "Power"),
];

struct ResolvedTile {
    label: &'static str,
    value: String,
    secondary: Option<String>,
    available: bool,
    accent: Rgba,
}

/// Compact floating GPUI HUD showing customizable live hardware telemetry.
pub struct MiniWidget {
    backend: Arc<SharedBackend>,
    snapshot: Option<HardwareSnapshot>,
    settings: AppSettings,
    last_rev: u64,
}

impl MiniWidget {
    pub fn new(backend: Arc<SharedBackend>, cx: &mut Context<Self>) -> Self {
        let snapshot = backend.live_snapshot();
        let settings = backend.settings();
        let last_rev = backend.snapshot_revision();

        let poll_backend = Arc::clone(&backend);
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_secs(1)).await;

            let rev = poll_backend.snapshot_revision();
            let current_settings = poll_backend.settings();
            let updated = this.update(cx, |widget, cx| {
                if widget.last_rev != rev || widget.settings != current_settings {
                    widget.last_rev = rev;
                    widget.snapshot = poll_backend.live_snapshot();
                    widget.settings = current_settings;
                    cx.notify();
                }
            });
            if updated.is_err() {
                break;
            }
        })
        .detach();

        Self {
            backend,
            snapshot,
            settings,
            last_rev,
        }
    }

    fn adjust_opacity(&mut self, delta: f64, cx: &mut Context<Self>) {
        if self.settings.widget.locked {
            return;
        }
        let mut next = self.settings.widget.clone();
        next.opacity = ((next.opacity + delta) * 20.0).round() / 20.0;
        next.opacity = next.opacity.clamp(0.35, 1.0);
        if let Ok(saved) = self.backend.update_widget_settings(next) {
            self.settings = saved;
            cx.notify();
        }
    }

    fn toggle_lock(&mut self, cx: &mut Context<Self>) {
        let mut next = self.settings.widget.clone();
        next.locked = !next.locked;
        if let Ok(saved) = self.backend.update_widget_settings(next) {
            self.settings = saved;
            cx.notify();
        }
    }

    fn toggle_metric(&mut self, key: &str, cx: &mut Context<Self>) {
        if self.settings.widget.locked {
            return;
        }
        let mut next = self.settings.widget.clone();
        if let Some(pos) = next.metrics.iter().position(|m| m == key) {
            if next.metrics.len() > 1 {
                next.metrics.remove(pos);
            }
        } else {
            next.metrics.push(key.to_string());
        }
        if let Ok(saved) = self.backend.update_widget_settings(next) {
            self.settings = saved;
            cx.notify();
        }
    }

    fn resolve_metric(&self, key: &str, theme: &ThemePalette) -> ResolvedTile {
        let Some(snap) = self.snapshot.as_ref() else {
            let label = CANONICAL_WIDGET_METRICS
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, l)| *l)
                .unwrap_or("Metric");
            return ResolvedTile {
                label,
                value: "—".to_string(),
                secondary: None,
                available: false,
                accent: theme.status_unknown,
            };
        };

        match key {
            "cpu_usage" => {
                let r = &snap.cpu.total_usage_pct;
                let avail = r.availability == Availability::Available && r.value.is_some();
                let secondary = if snap.cpu.temperature_c.availability == Availability::Available
                    && snap.cpu.temperature_c.value.is_some()
                {
                    Some(format_temp(
                        snap.cpu.temperature_c.value,
                        snap.cpu.temperature_c.availability,
                    ))
                } else {
                    None
                };
                ResolvedTile {
                    label: "CPU",
                    value: format_percent(r.value, r.availability),
                    secondary,
                    available: avail,
                    accent: theme.chart_cpu,
                }
            }
            "ram_usage" => {
                let r = &snap.ram.usage_pct;
                let avail = r.availability == Availability::Available && r.value.is_some();
                ResolvedTile {
                    label: "RAM",
                    value: format_percent(r.value, r.availability),
                    secondary: None,
                    available: avail,
                    accent: theme.chart_ram,
                }
            }
            "gpu_usage" => match snap.gpus.first() {
                Some(gpu) => {
                    let r = &gpu.utilization_pct;
                    let avail = r.availability == Availability::Available && r.value.is_some();
                    let secondary = if gpu.temperature_c.availability == Availability::Available
                        && gpu.temperature_c.value.is_some()
                    {
                        Some(format_temp(
                            gpu.temperature_c.value,
                            gpu.temperature_c.availability,
                        ))
                    } else {
                        None
                    };
                    ResolvedTile {
                        label: "GPU",
                        value: format_percent(r.value, r.availability),
                        secondary,
                        available: avail,
                        accent: theme.chart_gpu,
                    }
                }
                None => ResolvedTile {
                    label: "GPU",
                    value: unavailable_label(Availability::Unavailable).to_string(),
                    secondary: None,
                    available: false,
                    accent: theme.chart_gpu,
                },
            },
            "gpu_temp" => match snap.gpus.first() {
                Some(gpu) => {
                    let r = &gpu.temperature_c;
                    let avail = r.availability == Availability::Available && r.value.is_some();
                    ResolvedTile {
                        label: "GPU °C",
                        value: format_temp(r.value, r.availability),
                        secondary: None,
                        available: avail,
                        accent: theme.chart_gpu,
                    }
                }
                None => ResolvedTile {
                    label: "GPU °C",
                    value: unavailable_label(Availability::Unavailable).to_string(),
                    secondary: None,
                    available: false,
                    accent: theme.chart_gpu,
                },
            },
            "drive_temp" => {
                let hottest = snap
                    .drives
                    .iter()
                    .filter(|d| d.temperature_c.availability == Availability::Available)
                    .filter_map(|d| {
                        d.temperature_c
                            .value
                            .filter(|v| v.is_finite())
                            .map(|v| (v, d.temperature_c.availability))
                    })
                    .max_by(|a, b| a.0.total_cmp(&b.0));

                match hottest {
                    Some((val, avail)) => ResolvedTile {
                        label: "SSD °C",
                        value: format_temp(Some(val), avail),
                        secondary: None,
                        available: true,
                        accent: theme.chart_storage,
                    },
                    None => {
                        let fallback_avail = snap
                            .drives
                            .first()
                            .map(|d| d.temperature_c.availability)
                            .unwrap_or(Availability::Unavailable);
                        ResolvedTile {
                            label: "SSD °C",
                            value: unavailable_label(fallback_avail).to_string(),
                            secondary: None,
                            available: false,
                            accent: theme.chart_storage,
                        }
                    }
                }
            }
            "battery_charge" => {
                if !snap.battery.present {
                    ResolvedTile {
                        label: "BAT",
                        value: "AC".to_string(),
                        secondary: Some("Desktop".to_string()),
                        available: false,
                        accent: theme.chart_battery,
                    }
                } else {
                    let r = &snap.battery.charge_pct;
                    let avail = r.availability == Availability::Available && r.value.is_some();
                    // Directly surface Battery Capacity Health % alongside Charge % on the HUD.
                    let health_sub = if snap.battery.capacity_health_pct.availability
                        == Availability::Available
                    {
                        snap.battery
                            .capacity_health_pct
                            .value
                            .filter(|v| v.is_finite())
                            .map(|h| format!("{h:.0}% health"))
                    } else {
                        None
                    };
                    ResolvedTile {
                        label: "BAT",
                        value: format_percent(r.value, r.availability),
                        secondary: health_sub,
                        available: avail,
                        accent: theme.chart_battery,
                    }
                }
            }
            "battery_health" => {
                if !snap.battery.present {
                    ResolvedTile {
                        label: "BAT HLTH",
                        value: "AC".to_string(),
                        secondary: None,
                        available: false,
                        accent: theme.chart_battery,
                    }
                } else {
                    let r = &snap.battery.capacity_health_pct;
                    let avail = r.availability == Availability::Available && r.value.is_some();
                    let accent = match r.value {
                        Some(h) if avail && h < 60.0 => theme.status_warning,
                        Some(h) if avail && h < 80.0 => theme.status_attention,
                        _ => theme.chart_battery,
                    };
                    ResolvedTile {
                        label: "BAT HLTH",
                        value: format_percent(r.value, r.availability),
                        secondary: None,
                        available: avail,
                        accent,
                    }
                }
            }
            "battery_discharge" => {
                if !snap.battery.present {
                    ResolvedTile {
                        label: "PWR",
                        value: "AC".to_string(),
                        secondary: None,
                        available: false,
                        accent: theme.chart_battery,
                    }
                } else {
                    let r = &snap.battery.discharge_rate_w;
                    let avail = r.availability == Availability::Available && r.value.is_some();
                    ResolvedTile {
                        label: "PWR",
                        value: format_watts(r.value, r.availability),
                        secondary: None,
                        available: avail,
                        accent: theme.chart_battery,
                    }
                }
            }
            _ => ResolvedTile {
                label: "Metric",
                value: "Unavailable".to_string(),
                secondary: None,
                available: false,
                accent: theme.status_unknown,
            },
        }
    }
}

impl Render for MiniWidget {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = ThemePalette::for_mode(self.settings.theme);
        let locked = self.settings.widget.locked;
        let opacity = self.settings.widget.opacity.clamp(0.35, 1.0) as f32;

        let active_metrics: Vec<String> = if self.settings.widget.metrics.is_empty() {
            vec![
                "cpu_usage".to_string(),
                "ram_usage".to_string(),
                "gpu_usage".to_string(),
                "battery_charge".to_string(),
            ]
        } else {
            self.settings.widget.metrics.clone()
        };

        let opacity_pct = format!("{:.0}%", opacity * 100.0);

        // Minimal unobtrusive top bar
        let header = div()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .w_full()
            .pb(px(4.0))
            .border_b_1()
            .border_color(theme.border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        div()
                            .w(px(6.0))
                            .h(px(6.0))
                            .rounded_full()
                            .bg(theme.accent)
                            .flex_none(),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text_primary)
                            .child("HardwareScope"),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(3.0))
                    .child(
                        div()
                            .id("widget-opacity-down")
                            .px(px(5.0))
                            .py(px(1.0))
                            .rounded_sm()
                            .cursor_pointer()
                            .hover(move |s| s.bg(theme.bg_hover))
                            .text_size(px(11.0))
                            .text_color(if locked {
                                theme.text_muted
                            } else {
                                theme.text_secondary
                            })
                            .child("−")
                            .on_click(cx.listener(|this, _ev, _window, cx| {
                                this.adjust_opacity(-0.10, cx);
                            })),
                    )
                    .child(
                        div()
                            .text_size(px(10.0))
                            .text_color(theme.text_muted)
                            .child(opacity_pct),
                    )
                    .child(
                        div()
                            .id("widget-opacity-up")
                            .px(px(5.0))
                            .py(px(1.0))
                            .rounded_sm()
                            .cursor_pointer()
                            .hover(move |s| s.bg(theme.bg_hover))
                            .text_size(px(11.0))
                            .text_color(if locked {
                                theme.text_muted
                            } else {
                                theme.text_secondary
                            })
                            .child("+")
                            .on_click(cx.listener(|this, _ev, _window, cx| {
                                this.adjust_opacity(0.10, cx);
                            })),
                    )
                    .child(
                        div()
                            .id("widget-toggle-lock")
                            .px(px(6.0))
                            .py(px(1.0))
                            .rounded_sm()
                            .cursor_pointer()
                            .bg(if locked {
                                theme.status_attention_bg
                            } else {
                                theme.bg_sidebar
                            })
                            .hover(move |s| s.bg(theme.bg_hover))
                            .text_size(px(10.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(if locked {
                                theme.status_attention
                            } else {
                                theme.text_secondary
                            })
                            .child(if locked { "Locked" } else { "Lock" })
                            .on_click(cx.listener(|this, _ev, _window, cx| {
                                this.toggle_lock(cx);
                            })),
                    )
                    .child(
                        div()
                            .id("widget-open-dashboard")
                            .px(px(6.0))
                            .py(px(1.0))
                            .rounded_sm()
                            .cursor_pointer()
                            .hover(move |s| s.bg(theme.bg_hover))
                            .text_size(px(10.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme.accent)
                            .child("Dashboard")
                            .on_click(cx.listener(|_this, _ev, _window, cx| {
                                let main_window = cx
                                    .windows()
                                    .into_iter()
                                    .find(|w| w.downcast::<HardwareScopeApp>().is_some());
                                if let Some(handle) = main_window {
                                    let _ = cx.update_window(handle, |_, win, _| {
                                        win.activate_window();
                                    });
                                }
                                cx.activate(true);
                            })),
                    )
                    .child(
                        div()
                            .id("widget-close")
                            .px(px(5.0))
                            .py(px(1.0))
                            .rounded_sm()
                            .cursor_pointer()
                            .hover(move |s| s.bg(theme.status_warning_bg))
                            .text_size(px(11.0))
                            .text_color(theme.text_muted)
                            .child("×")
                            .on_click(cx.listener(|this, _ev, window, _cx| {
                                let mut next = this.settings.widget.clone();
                                next.enabled = false;
                                let _ = this.backend.update_widget_settings(next);
                                this.backend.set_widget_visibility(false);
                                window.remove_window();
                            })),
                    ),
            );

        // Clean tabular live metric tiles
        let tiles =
            div()
                .flex()
                .flex_wrap()
                .gap(px(6.0))
                .w_full()
                .children(active_metrics.iter().map(|key| {
                    let tile = self.resolve_metric(key, &theme);
                    let mut col = div()
                        .flex()
                        .flex_col()
                        .gap(px(1.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(5.0))
                                .child(
                                    div()
                                        .w(px(5.0))
                                        .h(px(5.0))
                                        .rounded_full()
                                        .bg(if tile.available {
                                            tile.accent
                                        } else {
                                            theme.text_muted
                                        })
                                        .flex_none(),
                                )
                                .child(
                                    div()
                                        .text_size(px(10.0))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(theme.text_muted)
                                        .child(tile.label),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(14.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(if tile.available {
                                    theme.text_primary
                                } else {
                                    theme.text_muted
                                })
                                .child(tile.value),
                        );

                    if let Some(sub) = tile.secondary {
                        col = col.child(
                            div()
                                .text_size(px(10.0))
                                .text_color(theme.text_secondary)
                                .child(sub),
                        );
                    }

                    div()
                        .flex()
                        .flex_1()
                        .min_w(px(76.0))
                        .px(px(8.0))
                        .py(px(6.0))
                        .rounded_md()
                        .bg(theme.bg_surface)
                        .border_1()
                        .border_color(theme.border)
                        .child(col)
                }));

        // Subtle inline metric toggle strip
        let metric_strip = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(4.0))
            .pt(px(5.0))
            .border_t_1()
            .border_color(theme.border)
            .children(CANONICAL_WIDGET_METRICS.iter().enumerate().map(
                |(idx, (key, short_label))| {
                    let key_owned = (*key).to_string();
                    let is_on = active_metrics.iter().any(|m| m == key);
                    div()
                        .id(("widget-metric-toggle", idx))
                        .px(px(6.0))
                        .py(px(2.0))
                        .rounded_sm()
                        .cursor_pointer()
                        .bg(if is_on {
                            theme.accent_subtle
                        } else {
                            theme.bg_surface
                        })
                        .hover(move |s| s.bg(theme.bg_hover))
                        .text_size(px(10.0))
                        .font_weight(if is_on {
                            FontWeight::MEDIUM
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(if locked {
                            theme.text_muted
                        } else if is_on {
                            theme.accent
                        } else {
                            theme.text_muted
                        })
                        .child(*short_label)
                        .on_click(cx.listener(move |this, _ev, _window, cx| {
                            this.toggle_metric(&key_owned, cx);
                        }))
                },
            ));

        div()
            .flex()
            .flex_col()
            .justify_between()
            .size_full()
            .p_3()
            .gap_2()
            .opacity(opacity)
            .bg(theme.bg_sidebar)
            .text_color(theme.text_primary)
            .border_1()
            .border_color(theme.border_strong)
            .rounded_lg()
            .child(header)
            .child(tiles)
            .child(metric_strip)
    }
}
