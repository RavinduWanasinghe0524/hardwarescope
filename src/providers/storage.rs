//! Storage volumes, physical drives, throughput, and SMART/NVMe reliability provider.
//!
//! Combines `sysinfo::Disks` for mounted logical volumes and I/O deltas with Windows
//! physical drive enumeration (`\\.\PhysicalDrive0..15`), `IOCTL_STORAGE_QUERY_PROPERTY`
//! (descriptor, seek penalty, NVMe SMART/Health Information Log), and
//! `IOCTL_STORAGE_PREDICT_FAILURE` where accessible without elevation.
//!
//! Core honesty invariants:
//! - Strictly 4-state `HealthStatus`: `Normal`, `Attention`, `Warning`, `Unknown`.
//! - NEVER invent drive health percentages or predicted failure dates.
//! - If reliability counters are inaccessible due to permissions, mark them
//!   `Availability::PermissionRequired` and classify health as `HealthStatus::Unknown`.

use crate::models::{
    Availability, CollectorCapability, ComponentType, HealthStatus, MetricReading,
    StorageDriveSnapshot, StorageVolumeSnapshot,
};
use crate::providers::now_ms;
use std::collections::HashMap;
use std::time::Instant;
use sysinfo::{DiskRefreshKind, Disks};

const SOURCE_SYSINFO: &str = "sysinfo Disks";
#[cfg(windows)]
const SOURCE_WIN32_STORAGE: &str = "Win32 Storage IOCTL";
const SOURCE_COMBINED: &str = "Win32 Storage IOCTL + sysinfo";
#[cfg(windows)]
const MAX_PHYSICAL_DRIVES: u32 = 16;

/// Raw reliability signals passed into the deterministic 4-state `classify_drive_health` function.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DriveHealthInputs {
    pub predict_failure: Option<bool>,
    pub nvme_critical_warning: Option<u8>,
    pub temperature_c: Option<f64>,
    pub wear_pct: Option<f64>,
    pub error_count: Option<u64>,
    pub permission_denied: bool,
}

/// Parsed fields from the 512-byte NVMe SMART / Health Information Log (Log Page `0x02`).
#[derive(Debug, Clone, PartialEq)]
pub struct NvmeHealthLog {
    pub critical_warning: u8,
    pub temperature_c: Option<f64>,
    pub wear_pct: f64,
    pub power_on_hours: u64,
    pub media_errors: u64,
}

/// Cached reliability probe for a physical drive so fast 2-second throughput polls do not
/// hammer SMART/NVMe IOCTLs yet still retain the most recent health status.
#[allow(dead_code)]
#[derive(Debug, Clone)]
struct CachedDriveHealth {
    temperature_c: MetricReading,
    wear_pct: MetricReading,
    power_on_hours: MetricReading,
    error_count: MetricReading,
    nvme_warning: Option<bool>,
    health_status: HealthStatus,
    health_reason: String,
    availability: Availability,
}

/// Collects mounted volumes, physical drive descriptors, throughput, and reliability counters.
pub struct StorageProvider {
    disks: Disks,
    last_poll_instant: Option<Instant>,
    cached_health: HashMap<String, CachedDriveHealth>,
    capability: CollectorCapability,
}

impl StorageProvider {
    pub fn new() -> Self {
        let disks = Disks::new_with_refreshed_list();

        let source = if cfg!(windows) {
            SOURCE_COMBINED
        } else {
            SOURCE_SYSINFO
        };

        let capability = CollectorCapability {
            collector_id: "storage".to_string(),
            name: "Storage Drives & Health".to_string(),
            component: ComponentType::Storage,
            supported: true,
            availability: Availability::Available,
            poll_interval_secs: 2,
            source: source.to_string(),
            requires_elevation: false,
            last_success_ms: None,
            last_error: None,
            notes: Some(
                "Volumes via sysinfo; physical drive descriptors and NVMe/SMART reliability via Win32 IOCTLs where permitted. Some controllers require Administrator privileges for SMART queries."
                    .to_string(),
            ),
        };

        Self {
            disks,
            last_poll_instant: Some(Instant::now()),
            cached_health: HashMap::new(),
            capability,
        }
    }

    pub fn capability(&self) -> CollectorCapability {
        self.capability.clone()
    }

    pub fn collect(
        &mut self,
        include_health: bool,
    ) -> (Vec<StorageDriveSnapshot>, Vec<StorageVolumeSnapshot>) {
        let ts = now_ms();
        let now_inst = Instant::now();
        let elapsed_secs = self
            .last_poll_instant
            .map(|prev| now_inst.duration_since(prev).as_secs_f64())
            .unwrap_or(0.0);
        self.last_poll_instant = Some(now_inst);

        self.disks
            .refresh_specifics(true, DiskRefreshKind::everything());

        let mut volumes = Vec::new();
        let mut drive_io_accum: HashMap<String, (u64, u64)> = HashMap::new();

        for disk in self.disks.list() {
            let mount_point = disk.mount_point().to_string_lossy().into_owned();
            let label = disk.name().to_string_lossy().trim().to_string();
            let file_system = disk.file_system().to_string_lossy().trim().to_string();
            let total_bytes = disk.total_space();
            let free_bytes = disk.available_space().min(total_bytes);
            let used_bytes = total_bytes.saturating_sub(free_bytes);

            let drive_id = resolve_volume_drive_id(&mount_point);

            if let Some(ref did) = drive_id {
                let usage = disk.usage();
                let entry = drive_io_accum.entry(did.clone()).or_insert((0, 0));
                entry.0 = entry.0.saturating_add(usage.read_bytes);
                entry.1 = entry.1.saturating_add(usage.written_bytes);
            }

            volumes.push(StorageVolumeSnapshot {
                mount_point,
                label,
                file_system,
                total_bytes,
                free_bytes,
                used_bytes,
                drive_id,
            });
        }

        let drives = collect_platform_drives(
            &mut self.cached_health,
            &volumes,
            &drive_io_accum,
            elapsed_secs,
            include_health,
            ts,
        );

        let any_permission_required = drives
            .iter()
            .any(|d| d.availability == Availability::PermissionRequired);

        self.capability.last_success_ms = Some(ts);
        self.capability.last_error = None;
        self.capability.availability = if drives.is_empty() && volumes.is_empty() {
            Availability::Unavailable
        } else if any_permission_required {
            Availability::PermissionRequired
        } else {
            Availability::Available
        };

        (drives, volumes)
    }
}

