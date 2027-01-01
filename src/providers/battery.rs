//! Battery & power status telemetry provider.
//!
//! On Windows, combines `GetSystemPowerStatus` with Windows Battery Device Interface
//! IOCTLs (`IOCTL_BATTERY_QUERY_TAG`, `IOCTL_BATTERY_QUERY_INFORMATION`,
//! `IOCTL_BATTERY_QUERY_STATUS`) to collect charge percentage, power source,
//! charging state, remaining minutes, design/full capacities, discharge rate (W),
//! and cycle count.
//!
//! Desktop PCs without a battery cleanly return `present: false` with
//! `Availability::Unsupported` and `value: None` on all metrics.

use crate::models::{
    Availability, BatterySnapshot, ChargingState, CollectorCapability, ComponentType,
    MetricReading, PowerSource,
};
use crate::providers::now_ms;

/// Re-exported canonical battery capacity health calculation from `crate::models`.
pub use crate::models::compute_battery_capacity_health;

#[cfg(any(windows, test))]
const SOURCE_WIN32_POWER: &str = "Win32 GetSystemPowerStatus";
#[cfg(any(windows, test))]
const SOURCE_WIN32_IOCTL: &str = "Win32 Battery IOCTL";
const SOURCE_COMBINED: &str = "Win32 Power + Battery IOCTL";
const SOURCE_UNSUPPORTED: &str = "Platform Battery Stub";

/// Collects battery state, capacity health, discharge rate, and cycle count.
pub struct BatteryProvider {
    capability: CollectorCapability,
}

impl BatteryProvider {
    pub fn new() -> Self {
        let capability = CollectorCapability {
            collector_id: "battery".to_string(),
            name: "Battery & Power Status".to_string(),
            component: ComponentType::Battery,
            supported: cfg!(windows),
            availability: if cfg!(windows) {
                Availability::Available
            } else {
                Availability::Unsupported
            },
            poll_interval_secs: 15,
            source: if cfg!(windows) {
                SOURCE_COMBINED.to_string()
            } else {
                SOURCE_UNSUPPORTED.to_string()
            },
            requires_elevation: false,
            last_success_ms: None,
            last_error: None,
            notes: Some(
                "Charge, AC/Battery state, design/full charge capacity, discharge rate (W), and cycle count. Returns Unsupported on AC-only desktop PCs."
                    .to_string(),
            ),
        };

        Self { capability }
    }

    pub fn capability(&self) -> CollectorCapability {
        self.capability.clone()
    }

    pub fn collect(&mut self) -> BatterySnapshot {
        let ts = now_ms();
        let snapshot = collect_platform_battery(ts);

        self.capability.supported = snapshot.present;
        self.capability.availability = snapshot.availability;
        self.capability.source = snapshot.source.clone();

        match snapshot.availability {
            Availability::Available => {
                self.capability.last_success_ms = Some(ts);
                self.capability.last_error = None;
            }
            Availability::Error => {
                self.capability.last_error = snapshot.note.clone();
            }
            _ => {
                self.capability.last_error = None;
            }
        }

        snapshot
    }
}

impl Default for BatteryProvider {
    fn default() -> Self {
        Self::new()
    }
}

/// Builds an honest snapshot for desktop or AC-only machines with no system battery.
pub fn build_absent_battery_snapshot(
    power_source: PowerSource,
    timestamp_ms: i64,
    source: &str,
    note: &str,
) -> BatterySnapshot {
    let reason = Some(note.to_string());
    BatterySnapshot {
        present: false,
        charge_pct: MetricReading::unavailable(
            "%",
            timestamp_ms,
            source,
            Availability::Unsupported,
            reason.clone(),
        ),
        power_source,
        charging_state: ChargingState::NotPresent,
        remaining_minutes: MetricReading::unavailable(
            "min",
            timestamp_ms,
            source,
            Availability::Unsupported,
            reason.clone(),
        ),
        design_capacity_mwh: MetricReading::unavailable(
            "mWh",
            timestamp_ms,
            source,
            Availability::Unsupported,
            reason.clone(),
        ),
        full_charge_capacity_mwh: MetricReading::unavailable(
            "mWh",
            timestamp_ms,
            source,
            Availability::Unsupported,
            reason.clone(),
        ),
        capacity_health_pct: MetricReading::unavailable(
            "%",
            timestamp_ms,
            source,
            Availability::Unsupported,
            reason.clone(),
        ),
        discharge_rate_w: MetricReading::unavailable(
            "W",
            timestamp_ms,
            source,
            Availability::Unsupported,
            reason.clone(),
        ),
        cycle_count: MetricReading::unavailable(
            "cycles",
            timestamp_ms,
            source,
            Availability::Unsupported,
            reason.clone(),
        ),
        inconsistent_reading: false,
        note: reason,
        source: source.to_string(),
        availability: Availability::Unsupported,
    }
}

