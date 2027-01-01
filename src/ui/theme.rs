//! Refined neutral Dark & Light palettes and semantic status colors for HardwareScope GPUI views.
//!
//! Designed around a calm, high-contrast native hardware-instrument aesthetic
//! (neutral obsidian/zinc in Dark, crisp alabaster/stone in Light) with cobalt blue
//! primary accents and restrained semantic colors reserved strictly for telemetry.

use gpui::{rgb, rgba, Rgba};

use crate::models::{Availability, HealthStatus, Severity, ThemeMode};

/// Semantic palette consumed by all GPUI components and pages.
#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    pub is_dark: bool,
    // Surfaces
    pub bg_app: Rgba,
    pub bg_sidebar: Rgba,
    pub bg_surface: Rgba,
    pub bg_surface_alt: Rgba,
    pub bg_hover: Rgba,
    pub bg_active: Rgba,
    pub bg_overlay: Rgba,
    // Borders
    pub border: Rgba,
    pub border_strong: Rgba,
    // Typography
    pub text_primary: Rgba,
    pub text_secondary: Rgba,
    pub text_muted: Rgba,
    pub text_on_accent: Rgba,
    // Primary accent (Cobalt / Steel Blue)
    pub accent: Rgba,
    pub accent_hover: Rgba,
    pub accent_subtle: Rgba,
    // Chart & subsystem accents
    pub chart_cpu: Rgba,
    pub chart_ram: Rgba,
    pub chart_gpu: Rgba,
    pub chart_storage: Rgba,
    pub chart_battery: Rgba,
    // Semantic status (fg + quiet soft bg)
    pub status_normal: Rgba,
    pub status_normal_bg: Rgba,
    pub status_attention: Rgba,
    pub status_attention_bg: Rgba,
    pub status_warning: Rgba,
    pub status_warning_bg: Rgba,
    pub status_critical: Rgba,
    pub status_critical_bg: Rgba,
    pub status_unknown: Rgba,
    pub status_unknown_bg: Rgba,
    pub status_info: Rgba,
    pub status_info_bg: Rgba,
}

impl ThemePalette {
    /// Neutral obsidian/zinc dark theme with crisp `#3b82f6` cobalt blue accent.
    pub fn dark() -> Self {
        Self {
            is_dark: true,
            bg_app: rgb(0x0d0e11),
            bg_sidebar: rgb(0x121418),
            bg_surface: rgb(0x181a20),
            bg_surface_alt: rgb(0x1d2028),
            bg_hover: rgb(0x20232b),
            bg_active: rgba(0x3b82f61f),
            bg_overlay: rgba(0x06070acc),
            border: rgb(0x272b35),
            border_strong: rgb(0x353b48),
            text_primary: rgb(0xf3f4f6),
            text_secondary: rgb(0x9ca3af),
            text_muted: rgb(0x6b7280),
            text_on_accent: rgb(0xffffff),
            accent: rgb(0x3b82f6),
            accent_hover: rgb(0x60a5fa),
            accent_subtle: rgba(0x3b82f61c),
            chart_cpu: rgb(0x3b82f6),
            chart_ram: rgb(0xa855f7),
            chart_gpu: rgb(0x6366f1),
            chart_storage: rgb(0x0ea5e9),
            chart_battery: rgb(0x10b981),
            status_normal: rgb(0x22c55e),
            status_normal_bg: rgba(0x22c55e1a),
            status_attention: rgb(0xf59e0b),
            status_attention_bg: rgba(0xf59e0b1a),
            status_warning: rgb(0xef4444),
            status_warning_bg: rgba(0xef44441a),
            status_critical: rgb(0xf43f5e),
            status_critical_bg: rgba(0xf43f5e24),
            status_unknown: rgb(0x6b7280),
            status_unknown_bg: rgba(0x6b72801c),
            status_info: rgb(0x38bdf8),
            status_info_bg: rgba(0x38bdf81a),
        }
    }