impl Default for StorageProvider {
    fn default() -> Self {
        Self::new()
    }
}

/// Strictly 4-state storage health classifier (`Normal`, `Attention`, `Warning`, `Unknown`).
///
/// Never invents drive health percentages or estimated failure dates.
/// If no genuine reliability telemetry was reported, ALWAYS returns `HealthStatus::Unknown`.
pub fn classify_drive_health(inputs: &DriveHealthInputs) -> (HealthStatus, String) {
    let mut warnings: Vec<String> = Vec::new();
    let mut attentions: Vec<String> = Vec::new();

    if inputs.predict_failure == Some(true) {
        warnings.push("Drive reported a predictive SMART failure flag".to_string());
    }
    if let Some(cw) = inputs.nvme_critical_warning {
        if cw != 0 {
            warnings.push(format!("NVMe critical warning bitmask active (0x{cw:02X})"));
        }
    }
    if let Some(wear) = inputs.wear_pct {
        if wear.is_finite() {
            if wear >= 95.0 {
                warnings.push(format!("Reported SSD wear reached {wear:.0}% (>= 95%)"));
            } else if wear >= 80.0 {
                attentions.push(format!(
                    "Reported SSD wear is elevated at {wear:.0}% (>= 80%)"
                ));
            }
        }
    }
    if let Some(temp) = inputs.temperature_c {
        if temp.is_finite() {
            if temp >= 75.0 {
                warnings.push(format!(
                    "Drive temperature is critically high at {temp:.1} °C"
                ));
            } else if temp >= 60.0 {
                attentions.push(format!("Drive temperature is elevated at {temp:.1} °C"));
            }
        }
    }
    if let Some(errors) = inputs.error_count {
        if errors > 0 {
            attentions.push(format!(
                "Drive reported {errors} media/data integrity error(s)"
            ));
        }
    }

    if !warnings.is_empty() {
        return (HealthStatus::Warning, warnings.join("; "));
    }
    if !attentions.is_empty() {
        return (HealthStatus::Attention, attentions.join("; "));
    }

    let has_reliability_signal = inputs.predict_failure.is_some()
        || inputs.nvme_critical_warning.is_some()
        || inputs.wear_pct.map_or(false, |w| w.is_finite())
        || inputs.error_count.is_some();

    if has_reliability_signal {
        (
            HealthStatus::Normal,
            "Device-reported SMART/NVMe reliability counters are within normal thresholds."
                .to_string(),
        )
    } else if inputs.permission_denied {
        (
            HealthStatus::Unknown,
            "Administrator privileges are required to query SMART/NVMe reliability counters on this drive."
                .to_string(),
        )
    } else {
        (
            HealthStatus::Unknown,
            "No SMART or NVMe reliability counters were exposed by this drive or storage controller."
                .to_string(),
        )
    }
}

/// Parses the standard 512-byte NVMe SMART / Health Information Log (Log Page `0x02`).
pub fn parse_nvme_health_log(log: &[u8]) -> Option<NvmeHealthLog> {
    if log.len() < 176 {
        return None;
    }

    let critical_warning = log[0];
    let temp_kelvin = u16::from_le_bytes([log[1], log[2]]);
    let temperature_c = if temp_kelvin > 0 {
        let celsius = (temp_kelvin as f64) - 273.15;
        if (-40.0..=150.0).contains(&celsius) {
            Some((celsius * 10.0).round() / 10.0)
        } else {
            None
        }
    } else {
        None
    };

    let wear_pct = log[5] as f64;

    // Power On Hours is a 128-bit little-endian integer at bytes 128..144 (low 64 bits suffice).
    let power_on_hours = u64::from_le_bytes([
        log[128], log[129], log[130], log[131], log[132], log[133], log[134], log[135],
    ]);

    // Media and Data Integrity Errors is a 128-bit little-endian integer at bytes 160..176.
    let media_errors = u64::from_le_bytes([
        log[160], log[161], log[162], log[163], log[164], log[165], log[166], log[167],
    ]);

    Some(NvmeHealthLog {
        critical_warning,
        temperature_c,
        wear_pct,
        power_on_hours,
        media_errors,
    })
}

/// Maps Windows `STORAGE_BUS_TYPE` numeric discriminant to a readable interface name.
pub fn bus_type_label(bus_type_raw: i32) -> &'static str {
    match bus_type_raw {
        1 => "SCSI",
        2 => "ATAPI",
        3 => "ATA",
        4 => "IEEE 1394",
        5 => "SSA",
        6 => "Fibre Channel",
        7 => "USB",
        8 => "RAID",
        9 => "iSCSI",
        10 => "SAS",
        11 => "SATA",
        12 => "SD",
        13 => "MMC",
        14 => "Virtual",
        15 => "File-Backed Virtual",
        16 => "Storage Spaces",
        17 => "NVMe",
        18 => "SCM",
        19 => "UFS",
        _ => "Unknown",
    }
}

