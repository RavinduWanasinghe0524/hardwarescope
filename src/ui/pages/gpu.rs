//! GPU dashboard page: multi-GPU switcher (integrated + dedicated), vendor/source provenance,
//! honest VRAM & shared memory progress bars, utilization & temp history charts, and partial-telemetry notice.

use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, Window};

use crate::models::{Availability, ComponentType};
use crate::ui::app::HardwareScopeApp;
use crate::ui::components::{
    availability_pill, format_clock_mhz, format_percent, format_reading, format_temp, format_watts,
    history_chart, info_banner, metric_card_shell, progress_bar, section_header, unavailable_label,
};
use crate::ui::pages::{
    card, history_window_selector, loading_placeholder, pill_button, query_history, subcard,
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
        return loading_placeholder("GPU Telemetry", &theme);
    };

    let mut page = div().flex().flex_col().gap_5().w_full();

    if snap.gpus.is_empty() {
        page = page
            .child(section_header(
                "GPU Telemetry",
                "No graphics adapters were reported by Windows DXGI or NVML.",
                &theme,
            ))
            .child(info_banner(
                "No GPU Adapters Detected",
                "No supported GPU adapter was enumerated. Headless, virtualized, or remote sessions may not expose hardware GPU counters.",
                theme.status_unknown,
                theme.status_unknown_bg,
                &theme,
            ));
        return page.into_any_element();
    }

    let selected_idx = app.ui.selected_gpu_idx.min(snap.gpus.len() - 1);
    let gpu = &snap.gpus[selected_idx];

    // Header & provenance
    let adapter_kind = if gpu.is_integrated {
        "Integrated GPU"
    } else {
        "Dedicated GPU"
    };
    page = page.child(
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_3()
            .child(section_header(
                "GPU Telemetry",
                format!("{} · {} · {}", gpu.name, gpu.vendor, adapter_kind),
                &theme,
            ))
            .child(availability_pill(
                gpu.availability,
                Some(&gpu.source),
                &theme,
            )),
    );

    // Multi-GPU switcher
    if snap.gpus.len() > 1 {
        let mut switcher = div().flex().flex_wrap().items_center().gap_2();
        for (idx, item) in snap.gpus.iter().enumerate() {
            let tag = if item.is_integrated { "iGPU" } else { "dGPU" };
            let label = format!("[{tag}] {} ({})", item.name, item.vendor);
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

    // Honest partial-telemetry notice (AMD / Intel / missing NVML / DXGI-only)
    let partial_fields: Vec<&str> = [
        ("Utilization", gpu.utilization_pct.availability),
        ("Temperature", gpu.temperature_c.availability),
        ("Power Draw", gpu.power_w.availability),
        ("Core Clock", gpu.clock_mhz.availability),
        ("VRAM Used", gpu.vram_used_mb.availability),
    ]
    .into_iter()
    .filter(|(_, a)| *a != Availability::Available)
    .map(|(label, _)| label)
    .collect();

    if !partial_fields.is_empty() {
        page = page.child(info_banner(
            format!("Partial GPU Telemetry ({})", gpu.source),
            format!(
                "Unavailable metrics on this adapter: {}. Full thermal, power, and clock counters currently require NVIDIA NVML; AMD and Intel adapters fall back to Windows DXGI metadata without fabricating missing values.",
                partial_fields.join(", ")
            ),
            theme.status_info,
            theme.status_info_bg,
            &theme,
        ));
    }

    // KPI cards: Utilization, Temperature, Power, Clock
    let mut kpis = div().flex().flex_wrap().gap_4().w_full();

    let mut util_card = metric_card_shell(
        "GPU Utilization",
        format_percent(gpu.utilization_pct.value, gpu.utilization_pct.availability),
        gpu.utilization_pct.note.clone(),
        None,
        gpu.utilization_pct.availability,
        Some(&gpu.utilization_pct.source),
        theme.chart_gpu,
        &theme,
    )
    .flex_1()
    .min_w(px(200.0));
    if gpu.utilization_pct.availability == Availability::Available
        && gpu.utilization_pct.value.is_some()
    {
        util_card = util_card.child(progress_bar(
            gpu.utilization_pct.value.unwrap_or(0.0),
            theme.chart_gpu,
            6.0,
            &theme,
        ));
    }
    kpis = kpis.child(util_card);

    kpis = kpis.child(
        metric_card_shell(
            "GPU Temperature",
            format_temp(gpu.temperature_c.value, gpu.temperature_c.availability),
            Some(format!("Alert limit: {:.0} °C", alerts.gpu_temp_high_c)),
            None,
            gpu.temperature_c.availability,
            Some(&gpu.temperature_c.source),
            theme.status_attention,
            &theme,
        )
        .flex_1()
        .min_w(px(200.0)),
    );

    kpis = kpis.child(
        metric_card_shell(
            "GPU Power Draw",
            format_watts(gpu.power_w.value, gpu.power_w.availability),
            gpu.power_w.note.clone(),
            None,
            gpu.power_w.availability,
            Some(&gpu.power_w.source),
            theme.chart_battery,
            &theme,
        )
        .flex_1()
        .min_w(px(200.0)),
    );

    kpis = kpis.child(
        metric_card_shell(
            "Core Clock",
            format_clock_mhz(gpu.clock_mhz.value, gpu.clock_mhz.availability),
            gpu.clock_mhz.note.clone(),
            None,
            gpu.clock_mhz.availability,
            Some(&gpu.clock_mhz.source),
            theme.accent,
            &theme,
        )
        .flex_1()
        .min_w(px(200.0)),
    );
    page = page.child(kpis);

    // Dedicated & Shared VRAM bars (strictly honest — never render "(0%)" for unavailable!)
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
            format!("{used:.0} MB / {total:.0} MB ({pct:.1}%)")
        }
        (_, None, Availability::Available, Some(total), _) => format!(
            "Usage {} · Total {:.0} MB",
            unavailable_label(gpu.vram_used_mb.availability),
            total
        ),
        _ => unavailable_label(gpu.vram_used_mb.availability).to_string(),
    };

    let mut dedicated_block = subcard(&theme).flex_1().min_w(px(280.0)).child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.text_primary)
                    .child("Dedicated VRAM"),
            )
            .child(availability_pill(
                gpu.vram_used_mb.availability,
                Some(&gpu.vram_used_mb.source),
                &theme,
            )),
    );
    dedicated_block = dedicated_block.child(
        div()
            .text_sm()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(theme.text_primary)
            .child(vram_summary),
    );
    if let Some(pct) = vram_pct {
        dedicated_block = dedicated_block.child(progress_bar(pct, theme.chart_gpu, 8.0, &theme));
    } else {
        dedicated_block = dedicated_block.child(
            div()
                .text_xs()
                .text_color(theme.text_muted)
                .child("Live VRAM usage counter unavailable; bar omitted rather than showing 0%."),
        );
    }

    let shared_block = subcard(&theme)
        .flex_1()
        .min_w(px(280.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text_primary)
                        .child("Shared System Memory Budget"),
                )
                .child(availability_pill(
                    gpu.shared_memory_mb.availability,
                    Some(&gpu.shared_memory_mb.source),
                    &theme,
                )),
        )
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.text_primary)
                .child(format_reading(&gpu.shared_memory_mb)),
        )
        .child(
            div()
                .text_xs()
                .text_color(theme.text_muted)
                .child("System RAM shared with the graphics adapter (DXGI budget)."),
        );

    page = page.child(
        card(&theme)
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.text_primary)
                    .child("Graphics Memory"),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_3()
                    .w_full()
                    .child(dedicated_block)
                    .child(shared_block),
            ),
    );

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
        card(&theme)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text_primary)
                            .child(format!("{} History", gpu.name)),
                    )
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

    page.into_any_element()
}
