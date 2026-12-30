//! Honest telemetry value formatters for HardwareScope GPUI views.
//!
//! Core honesty invariant: NEVER format `None`, `NaN`, non-finite, or non-`Available`
//! readings as `"0%"`, `"0 °C"`, or `"0 W"`. Always surface an explicit availability label.

use chrono::Utc;

use crate::models::{Availability, MetricReading};

/// Maps an unavailable `Availability` state to a concise, honest user-facing label.
///
/// If called on `Availability::Available` (e.g. when a reading's value is `None` or
/// non-finite despite the flag), returns `"Unavailable"`.
pub fn unavailable_label(avail: Availability) -> &'static str {
    match avail {
        Availability::Available | Availability::Unavailable => "Unavailable",
        Availability::Unsupported => "Unsupported",
        Availability::PermissionRequired => "Admin required",
        Availability::Error => "Error",
    }
}

/// Formats a non-negative byte count into human-readable binary units (`B`, `KB`, `MB`, `GB`, `TB`).
pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    const TB: f64 = GB * 1024.0;

    let v = bytes as f64;
    if v >= TB {
        format!("{:.2} TB", v / TB)
    } else if v >= GB {
        if v >= 100.0 * GB {
            format!("{:.0} GB", v / GB)
        } else if v >= 10.0 * GB {
            format!("{:.1} GB", v / GB)
        } else {
            format!("{:.2} GB", v / GB)
        }
    } else if v >= MB {
        if v >= 100.0 * MB {
            format!("{:.0} MB", v / MB)
        } else {
            format!("{:.1} MB", v / MB)
        }
    } else if v >= KB {
        format!("{:.1} KB", v / KB)
    } else {
        format!("{bytes} B")
    }
}

/// Formats an optional byte count respecting `Availability`.
pub fn format_bytes_opt(bytes: Option<u64>, avail: Availability) -> String {
    if avail != Availability::Available {
        return unavailable_label(avail).to_string();
    }
    match bytes {
        Some(b) => format_bytes(b),
        None => unavailable_label(Availability::Unavailable).to_string(),
    }
}

/// Formats an optional percentage reading respecting `Availability` and finiteness.
pub fn format_percent(val: Option<f64>, avail: Availability) -> String {
    if avail != Availability::Available {
        return unavailable_label(avail).to_string();
    }
    match val {
        Some(v) if v.is_finite() => format!("{v:.1}%"),
        _ => unavailable_label(Availability::Unavailable).to_string(),
    }
}

/// Formats an optional Celsius temperature reading respecting `Availability` and finiteness.
pub fn format_temp(celsius: Option<f64>, avail: Availability) -> String {
    if avail != Availability::Available {
        return unavailable_label(avail).to_string();
    }
    match celsius {
        Some(v) if v.is_finite() => format!("{v:.1} °C"),
        _ => unavailable_label(Availability::Unavailable).to_string(),
    }
}

/// Formats an optional power reading in watts respecting `Availability` and finiteness.
pub fn format_watts(watts: Option<f64>, avail: Availability) -> String {
    if avail != Availability::Available {
        return unavailable_label(avail).to_string();
    }
    match watts {
        Some(v) if v.is_finite() => format!("{v:.1} W"),
        _ => unavailable_label(Availability::Unavailable).to_string(),
    }
}

/// Formats an optional clock speed in MHz (switching to GHz at >= 1000 MHz).
pub fn format_clock_mhz(mhz: Option<f64>, avail: Availability) -> String {
    if avail != Availability::Available {
        return unavailable_label(avail).to_string();
    }
    match mhz {
        Some(v) if v.is_finite() && v >= 0.0 => {
            if v >= 1000.0 {
                format!("{:.2} GHz", v / 1000.0)
            } else {
                format!("{v:.0} MHz")
            }
        }
        _ => unavailable_label(Availability::Unavailable).to_string(),
    }
}

/// Formats an optional byte-per-second throughput rate (`B/s`, `KB/s`, `MB/s`, `GB/s`).
pub fn format_throughput(bps: Option<f64>, avail: Availability) -> String {
    if avail != Availability::Available {
        return unavailable_label(avail).to_string();
    }
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;

    match bps {
        Some(v) if v.is_finite() && v >= 0.0 => {
            if v >= GB {
                format!("{:.2} GB/s", v / GB)
            } else if v >= MB {
                format!("{:.1} MB/s", v / MB)
            } else if v >= KB {
                format!("{:.1} KB/s", v / KB)
            } else {
                format!("{v:.0} B/s")
            }
        }
        _ => unavailable_label(Availability::Unavailable).to_string(),
    }
}

/// Formats an optional duration in minutes into `"Xh Ym"` / `"Xm"` / `"Unavailable"`.
pub fn format_duration_mins(mins: Option<u32>) -> String {
    match mins {
        None => "Unavailable".to_string(),
        Some(0) => "< 1 min".to_string(),
        Some(m) if m < 60 => format!("{m}m"),
        Some(m) => {
            let hours = m / 60;
            let rem = m % 60;
            if rem == 0 {
                format!("{hours}h")
            } else {
                format!("{hours}h {rem}m")
            }
        }
    }
}