/// Maps Windows `SYSTEM_POWER_STATUS.ACLineStatus` byte to `PowerSource`.
pub fn map_ac_line_status(ac_line_status: u8) -> PowerSource {
    match ac_line_status {
        0 => PowerSource::Battery,
        1 => PowerSource::Ac,
        _ => PowerSource::Unknown,
    }
}

/// Classifies battery charging state from Win32 `BatteryFlag`, `ACLineStatus`, `BatteryLifePercent`,
/// and optional IOCTL `PowerState` bitmask.
pub fn classify_charging_state(
    present: bool,
    battery_flag: u8,
    ac_line_status: u8,
    life_percent: u8,
    ioctl_power_state: Option<u32>,
) -> ChargingState {
    if !present {
        return ChargingState::NotPresent;
    }
    if let Some(ps) = ioctl_power_state {
        // BATTERY_CHARGING = 0x0000_0004, BATTERY_DISCHARGING = 0x0000_0002, BATTERY_POWER_ON_LINE = 0x0000_0001
        if (ps & 0x0000_0004) != 0 {
            return ChargingState::Charging;
        }
        if (ps & 0x0000_0002) != 0 {
            return ChargingState::Discharging;
        }
        if (ps & 0x0000_0001) != 0 {
            return if life_percent == 100 {
                ChargingState::Full
            } else {
                ChargingState::Idle
            };
        }
    }

    // Fallback to GetSystemPowerStatus flags (8 = Charging)
    if battery_flag != 255 && (battery_flag & 8) != 0 {
        return ChargingState::Charging;
    }
    match ac_line_status {
        0 => ChargingState::Discharging,
        1 => {
            if life_percent == 100 {
                ChargingState::Full
            } else {
                ChargingState::Idle
            }
        }
        _ => ChargingState::Unknown,
    }
}

/// Converts a signed battery rate in milliwatts (`BATTERY_STATUS.Rate`) into a positive
/// discharge rate in watts, strictly returning `None` if rate is unknown (`i32::MIN`)
/// or the battery is not actively discharging.
pub fn convert_battery_rate_to_discharge_w(rate_mw: i32, is_discharging: bool) -> Option<f64> {
    // BATTERY_UNKNOWN_RATE is 0x8000_0000 (i32::MIN).
    if rate_mw == i32::MIN {
        return None;
    }
    if !is_discharging && rate_mw >= 0 {
        return None;
    }
    let abs_mw = rate_mw.unsigned_abs();
    if abs_mw == 0 {
        return None;
    }
    let watts = (abs_mw as f64) / 1000.0;
    Some((watts * 100.0).round() / 100.0)
}

/// Converts a Windows DeviceClasses registry subkey name (e.g. `##?#ACPI#PNP0C0A#...`)
/// into a Win32 device interface path (`\\?\ACPI#PNP0C0A#...`) suitable for `CreateFileW`.
pub fn parse_battery_device_class_subkey(subkey: &str) -> Option<String> {
    let trimmed = subkey.trim();
    if let Some(rest) = trimmed.strip_prefix("##?#") {
        if !rest.is_empty() {
            return Some(format!(r"\\?\{rest}"));
        }
    }
    None
}