fn build_throughput_reading(
    delta_bytes: Option<u64>,
    elapsed_secs: f64,
    timestamp_ms: i64,
    source: &str,
) -> MetricReading {
    if elapsed_secs < 0.05 {
        return MetricReading::unavailable(
            "B/s",
            timestamp_ms,
            source,
            Availability::Unavailable,
            Some("Waiting for next sampling interval to compute drive throughput.".to_string()),
        );
    }
    match delta_bytes {
        Some(bytes) => {
            let rate = (bytes as f64) / elapsed_secs;
            MetricReading::available(rate.round(), "B/s", timestamp_ms, source)
        }
        None => MetricReading::unavailable(
            "B/s",
            timestamp_ms,
            source,
            Availability::Unavailable,
            Some("Drive-level throughput counter not mapped to a mounted volume.".to_string()),
        ),
    }
}

#[cfg(not(windows))]
fn resolve_volume_drive_id(mount_point: &str) -> Option<String> {
    let slug: String = mount_point
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    Some(format!("vol-{}", slug.trim_matches('-')))
}

#[cfg(not(windows))]
fn collect_platform_drives(
    _cached_health: &mut HashMap<String, CachedDriveHealth>,
    volumes: &[StorageVolumeSnapshot],
    drive_io_accum: &HashMap<String, (u64, u64)>,
    elapsed_secs: f64,
    _include_health: bool,
    ts: i64,
) -> Vec<StorageDriveSnapshot> {
    let note = Some(
        "Physical drive SMART/NVMe IOCTL queries are supported on Windows targets.".to_string(),
    );

    volumes
        .iter()
        .enumerate()
        .map(|(idx, vol)| {
            let id = vol
                .drive_id
                .clone()
                .unwrap_or_else(|| format!("drive-{idx}"));
            let io = drive_io_accum.get(&id);
            let model = if vol.label.is_empty() {
                format!("Volume {}", vol.mount_point)
            } else {
                vol.label.clone()
            };

            StorageDriveSnapshot {
                id,
                model,
                interface_type: "Unknown".to_string(),
                media_type: "Unknown".to_string(),
                capacity_bytes: Some(vol.total_bytes),
                read_bytes_per_sec: build_throughput_reading(
                    io.map(|x| x.0),
                    elapsed_secs,
                    ts,
                    SOURCE_SYSINFO,
                ),
                write_bytes_per_sec: build_throughput_reading(
                    io.map(|x| x.1),
                    elapsed_secs,
                    ts,
                    SOURCE_SYSINFO,
                ),
                temperature_c: MetricReading::unavailable(
                    "°C",
                    ts,
                    SOURCE_SYSINFO,
                    Availability::Unsupported,
                    note.clone(),
                ),
                wear_pct: MetricReading::unavailable(
                    "%",
                    ts,
                    SOURCE_SYSINFO,
                    Availability::Unsupported,
                    note.clone(),
                ),
                power_on_hours: MetricReading::unavailable(
                    "h",
                    ts,
                    SOURCE_SYSINFO,
                    Availability::Unsupported,
                    note.clone(),
                ),
                error_count: MetricReading::unavailable(
                    "errors",
                    ts,
                    SOURCE_SYSINFO,
                    Availability::Unsupported,
                    note.clone(),
                ),
                nvme_warning: None,
                health_status: HealthStatus::Unknown,
                health_reason:
                    "SMART/NVMe health queries are unsupported on non-Windows platforms."
                        .to_string(),
                serial_number: None,
                source: SOURCE_SYSINFO.to_string(),
                availability: Availability::Available,
            }
        })
        .collect()
}

#[cfg(windows)]
struct SafeHandle(windows::Win32::Foundation::HANDLE);

#[cfg(windows)]
impl Drop for SafeHandle {
    fn drop(&mut self) {
        use windows::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
        if !self.0.is_invalid() && self.0 != INVALID_HANDLE_VALUE {
            // SAFETY: Handle is owned exclusively by `SafeHandle`.
            let _ = unsafe { CloseHandle(self.0) };
        }
    }
}

#[cfg(windows)]
fn open_device_handle(path: &str, desired_access: u32) -> Result<SafeHandle, windows::core::Error> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };

    let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: Valid null-terminated UTF-16 device path.
    let handle = unsafe {
        CreateFileW(
            PCWSTR(wide.as_ptr()),
            desired_access,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            None,
        )?
    };
    if handle.is_invalid() || handle == INVALID_HANDLE_VALUE {
        return Err(windows::core::Error::from_win32());
    }
    Ok(SafeHandle(handle))
}

#[cfg(windows)]
fn is_access_denied(err: &windows::core::Error) -> bool {
    use windows::Win32::Foundation::ERROR_ACCESS_DENIED;
    err.code() == ERROR_ACCESS_DENIED.to_hresult()
}

