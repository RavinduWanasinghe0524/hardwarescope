//! Top-level GPUI desktop application shell, Tokio runtime bootstrap, and clean exit handling.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    div, prelude::*, px, size, App, Bounds, Context, FontWeight, Render, Rgba, TitlebarOptions,
    Window, WindowBounds, WindowKind, WindowOptions,
};
use gpui_platform::application;
use tracing::{info, warn};
use tracing_subscriber::EnvFilter;

use crate::database::Database;
use crate::models::{
    AppSettings, Availability, HardwareSnapshot, HealthStatus, ThemeMode, ViewProfile,
};
use crate::monitoring::MonitoringRuntime;
use crate::ui::components::export_modal::render_export_modal;
use crate::ui::components::formatters::format_relative_time;
use crate::ui::pages::render_active_page;
use crate::ui::state::{NavRoute, SharedBackend, UiState};
use crate::ui::theme::ThemePalette;
use crate::ui::widget::MiniWidget;

const VIEW_PROFILES: &[(ViewProfile, &str)] = &[
    (ViewProfile::Everyday, "Everyday"),
    (ViewProfile::Laptop, "Laptop"),
    (ViewProfile::Gaming, "Gaming"),
    (ViewProfile::Storage, "Storage"),
    (ViewProfile::Developer, "Developer"),
];

const NAV_MONITOR: &[NavRoute] = &[
    NavRoute::Overview,
    NavRoute::Cpu,
    NavRoute::Gpu,
    NavRoute::Ram,
    NavRoute::Storage,
    NavRoute::Battery,
    NavRoute::Sensors,
];

const NAV_ANALYSIS: &[NavRoute] = &[NavRoute::Explain, NavRoute::Timeline];

const NAV_SYSTEM: &[NavRoute] = &[NavRoute::Settings];

fn sidebar_label(route: NavRoute) -> &'static str {
    match route {
        NavRoute::Overview => "Overview",
        NavRoute::Cpu => "CPU",
        NavRoute::Gpu => "GPU",
        NavRoute::Ram => "Memory",
        NavRoute::Storage => "Storage",
        NavRoute::Battery => "Battery",
        NavRoute::Sensors => "Sensors",
        NavRoute::Explain => "Insights",
        NavRoute::Timeline => "Timeline",
        NavRoute::Settings => "Settings",
    }
}

fn route_accent(route: NavRoute, theme: &ThemePalette) -> Rgba {
    match route {
        NavRoute::Cpu => theme.chart_cpu,
        NavRoute::Gpu => theme.chart_gpu,
        NavRoute::Ram => theme.chart_ram,
        NavRoute::Storage => theme.chart_storage,
        NavRoute::Battery => theme.chart_battery,
        _ => theme.accent,
    }
}

/// Main HardwareScope dashboard window root view.
pub struct HardwareScopeApp {
    pub(crate) backend: Arc<SharedBackend>,
    pub(crate) ui: UiState,
    pub(crate) theme: ThemePalette,
    pub(crate) snapshot: Option<HardwareSnapshot>,
    pub(crate) settings: AppSettings,
    last_rev: u64,
}

impl HardwareScopeApp {
    pub fn new(backend: Arc<SharedBackend>, cx: &mut Context<Self>) -> Self {
        let settings = backend.settings();
        let theme = ThemePalette::for_mode(settings.theme);
        let snapshot = backend.live_snapshot();
        let last_rev = backend.snapshot_revision();
        let ui = UiState::from_settings(&settings);

        // Reactive 1-second GPUI background poll: updates view when snapshot_rev or settings change.
        let poll_backend = Arc::clone(&backend);
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_secs(1)).await;