/// Evaluates battery capacity health and enforces both the `models.rs` (>110%) and
/// spec (>115% / invalid) inconsistency rules without ever inventing a fake percentage.
pub fn build_capacity_health_reading(
    design_mwh: Option<f64>,
    full_mwh: Option<f64>,
    timestamp_ms: i64,
    source: &str,
) -> (MetricReading, bool, Option<String>) {
    let (health_pct, inconsistent, health_note) =
        compute_battery_capacity_health(design_mwh, full_mwh);

    if inconsistent {
        let reading = MetricReading::unavailable(
            "%",
            timestamp_ms,
            source,
            Availability::Error,
            health_note.clone(),
        );
        return (reading, true, health_note);
    }

    match health_pct {
        Some(pct) => {
            let mut reading = MetricReading::available(pct, "%", timestamp_ms, source);
            if let Some(ref note) = health_note {
                reading = reading.with_note(note.clone());
            }
            (reading, false, health_note)
        }
        None => (
            MetricReading::unavailable(
                "%",
                timestamp_ms,
                source,
                Availability::Unavailable,
                health_note.clone(),
            ),
            false,
            health_note,
        ),
    }
}

#[cfg(not(windows))]
fn collect_platform_battery(ts: i64) -> BatterySnapshot {
    build_absent_battery_snapshot(
        PowerSource::Unknown,
        ts,
        SOURCE_UNSUPPORTED,
        "Windows battery telemetry is unsupported on non-Windows platforms.",
    )
}