    /// Clean native alabaster/stone light theme with crisp `#2563eb` cobalt accent.
    pub fn light() -> Self {
        Self {
            is_dark: false,
            bg_app: rgb(0xf4f5f7),
            bg_sidebar: rgb(0xeceef2),
            bg_surface: rgb(0xffffff),
            bg_surface_alt: rgb(0xf3f4f6),
            bg_hover: rgb(0xe5e7eb),
            bg_active: rgba(0x2563eb14),
            bg_overlay: rgba(0x0d0e1173),
            border: rgb(0xe2e5eb),
            border_strong: rgb(0xcbd1dc),
            text_primary: rgb(0x111827),
            text_secondary: rgb(0x4b5563),
            text_muted: rgb(0x6b7280),
            text_on_accent: rgb(0xffffff),
            accent: rgb(0x2563eb),
            accent_hover: rgb(0x1d4ed8),
            accent_subtle: rgba(0x2563eb14),
            chart_cpu: rgb(0x2563eb),
            chart_ram: rgb(0x9333ea),
            chart_gpu: rgb(0x4f46e5),
            chart_storage: rgb(0x0284c7),
            chart_battery: rgb(0x059669),
            status_normal: rgb(0x16a34a),
            status_normal_bg: rgba(0x16a34a14),
            status_attention: rgb(0xd97706),
            status_attention_bg: rgba(0xd9770618),
            status_warning: rgb(0xdc2626),
            status_warning_bg: rgba(0xdc262614),
            status_critical: rgb(0xe11d48),
            status_critical_bg: rgba(0xe11d481a),
            status_unknown: rgb(0x6b7280),
            status_unknown_bg: rgba(0x6b728014),
            status_info: rgb(0x0284c7),
            status_info_bg: rgba(0x0284c714),
        }
    }

    /// Resolves a `ThemeMode` into a concrete `ThemePalette`.
    pub fn for_mode(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Dark => Self::dark(),
            ThemeMode::Light => Self::light(),
            ThemeMode::System => {
                if system_prefers_light_theme() {
                    Self::light()
                } else {
                    Self::dark()
                }
            }
        }
    }

    /// Returns `(foreground, background)` colors for a 4-state `HealthStatus`.
    pub fn health_colors(&self, status: HealthStatus) -> (Rgba, Rgba) {
        match status {
            HealthStatus::Normal => (self.status_normal, self.status_normal_bg),
            HealthStatus::Attention => (self.status_attention, self.status_attention_bg),
            HealthStatus::Warning => (self.status_warning, self.status_warning_bg),
            HealthStatus::Unknown => (self.status_unknown, self.status_unknown_bg),
        }
    }

    /// Returns `(foreground, background)` colors for a `Severity` level.
    pub fn severity_colors(&self, severity: Severity) -> (Rgba, Rgba) {
        match severity {
            Severity::Info => (self.status_info, self.status_info_bg),
            Severity::Attention => (self.status_attention, self.status_attention_bg),
            Severity::Warning => (self.status_warning, self.status_warning_bg),
            Severity::Critical => (self.status_critical, self.status_critical_bg),
        }
    }

    /// Returns `(foreground, background)` colors for a metric/collector `Availability`.
    pub fn availability_colors(&self, availability: Availability) -> (Rgba, Rgba) {
        match availability {
            Availability::Available => (self.status_normal, self.status_normal_bg),
            Availability::Unavailable | Availability::Unsupported => {
                (self.status_unknown, self.status_unknown_bg)
            }
            Availability::PermissionRequired => (self.status_attention, self.status_attention_bg),
            Availability::Error => (self.status_warning, self.status_warning_bg),
        }
    }
}

#[cfg(windows)]
fn system_prefers_light_theme() -> bool {
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ, REG_DWORD,
        REG_VALUE_TYPE,
    };

    let subkey: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize\0"
        .encode_utf16()
        .collect();
    let value_name: Vec<u16> = "AppsUseLightTheme\0".encode_utf16().collect();

    unsafe {
        let mut hkey = HKEY::default();
        let open_err = RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            0,
            KEY_READ,
            &mut hkey,
        );
        if open_err.is_err() {
            return false;
        }
        let mut data: u32 = 0;
        let mut data_len: u32 = std::mem::size_of::<u32>() as u32;
        let mut value_type = REG_VALUE_TYPE::default();
        let query_err = RegQueryValueExW(
            hkey,
            PCWSTR(value_name.as_ptr()),
            None,
            Some(&mut value_type),
            Some(&mut data as *mut u32 as *mut u8),
            Some(&mut data_len),
        );
        let _ = RegCloseKey(hkey);
        query_err.is_ok() && value_type == REG_DWORD && data != 0
    }
}

#[cfg(not(windows))]
fn system_prefers_light_theme() -> bool {
    false
}