            let rev = poll_backend.snapshot_revision();
            let current_settings = poll_backend.settings();
            let res = this.update(cx, |app, cx| {
                let widget_alive = cx
                    .windows()
                    .iter()
                    .any(|w| w.downcast::<MiniWidget>().is_some());
                let changed = app.last_rev != rev
                    || app.settings != current_settings
                    || app.ui.widget_open != widget_alive;

                if changed {
                    app.last_rev = rev;
                    app.snapshot = poll_backend.live_snapshot();
                    app.settings = current_settings;
                    app.theme = ThemePalette::for_mode(app.settings.theme);
                    app.ui.active_profile = app.settings.active_profile;
                    app.ui.widget_open = widget_alive;
                    cx.notify();
                }
            });
            if res.is_err() {
                break;
            }
        })
        .detach();

        Self {
            backend,
            ui,
            theme,
            snapshot,
            settings,
            last_rev,
        }
    }

    /// Navigates the main dashboard to `route`.
    pub(crate) fn navigate(&mut self, route: NavRoute, cx: &mut Context<Self>) {
        self.ui.active_route = route;
        cx.notify();
    }

    /// Switches the active `ViewProfile` and persists it to local settings.
    pub(crate) fn set_profile(&mut self, profile: ViewProfile, cx: &mut Context<Self>) {
        self.ui.active_profile = profile;
        let mut next = self.settings.clone();
        next.active_profile = profile;
        self.update_settings(next, cx);
    }

    /// Validates, applies, and persists updated `AppSettings`, syncing the active palette.
    pub(crate) fn update_settings(&mut self, next: AppSettings, cx: &mut Context<Self>) {
        match self.backend.update_settings(next) {
            Ok(saved) => {
                self.settings = saved;
                self.theme = ThemePalette::for_mode(self.settings.theme);
                self.ui.active_profile = self.settings.active_profile;
                self.ui.status_banner = None;
            }
            Err(err) => {
                self.ui.status_banner = Some(err);
            }
        }
        cx.notify();
    }

    /// Opens the redacted export preview modal.
    pub(crate) fn open_export_modal(&mut self, cx: &mut Context<Self>) {
        self.ui.export_modal_open = true;
        self.ui.export_status_msg = None;
        cx.notify();
    }

    /// Toggles the compact floating mini widget window open or closed.
    pub(crate) fn toggle_mini_widget(&mut self, cx: &mut Context<Self>) {
        let existing_widget = cx
            .windows()
            .into_iter()
            .find(|w| w.downcast::<MiniWidget>().is_some());

        if let Some(handle) = existing_widget {
            let _ = cx.update_window(handle, |_, window, _| {
                window.remove_window();
            });
            self.ui.widget_open = false;
            self.backend.set_widget_visibility(false);
            let mut next = self.settings.clone();
            next.widget.enabled = false;
            self.update_settings(next, cx);
            return;
        }

        let backend = Arc::clone(&self.backend);
        let bounds = Bounds::centered(None, size(px(400.0), px(188.0)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(330.0), px(156.0))),
            titlebar: Some(TitlebarOptions {
                title: Some("HardwareScope Mini".into()),
                appears_transparent: true,
                traffic_light_position: None,
            }),
            kind: WindowKind::Floating,
            is_resizable: true,
            is_minimizable: false,
            ..Default::default()
        };

        cx.open_window(options, move |_window, cx| {
            let b = Arc::clone(&backend);
            cx.new(move |cx| MiniWidget::new(b, cx))
        })
        .detach_and_log_err(cx);

        self.ui.widget_open = true;
        self.backend.set_widget_visibility(true);
        let mut next = self.settings.clone();
        next.widget.enabled = true;
        self.update_settings(next, cx);
    }

    /// Triggers an immediate non-blocking hardware telemetry refresh.
    pub(crate) fn refresh_now(&mut self, cx: &mut Context<Self>) {
        self.backend.trigger_refresh_async();
        cx.notify();
    }
}