#[cfg(windows)]
fn collect_platform_battery(ts: i64) -> BatterySnapshot {
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

    let mut sps = SYSTEM_POWER_STATUS::default();
    // SAFETY: `sps` is a valid mutable `SYSTEM_POWER_STATUS` struct.
    if let Err(err) = unsafe { GetSystemPowerStatus(&mut sps) } {
        let msg = format!("GetSystemPowerStatus failed: {err}");
        tracing::warn!("{msg}");
        let reason = Some(msg);
        return BatterySnapshot {
            present: false,
            charge_pct: MetricReading::unavailable(
                "%",
                ts,
                SOURCE_WIN32_POWER,
                Availability::Error,
                reason.clone(),
            ),
            power_source: PowerSource::Unknown,
            charging_state: ChargingState::Unknown,
            remaining_minutes: MetricReading::unavailable(
                "min",
                ts,
                SOURCE_WIN32_POWER,
                Availability::Error,
                reason.clone(),
            ),
            design_capacity_mwh: MetricReading::unavailable(
                "mWh",
                ts,
                SOURCE_WIN32_IOCTL,
                Availability::Error,
                reason.clone(),
            ),
            full_charge_capacity_mwh: MetricReading::unavailable(
                "mWh",
                ts,
                SOURCE_WIN32_IOCTL,
                Availability::Error,
                reason.clone(),
            ),
            capacity_health_pct: MetricReading::unavailable(
                "%",
                ts,
                SOURCE_WIN32_IOCTL,
                Availability::Error,
                reason.clone(),
            ),
            discharge_rate_w: MetricReading::unavailable(
                "W",
                ts,
                SOURCE_WIN32_IOCTL,
                Availability::Error,
                reason.clone(),
            ),
            cycle_count: MetricReading::unavailable(
                "cycles",
                ts,
                SOURCE_WIN32_IOCTL,
                Availability::Error,
                reason.clone(),
            ),
            inconsistent_reading: false,
            note: reason,
            source: SOURCE_WIN32_POWER.to_string(),
            availability: Availability::Error,
        };
    }

    let power_source = map_ac_line_status(sps.ACLineStatus);

    // Bit 7 (128) indicates no system battery (typical desktop PC).
    let no_system_battery = sps.BatteryFlag != 255 && (sps.BatteryFlag & 128) != 0;
    if no_system_battery {
        return build_absent_battery_snapshot(
            power_source,
            ts,
            SOURCE_WIN32_POWER,
            "No system battery detected (desktop or AC-only system).",
        );
    }

    let ioctl_data = query_windows_battery_ioctls();

    // If GetSystemPowerStatus returned 255 (unknown) AND IOCTLs found zero batteries,
    // treat as absent/unsupported rather than fabricating readings.
    if sps.BatteryFlag == 255 && sps.BatteryLifePercent == 255 && ioctl_data.batteries_found == 0 {
        return build_absent_battery_snapshot(
            power_source,
            ts,
            SOURCE_WIN32_POWER,
            "No system battery detected.",
        );
    }

    let charge_pct = if sps.BatteryLifePercent <= 100 {
        MetricReading::available(sps.BatteryLifePercent as f64, "%", ts, SOURCE_WIN32_POWER)
    } else if let (Some(rem), Some(full)) = (ioctl_data.remaining_mwh, ioctl_data.full_mwh) {
        if full > 0.0 {
            let pct = ((rem / full) * 100.0).clamp(0.0, 100.0);
            MetricReading::available((pct * 10.0).round() / 10.0, "%", ts, SOURCE_WIN32_IOCTL)
        } else {
            MetricReading::unavailable(
                "%",
                ts,
                SOURCE_WIN32_POWER,
                Availability::Unavailable,
                Some("Battery charge percentage was not reported by firmware.".to_string()),
            )
        }
    } else {
        MetricReading::unavailable(
            "%",
            ts,
            SOURCE_WIN32_POWER,
            Availability::Unavailable,
            Some("Battery charge percentage was not reported by firmware.".to_string()),
        )
    };

    let charging_state = classify_charging_state(
        true,
        sps.BatteryFlag,
        sps.ACLineStatus,
        sps.BatteryLifePercent,
        ioctl_data.combined_power_state,
    );

    let remaining_minutes = if sps.BatteryLifeTime != u32::MAX {
        let mins = ((sps.BatteryLifeTime as f64 / 60.0) * 10.0).round() / 10.0;
        MetricReading::available(mins, "min", ts, SOURCE_WIN32_POWER)
    } else {
        let note = match charging_state {
            ChargingState::Charging | ChargingState::Full | ChargingState::Idle => {
                "Remaining runtime is only reported while discharging on battery."
            }
            _ => "Estimated remaining runtime was not reported by Windows.",
        };
        MetricReading::unavailable(
            "min",
            ts,
            SOURCE_WIN32_POWER,
            Availability::Unavailable,
            Some(note.to_string()),
        )
    };

    let design_capacity_mwh = if ioctl_data.relative_units_only {
        MetricReading::unavailable(
            "mWh",
            ts,
            SOURCE_WIN32_IOCTL,
            Availability::Unsupported,
            Some("Battery firmware reports relative capacity units rather than mWh.".to_string()),
        )
    } else if let Some(design) = ioctl_data.design_mwh {
        MetricReading::available(design, "mWh", ts, SOURCE_WIN32_IOCTL)
    } else {
        MetricReading::unavailable(
            "mWh",
            ts,
            SOURCE_WIN32_IOCTL,
            Availability::Unavailable,
            Some("Design capacity was not exposed by battery firmware.".to_string()),
        )
    };

    let full_charge_capacity_mwh = if ioctl_data.relative_units_only {
        MetricReading::unavailable(
            "mWh",
            ts,
            SOURCE_WIN32_IOCTL,
            Availability::Unsupported,
            Some("Battery firmware reports relative capacity units rather than mWh.".to_string()),
        )
    } else if let Some(full) = ioctl_data.full_mwh {
        MetricReading::available(full, "mWh", ts, SOURCE_WIN32_IOCTL)
    } else {
        MetricReading::unavailable(
            "mWh",
            ts,
            SOURCE_WIN32_IOCTL,
            Availability::Unavailable,
            Some("Full charge capacity was not exposed by battery firmware.".to_string()),
        )
    };

    let (capacity_health_pct, inconsistent_reading, health_note) = if ioctl_data.relative_units_only
    {
        (
            MetricReading::unavailable(
                "%",
                ts,
                SOURCE_WIN32_IOCTL,
                Availability::Unsupported,
                Some(
                    "Battery capacity health requires absolute mWh capacity reporting.".to_string(),
                ),
            ),
            false,
            Some("Battery firmware reports relative units instead of mWh.".to_string()),
        )
    } else {
        build_capacity_health_reading(
            ioctl_data.design_mwh,
            ioctl_data.full_mwh,
            ts,
            SOURCE_WIN32_IOCTL,
        )
    };

    let discharge_rate_w = if let Some(w) = ioctl_data.discharge_rate_w {
        MetricReading::available(w, "W", ts, SOURCE_WIN32_IOCTL)
    } else {
        let note = match charging_state {
            ChargingState::Charging => match ioctl_data.charge_rate_w {
                Some(cw) => {
                    format!("Charging on AC power at {cw:.1} W; battery is not discharging.")
                }
                None => "Battery is currently charging on AC power.".to_string(),
            },
            ChargingState::Full | ChargingState::Idle => {
                "System is on AC power; battery is not discharging.".to_string()
            }
            _ => "Instantaneous discharge rate was not reported by battery firmware.".to_string(),
        };
        MetricReading::unavailable(
            "W",
            ts,
            SOURCE_WIN32_IOCTL,
            Availability::Unavailable,
            Some(note),
        )
    };

    let cycle_count = match ioctl_data.cycle_count {
        Some(cycles) => MetricReading::available(cycles as f64, "cycles", ts, SOURCE_WIN32_IOCTL),
        None => MetricReading::unavailable(
            "cycles",
            ts,
            SOURCE_WIN32_IOCTL,
            Availability::Unavailable,
            Some(
                "Cycle counter was not reported by battery firmware (or reported 0/unsupported)."
                    .to_string(),
            ),
        ),
    };

    let source = if ioctl_data.batteries_found > 0 {
        SOURCE_COMBINED.to_string()
    } else {
        SOURCE_WIN32_POWER.to_string()
    };

    let note = health_note.or(ioctl_data.note);

    BatterySnapshot {
        present: true,
        charge_pct,
        power_source,
        charging_state,
        remaining_minutes,
        design_capacity_mwh,
        full_charge_capacity_mwh,
        capacity_health_pct,
        discharge_rate_w,
        cycle_count,
        inconsistent_reading,
        note,
        source,
        availability: Availability::Available,
    }
}