/// Formats any canonical `MetricReading` using its unit and explicit availability state.
pub fn format_reading(r: &MetricReading) -> String {
    if r.availability != Availability::Available {
        return unavailable_label(r.availability).to_string();
    }
    let Some(v) = r.value else {
        return unavailable_label(Availability::Unavailable).to_string();
    };
    if !v.is_finite() {
        return unavailable_label(Availability::Error).to_string();
    }

    match r.unit.trim() {
        "%" => format_percent(Some(v), Availability::Available),
        "°C" | "C" => format_temp(Some(v), Availability::Available),
        "W" => format_watts(Some(v), Availability::Available),
        "MHz" => format_clock_mhz(Some(v), Availability::Available),
        "B/s" => format_throughput(Some(v), Availability::Available),
        "B" | "bytes" => {
            if v >= 0.0 {
                format_bytes(v.round() as u64)
            } else {
                unavailable_label(Availability::Error).to_string()
            }
        }
        "MB" => {
            if v >= 1024.0 {
                format!("{:.2} GB", v / 1024.0)
            } else {
                format!("{v:.0} MB")
            }
        }
        "mWh" => format!("{v:.0} mWh"),
        "min" | "mins" | "minutes" => {
            if v >= 0.0 {
                format_duration_mins(Some(v.round() as u32))
            } else {
                unavailable_label(Availability::Unavailable).to_string()
            }
        }
        "RPM" | "rpm" => format!("{v:.0} RPM"),
        "V" => format!("{v:.2} V"),
        "hours" | "hrs" | "h" => format!("{v:.0} h"),
        "cycles" | "count" | "" => {
            if (v - v.round()).abs() < 1e-6 {
                format!("{v:.0}")
            } else {
                format!("{v:.1}")
            }
        }
        unit => format!("{v:.1} {unit}"),
    }
}

/// Formats an epoch millisecond timestamp relative to now (`"just now"`, `"12s ago"`, `"4m ago"`, etc.).
pub fn format_relative_time(timestamp_ms: i64) -> String {
    if timestamp_ms <= 0 {
        return "Unknown".to_string();
    }
    let now_ms = Utc::now().timestamp_millis();
    let diff_ms = now_ms.saturating_sub(timestamp_ms);
    if diff_ms < 0 {
        return "just now".to_string();
    }
    let secs = diff_ms / 1000;
    if secs < 5 {
        "just now".to_string()
    } else if secs < 60 {
        format!("{secs}s ago")
    } else if secs < 3600 {
        format!("{}m ago", secs / 60)
    } else if secs < 86_400 {
        format!("{}h ago", secs / 3600)
    } else {
        format!("{}d ago", secs / 86_400)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unavailable_values_never_format_as_zero() {
        assert_eq!(
            format_percent(None, Availability::Unavailable),
            "Unavailable"
        );
        assert_eq!(
            format_percent(Some(f64::NAN), Availability::Available),
            "Unavailable"
        );
        assert_eq!(
            format_percent(Some(0.0), Availability::Unsupported),
            "Unsupported"
        );
        assert_eq!(
            format_temp(None, Availability::PermissionRequired),
            "Admin required"
        );
        assert_eq!(
            format_temp(Some(f64::INFINITY), Availability::Available),
            "Unavailable"
        );
        assert_eq!(format_watts(None, Availability::Error), "Error");
        assert_eq!(
            format_clock_mhz(None, Availability::Unsupported),
            "Unsupported"
        );
        assert_eq!(
            format_throughput(Some(f64::NAN), Availability::Available),
            "Unavailable"
        );
        assert_eq!(
            format_bytes_opt(None, Availability::Unavailable),
            "Unavailable"
        );
        assert_eq!(format_duration_mins(None), "Unavailable");
    }

    #[test]
    fn valid_readings_format_cleanly() {
        assert_eq!(
            format_percent(Some(42.56), Availability::Available),
            "42.6%"
        );
        assert_eq!(format_temp(Some(67.2), Availability::Available), "67.2 °C");
        assert_eq!(format_watts(Some(18.45), Availability::Available), "18.4 W");
        assert_eq!(
            format_clock_mhz(Some(3650.0), Availability::Available),
            "3.65 GHz"
        );
        assert_eq!(
            format_clock_mhz(Some(850.0), Availability::Available),
            "850 MHz"
        );
        assert_eq!(format_bytes(16 * 1024 * 1024 * 1024), "16.0 GB");
        assert_eq!(format_duration_mins(Some(135)), "2h 15m");
    }

    #[test]
    fn format_reading_respects_availability() {
        let missing = MetricReading::unavailable(
            "°C",
            1_700_000_000_000,
            "nvml",
            Availability::Unsupported,
            None,
        );
        assert_eq!(format_reading(&missing), "Unsupported");

        let ok = MetricReading::available(55.5, "°C", 1_700_000_000_000, "nvml");
        assert_eq!(format_reading(&ok), "55.5 °C");
    }
}
