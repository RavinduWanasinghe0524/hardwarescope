//! Read-only hardware sensor provider using `sysinfo::Components`.
//!
//! Fan control is explicitly out of scope for v1. Motherboard, fan RPM, and voltage
//! sensors require an optional external hardware sensor provider when not exposed
//! by the operating system.

use crate::models::{
    Availability, CollectorCapability, ComponentType, SensorCategory, SensorSnapshot,
};
use crate::providers::now_ms;
use sysinfo::Components;

const SOURCE: &str = "sysinfo Components";
#[cfg(windows)]
const SOURCE_PDH_THERMAL: &str = "Win32 PDH Thermal Zone";

/// Collects read-only thermal/hardware sensors exposed by the OS via `sysinfo`.
pub struct SensorProvider {
    components: Components,
    capability: CollectorCapability,
}

impl SensorProvider {
    pub fn new() -> Self {
        let components = Components::new_with_refreshed_list();
        let has_sensors = !components.list().is_empty();

        let capability = CollectorCapability {
            collector_id: "sensors".to_string(),
            name: "Thermal & System Sensors".to_string(),
            component: ComponentType::Sensor,
            supported: has_sensors,
            availability: if has_sensors {
                Availability::Available
            } else {
                Availability::Unavailable
            },
            poll_interval_secs: 5,
            source: SOURCE.to_string(),
            requires_elevation: false,
            last_success_ms: None,
            last_error: None,
            notes: Some(
                "Read-only OS sensors via sysinfo. Fan control is out of scope in v1; motherboard, fan RPM, and voltage sensors require an optional hardware sensor provider."
                    .to_string(),
            ),
        };

        Self {
            components,
            capability,
        }
    }

    pub fn capability(&self) -> CollectorCapability {
        self.capability.clone()
    }

    pub fn collect(&mut self) -> Vec<SensorSnapshot> {
        let ts = now_ms();
        self.components.refresh(true);

        let mut sensors: Vec<SensorSnapshot> = self
            .components
            .list()
            .iter()
            .enumerate()
            .map(|(idx, comp)| {
                let name = comp.label().trim().to_string();
                let display_name = if name.is_empty() {
                    format!("Thermal Sensor {}", idx + 1)
                } else {
                    name
                };
                let temp = comp.temperature().map(|t| t as f64);
                let limit = comp
                    .critical()
                    .or_else(|| comp.max())
                    .map(|v| v as f64)
                    .filter(|v| v.is_finite() && *v > 0.0);

                build_sensor_snapshot(idx, &display_name, temp, limit, ts, SOURCE)
            })
            .collect();

        #[cfg(windows)]
        {
            let pdh_zones = collect_windows_pdh_thermal_zones(ts, sensors.len());
            for zone in pdh_zones {
                if !sensors
                    .iter()
                    .any(|s| s.name.eq_ignore_ascii_case(&zone.name))
                {
                    sensors.push(zone);
                }
            }
        }

        if sensors.is_empty() {
            self.capability.supported = false;
            self.capability.availability = Availability::Unavailable;
            self.capability.notes = Some(
                "No OS-exposed thermal sensors detected. Fan control is out of scope in v1; motherboard and fan RPM sensors require an optional hardware provider."
                    .to_string(),
            );
        } else {
            let any_available = sensors
                .iter()
                .any(|s| s.availability == Availability::Available);
            self.capability.supported = true;
            self.capability.availability = if any_available {
                Availability::Available
            } else {
                Availability::Unavailable
            };
            self.capability.source = if sensors.iter().any(|s| s.source != SOURCE) {
                if sensors.iter().any(|s| s.source == SOURCE) {
                    "sysinfo Components + Win32 PDH Thermal Zone".to_string()
                } else {
                    "Win32 PDH Thermal Zone".to_string()
                }
            } else {
                SOURCE.to_string()
            };
            if any_available {
                self.capability.last_success_ms = Some(ts);
                self.capability.last_error = None;
            }
        }

        sensors
    }
}

impl Default for SensorProvider {
    fn default() -> Self {
        Self::new()
    }
}