#[cfg(windows)]
#[derive(Default)]
struct BatteryIoctlSummary {
    batteries_found: usize,
    design_mwh: Option<f64>,
    full_mwh: Option<f64>,
    remaining_mwh: Option<f64>,
    discharge_rate_w: Option<f64>,
    charge_rate_w: Option<f64>,
    cycle_count: Option<u32>,
    combined_power_state: Option<u32>,
    relative_units_only: bool,
    note: Option<String>,
}

#[cfg(windows)]
struct SafeHandle(windows::Win32::Foundation::HANDLE);

#[cfg(windows)]
impl Drop for SafeHandle {
    fn drop(&mut self) {
        use windows::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
        if !self.0.is_invalid() && self.0 != INVALID_HANDLE_VALUE {
            // SAFETY: Handle was opened via `CreateFileW` and is owned exclusively by `SafeHandle`.
            let _ = unsafe { CloseHandle(self.0) };
        }
    }
}

/// Minimal direct `advapi32` FFI for reading battery DeviceClasses subkeys from HKLM
/// without SetupAPI or `windows` minor-version signature drift.
#[cfg(windows)]
mod advapi32_reg {
    pub const HKEY_LOCAL_MACHINE: isize = 0x8000_0002_u32 as i32 as isize;
    pub const KEY_READ: u32 = 0x0002_0019;
    pub const ERROR_SUCCESS: i32 = 0;
    pub const ERROR_NO_MORE_ITEMS: i32 = 259;

    #[link(name = "advapi32")]
    extern "system" {
        pub fn RegOpenKeyExW(
            hkey: isize,
            lp_sub_key: *const u16,
            ul_options: u32,
            sam_desired: u32,
            phk_result: *mut isize,
        ) -> i32;

        pub fn RegEnumKeyExW(
            hkey: isize,
            dw_index: u32,
            lp_name: *mut u16,
            lpcch_name: *mut u32,
            lp_reserved: *mut u32,
            lp_class: *mut u16,
            lpcch_class: *mut u32,
            lpft_last_write_time: *mut std::ffi::c_void,
        ) -> i32;

        pub fn RegCloseKey(hkey: isize) -> i32;
    }