/// Resolves a Windows drive letter mount point (e.g. `C:\`) to its physical drive ID
/// (`physical-drive-0`) via `IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS` using zero-access open.
#[cfg(windows)]
fn resolve_volume_drive_id(mount_point: &str) -> Option<String> {
    use std::ffi::c_void;
    use windows::Win32::System::Ioctl::VOLUME_DISK_EXTENTS;
    use windows::Win32::System::IO::DeviceIoControl;

    // CTL_CODE(IOCTL_VOLUME_BASE ('V' = 0x56), 0, METHOD_BUFFERED (0), FILE_ANY_ACCESS (0))
    const IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS: u32 = 0x0056_0000;

    let trimmed = mount_point.trim_end_matches('\\');
    if trimmed.len() != 2 || !trimmed.ends_with(':') {
        return None;
    }

    let volume_path = format!(r"\\.\{trimmed}");
    let handle = open_device_handle(&volume_path, 0).ok()?;
    let mut extents = VOLUME_DISK_EXTENTS::default();
    let mut bytes_returned: u32 = 0;

    let ok = unsafe {
        DeviceIoControl(
            handle.0,
            IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS,
            None,
            0,
            Some(&mut extents as *mut VOLUME_DISK_EXTENTS as *mut c_void),
            std::mem::size_of::<VOLUME_DISK_EXTENTS>() as u32,
            Some(&mut bytes_returned),
            None,
        )
    };

    if ok.is_ok() && extents.NumberOfDiskExtents >= 1 {
        let disk_num = extents.Extents[0].DiskNumber;
        Some(format!("physical-drive-{disk_num}"))
    } else {
        None
    }
}

#[cfg(windows)]
struct PhysicalDriveDescriptor {
    model: String,
    interface_type: String,
    is_nvme: bool,
    serial_number: Option<String>,
}