/// Builds a `SensorSnapshot` while enforcing the no-zero-substitution honesty rule.
pub fn build_sensor_snapshot(
    index: usize,
    name: &str,
    raw_value: Option<f64>,
    limit_value: Option<f64>,
    timestamp_ms: i64,
    source: &str,
) -> SensorSnapshot {
    let category = infer_sensor_category(name);
    let unit = match category {
        SensorCategory::Temperature => "°C",
        SensorCategory::Fan => "RPM",
        SensorCategory::Voltage => "V",
        SensorCategory::Power => "W",
        SensorCategory::Clock => "MHz",
        SensorCategory::Other => "°C",
    };

    let (value, availability) = match raw_value {
        Some(v) if v.is_finite() => {
            let rounded = (v * 10.0).round() / 10.0;
            (Some(rounded), Availability::Available)
        }
        Some(_) => (None, Availability::Error),
        None => (None, Availability::Unavailable),
    };

    SensorSnapshot {
        id: sanitize_sensor_id(name, index),
        name: name.to_string(),
        category,
        value,
        unit: unit.to_string(),
        limit_value: limit_value.map(|v| (v * 10.0).round() / 10.0),
        source: source.to_string(),
        timestamp_ms,
        availability,
    }
}

/// Infers sensor category from label; defaults to `Temperature` for `sysinfo::Components`.
pub fn infer_sensor_category(label: &str) -> SensorCategory {
    let lower = label.to_ascii_lowercase();
    if lower.contains("fan") || lower.contains("rpm") {
        SensorCategory::Fan
    } else if lower.contains("volt") || lower.contains("vcore") {
        SensorCategory::Voltage
    } else if lower.contains("watt") || lower.contains("power") {
        SensorCategory::Power
    } else if lower.contains("clock") || lower.contains("mhz") {
        SensorCategory::Clock
    } else {
        SensorCategory::Temperature
    }
}