    pub fn enumerate_battery_device_paths() -> Vec<String> {
        let mut paths = Vec::new();
        let subkey_utf16: Vec<u16> =
            r"SYSTEM\CurrentControlSet\Control\DeviceClasses\{72631e54-78a4-11d0-bcf7-00aa00b7b32a}"
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();

        let mut hkey: isize = 0;
        // SAFETY: Valid null-terminated UTF-16 key name and output handle pointer.
        let status = unsafe {
            RegOpenKeyExW(
                HKEY_LOCAL_MACHINE,
                subkey_utf16.as_ptr(),
                0,
                KEY_READ,
                &mut hkey,
            )
        };
        if status != ERROR_SUCCESS || hkey == 0 {
            return paths;
        }

        let mut index: u32 = 0;
        loop {
            let mut buf = [0u16; 512];
            let mut len = buf.len() as u32;
            // SAFETY: Valid open registry key handle and writable UTF-16 buffer.
            let enum_status = unsafe {
                RegEnumKeyExW(
                    hkey,
                    index,
                    buf.as_mut_ptr(),
                    &mut len,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                )
            };
            if enum_status == ERROR_NO_MORE_ITEMS {
                break;
            }
            if enum_status == ERROR_SUCCESS {
                let name = String::from_utf16_lossy(&buf[..len as usize]);
                if let Some(dev_path) = super::parse_battery_device_class_subkey(&name) {
                    paths.push(dev_path);
                }
            } else {
                break;
            }
            index += 1;
            if index > 32 {
                break;
            }
        }

        // SAFETY: `hkey` was successfully opened above.
        unsafe {
            RegCloseKey(hkey);
        }

        paths
    }
}