impl Render for HardwareScopeApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.theme = ThemePalette::for_mode(self.settings.theme);
        let theme = self.theme;
        let active_route = self.ui.active_route;
        let active_profile = self.ui.active_profile;
        let widget_is_open = cx
            .windows()
            .iter()
            .any(|w| w.downcast::<MiniWidget>().is_some());
        self.ui.widget_open = widget_is_open;

        // Subtle sidebar indicators only when actionable.
        let storage_alert = self.snapshot.as_ref().and_then(|snap| {
            if snap
                .drives
                .iter()
                .any(|d| d.health_status == HealthStatus::Warning)
            {
                Some(HealthStatus::Warning)
            } else if snap
                .drives
                .iter()
                .any(|d| d.health_status == HealthStatus::Attention)
            {
                Some(HealthStatus::Attention)
            } else {
                None
            }
        });

        let battery_health_badge = self.snapshot.as_ref().and_then(|snap| {
            if !snap.battery.present
                || snap.battery.capacity_health_pct.availability != Availability::Available
            {
                return None;
            }
            let pct = snap
                .battery
                .capacity_health_pct
                .value
                .filter(|v| v.is_finite())?;
            let status = if pct >= 80.0 {
                HealthStatus::Normal
            } else if pct >= 60.0 {
                HealthStatus::Attention
            } else {
                HealthStatus::Warning
            };
            Some((pct, status))
        });

        let degraded_count = self
            .snapshot
            .as_ref()
            .map(|snap| snap.degraded_collectors.len())
            .unwrap_or(0);

        let last_sample_label = self
            .snapshot
            .as_ref()
            .map(|snap| format_relative_time(snap.timestamp_ms))
            .unwrap_or_else(|| "starting".to_string());

        let status_banner = self.ui.status_banner.clone();
        let show_export_modal = self.ui.export_modal_open;

        // Render active page and optional export modal before constructing the outer shell.
        let page_content = render_active_page(self, window, cx);
        let export_modal = if show_export_modal {
            Some(render_export_modal(self, cx))
        } else {
            None
        };

        // Clean geometric 24x24 app emblem (3 vertical instrument bars) + title + live dot.
        let sidebar_header = div()
            .flex()
            .items_center()
            .justify_between()
            .h(px(52.0))
            .px_3()
            .border_b_1()
            .border_color(theme.border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(9.0))
                    .child(
                        div()
                            .flex()
                            .items_end()
                            .justify_center()
                            .gap(px(2.0))
                            .w(px(24.0))
                            .h(px(24.0))
                            .pb(px(5.0))
                            .rounded_md()
                            .bg(theme.accent)
                            .flex_none()
                            .child(
                                div()
                                    .w(px(3.0))
                                    .h(px(7.0))
                                    .rounded_full()
                                    .bg(theme.text_on_accent),
                            )
                            .child(
                                div()
                                    .w(px(3.0))
                                    .h(px(13.0))
                                    .rounded_full()
                                    .bg(theme.text_on_accent),
                            )
                            .child(
                                div()
                                    .w(px(3.0))
                                    .h(px(9.0))
                                    .rounded_full()
                                    .bg(theme.text_on_accent),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(14.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text_primary)
                            .child("HardwareScope"),
                    ),
            )
            .child(
                div()
                    .w(px(7.0))
                    .h(px(7.0))
                    .rounded_full()
                    .bg(theme.status_normal)
                    .flex_none(),
            );

        let nav_section = |heading: &'static str, routes: &'static [NavRoute]| {
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .px_2()
                        .pt_2()
                        .pb(px(4.0))
                        .text_size(px(10.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text_muted)
                        .child(heading),
                )
                .children(routes.iter().copied().map(|route| {
                    let is_active = route == active_route;
                    let indicator_color = if is_active {
                        route_accent(route, &theme)
                    } else {
                        Rgba {
                            a: 0.45,
                            ..theme.text_muted
                        }
                    };

                    let mut item = div()
                        .id(("nav-route", route as usize))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .pr_2()
                        .pl(px(2.0))
                        .py(px(6.0))
                        .rounded_md()
                        .cursor_pointer()
                        .bg(if is_active {
                            theme.bg_active
                        } else {
                            theme.bg_sidebar
                        })
                        .hover(move |s| s.bg(theme.bg_hover))
                        .on_click(cx.listener(move |this, _ev, _window, cx| {
                            this.navigate(route, cx);
                        }))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(9.0))
                                .min_w(px(0.0))
                                .child(
                                    div()
                                        .w(px(3.0))
                                        .h(px(14.0))
                                        .rounded_full()
                                        .bg(if is_active {
                                            theme.accent
                                        } else {
                                            Rgba {
                                                a: 0.0,
                                                ..theme.accent
                                            }
                                        })
                                        .flex_none(),
                                )
                                .child(
                                    div()
                                        .w(px(6.0))
                                        .h(px(6.0))
                                        .rounded_full()
                                        .bg(indicator_color)
                                        .flex_none(),
                                )
                                .child(
                                    div()
                                        .text_size(px(13.0))
                                        .font_weight(if is_active {
                                            FontWeight::MEDIUM
                                        } else {
                                            FontWeight::NORMAL
                                        })
                                        .text_color(if is_active {
                                            theme.text_primary
                                        } else {
                                            theme.text_secondary
                                        })
                                        .truncate()
                                        .child(sidebar_label(route)),
                                ),
                        );

                    if route == NavRoute::Storage {
                        if let Some(alert) = storage_alert {
                            let (dot_color, _) = theme.health_colors(alert);
                            item = item.child(
                                div()
                                    .w(px(7.0))
                                    .h(px(7.0))
                                    .rounded_full()
                                    .bg(dot_color)
                                    .flex_none(),
                            );
                        }
                    } else if route == NavRoute::Battery {
                        if let Some((pct, health_status)) = battery_health_badge {
                            let (fg, bg) = theme.health_colors(health_status);
                            item = item.child(
                                div()
                                    .px(px(6.0))
                                    .py(px(1.0))
                                    .rounded_full()
                                    .bg(bg)
                                    .text_size(px(10.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(fg)
                                    .flex_none()
                                    .child(format!("{pct:.0}%")),
                            );
                        }
                    } else if route == NavRoute::Sensors && degraded_count > 0 {
                        item = item.child(
                            div()
                                .px(px(5.0))
                                .py(px(1.0))
                                .rounded_full()
                                .bg(theme.status_attention_bg)
                                .text_size(px(10.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.status_attention)
                                .flex_none()
                                .child(format!("{degraded_count}")),
                        );
                    }

                    item
                }))
        };

        let nav_body = div()
            .flex()
            .flex_col()
            .flex_1()
            .gap_2()
            .px_2()
            .py_2()
            .child(nav_section("MONITOR", NAV_MONITOR))
            .child(nav_section("ANALYSIS", NAV_ANALYSIS))
            .child(nav_section("SYSTEM", NAV_SYSTEM));

        let sidebar_footer = div()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .px_3()
            .py(px(10.0))
            .border_t_1()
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
                            .bg(theme.status_normal)
                            .flex_none(),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(theme.text_muted)
                            .child("Local SQLite · Offline"),
                    ),
            )
            .child(
                div()
                    .text_size(px(10.0))
                    .text_color(theme.text_muted)
                    .child(last_sample_label),
            );

        let sidebar = div()
            .flex()
            .flex_col()
            .w(px(216.0))
            .flex_none()
            .h_full()
            .bg(theme.bg_sidebar)
            .border_r_1()
            .border_color(theme.border)
            .child(sidebar_header)
            .child(nav_body)
            .child(sidebar_footer);

        // Compact segmented ViewProfile track
        let profile_switcher = div()
            .flex()
            .items_center()
            .gap(px(2.0))
            .p(px(2.0))
            .rounded_md()
            .bg(theme.bg_app)
            .border_1()
            .border_color(theme.border)
            .children(
                VIEW_PROFILES
                    .iter()
                    .enumerate()
                    .map(|(idx, (profile, label))| {
                        let profile = *profile;
                        let is_active = profile == active_profile;
                        div()
                            .id(("profile-pill", idx))
                            .px(px(8.0))
                            .py(px(3.0))
                            .rounded_sm()
                            .cursor_pointer()
                            .bg(if is_active {
                                theme.bg_surface
                            } else {
                                theme.bg_app
                            })
                            .hover(move |s| s.bg(theme.bg_hover))
                            .text_size(px(11.0))
                            .font_weight(if is_active {
                                FontWeight::MEDIUM
                            } else {
                                FontWeight::NORMAL
                            })
                            .text_color(if is_active {
                                theme.text_primary
                            } else {
                                theme.text_muted
                            })
                            .whitespace_nowrap()
                            .child(*label)
                            .on_click(cx.listener(move |this, _ev, _window, cx| {
                                this.set_profile(profile, cx);
                            }))
                    }),
            );

        // Sleek single-row 52px topbar
        let top_bar = div()
            .flex()
            .items_center()
            .justify_between()
            .gap_4()
            .w_full()
            .h(px(52.0))
            .flex_none()
            .px_5()
            .bg(theme.bg_surface)
            .border_b_1()
            .border_color(theme.border)
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .gap_2()
                    .min_w(px(0.0))
                    .child(
                        div()
                            .text_size(px(15.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text_primary)
                            .whitespace_nowrap()
                            .child(active_route.label()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.text_muted)
                            .truncate()
                            .child(active_route.subtitle()),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .flex_none()
                    .child(profile_switcher)
                    .child(div().w(px(1.0)).h(px(18.0)).bg(theme.border).mx(px(2.0)))
                    .child(
                        div()
                            .id("btn-refresh-now")
                            .px(px(9.0))
                            .py(px(4.0))
                            .rounded_md()
                            .cursor_pointer()
                            .hover(move |s| s.bg(theme.bg_hover))
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme.text_secondary)
                            .whitespace_nowrap()
                            .child("Refresh")
                            .on_click(cx.listener(|this, _ev, _window, cx| {
                                this.refresh_now(cx);
                            })),
                    )
                    .child(
                        div()
                            .id("btn-toggle-theme")
                            .px(px(9.0))
                            .py(px(4.0))
                            .rounded_md()
                            .cursor_pointer()
                            .hover(move |s| s.bg(theme.bg_hover))
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme.text_secondary)
                            .whitespace_nowrap()
                            .child(if theme.is_dark { "Light" } else { "Dark" })
                            .on_click(cx.listener(move |this, _ev, _window, cx| {
                                let mut next = this.settings.clone();
                                next.theme = if theme.is_dark {
                                    ThemeMode::Light
                                } else {
                                    ThemeMode::Dark
                                };
                                this.update_settings(next, cx);
                            })),
                    )
                    .child(
                        div()
                            .id("btn-toggle-widget")
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .px(px(9.0))
                            .py(px(4.0))
                            .rounded_md()
                            .cursor_pointer()
                            .bg(if widget_is_open {
                                theme.accent_subtle
                            } else {
                                theme.bg_surface
                            })
                            .hover(move |s| s.bg(theme.bg_hover))
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(if widget_is_open {
                                theme.accent
                            } else {
                                theme.text_secondary
                            })
                            .whitespace_nowrap()
                            .child(div().w(px(5.0)).h(px(5.0)).rounded_full().bg(
                                if widget_is_open {
                                    theme.accent
                                } else {
                                    theme.text_muted
                                },
                            ))
                            .child("Widget")
                            .on_click(cx.listener(|this, _ev, _window, cx| {
                                this.toggle_mini_widget(cx);
                            })),
                    )
                    .child(
                        div()
                            .id("btn-open-export")
                            .px(px(10.0))
                            .py(px(4.0))
                            .rounded_md()
                            .cursor_pointer()
                            .bg(theme.accent)
                            .hover(move |s| s.bg(theme.accent_hover))
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme.text_on_accent)
                            .whitespace_nowrap()
                            .child("Export")
                            .on_click(cx.listener(|this, _ev, _window, cx| {
                                this.open_export_modal(cx);
                            })),
                    ),
            );

        let mut main_col = div()
            .flex()
            .flex_col()
            .flex_1()
            .h_full()
            .overflow_hidden()
            .child(top_bar);

        if let Some(banner_msg) = status_banner {
            main_col = main_col.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_5()
                    .py_2()
                    .bg(theme.status_warning_bg)
                    .border_b_1()
                    .border_color(theme.border)
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.status_warning)
                            .child(banner_msg),
                    )
                    .child(
                        div()
                            .id("btn-dismiss-banner")
                            .px_2()
                            .py(px(1.0))
                            .rounded_sm()
                            .cursor_pointer()
                            .text_xs()
                            .text_color(theme.status_warning)
                            .child("Dismiss")
                            .on_click(cx.listener(|this, _ev, _window, cx| {
                                this.ui.status_banner = None;
                                cx.notify();
                            })),
                    ),
            );
        }

        let scroll_content = div()
            .id("main-scroll-area")
            .flex_1()
            .size_full()
            .overflow_y_scroll()
            .p_5()
            .child(page_content);

        main_col = main_col.child(scroll_content);

        let mut root = div()
            .relative()
            .flex()
            .size_full()
            .bg(theme.bg_app)
            .text_color(theme.text_primary)
            .child(sidebar)
            .child(main_col);

        if let Some(modal) = export_modal {
            root = root.child(modal);
        }

        root
    }
}