/// Produces a deterministic, filesystem- and DB-safe sensor identifier.
pub fn sanitize_sensor_id(name: &str, index: usize) -> String {
    let slug: String = name
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let compact: String = slug
        .split('-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-");

    if compact.is_empty() {
        format!("sensor-{index}")
    } else {
        format!("sensor-{index}-{compact}")
    }
}

/// Converts Windows PDH Thermal Zone temperature values (either tenths of Kelvin from
/// `High Precision Temperature` or whole Kelvin from `Temperature`) into °C.
pub fn convert_pdh_thermal_zone_to_c(raw_value: f64, is_high_precision: bool) -> Option<f64> {
    if !raw_value.is_finite() || raw_value <= 0.0 {
        return None;
    }
    let kelvin = if is_high_precision {
        raw_value / 10.0
    } else {
        raw_value
    };
    let celsius = kelvin - 273.15;
    if (-40.0..=150.0).contains(&celsius) {
        Some((celsius * 10.0).round() / 10.0)
    } else {
        None
    }
}

/// Queries Windows ACPI Thermal Zones via Win32 Performance Data Helper (PDH) without admin rights.
#[cfg(windows)]
fn collect_windows_pdh_thermal_zones(ts: i64, start_index: usize) -> Vec<SensorSnapshot> {
    use windows::core::PCWSTR;
    use windows::Win32::System::Performance::{
        PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW,
        PdhOpenQueryW, PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_MORE_DATA,
    };

    const ERROR_SUCCESS: u32 = 0;

    let mut results = Vec::new();
    let candidates = [
        (
            r"\Thermal Zone Information(*)\High Precision Temperature",
            true,
        ),
        (r"\Thermal Zone Information(*)\Temperature", false),
    ];

    for (counter_path, is_high_precision) in candidates {
        let mut query = isize::default();
        // SAFETY: Opening a fresh PDH query handle.
        let open_status = unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &mut query) };
        if open_status != ERROR_SUCCESS || query == 0 {
            continue;
        }

        let wide_path: Vec<u16> = counter_path
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let mut counter = isize::default();
        // SAFETY: Valid open PDH query and null-terminated UTF-16 English counter path.
        let add_status =
            unsafe { PdhAddEnglishCounterW(query, PCWSTR(wide_path.as_ptr()), 0, &mut counter) };
        if add_status != ERROR_SUCCESS || counter == 0 {
            unsafe {
                PdhCloseQuery(query);
            }
            continue;
        }

        // SAFETY: Collect current thermal zone readings.
        let collect_status = unsafe { PdhCollectQueryData(query) };
        if collect_status != ERROR_SUCCESS {
            unsafe {
                PdhCloseQuery(query);
            }
            continue;
        }

        let mut buf_size: u32 = 0;
        let mut item_count: u32 = 0;
        // SAFETY: First call queries required byte size for the formatted array.
        let size_status = unsafe {
            PdhGetFormattedCounterArrayW(
                counter,
                PDH_FMT_DOUBLE,
                &mut buf_size,
                &mut item_count,
                None,
            )
        };

        if (size_status == PDH_MORE_DATA || size_status == ERROR_SUCCESS)
            && buf_size > 0
            && item_count > 0
        {
            let elem_size = std::mem::size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>().max(1);
            let vec_len = (buf_size as usize).div_ceil(elem_size) + 1;
            let mut buffer: Vec<PDH_FMT_COUNTERVALUE_ITEM_W> =
                vec![unsafe { std::mem::zeroed() }; vec_len];

            // SAFETY: `buffer` holds at least `buf_size` bytes.
            let read_status = unsafe {
                PdhGetFormattedCounterArrayW(
                    counter,
                    PDH_FMT_DOUBLE,
                    &mut buf_size,
                    &mut item_count,
                    Some(buffer.as_mut_ptr()),
                )
            };

            if read_status == ERROR_SUCCESS {
                for i in 0..(item_count as usize).min(buffer.len()) {
                    let item = &buffer[i];
                    if item.FmtValue.CStatus != ERROR_SUCCESS {
                        continue;
                    }
                    // SAFETY: `PDH_FMT_DOUBLE` populates `Anonymous.doubleValue`.
                    let raw_val = unsafe { item.FmtValue.Anonymous.doubleValue };
                    let instance_name = if !item.szName.is_null() {
                        // SAFETY: PDH guarantees `szName` is a valid NUL-terminated UTF-16 string in `buffer`.
                        unsafe { item.szName.to_string().unwrap_or_default() }
                    } else {
                        String::new()
                    };
                    let label = if instance_name.trim().is_empty() {
                        format!("ACPI Thermal Zone {}", i + 1)
                    } else {
                        format!("ACPI Thermal Zone ({})", instance_name.trim())
                    };
                    if let Some(temp_c) = convert_pdh_thermal_zone_to_c(raw_val, is_high_precision)
                    {
                        results.push(build_sensor_snapshot(
                            start_index + results.len(),
                            &label,
                            Some(temp_c),
                            None,
                            ts,
                            SOURCE_PDH_THERMAL,
                        ));
                    }
                }
            }
        }

        // SAFETY: Always close the opened PDH query handle.
        unsafe {
            PdhCloseQuery(query);
        }

        if !results.is_empty() {
            break;
        }
    }

    results
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unavailable_and_nan_sensors_never_substitute_zero() {
        let missing =
            build_sensor_snapshot(0, "ACPI Thermal Zone", None, Some(100.0), 1000, SOURCE);
        assert_eq!(missing.value, None);
        assert_eq!(missing.availability, Availability::Unavailable);
        assert_eq!(missing.limit_value, Some(100.0));

        let nan = build_sensor_snapshot(1, "CPU Package", Some(f64::NAN), None, 1000, SOURCE);
        assert_eq!(nan.value, None);
        assert_eq!(nan.availability, Availability::Error);
    }

    #[test]
    fn valid_sensor_snapshot_populates_fields_cleanly() {
        let s = build_sensor_snapshot(2, "NVMe Composite", Some(46.24), Some(82.0), 2000, SOURCE);
        assert_eq!(s.id, "sensor-2-nvme-composite");
        assert_eq!(s.category, SensorCategory::Temperature);
        assert_eq!(s.value, Some(46.2));
        assert_eq!(s.unit, "°C");
        assert_eq!(s.limit_value, Some(82.0));
        assert_eq!(s.availability, Availability::Available);
    }

    #[test]
    fn pdh_thermal_zone_conversion_handles_high_precision_and_invalid() {
        // 3232 tenths of Kelvin = 323.2 K = 50.05 C -> 50.1 C
        assert_eq!(convert_pdh_thermal_zone_to_c(3232.0, true), Some(50.1));
        // 325 K = 51.85 C -> 51.9 C
        assert_eq!(convert_pdh_thermal_zone_to_c(325.0, false), Some(51.9));
        assert_eq!(convert_pdh_thermal_zone_to_c(0.0, true), None);
        assert_eq!(convert_pdh_thermal_zone_to_c(f64::NAN, true), None);
    }
}
