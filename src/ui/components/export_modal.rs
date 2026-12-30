//! Privacy-redacted export preview modal (CSV / JSON / HTML) with clipboard copy and local save.

use std::path::Path;

use gpui::{div, prelude::*, px, ClipboardItem, Context, Div, FontWeight};

use crate::models::ExportFormat;
use crate::ui::app::HardwareScopeApp;
use crate::ui::components::formatters::format_bytes;

const MAX_PREVIEW_CHARS: usize = 16_000;

const FORMAT_OPTIONS: &[(ExportFormat, &str)] = &[
    (ExportFormat::Json, "JSON"),
    (ExportFormat::Csv, "CSV"),
    (ExportFormat::Html, "HTML"),
];

const WINDOW_OPTIONS: &[(u32, &str)] = &[(15, "15m"), (60, "1h"), (360, "6h"), (1440, "24h")];

/// Renders the centered overlay dialog for previewing, redacting, copying, and saving reports.
pub fn render_export_modal(app: &mut HardwareScopeApp, cx: &mut Context<HardwareScopeApp>) -> Div {
    let theme = app.theme;
    let active_format = app.ui.export_format;
    let active_window = app.ui.explain_window_mins;
    let redaction = app.ui.export_redaction.clone();
    let status_msg = app.ui.export_status_msg.clone();

    let preview_result = app
        .backend
        .export_preview(active_format, &redaction, active_window);

    let (preview_display, full_content, suggested_name, redacted_fields, preview_error) =
        match preview_result {
            Ok(preview) => {
                let total_bytes = preview.content.len();
                let display = if preview.content.chars().count() > MAX_PREVIEW_CHARS {
                    let truncated: String =
                        preview.content.chars().take(MAX_PREVIEW_CHARS).collect();
                    format!(
                        "{truncated}\n\n--- Preview truncated ({total_bytes} bytes total). Full report is copied or saved. ---"
                    )
                } else {
                    preview.content.clone()
                };
                (
                    display,
                    Some(preview.content),
                    preview.suggested_filename,
                    preview.redacted_fields,
                    None,
                )
            }
            Err(err) => (
                String::new(),
                None,
                "hardwarescope-report".to_string(),
                Vec::new(),
                Some(err),
            ),
        };

    let redacted_count = redacted_fields.len();
    let (redacted_fg, redacted_bg) = if redacted_count > 0 {
        (theme.status_normal, theme.status_normal_bg)
    } else {
        (theme.status_attention, theme.status_attention_bg)
    };

    // Format selector pills
    let format_pills = div()
        .flex()
        .items_center()
        .gap_1()
        .p(px(2.0))
        .rounded_md()
        .bg(theme.bg_app)
        .border_1()
        .border_color(theme.border)
        .children(
            FORMAT_OPTIONS
                .iter()
                .enumerate()
                .map(|(idx, (fmt, label))| {
                    let fmt = *fmt;
                    let is_active = fmt == active_format;
                    div()
                        .id(("export-fmt", idx))
                        .px_3()
                        .py(px(4.0))
                        .rounded_sm()
                        .cursor_pointer()
                        .bg(if is_active {
                            theme.accent_subtle
                        } else {
                            theme.bg_app
                        })
                        .hover(move |s| s.bg(theme.bg_hover))
                        .text_xs()
                        .font_weight(if is_active {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(if is_active {
                            theme.accent
                        } else {
                            theme.text_secondary
                        })
                        .child(*label)
                        .on_click(cx.listener(move |this, _ev, _window, cx| {
                            this.ui.export_format = fmt;
                            this.ui.export_status_msg = None;
                            cx.notify();
                        }))
                }),
        );

    // Time window selector pills
    let window_pills = div()
        .flex()
        .items_center()
        .gap_1()
        .p(px(2.0))
        .rounded_md()
        .bg(theme.bg_app)
        .border_1()
        .border_color(theme.border)
        .children(
            WINDOW_OPTIONS
                .iter()
                .enumerate()
                .map(|(idx, (mins, label))| {
                    let mins = *mins;
                    let is_active = mins == active_window;
                    div()
                        .id(("export-win", idx))
                        .px_2()
                        .py(px(4.0))
                        .rounded_sm()
                        .cursor_pointer()
                        .bg(if is_active {
                            theme.accent_subtle
                        } else {
                            theme.bg_app
                        })
                        .hover(move |s| s.bg(theme.bg_hover))
                        .text_xs()
                        .font_weight(if is_active {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(if is_active {
                            theme.accent
                        } else {
                            theme.text_secondary
                        })
                        .child(*label)
                        .on_click(cx.listener(move |this, _ev, _window, cx| {
                            this.ui.explain_window_mins = mins;
                            this.ui.export_status_msg = None;
                            cx.notify();
                        }))
                }),
        );

    // Privacy redaction checkboxes
    let redaction_row = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(redaction_checkbox(
            "redact-serials",
            "Exclude serial numbers",
            redaction.exclude_serial_numbers,
            theme,
            cx.listener(|this, _ev, _window, cx| {
                this.ui.export_redaction.exclude_serial_numbers =
                    !this.ui.export_redaction.exclude_serial_numbers;
                this.ui.export_status_msg = None;
                cx.notify();
            }),
        ))
        .child(redaction_checkbox(
            "redact-hostname",
            "Exclude hostname",
            redaction.exclude_hostname,
            theme,
            cx.listener(|this, _ev, _window, cx| {
                this.ui.export_redaction.exclude_hostname =
                    !this.ui.export_redaction.exclude_hostname;
                this.ui.export_status_msg = None;
                cx.notify();
            }),
        ))
        .child(redaction_checkbox(
            "redact-volumes",
            "Exclude volume paths",
            redaction.exclude_volume_paths,
            theme,
            cx.listener(|this, _ev, _window, cx| {
                this.ui.export_redaction.exclude_volume_paths =
                    !this.ui.export_redaction.exclude_volume_paths;
                this.ui.export_status_msg = None;
                cx.notify();
            }),
        ))
        .child(redaction_checkbox(
            "redact-processes",
            "Exclude process names",
            redaction.exclude_process_names,
            theme,
            cx.listener(|this, _ev, _window, cx| {
                this.ui.export_redaction.exclude_process_names =
                    !this.ui.export_redaction.exclude_process_names;
                this.ui.export_status_msg = None;
                cx.notify();
            }),
        ));

    // Redacted fields pill summary
    let redacted_summary = if redacted_fields.is_empty() {
        "0 fields redacted (raw identifiers included)".to_string()
    } else {
        format!(
            "{redacted_count} field{} redacted: {}",
            if redacted_count == 1 { "" } else { "s" },
            redacted_fields.join(", ")
        )
    };

    let preview_size_label = full_content
        .as_ref()
        .map(|c| format_bytes(c.len() as u64))
        .unwrap_or_else(|| "0 B".to_string());

    let preview_box = div()
        .id("export-preview-scroll")
        .w_full()
        .h(px(260.0))
        .overflow_y_scroll()
        .p_3()
        .rounded_md()
        .bg(theme.bg_app)
        .border_1()
        .border_color(theme.border)
        .text_xs()
        .text_color(if preview_error.is_some() {
            theme.status_warning
        } else {
            theme.text_secondary
        })
        .child(match preview_error {
            Some(err) => err,
            None => preview_display,
        });

    let copy_content = full_content.clone();
    let can_export = full_content.is_some();

    let copy_btn = div()
        .id("btn-export-copy")
        .px_3()
        .py(px(6.0))
        .rounded_md()
        .cursor_pointer()
        .bg(theme.bg_surface_alt)
        .border_1()
        .border_color(theme.border_strong)
        .hover(move |s| s.bg(theme.bg_hover))
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .text_color(if can_export {
            theme.text_primary
        } else {
            theme.text_muted
        })
        .child("Copy to Clipboard")
        .on_click(cx.listener(move |this, _ev, _window, cx| {
            if let Some(ref text) = copy_content {
                cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
                this.ui.export_status_msg =
                    Some("Copied full redacted report to clipboard.".to_string());
                cx.notify();
            }
        }));

    let save_btn = div()
        .id("btn-export-save")
        .px_4()
        .py(px(6.0))
        .rounded_md()
        .cursor_pointer()
        .bg(if can_export {
            theme.accent
        } else {
            theme.bg_surface_alt
        })
        .hover(move |s| {
            s.bg(if can_export {
                theme.accent_hover
            } else {
                theme.bg_surface_alt
            })
        })
        .text_xs()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(if can_export {
            theme.text_on_accent
        } else {
            theme.text_muted
        })
        .child("Save Report")
        .on_click(cx.listener(move |this, _ev, _window, cx| {
            if !can_export {
                return;
            }
            let fmt = this.ui.export_format;
            let red = this.ui.export_redaction.clone();
            let win = this.ui.explain_window_mins;
            match this.backend.save_export(fmt, &red, win, None) {
                Ok(saved) => {
                    let size_str = format_bytes(saved.bytes_written as u64);
                    this.ui.export_status_msg = Some(format!(
                        "Saved {size_str} ({} redacted) to {}",
                        saved.redacted_fields.len(),
                        saved.path
                    ));
                    cx.reveal_path(Path::new(&saved.path));
                }
                Err(err) => {
                    this.ui.export_status_msg = Some(format!("Failed to save report: {err}"));
                }
            }
            cx.notify();
        }));

    let close_footer_btn = div()
        .id("btn-export-cancel")
        .px_3()
        .py(px(6.0))
        .rounded_md()
        .cursor_pointer()
        .bg(theme.bg_surface_alt)
        .border_1()
        .border_color(theme.border)
        .hover(move |s| s.bg(theme.bg_hover))
        .text_xs()
        .text_color(theme.text_secondary)
        .child("Close")
        .on_click(cx.listener(|this, _ev, _window, cx| {
            this.ui.export_modal_open = false;
            this.ui.export_status_msg = None;
            cx.notify();
        }));

    let mut modal_card = div()
        .flex()
        .flex_col()
        .gap_4()
        .w(px(760.0))
        .max_w(px(860.0))
        .p_5()
        .rounded_lg()
        .bg(theme.bg_surface)
        .border_1()
        .border_color(theme.border_strong)
        .shadow_lg()
        // Header
        .child(
            div()
                .flex()
                .items_start()
                .justify_between()
                .gap_4()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_lg()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.text_primary)
                                .child("Export Hardware Report"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.text_secondary)
                                .child("Preview and redact sensitive identifiers before copying or saving locally."),
                        ),
                )
                .child(
                    div()
                        .id("btn-export-x")
                        .px_2()
                        .py(px(2.0))
                        .rounded_sm()
                        .cursor_pointer()
                        .bg(theme.bg_surface_alt)
                        .border_1()
                        .border_color(theme.border)
                        .hover(move |s| s.bg(theme.bg_hover))
                        .text_sm()
                        .text_color(theme.text_secondary)
                        .child("×")
                        .on_click(cx.listener(|this, _ev, _window, cx| {
                            this.ui.export_modal_open = false;
                            this.ui.export_status_msg = None;
                            cx.notify();
                        })),
                ),
        )
        // Format + Window selectors
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .flex_wrap()
                .gap_3()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme.text_secondary)
                                .child("Format"),
                        )
                        .child(format_pills),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme.text_secondary)
                                .child("Explain Window"),
                        )
                        .child(window_pills),
                ),
        )
        // Privacy Redaction Controls
        .child(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .p_3()
                .rounded_md()
                .bg(theme.bg_surface_alt)
                .border_1()
                .border_color(theme.border)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .flex_wrap()
                        .gap_2()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.text_primary)
                                .child("Privacy Redaction"),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(5.0))
                                .px_2()
                                .py(px(2.0))
                                .rounded_full()
                                .bg(redacted_bg)
                                .child(
                                    div()
                                        .w(px(6.0))
                                        .h(px(6.0))
                                        .rounded_full()
                                        .bg(redacted_fg),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(redacted_fg)
                                        .child(redacted_summary),
                                ),
                        ),
                )
                .child(redaction_row),
        )
        // Preview header + scrollable preview
        .child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .text_xs()
                        .text_color(theme.text_muted)
                        .child(format!("Preview · {suggested_name}"))
                        .child(preview_size_label),
                )
                .child(preview_box),
        );

    if let Some(msg) = status_msg {
        let is_err = msg.starts_with("Failed");
        let (fg, bg) = if is_err {
            (theme.status_warning, theme.status_warning_bg)
        } else {
            (theme.status_normal, theme.status_normal_bg)
        };
        modal_card = modal_card.child(
            div()
                .px_3()
                .py_2()
                .rounded_md()
                .bg(bg)
                .border_1()
                .border_color(fg)
                .text_xs()
                .text_color(fg)
                .child(msg),
        );
    }

    // Footer actions
    modal_card = modal_card.child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .pt_1()
            .child(
                div()
                    .text_xs()
                    .text_color(theme.text_muted)
                    .child("100% local export — nothing leaves your PC"),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(close_footer_btn)
                    .child(copy_btn)
                    .child(save_btn),
            ),
    );

    div()
        .absolute()
        .inset_0()
        .bg(theme.bg_overlay)
        .flex()
        .items_center()
        .justify_center()
        .p_6()
        .child(modal_card)
}

fn redaction_checkbox(
    id: &'static str,
    label: &'static str,
    checked: bool,
    theme: crate::ui::theme::ThemePalette,
    on_click: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap_2()
        .px_2()
        .py(px(4.0))
        .rounded_sm()
        .cursor_pointer()
        .bg(if checked {
            theme.accent_subtle
        } else {
            theme.bg_surface
        })
        .border_1()
        .border_color(if checked { theme.accent } else { theme.border })
        .hover(move |s| s.bg(theme.bg_hover))
        .on_click(on_click)
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .w(px(14.0))
                .h(px(14.0))
                .rounded_sm()
                .bg(if checked { theme.accent } else { theme.bg_app })
                .border_1()
                .border_color(if checked {
                    theme.accent
                } else {
                    theme.border_strong
                })
                .text_xs()
                .font_weight(FontWeight::BOLD)
                .text_color(theme.text_on_accent)
                .child(if checked { "✓" } else { "" }),
        )
        .child(
            div()
                .text_xs()
                .text_color(if checked {
                    theme.text_primary
                } else {
                    theme.text_secondary
                })
                .child(label),
        )
}
