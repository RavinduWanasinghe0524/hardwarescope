//! Crisp Dark & Light color palettes and semantic status colors for HardwareScope GPUI views.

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
    // Brand accent (Teal)
    pub accent: Rgba,
    pub accent_hover: Rgba,
    pub accent_subtle: Rgba,
    // Chart & subsystem accents
    pub chart_cpu: Rgba,
    pub chart_ram: Rgba,
    pub chart_gpu: Rgba,
    pub chart_storage: Rgba,
    pub chart_battery: Rgba,
    // Semantic status (fg + soft bg)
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
    /// Deep slate dark theme with `#14b8a6` teal accent.
    pub fn dark() -> Self {
        Self {
            is_dark: true,
            bg_app: rgb(0x0b1120),
            bg_sidebar: rgb(0x0f172a),
            bg_surface: rgb(0x111c33),
            bg_surface_alt: rgb(0x16223b),
            bg_hover: rgb(0x1e2d4d),
            bg_active: rgba(0x14b8a626),
            bg_overlay: rgba(0x020617cc),
            border: rgb(0x1e293b),
            border_strong: rgb(0x334155),
            text_primary: rgb(0xf1f5f9),
            text_secondary: rgb(0x94a3b8),
            text_muted: rgb(0x64748b),
            text_on_accent: rgb(0x042f2e),
            accent: rgb(0x14b8a6),
            accent_hover: rgb(0x2dd4bf),
            accent_subtle: rgba(0x14b8a624),
            chart_cpu: rgb(0x14b8a6),
            chart_ram: rgb(0x38bdf8),
            chart_gpu: rgb(0xa78bfa),
            chart_storage: rgb(0xf59e0b),
            chart_battery: rgb(0x34d399),
            status_normal: rgb(0x34d399),
            status_normal_bg: rgba(0x10b98126),
            status_attention: rgb(0xfbbf24),
            status_attention_bg: rgba(0xf59e0b26),
            status_warning: rgb(0xf87171),
            status_warning_bg: rgba(0xef444426),
            status_critical: rgb(0xfb7185),
            status_critical_bg: rgba(0xf43f5e33),
            status_unknown: rgb(0x94a3b8),
            status_unknown_bg: rgba(0x64748b26),
            status_info: rgb(0x38bdf8),
            status_info_bg: rgba(0x0ea5e926),
        }
    }

    /// Crisp alabaster light theme with `#0d9488` teal accent.
    pub fn light() -> Self {
        Self {
            is_dark: false,
            bg_app: rgb(0xf8fafc),
            bg_sidebar: rgb(0xf1f5f9),
            bg_surface: rgb(0xffffff),
            bg_surface_alt: rgb(0xf1f5f9),
            bg_hover: rgb(0xe2e8f0),
            bg_active: rgba(0x0d94881f),
            bg_overlay: rgba(0x0f172a80),
            border: rgb(0xe2e8f0),
            border_strong: rgb(0xcbd5e1),
            text_primary: rgb(0x0f172a),
            text_secondary: rgb(0x475569),
            text_muted: rgb(0x64748b),
            text_on_accent: rgb(0xffffff),
            accent: rgb(0x0d9488),
            accent_hover: rgb(0x0f766e),
            accent_subtle: rgba(0x0d94881a),
            chart_cpu: rgb(0x0d9488),
            chart_ram: rgb(0x0284c7),
            chart_gpu: rgb(0x7c3aed),
            chart_storage: rgb(0xd97706),
            chart_battery: rgb(0x059669),
            status_normal: rgb(0x059669),
            status_normal_bg: rgba(0x10b9811f),
            status_attention: rgb(0xb45309),
            status_attention_bg: rgba(0xf59e0b24),
            status_warning: rgb(0xdc2626),
            status_warning_bg: rgba(0xef44441f),
            status_critical: rgb(0xbe123c),
            status_critical_bg: rgba(0xf43f5e24),
            status_unknown: rgb(0x64748b),
            status_unknown_bg: rgba(0x64748b1c),
            status_info: rgb(0x0284c7),
            status_info_bg: rgba(0x0ea5e91f),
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
