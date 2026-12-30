//! Compact floating desktop mini widget window with live telemetry, opacity, lock, and metric toggles.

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
    ("battery_charge", "BAT"),
    ("battery_discharge", "PWR"),
];

/// Compact floating GPUI window showing customizable live hardware telemetry.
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

    fn resolve_metric(
        &self,
        key: &str,
        theme: &ThemePalette,
    ) -> (&'static str, String, bool, Rgba) {
        let Some(snap) = self.snapshot.as_ref() else {
            let label = CANONICAL_WIDGET_METRICS
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, l)| *l)
                .unwrap_or("Metric");
            return (label, "—".to_string(), false, theme.status_unknown);
        };

        match key {
            "cpu_usage" => {
                let r = &snap.cpu.total_usage_pct;
                let avail = r.availability == Availability::Available && r.value.is_some();
                (
                    "CPU",
                    format_percent(r.value, r.availability),
                    avail,
                    theme.chart_cpu,
                )
            }
            "ram_usage" => {
                let r = &snap.ram.usage_pct;
                let avail = r.availability == Availability::Available && r.value.is_some();
                (
                    "RAM",
                    format_percent(r.value, r.availability),
                    avail,
                    theme.chart_ram,
                )
            }
            "gpu_usage" => match snap.gpus.first() {
                Some(gpu) => {
                    let r = &gpu.utilization_pct;
                    let avail = r.availability == Availability::Available && r.value.is_some();
                    (
                        "GPU",
                        format_percent(r.value, r.availability),
                        avail,
                        theme.chart_gpu,
                    )
                }
                None => (
                    "GPU",
                    unavailable_label(Availability::Unavailable).to_string(),
                    false,
                    theme.chart_gpu,
                ),
            },
            "gpu_temp" => match snap.gpus.first() {
                Some(gpu) => {
                    let r = &gpu.temperature_c;
                    let avail = r.availability == Availability::Available && r.value.is_some();
                    (
                        "GPU °C",
                        format_temp(r.value, r.availability),
                        avail,
                        theme.chart_gpu,
                    )
                }
                None => (
                    "GPU °C",
                    unavailable_label(Availability::Unavailable).to_string(),
                    false,
                    theme.chart_gpu,
                ),
            },
            "drive_temp" => {
                // Pick hottest available drive temperature; never fabricate 0 °C.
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
                    Some((val, avail)) => (
                        "SSD °C",
                        format_temp(Some(val), avail),
                        true,
                        theme.chart_storage,
                    ),
                    None => {
                        let fallback_avail = snap
                            .drives
                            .first()
                            .map(|d| d.temperature_c.availability)
                            .unwrap_or(Availability::Unavailable);
                        (
                            "SSD °C",
                            unavailable_label(fallback_avail).to_string(),
                            false,
                            theme.chart_storage,
                        )
                    }
                }
            }
            "battery_charge" => {
                if !snap.battery.present {
                    ("BAT", "AC".to_string(), false, theme.chart_battery)
                } else {
                    let r = &snap.battery.charge_pct;
                    let avail = r.availability == Availability::Available && r.value.is_some();
                    (
                        "BAT",
                        format_percent(r.value, r.availability),
                        avail,
                        theme.chart_battery,
                    )
                }
            }
            "battery_discharge" => {
                if !snap.battery.present {
                    ("PWR", "AC".to_string(), false, theme.chart_battery)
                } else {
                    let r = &snap.battery.discharge_rate_w;
                    let avail = r.availability == Availability::Available && r.value.is_some();
                    (
                        "PWR",
                        format_watts(r.value, r.availability),
                        avail,
                        theme.chart_battery,
                    )
                }
            }
            _ => (
                "Metric",
                "Unavailable".to_string(),
                false,
                theme.status_unknown,
            ),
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

        let header = div()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .w_full()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        div()
                            .w(px(7.0))
                            .h(px(7.0))
                            .rounded_full()
                            .bg(theme.accent)
                            .flex_none(),
                    )
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text_primary)
                            .child("HardwareScope"),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    // Opacity -
                    .child(
                        div()
                            .id("widget-opacity-down")
                            .px(px(5.0))
                            .py(px(1.0))
                            .rounded_sm()
                            .cursor_pointer()
                            .bg(theme.bg_surface)
                            .border_1()
                            .border_color(theme.border)
                            .hover(move |s| s.bg(theme.bg_hover))
                            .text_xs()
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
                            .text_xs()
                            .text_color(theme.text_muted)
                            .child(opacity_pct),
                    )
                    // Opacity +
                    .child(
                        div()
                            .id("widget-opacity-up")
                            .px(px(5.0))
                            .py(px(1.0))
                            .rounded_sm()
                            .cursor_pointer()
                            .bg(theme.bg_surface)
                            .border_1()
                            .border_color(theme.border)
                            .hover(move |s| s.bg(theme.bg_hover))
                            .text_xs()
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
                    // Lock / Unlock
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
                                theme.bg_surface
                            })
                            .border_1()
                            .border_color(if locked {
                                theme.status_attention
                            } else {
                                theme.border
                            })
                            .hover(move |s| s.bg(theme.bg_hover))
                            .text_xs()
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
                    // Focus Dashboard
                    .child(
                        div()
                            .id("widget-open-dashboard")
                            .px(px(6.0))
                            .py(px(1.0))
                            .rounded_sm()
                            .cursor_pointer()
                            .bg(theme.accent_subtle)
                            .border_1()
                            .border_color(theme.accent)
                            .hover(move |s| s.bg(theme.bg_active))
                            .text_xs()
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
                    // Close Widget
                    .child(
                        div()
                            .id("widget-close")
                            .px(px(6.0))
                            .py(px(1.0))
                            .rounded_sm()
                            .cursor_pointer()
                            .bg(theme.bg_surface)
                            .border_1()
                            .border_color(theme.border)
                            .hover(move |s| s.bg(theme.status_warning_bg))
                            .text_xs()
                            .text_color(theme.text_secondary)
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

        // Selected live metric tiles
        let tiles = div()
            .flex()
            .flex_wrap()
            .gap_2()
            .w_full()
            .children(active_metrics.iter().map(|key| {
                let (label, value, available, accent) = self.resolve_metric(key, &theme);
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .min_w(px(80.0))
                    .flex_1()
                    .px_2()
                    .py(px(6.0))
                    .rounded_md()
                    .bg(theme.bg_surface)
                    .border_1()
                    .border_color(theme.border)
                    .child(
                        div()
                            .w(px(3.0))
                            .h(px(22.0))
                            .rounded_full()
                            .bg(if available {
                                accent
                            } else {
                                theme.status_unknown
                            })
                            .flex_none(),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(div().text_xs().text_color(theme.text_muted).child(label))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(if available {
                                        theme.text_primary
                                    } else {
                                        theme.text_muted
                                    })
                                    .child(value),
                            ),
                    )
            }));

        // Inline metric toggle strip
        let metric_strip = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_1()
            .pt_1()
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
                            theme.bg_surface_alt
                        })
                        .border_1()
                        .border_color(if is_on { theme.accent } else { theme.border })
                        .hover(move |s| s.bg(theme.bg_hover))
                        .text_xs()
                        .text_color(if locked {
                            theme.text_muted
                        } else if is_on {
                            theme.accent
                        } else {
                            theme.text_secondary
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
            .bg(theme.bg_app)
            .text_color(theme.text_primary)
            .border_1()
            .border_color(theme.border_strong)
            .rounded_lg()
            .child(header)
            .child(tiles)
            .child(metric_strip)
    }
}