#[cfg(windows)]
fn read_cstr_at_offset(buf: &[u8], offset: u32) -> Option<String> {
    let start = offset as usize;
    if start == 0 || start >= buf.len() {
        return None;
    }
    let slice = &buf[start..];
    let end = slice.iter().position(|&b| b == 0).unwrap_or(slice.len());
    let text = String::from_utf8_lossy(&slice[..end]).trim().to_string();
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

#[cfg(windows)]
fn query_device_descriptor(
    handle: &SafeHandle,
    drive_index: u32,
) -> Option<PhysicalDriveDescriptor> {
    use std::ffi::c_void;
    use windows::Win32::System::Ioctl::{
        PropertyStandardQuery, StorageDeviceProperty, IOCTL_STORAGE_QUERY_PROPERTY,
        STORAGE_DEVICE_DESCRIPTOR, STORAGE_PROPERTY_QUERY,
    };
    use windows::Win32::System::IO::DeviceIoControl;

    let query = STORAGE_PROPERTY_QUERY {
        PropertyId: StorageDeviceProperty,
        QueryType: PropertyStandardQuery,
        ..Default::default()
    };
    let mut out_buf = vec![0u8; 4096];
    let mut bytes_returned: u32 = 0;

    let ok = unsafe {
        DeviceIoControl(
            handle.0,
            IOCTL_STORAGE_QUERY_PROPERTY,
            Some(&query as *const STORAGE_PROPERTY_QUERY as *const c_void),
            std::mem::size_of::<STORAGE_PROPERTY_QUERY>() as u32,
            Some(out_buf.as_mut_ptr() as *mut c_void),
            out_buf.len() as u32,
            Some(&mut bytes_returned),
            None,
        )
    };
    if ok.is_err() || (bytes_returned as usize) < std::mem::size_of::<STORAGE_DEVICE_DESCRIPTOR>() {
        return None;
    }

    // SAFETY: `out_buf` is at least `size_of::<STORAGE_DEVICE_DESCRIPTOR>()` bytes; read unaligned safely.
    let desc: STORAGE_DEVICE_DESCRIPTOR =
        unsafe { std::ptr::read_unaligned(out_buf.as_ptr() as *const STORAGE_DEVICE_DESCRIPTOR) };

    let valid_slice = &out_buf[..bytes_returned as usize];
    let vendor = read_cstr_at_offset(valid_slice, desc.VendorIdOffset);
    let product = read_cstr_at_offset(valid_slice, desc.ProductIdOffset);
    let serial_number = read_cstr_at_offset(valid_slice, desc.SerialNumberOffset);

    let model = match (vendor, product) {
        (Some(v), Some(p)) if !p.to_ascii_lowercase().starts_with(&v.to_ascii_lowercase()) => {
            format!("{v} {p}")
        }
        (_, Some(p)) => p,
        (Some(v), None) => v,
        (None, None) => format!("Physical Drive {drive_index}"),
    };

    let bus_raw = desc.BusType.0;
    let interface_type = bus_type_label(bus_raw).to_string();
    let is_nvme = bus_raw == 17;

    Some(PhysicalDriveDescriptor {
        model,
        interface_type,
        is_nvme,
        serial_number,
    })
}

#[cfg(windows)]
fn query_media_type(handle: &SafeHandle, is_nvme: bool) -> String {
    use std::ffi::c_void;
    use windows::Win32::System::Ioctl::{
        PropertyStandardQuery, StorageDeviceSeekPenaltyProperty, IOCTL_STORAGE_QUERY_PROPERTY,
        STORAGE_PROPERTY_QUERY,
    };
    use windows::Win32::System::IO::DeviceIoControl;

    if is_nvme {
        return "NVMe SSD".to_string();
    }

    let query = STORAGE_PROPERTY_QUERY {
        PropertyId: StorageDeviceSeekPenaltyProperty,
        QueryType: PropertyStandardQuery,
        ..Default::default()
    };
    let mut out_buf = [0u8; 32];
    let mut bytes_returned: u32 = 0;

    let ok = unsafe {
        DeviceIoControl(
            handle.0,
            IOCTL_STORAGE_QUERY_PROPERTY,
            Some(&query as *const STORAGE_PROPERTY_QUERY as *const c_void),
            std::mem::size_of::<STORAGE_PROPERTY_QUERY>() as u32,
            Some(out_buf.as_mut_ptr() as *mut c_void),
            out_buf.len() as u32,
            Some(&mut bytes_returned),
            None,
        )
    };

    // DEVICE_SEEK_PENALTY_DESCRIPTOR layout: Version (u32, 0..4), Size (u32, 4..8), IncursSeekPenalty (u8, 8).
    if ok.is_ok() && bytes_returned >= 9 {
        if out_buf[8] != 0 {
            "HDD".to_string()
        } else {
            "SSD".to_string()
        }
    } else {
        "Unknown".to_string()
    }
}

#[cfg(windows)]
fn query_drive_capacity(path: &str) -> Option<u64> {
    use std::ffi::c_void;
    use windows::Win32::Foundation::GENERIC_READ;
    use windows::Win32::System::Ioctl::{GET_LENGTH_INFORMATION, IOCTL_DISK_GET_LENGTH_INFO};
    use windows::Win32::System::IO::DeviceIoControl;

    let handle = open_device_handle(path, GENERIC_READ.0)
        .or_else(|_| open_device_handle(path, 0))
        .ok()?;
    let mut len_info = GET_LENGTH_INFORMATION::default();
    let mut bytes_returned: u32 = 0;

    let ok = unsafe {
        DeviceIoControl(
            handle.0,
            IOCTL_DISK_GET_LENGTH_INFO,
            None,
            0,
            Some(&mut len_info as *mut GET_LENGTH_INFORMATION as *mut c_void),
            std::mem::size_of::<GET_LENGTH_INFORMATION>() as u32,
            Some(&mut bytes_returned),
            None,
        )
    };

    if ok.is_ok() && len_info.Length > 0 {
        Some(len_info.Length as u64)
    } else {
        None
    }
}

#[cfg(windows)]
fn query_nvme_health_log(
    handle: &SafeHandle,
) -> Result<Option<NvmeHealthLog>, windows::core::Error> {
    use std::ffi::c_void;
    use windows::Win32::System::Ioctl::{
        PropertyStandardQuery, StorageAdapterProtocolSpecificProperty,
        StorageDeviceProtocolSpecificProperty, IOCTL_STORAGE_QUERY_PROPERTY,
        STORAGE_PROTOCOL_DATA_DESCRIPTOR, STORAGE_PROTOCOL_SPECIFIC_DATA, STORAGE_PROTOCOL_TYPE,
    };
    use windows::Win32::System::IO::DeviceIoControl;

    let proto_size = std::mem::size_of::<STORAGE_PROTOCOL_SPECIFIC_DATA>();
    // Header before AdditionalParameters in STORAGE_PROPERTY_QUERY is 8 bytes (PropertyId: i32, QueryType: i32).
    let header_size = 8usize;
    let payload_len = 512usize;
    let total_size = header_size + proto_size + payload_len;
    let mut saw_access_denied: Option<windows::core::Error> = None;

    // Windows inbox `stornvme.sys` commonly expects SubValue = 0 (or 1) for Log Page 0x02,
    // while some controllers accept 0xFFFF_FFFF (all namespaces). Try all three in order.
    for prop_id in [
        StorageAdapterProtocolSpecificProperty,
        StorageDeviceProtocolSpecificProperty,
    ] {
        for sub_value in [0u32, 1u32, 0xFFFF_FFFFu32] {
            let mut buf = vec![0u8; total_size];
            buf[0..4].copy_from_slice(&prop_id.0.to_le_bytes());
            buf[4..8].copy_from_slice(&PropertyStandardQuery.0.to_le_bytes());

            let proto = STORAGE_PROTOCOL_SPECIFIC_DATA {
                // ProtocolTypeNvme = 3
                ProtocolType: STORAGE_PROTOCOL_TYPE(3),
                // NVMeDataTypeLogPage = 2
                DataType: 2,
                // NVME_LOG_PAGE_HEALTH_INFO = 0x02
                ProtocolDataRequestValue: 0x02,
                ProtocolDataRequestSubValue: sub_value,
                ProtocolDataOffset: proto_size as u32,
                ProtocolDataLength: payload_len as u32,
                ..Default::default()
            };

            // SAFETY: `buf` has at least `header_size + proto_size` bytes allocated.
            unsafe {
                std::ptr::write_unaligned(
                    buf.as_mut_ptr().add(header_size) as *mut STORAGE_PROTOCOL_SPECIFIC_DATA,
                    proto,
                );
            }

            let mut bytes_returned: u32 = 0;
            let res = unsafe {
                DeviceIoControl(
                    handle.0,
                    IOCTL_STORAGE_QUERY_PROPERTY,
                    Some(buf.as_ptr() as *const c_void),
                    buf.len() as u32,
                    Some(buf.as_mut_ptr() as *mut c_void),
                    buf.len() as u32,
                    Some(&mut bytes_returned),
                    None,
                )
            };

            match res {
                Ok(()) => {
                    let min_desc = std::mem::size_of::<STORAGE_PROTOCOL_DATA_DESCRIPTOR>();
                    if (bytes_returned as usize) < min_desc {
                        continue;
                    }
                    // SAFETY: `bytes_returned >= size_of::<STORAGE_PROTOCOL_DATA_DESCRIPTOR>()`.
                    let out_desc: STORAGE_PROTOCOL_DATA_DESCRIPTOR = unsafe {
                        std::ptr::read_unaligned(
                            buf.as_ptr() as *const STORAGE_PROTOCOL_DATA_DESCRIPTOR
                        )
                    };
                    let data_offset =
                        header_size + (out_desc.ProtocolSpecificData.ProtocolDataOffset as usize);
                    let data_len = out_desc.ProtocolSpecificData.ProtocolDataLength as usize;
                    if data_offset + data_len <= buf.len() && data_len >= 176 {
                        if let Some(parsed) =
                            parse_nvme_health_log(&buf[data_offset..data_offset + data_len])
                        {
                            return Ok(Some(parsed));
                        }
                    }
                }
                Err(err) => {
                    if is_access_denied(&err) {
                        saw_access_denied = Some(err);
                    }
                }
            }
        }
    }

    if let Some(err) = saw_access_denied {
        Err(err)
    } else {
        Ok(None)
    }
}

/// Queries standard Win32 `StorageDeviceTemperatureProperty` (52) / `StorageAdapterTemperatureProperty` (51)
/// via `IOCTL_STORAGE_QUERY_PROPERTY`. Works without Administrator privileges on Windows 10/11 drives.
#[cfg(windows)]
fn query_storage_temperature_property(handle: &SafeHandle) -> Option<f64> {
    use std::ffi::c_void;
    use windows::Win32::System::Ioctl::{
        PropertyStandardQuery, IOCTL_STORAGE_QUERY_PROPERTY, STORAGE_PROPERTY_ID,
        STORAGE_PROPERTY_QUERY,
    };
    use windows::Win32::System::IO::DeviceIoControl;

    // StorageDeviceTemperatureProperty = 52, StorageAdapterTemperatureProperty = 51
    for prop_id in [52i32, 51i32] {
        let query = STORAGE_PROPERTY_QUERY {
            PropertyId: STORAGE_PROPERTY_ID(prop_id),
            QueryType: PropertyStandardQuery,
            ..Default::default()
        };
        let mut out_buf = [0u8; 512];
        let mut bytes_returned: u32 = 0;
        let ok = unsafe {
            DeviceIoControl(
                handle.0,
                IOCTL_STORAGE_QUERY_PROPERTY,
                Some(&query as *const STORAGE_PROPERTY_QUERY as *const c_void),
                std::mem::size_of::<STORAGE_PROPERTY_QUERY>() as u32,
                Some(out_buf.as_mut_ptr() as *mut c_void),
                out_buf.len() as u32,
                Some(&mut bytes_returned),
                None,
            )
        };
        // STORAGE_TEMPERATURE_DATA_DESCRIPTOR: InfoCount (u16 @ 12..14), TemperatureInfo[0] starts @ 24,
        // where TemperatureInfo.Temperature is i16 @ offset +2 (byte 26..28).
        if ok.is_ok() && bytes_returned >= 28 {
            let info_count = u16::from_le_bytes([out_buf[12], out_buf[13]]);
            if info_count > 0 {
                let temp_c = i16::from_le_bytes([out_buf[26], out_buf[27]]) as f64;
                if (-40.0..=150.0).contains(&temp_c) && temp_c != 0.0 {
                    return Some(temp_c);
                }
            }
        }
    }

    None
}

#[cfg(windows)]
fn query_predict_failure(handle: &SafeHandle) -> Result<Option<bool>, windows::core::Error> {
    use std::ffi::c_void;
    use windows::Win32::System::Ioctl::{IOCTL_STORAGE_PREDICT_FAILURE, STORAGE_PREDICT_FAILURE};
    use windows::Win32::System::IO::DeviceIoControl;

    let mut out = STORAGE_PREDICT_FAILURE::default();
    let mut bytes_returned: u32 = 0;
    let res = unsafe {
        DeviceIoControl(
            handle.0,
            IOCTL_STORAGE_PREDICT_FAILURE,
            None,
            0,
            Some(&mut out as *mut STORAGE_PREDICT_FAILURE as *mut c_void),
            std::mem::size_of::<STORAGE_PREDICT_FAILURE>() as u32,
            Some(&mut bytes_returned),
            None,
        )
    };

    match res {
        Ok(()) => Ok(Some(out.PredictFailure != 0)),
        Err(err) => {
            if is_access_denied(&err) {
                Err(err)
            } else {
                Ok(None)
            }
        }
    }
}

#[cfg(windows)]
fn probe_drive_health(path: &str, is_nvme: bool, ts: i64) -> CachedDriveHealth {
    use windows::Win32::Foundation::GENERIC_READ;

    let mut inputs = DriveHealthInputs::default();

    // Open with access = 0 first: `IOCTL_STORAGE_QUERY_PROPERTY` (NVMe SMART/Health Log and
    // StorageDeviceTemperatureProperty) works WITHOUT Administrator privileges on Windows 10/11.
    let zero_handle = open_device_handle(path, 0).ok();
    let mut read_handle: Option<SafeHandle> = None;
    let mut ioctl_denied = false;

    let mut nvme_log: Option<NvmeHealthLog> = None;
    let mut temp_fallback_c: Option<f64> = None;

    if is_nvme {
        if let Some(ref handle) = zero_handle {
            match query_nvme_health_log(handle) {
                Ok(Some(log)) => {
                    nvme_log = Some(log);
                }
                Ok(None) => {}
                Err(_) => {
                    ioctl_denied = true;
                }
            }
        }

        // If access=0 failed or returned None, try GENERIC_READ as a fallback.
        if nvme_log.is_none() {
            match open_device_handle(path, GENERIC_READ.0) {
                Ok(h) => {
                    match query_nvme_health_log(&h) {
                        Ok(Some(log)) => {
                            nvme_log = Some(log);
                            ioctl_denied = false;
                        }
                        Ok(None) => {}
                        Err(_) => {
                            ioctl_denied = true;
                        }
                    }
                    read_handle = Some(h);
                }
                Err(err) if is_access_denied(&err) => {
                    ioctl_denied = true;
                }
                Err(_) => {}
            }
        }
    }

    if let Some(ref log) = nvme_log {
        inputs.nvme_critical_warning = Some(log.critical_warning);
        inputs.temperature_c = log.temperature_c;
        inputs.wear_pct = Some(log.wear_pct);
        inputs.error_count = Some(log.media_errors);
        ioctl_denied = false;
    }

    // Fallback temperature via StorageDeviceTemperatureProperty (no admin required) if NVMe log
    // didn't yield a temperature.
    if inputs.temperature_c.is_none() {
        if let Some(ref handle) = zero_handle {
            temp_fallback_c = query_storage_temperature_property(handle);
            inputs.temperature_c = temp_fallback_c;
        }
    }

    // For non-NVMe drives (or if NVMe log was unavailable), try IOCTL_STORAGE_PREDICT_FAILURE.
    if nvme_log.is_none() {
        if read_handle.is_none() {
            match open_device_handle(path, GENERIC_READ.0) {
                Ok(h) => read_handle = Some(h),
                Err(err) if is_access_denied(&err) => ioctl_denied = true,
                Err(_) => {}
            }
        }
        let target_handle = read_handle.as_ref().or(zero_handle.as_ref());
        if let Some(handle) = target_handle {
            match query_predict_failure(handle) {
                Ok(Some(pred)) => {
                    inputs.predict_failure = Some(pred);
                    ioctl_denied = false;
                }
                Ok(None) => {}
                Err(_) => {
                    ioctl_denied = true;
                }
            }
        }
    }

    inputs.permission_denied = ioctl_denied;
    let (health_status, health_reason) = classify_drive_health(&inputs);

    let fallback_avail = if ioctl_denied {
        Availability::PermissionRequired
    } else {
        Availability::Unavailable
    };
    let fallback_note = Some(if ioctl_denied {
        "Administrator privileges required to read SMART/NVMe reliability counters.".to_string()
    } else {
        "Counter not exposed by this drive or storage controller.".to_string()
    });

    let temperature_c = match nvme_log
        .as_ref()
        .and_then(|l| l.temperature_c)
        .or(temp_fallback_c)
    {
        Some(t) => MetricReading::available(t, "°C", ts, SOURCE_WIN32_STORAGE),
        None => MetricReading::unavailable(
            "°C",
            ts,
            SOURCE_WIN32_STORAGE,
            fallback_avail,
            fallback_note.clone(),
        ),
    };

    let wear_pct = match nvme_log.as_ref() {
        Some(l) => MetricReading::available(l.wear_pct, "%", ts, SOURCE_WIN32_STORAGE),
        None => MetricReading::unavailable(
            "%",
            ts,
            SOURCE_WIN32_STORAGE,
            fallback_avail,
            fallback_note.clone(),
        ),
    };

    let power_on_hours = match nvme_log.as_ref() {
        Some(l) => MetricReading::available(l.power_on_hours as f64, "h", ts, SOURCE_WIN32_STORAGE),
        None => MetricReading::unavailable(
            "h",
            ts,
            SOURCE_WIN32_STORAGE,
            fallback_avail,
            fallback_note.clone(),
        ),
    };

    let error_count = match nvme_log.as_ref() {
        Some(l) => {
            MetricReading::available(l.media_errors as f64, "errors", ts, SOURCE_WIN32_STORAGE)
        }
        None => MetricReading::unavailable(
            "errors",
            ts,
            SOURCE_WIN32_STORAGE,
            fallback_avail,
            fallback_note,
        ),
    };

    let nvme_warning = nvme_log.as_ref().map(|l| l.critical_warning != 0);

    let availability = if health_status != HealthStatus::Unknown {
        Availability::Available
    } else if ioctl_denied {
        Availability::PermissionRequired
    } else {
        Availability::Available
    };

    CachedDriveHealth {
        temperature_c,
        wear_pct,
        power_on_hours,
        error_count,
        nvme_warning,
        health_status,
        health_reason,
        availability,
    }
}

#[cfg(windows)]
fn collect_platform_drives(
    cached_health: &mut HashMap<String, CachedDriveHealth>,
    volumes: &[StorageVolumeSnapshot],
    drive_io_accum: &HashMap<String, (u64, u64)>,
    elapsed_secs: f64,
    include_health: bool,
    ts: i64,
) -> Vec<StorageDriveSnapshot> {
    let mut drives = Vec::new();

    for index in 0..MAX_PHYSICAL_DRIVES {
        let dev_path = format!(r"\\.\PhysicalDrive{index}");
        // Desired access `0` allows metadata queries without requiring Administrator rights.
        let Ok(meta_handle) = open_device_handle(&dev_path, 0) else {
            continue;
        };

        let Some(desc) = query_device_descriptor(&meta_handle, index) else {
            continue;
        };

        let id = format!("physical-drive-{index}");
        let media_type = query_media_type(&meta_handle, desc.is_nvme);

        // Sum volume sizes mapped to this drive as a safe fallback if capacity IOCTL is denied.
        let volume_sum: u64 = volumes
            .iter()
            .filter(|v| v.drive_id.as_deref() == Some(id.as_str()))
            .map(|v| v.total_bytes)
            .sum();

        let capacity_bytes = query_drive_capacity(&dev_path).or_else(|| {
            if volume_sum > 0 {
                Some(volume_sum)
            } else {
                None
            }
        });

        if include_health || !cached_health.contains_key(&id) {
            let probe = probe_drive_health(&dev_path, desc.is_nvme, ts);
            cached_health.insert(id.clone(), probe);
        }

        let health = cached_health.get(&id).cloned().unwrap_or_else(|| {
            let note = Some("Reliability counters have not been queried yet.".to_string());
            CachedDriveHealth {
                temperature_c: MetricReading::unavailable(
                    "°C",
                    ts,
                    SOURCE_WIN32_STORAGE,
                    Availability::Unavailable,
                    note.clone(),
                ),
                wear_pct: MetricReading::unavailable(
                    "%",
                    ts,
                    SOURCE_WIN32_STORAGE,
                    Availability::Unavailable,
                    note.clone(),
                ),
                power_on_hours: MetricReading::unavailable(
                    "h",
                    ts,
                    SOURCE_WIN32_STORAGE,
                    Availability::Unavailable,
                    note.clone(),
                ),
                error_count: MetricReading::unavailable(
                    "errors",
                    ts,
                    SOURCE_WIN32_STORAGE,
                    Availability::Unavailable,
                    note,
                ),
                nvme_warning: None,
                health_status: HealthStatus::Unknown,
                health_reason: "Reliability counters not yet queried.".to_string(),
                availability: Availability::Available,
            }
        });

        let io = drive_io_accum.get(&id);
        let read_bytes_per_sec =
            build_throughput_reading(io.map(|x| x.0), elapsed_secs, ts, SOURCE_SYSINFO);
        let write_bytes_per_sec =
            build_throughput_reading(io.map(|x| x.1), elapsed_secs, ts, SOURCE_SYSINFO);

        drives.push(StorageDriveSnapshot {
            id,
            model: desc.model,
            interface_type: desc.interface_type,
            media_type,
            capacity_bytes,
            read_bytes_per_sec,
            write_bytes_per_sec,
            temperature_c: health.temperature_c,
            wear_pct: health.wear_pct,
            power_on_hours: health.power_on_hours,
            error_count: health.error_count,
            nvme_warning: health.nvme_warning,
            health_status: health.health_status,
            health_reason: health.health_reason,
            serial_number: desc.serial_number,
            source: SOURCE_COMBINED.to_string(),
            availability: health.availability,
        });
    }

    drives
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drive_health_is_unknown_when_no_reliability_data_exists() {
        let (status, reason) = classify_drive_health(&DriveHealthInputs::default());
        assert_eq!(status, HealthStatus::Unknown);
        assert!(reason.contains("No SMART or NVMe"));

        let (perm_status, perm_reason) = classify_drive_health(&DriveHealthInputs {
            permission_denied: true,
            ..Default::default()
        });
        assert_eq!(perm_status, HealthStatus::Unknown);
        assert!(perm_reason.contains("Administrator"));
    }

    #[test]
    fn drive_health_classifies_all_four_states_accurately() {
        // 1. Normal
        let (normal, _) = classify_drive_health(&DriveHealthInputs {
            nvme_critical_warning: Some(0),
            temperature_c: Some(42.0),
            wear_pct: Some(12.0),
            error_count: Some(0),
            ..Default::default()
        });
        assert_eq!(normal, HealthStatus::Normal);

        // 2. Attention (elevated wear or temperature or media error)
        let (attention_wear, _) = classify_drive_health(&DriveHealthInputs {
            nvme_critical_warning: Some(0),
            wear_pct: Some(85.0),
            ..Default::default()
        });
        assert_eq!(attention_wear, HealthStatus::Attention);

        let (attention_err, _) = classify_drive_health(&DriveHealthInputs {
            nvme_critical_warning: Some(0),
            error_count: Some(3),
            ..Default::default()
        });
        assert_eq!(attention_err, HealthStatus::Attention);

        // 3. Warning (NVMe critical warning or predictive SMART failure or >=95% wear)
        let (warn_nvme, _) = classify_drive_health(&DriveHealthInputs {
            nvme_critical_warning: Some(0x04),
            ..Default::default()
        });
        assert_eq!(warn_nvme, HealthStatus::Warning);

        let (warn_smart, _) = classify_drive_health(&DriveHealthInputs {
            predict_failure: Some(true),
            ..Default::default()
        });
        assert_eq!(warn_smart, HealthStatus::Warning);

        let (warn_wear, _) = classify_drive_health(&DriveHealthInputs {
            wear_pct: Some(98.0),
            ..Default::default()
        });
        assert_eq!(warn_wear, HealthStatus::Warning);
    }

    #[test]
    fn nvme_health_log_parser_extracts_spec_offsets_accurately() {
        let mut log = [0u8; 512];
        log[0] = 0x02; // Critical warning bit 1 (temperature threshold)
                       // Composite temperature = 318 K (~44.85 °C -> 44.9 °C)
        let temp_k: u16 = 318;
        log[1..3].copy_from_slice(&temp_k.to_le_bytes());
        log[5] = 17; // Percentage Used = 17%
        let poh: u64 = 1234;
        log[128..136].copy_from_slice(&poh.to_le_bytes());
        let errors: u64 = 2;
        log[160..168].copy_from_slice(&errors.to_le_bytes());

        let parsed = parse_nvme_health_log(&log).expect("512-byte NVMe log must parse");
        assert_eq!(parsed.critical_warning, 0x02);
        assert_eq!(parsed.temperature_c, Some(44.9));
        assert_eq!(parsed.wear_pct, 17.0);
        assert_eq!(parsed.power_on_hours, 1234);
        assert_eq!(parsed.media_errors, 2);

        // Short buffer returns None cleanly
        assert_eq!(parse_nvme_health_log(&[0u8; 32]), None);
    }

    #[test]
    fn throughput_never_substitutes_zero_when_unmapped() {
        let unmapped = build_throughput_reading(None, 2.0, 1_700_000_000_000, SOURCE_SYSINFO);
        assert_eq!(unmapped.value, None);
        assert_eq!(unmapped.availability, Availability::Unavailable);
    }
}