/// Resolves the per-user local data directory (`%LOCALAPPDATA%\HardwareScope` on Windows).
fn resolve_data_dir() -> PathBuf {
    #[cfg(windows)]
    {
        if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
            if !local_app_data.trim().is_empty() {
                return PathBuf::from(local_app_data).join("HardwareScope");
            }
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        if !home.trim().is_empty() {
            return PathBuf::from(home).join(".hardwarescope");
        }
    }
    std::env::temp_dir().join("hardwarescope")
}

/// Bootstraps SQLite, Tokio `MonitoringRuntime`, and the GPUI desktop event loop.
pub fn run_app() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("hardwarescope=info,warn")),
        )
        .try_init();

    // Initialize GPUI platform FIRST on the main thread so Windows OLE (STA) is established
    // before any telemetry provider touches COM.
    let app = application();

    let tokio_rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .thread_name("hardwarescope-telemetry")
        .build()
        .expect("Failed to initialize Tokio runtime for HardwareScope monitoring");

    let data_dir = resolve_data_dir();
    let db_path = data_dir.join("hardwarescope.sqlite3");
    let export_dir = data_dir.join("exports");

    info!(path = %db_path.display(), "Opening HardwareScope SQLite database");
    let db = Arc::new(Database::open(&db_path).unwrap_or_else(|err| {
        warn!(error = %err, "Failed to open SQLite file; falling back to in-memory DB");
        Database::open_in_memory().expect("in-memory SQLite fallback")
    }));

    // Construct MonitoringRuntime (and all Windows hardware providers) on a Tokio worker thread
    // so COM/WMI/DXGI initialization never alters the main GPUI thread's STA apartment.
    let runtime_db = Arc::clone(&db);
    let runtime = tokio_rt
        .block_on(tokio_rt.spawn_blocking(move || Arc::new(MonitoringRuntime::new(runtime_db))))
        .expect("Failed to initialize HardwareScope monitoring runtime");
    runtime.start(tokio_rt.handle());

    let backend = Arc::new(SharedBackend::new(
        db,
        runtime,
        tokio_rt.handle().clone(),
        export_dir,
    ));

    let quit_backend = Arc::clone(&backend);
    let main_backend = Arc::clone(&backend);

    app.run(move |cx: &mut App| {
        let on_quit_backend = Arc::clone(&quit_backend);
        cx.on_app_quit(move |_cx| {
            let b = Arc::clone(&on_quit_backend);
            async move {
                info!(
                    "HardwareScope quitting; stopping monitoring runtime and flushing SQLite WAL"
                );
                b.stop();
            }
        })
        .detach();

        cx.on_window_closed(|cx, _window_id| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        let bounds = Bounds::centered(None, size(px(1280.0), px(820.0)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(960.0), px(640.0))),
            titlebar: Some(TitlebarOptions {
                title: Some("HardwareScope — Hardware Monitor".into()),
                appears_transparent: false,
                traffic_light_position: None,
            }),
            app_id: Some("com.hardwarescope.desktop".to_string()),
            ..Default::default()
        };

        let window_backend = Arc::clone(&main_backend);
        cx.open_window(options, move |_window, cx| {
            let b = Arc::clone(&window_backend);
            cx.new(move |cx| HardwareScopeApp::new(b, cx))
        })
        .detach_and_log_err(cx);

        cx.activate(true);
    });

    // Ensure monitoring runtime stops and WAL checkpoints even if event loop exits abruptly.
    backend.stop();
    drop(tokio_rt);
}
