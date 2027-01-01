//! GPU dashboard page: segmented multi-GPU switcher, direct Utilization/Temp/Power/Clock/VRAM
//! instrument card, honest VRAM progress bar, smooth GPU charts, and understated provenance footnote.

use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, Window};

use crate::models::{Availability, ComponentType};
use crate::ui::app::HardwareScopeApp;
use crate::ui::components::{
    format_clock_mhz, format_percent, format_reading, format_temp, format_watts, history_chart,
    progress_bar, unavailable_label,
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
        return loading_placeholder("GPU", &theme);
    };

    let mut page = div().flex().flex_col().gap_4().w_full();

    if snap.gpus.is_empty() {
        page = page.child(
            card(&theme)
                .child(micro_heading("GRAPHICS ADAPTERS", &theme))
                .child(
                    div()
                        .text_sm()
                        .text_color(theme.text_secondary)
                        .child("No GPU adapters were reported by Windows DXGI or NVIDIA NVML."),
                ),
        );
        return page.into_any_element();
    }

    let selected_idx = app.ui.selected_gpu_idx.min(snap.gpus.len() - 1);

    // Clean segmented multi-GPU switcher
    if snap.gpus.len() > 1 {
        let mut switcher = segmented_track(&theme).flex_wrap();
        for (idx, item) in snap.gpus.iter().enumerate() {
            let tag = if item.is_integrated { "iGPU" } else { "dGPU" };
            let label = format!("{tag} · {}", item.name);
            switcher = switcher.child(
                pill_button(("gpu-select", idx), label, idx == selected_idx, &theme).on_click(
                    cx.listener(move |app, _ev, _window, cx| {
                        app.ui.selected_gpu_idx = idx;
                        cx.notify();
                    }),
                ),
            );
        }
        page = page.child(switcher);
    }

    let gpu = &snap.gpus[selected_idx];
    let adapter_kind = if gpu.is_integrated {
        "Integrated"
    } else {
        "Dedicated"
    };

    // Primary GPU Hero Card
    let vram_pct = match (
        gpu.vram_used_mb.availability,
        gpu.vram_used_mb.value,
        gpu.vram_total_mb.availability,
        gpu.vram_total_mb.value,
    ) {
        (Availability::Available, Some(used), Availability::Available, Some(total))
            if total > 0.0 =>
        {
            Some(((used / total) * 100.0).clamp(0.0, 100.0))
        }
        _ => None,
    };

    let vram_summary = match (
        gpu.vram_used_mb.availability,
        gpu.vram_used_mb.value,
        gpu.vram_total_mb.availability,
        gpu.vram_total_mb.value,
        vram_pct,
    ) {
        (Availability::Available, Some(used), Availability::Available, Some(total), Some(pct)) => {
            format!("{used:.0} / {total:.0} MB ({pct:.1}%)")
        }
        (_, None, Availability::Available, Some(total), _) => format!(
            "Usage {} · {:.0} MB total",
            unavailable_label(gpu.vram_used_mb.availability),
            total
        ),
        _ => unavailable_label(gpu.vram_used_mb.availability).to_string(),
    };

    let mut hero = card(&theme).child(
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
                    .child(micro_heading("GRAPHICS PROCESSOR", &theme))
                    .child(
                        div()
                            .text_base()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text_primary)
                            .child(gpu.name.clone()),
                    )
                    .child(div().text_xs().text_color(theme.text_muted).child(format!(
                        "{} · {} · {}",
                        gpu.vendor, adapter_kind, gpu.source
                    ))),
            )
            .child(
                div()
                    .text_3xl()
                    .font_weight(FontWeight::BOLD)
                    .text_color(
                        if gpu.utilization_pct.availability == Availability::Available {
                            theme.text_primary
                        } else {
                            theme.text_muted
                        },
                    )
                    .child(format_percent(
                        gpu.utilization_pct.value,
                        gpu.utilization_pct.availability,
                    )),
            ),
    );

    if gpu.utilization_pct.availability == Availability::Available
        && gpu.utilization_pct.value.is_some()
    {
        hero = hero.child(progress_bar(
            gpu.utilization_pct.value.unwrap_or(0.0),
            theme.chart_gpu,
            6.0,
            &theme,
        ));
    }

    // Crisp horizontal telemetry strip (Temp, Power, Clock, Shared Memory)
    hero = hero.child(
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
                format_temp(gpu.temperature_c.value, gpu.temperature_c.availability),
                if gpu.temperature_c.availability == Availability::Available {
                    theme.text_primary
                } else {
                    theme.text_muted
                },
                &theme,
            ))
            .child(stat_cell(
                "Power Draw",
                format_watts(gpu.power_w.value, gpu.power_w.availability),
                if gpu.power_w.availability == Availability::Available {
                    theme.text_primary
                } else {
                    theme.text_muted
                },
                &theme,
            ))
            .child(stat_cell(
                "Core Clock",
                format_clock_mhz(gpu.clock_mhz.value, gpu.clock_mhz.availability),
                if gpu.clock_mhz.availability == Availability::Available {
                    theme.text_primary
                } else {
                    theme.text_muted
                },
                &theme,
            ))
            .child(stat_cell(
                "Shared Memory",
                format_reading(&gpu.shared_memory_mb),
                if gpu.shared_memory_mb.availability == Availability::Available {
                    theme.text_primary
                } else {
                    theme.text_muted
                },
                &theme,
            )),
    );

    // Dedicated VRAM bar (strictly honest — omit bar when unavailable!)
    let mut vram_row = div().flex().flex_col().gap_1().child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .text_xs()
            .child(micro_heading("DEDICATED VRAM", &theme))
            .child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(if vram_pct.is_some() {
                        theme.text_primary
                    } else {
                        theme.text_muted
                    })
                    .child(vram_summary),
            ),
    );
    if let Some(pct) = vram_pct {
        vram_row = vram_row.child(progress_bar(pct, theme.chart_gpu, 6.0, &theme));
    }
    hero = hero.child(vram_row);
    page = page.child(hero);

    // Utilization & Temperature history charts
    let util_history = query_history(
        &app.backend,
        ComponentType::Gpu,
        Some(gpu.id.clone()),
        "gpu_usage",
        window_mins,
        "%",
    );
    let temp_history = query_history(
        &app.backend,
        ComponentType::Gpu,
        Some(gpu.id.clone()),
        "gpu_temp",
        window_mins,
        "°C",
    );

    page = page.child(
        div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .px_1()
                    .child(micro_heading("GPU TELEMETRY HISTORY", &theme))
                    .child(history_window_selector("gpu-win", window_mins, theme, cx)),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_4()
                    .w_full()
                    .child(div().flex_1().min_w(px(300.0)).child(history_chart(
                        "GPU Utilization (%)",
                        &util_history,
                        theme.chart_gpu,
                        150.0,
                        Some(100.0),
                        &theme,
                    )))
                    .child(div().flex_1().min_w(px(300.0)).child(history_chart(
                        "GPU Temperature (°C)",
                        &temp_history,
                        theme.status_attention,
                        150.0,
                        Some(alerts.gpu_temp_high_c),
                        &theme,
                    ))),
            ),
    );

    // Quiet partial-telemetry footnote only when counters are genuinely unavailable
    let partial_fields: Vec<&str> = [
        ("Utilization", gpu.utilization_pct.availability),
        ("Temperature", gpu.temperature_c.availability),
        ("Power", gpu.power_w.availability),
        ("Clock", gpu.clock_mhz.availability),
        ("VRAM Used", gpu.vram_used_mb.availability),
    ]
    .into_iter()
    .filter(|(_, a)| *a != Availability::Available)
    .map(|(label, _)| label)
    .collect();

    if !partial_fields.is_empty() {
        page = page.child(quiet_footnote(
            format!(
                "Partial telemetry via {}: {} unavailable on this adapter (NVIDIA NVML provides full thermal/power/clock counters; DXGI-only adapters omit unsupported counters rather than reporting 0).",
                gpu.source,
                partial_fields.join(", ")
            ),
            &theme,
        ));
    }

    page.into_any_element()
}