#[cfg(windows)]
fn query_windows_battery_ioctls() -> BatteryIoctlSummary {
    use std::ffi::c_void;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{GENERIC_READ, GENERIC_WRITE, INVALID_HANDLE_VALUE};
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows::Win32::System::Power::{
        BatteryInformation, BATTERY_CAPACITY_RELATIVE, BATTERY_DISCHARGING, BATTERY_INFORMATION,
        BATTERY_QUERY_INFORMATION, BATTERY_STATUS, BATTERY_WAIT_STATUS,
        IOCTL_BATTERY_QUERY_INFORMATION, IOCTL_BATTERY_QUERY_STATUS, IOCTL_BATTERY_QUERY_TAG,
    };
    use windows::Win32::System::IO::DeviceIoControl;

    let mut summary = BatteryIoctlSummary::default();
    let device_paths = advapi32_reg::enumerate_battery_device_paths();

    let mut total_design: f64 = 0.0;
    let mut has_design = false;
    let mut total_full: f64 = 0.0;
    let mut has_full = false;
    let mut total_remaining: f64 = 0.0;
    let mut has_remaining = false;
    let mut total_discharge_w: f64 = 0.0;
    let mut has_discharge = false;
    let mut total_charge_w: f64 = 0.0;
    let mut has_charge = false;
    let mut max_cycles: Option<u32> = None;
    let mut combined_ps: u32 = 0;
    let mut has_ps = false;
    let mut saw_relative = false;
    let mut saw_absolute = false;

    for dev_path in device_paths {
        let wide: Vec<u16> = dev_path.encode_utf16().chain(std::iter::once(0)).collect();

        // Try read+write first (recommended for battery class IOCTLs), falling back to read-only.
        let handle = unsafe {
            CreateFileW(
                PCWSTR(wide.as_ptr()),
                GENERIC_READ.0 | GENERIC_WRITE.0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                None,
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                None,
            )
            .or_else(|_| {
                CreateFileW(
                    PCWSTR(wide.as_ptr()),
                    GENERIC_READ.0,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    None,
                    OPEN_EXISTING,
                    FILE_ATTRIBUTE_NORMAL,
                    None,
                )
            })
        };

        let handle = match handle {
            Ok(h) if !h.is_invalid() && h != INVALID_HANDLE_VALUE => SafeHandle(h),
            _ => continue,
        };

        // 1. IOCTL_BATTERY_QUERY_TAG
        let wait_timeout: u32 = 0;
        let mut battery_tag: u32 = 0;
        let mut bytes_returned: u32 = 0;
        let tag_ok = unsafe {
            DeviceIoControl(
                handle.0,
                IOCTL_BATTERY_QUERY_TAG,
                Some(&wait_timeout as *const u32 as *const c_void),
                std::mem::size_of::<u32>() as u32,
                Some(&mut battery_tag as *mut u32 as *mut c_void),
                std::mem::size_of::<u32>() as u32,
                Some(&mut bytes_returned),
                None,
            )
        };
        if tag_ok.is_err() || battery_tag == 0 {
            continue;
        }

        summary.batteries_found += 1;

        // 2. IOCTL_BATTERY_QUERY_INFORMATION (BatteryInformation)
        let query = BATTERY_QUERY_INFORMATION {
            BatteryTag: battery_tag,
            InformationLevel: BatteryInformation,
            ..Default::default()
        };
        let mut info = BATTERY_INFORMATION::default();
        let mut info_bytes: u32 = 0;
        let info_ok = unsafe {
            DeviceIoControl(
                handle.0,
                IOCTL_BATTERY_QUERY_INFORMATION,
                Some(&query as *const BATTERY_QUERY_INFORMATION as *const c_void),
                std::mem::size_of::<BATTERY_QUERY_INFORMATION>() as u32,
                Some(&mut info as *mut BATTERY_INFORMATION as *mut c_void),
                std::mem::size_of::<BATTERY_INFORMATION>() as u32,
                Some(&mut info_bytes),
                None,
            )
        };

        let is_relative = if info_ok.is_ok() {
            let rel = (info.Capabilities & BATTERY_CAPACITY_RELATIVE) != 0;
            if rel {
                saw_relative = true;
            } else {
                saw_absolute = true;
                if info.DesignedCapacity > 0 && info.DesignedCapacity != u32::MAX {
                    total_design += info.DesignedCapacity as f64;
                    has_design = true;
                }
                if info.FullChargedCapacity > 0 && info.FullChargedCapacity != u32::MAX {
                    total_full += info.FullChargedCapacity as f64;
                    has_full = true;
                }
            }
            if info.CycleCount > 0 {
                max_cycles =
                    Some(max_cycles.map_or(info.CycleCount, |prev| prev.max(info.CycleCount)));
            }
            rel
        } else {
            false
        };

        // 3. IOCTL_BATTERY_QUERY_STATUS
        let wait_status = BATTERY_WAIT_STATUS {
            BatteryTag: battery_tag,
            ..Default::default()
        };
        let mut status = BATTERY_STATUS::default();
        let mut status_bytes: u32 = 0;
        let status_ok = unsafe {
            DeviceIoControl(
                handle.0,
                IOCTL_BATTERY_QUERY_STATUS,
                Some(&wait_status as *const BATTERY_WAIT_STATUS as *const c_void),
                std::mem::size_of::<BATTERY_WAIT_STATUS>() as u32,
                Some(&mut status as *mut BATTERY_STATUS as *mut c_void),
                std::mem::size_of::<BATTERY_STATUS>() as u32,
                Some(&mut status_bytes),
                None,
            )
        };

        if status_ok.is_ok() {
            combined_ps |= status.PowerState;
            has_ps = true;

            // BATTERY_UNKNOWN_CAPACITY is 0xFFFF_FFFF
            if !is_relative && status.Capacity != u32::MAX {
                total_remaining += status.Capacity as f64;
                has_remaining = true;
            }

            let is_discharging = (status.PowerState & BATTERY_DISCHARGING) != 0;
            if let Some(w) = convert_battery_rate_to_discharge_w(status.Rate, is_discharging) {
                total_discharge_w += w;
                has_discharge = true;
            } else if !is_discharging && status.Rate > 0 && status.Rate != i32::MIN {
                total_charge_w += (status.Rate as f64) / 1000.0;
                has_charge = true;
            }
        }
    }

    summary.relative_units_only = saw_relative && !saw_absolute;
    if has_design {
        summary.design_mwh = Some(total_design);
    }
    if has_full {
        summary.full_mwh = Some(total_full);
    }
    if has_remaining {
        summary.remaining_mwh = Some(total_remaining);
    }
    if has_discharge {
        summary.discharge_rate_w = Some((total_discharge_w * 100.0).round() / 100.0);
    }
    if has_charge {
        summary.charge_rate_w = Some((total_charge_w * 100.0).round() / 100.0);
    }
    summary.cycle_count = max_cycles;
    if has_ps {
        summary.combined_power_state = Some(combined_ps);
    }
    if summary.batteries_found == 0 {
        summary.note = Some(
            "Detailed battery IOCTL metrics unavailable; showing OS power status only.".to_string(),
        );
    }

    summary
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_missing_battery_is_cleanly_unsupported() {
        let snap = build_absent_battery_snapshot(
            PowerSource::Ac,
            1_700_000_000_000,
            SOURCE_WIN32_POWER,
            "No system battery detected.",
        );
        assert!(!snap.present);
        assert_eq!(snap.power_source, PowerSource::Ac);
        assert_eq!(snap.charging_state, ChargingState::NotPresent);
        assert_eq!(snap.availability, Availability::Unsupported);
        assert_eq!(snap.charge_pct.value, None);
        assert_eq!(snap.charge_pct.availability, Availability::Unsupported);
        assert_eq!(snap.discharge_rate_w.value, None);
        assert_eq!(snap.capacity_health_pct.value, None);
        assert!(!snap.inconsistent_reading);
    }

    #[test]
    fn capacity_health_flags_inconsistent_and_invalid_readings() {
        let (ok_reading, ok_inc, _) = build_capacity_health_reading(
            Some(60_000.0),
            Some(51_000.0),
            1_700_000_000_000,
            SOURCE_WIN32_IOCTL,
        );
        assert_eq!(ok_reading.value, Some(85.0));
        assert_eq!(ok_reading.availability, Availability::Available);
        assert!(!ok_inc);

        // Full > design * 1.15 must be flagged inconsistent and omitted (never fake 100% or 0%)
        let (bad_reading, bad_inc, bad_note) = build_capacity_health_reading(
            Some(50_000.0),
            Some(60_000.0),
            1_700_000_000_000,
            SOURCE_WIN32_IOCTL,
        );
        assert_eq!(bad_reading.value, None);
        assert_eq!(bad_reading.availability, Availability::Error);
        assert!(bad_inc);
        assert!(bad_note.is_some());

        // Zero design capacity must be flagged inconsistent
        let (zero_reading, zero_inc, _) = build_capacity_health_reading(
            Some(0.0),
            Some(42_000.0),
            1_700_000_000_000,
            SOURCE_WIN32_IOCTL,
        );
        assert_eq!(zero_reading.value, None);
        assert!(zero_inc);
    }

    #[test]
    fn battery_discharge_rate_never_substitutes_zero_for_unknown() {
        assert_eq!(convert_battery_rate_to_discharge_w(i32::MIN, true), None);
        assert_eq!(convert_battery_rate_to_discharge_w(0, true), None);
        assert_eq!(convert_battery_rate_to_discharge_w(15_000, false), None);
        assert_eq!(
            convert_battery_rate_to_discharge_w(-14_250, true),
            Some(14.25)
        );
    }

    #[test]
    fn battery_device_class_subkey_converts_to_win32_path() {
        let subkey = "##?#ACPI#PNP0C0A#0#{72631e54-78a4-11d0-bcf7-00aa00b7b32a}";
        assert_eq!(
            parse_battery_device_class_subkey(subkey),
            Some(r"\\?\ACPI#PNP0C0A#0#{72631e54-78a4-11d0-bcf7-00aa00b7b32a}".to_string())
        );
        assert_eq!(parse_battery_device_class_subkey("invalid"), None);
    }
}
