//! Multi-GPU telemetry provider using Windows DXGI + optional NVIDIA NVML.
//!
//! Enumerates all hardware graphics adapters (integrated + discrete) via DXGI
//! (`CreateDXGIFactory1` -> `EnumAdapters1` -> `DXGI_ADAPTER_DESC1`) and dynamically
//! initializes NVIDIA NVML (`nvml_wrapper::Nvml::init()`), safely tolerating a
//! missing `nvml.dll` on AMD/Intel-only machines.
//!
//! Unsupported vendor telemetry (e.g., AMD/Intel temp, power, utilization without
//! ADL/IGCL in v1) is explicitly marked `Availability::Unsupported` or `Unavailable`
//! and NEVER substituted with `0.0`.

use crate::models::{Availability, CollectorCapability, ComponentType, GpuSnapshot, MetricReading};
use crate::providers::now_ms;

const SOURCE_DXGI: &str = "Win32 DXGI";
#[cfg(windows)]
const SOURCE_DXGI_NVML: &str = "Win32 DXGI + NVIDIA NVML";
#[cfg(not(windows))]
const SOURCE_UNSUPPORTED: &str = "Platform GPU Stub";

/// PCI Vendor IDs for major GPU manufacturers.
pub const VENDOR_ID_NVIDIA: u32 = 0x10DE;
pub const VENDOR_ID_AMD: u32 = 0x1002;
pub const VENDOR_ID_AMD_ALT: u32 = 0x1022;
pub const VENDOR_ID_INTEL: u32 = 0x8086;
pub const VENDOR_ID_MICROSOFT: u32 = 0x1414;

/// Collects multi-GPU adapter inventory and dynamic telemetry (NVML when available).
pub struct GpuProvider {
    #[cfg(windows)]
    nvml: Option<nvml_wrapper::Nvml>,
    #[cfg(windows)]
    nvml_init_error: Option<String>,
    capability: CollectorCapability,
}

impl GpuProvider {
    pub fn new() -> Self {
        #[cfg(windows)]
        let (nvml, nvml_init_error) = init_nvml_safely();

        #[cfg(windows)]
        let source = if nvml.is_some() {
            SOURCE_DXGI_NVML.to_string()
        } else {
            SOURCE_DXGI.to_string()
        };

        #[cfg(not(windows))]
        let source = SOURCE_UNSUPPORTED.to_string();

        #[cfg(windows)]
        let notes = if nvml.is_some() {
            Some(
                "All adapters enumerated via DXGI; NVIDIA live utilization, VRAM, temperature, power, and clock enriched via NVML."
                    .to_string(),
            )
        } else {
            Some(
                "All adapters enumerated via DXGI. NVML library was not loaded (normal on systems without NVIDIA drivers); vendor-specific live telemetry is marked Unsupported/Unavailable."
                    .to_string(),
            )
        };

        #[cfg(not(windows))]
        let notes = Some("DXGI/NVML GPU telemetry is supported on Windows targets.".to_string());

        let capability = CollectorCapability {
            collector_id: "gpu".to_string(),
            name: "GPU Adapters & Telemetry".to_string(),
            component: ComponentType::Gpu,
            supported: cfg!(windows),
            availability: if cfg!(windows) {
                Availability::Available
            } else {
                Availability::Unsupported
            },
            poll_interval_secs: 5,
            source,
            requires_elevation: false,
            last_success_ms: None,
            last_error: None,
            notes,
        };

        Self {
            #[cfg(windows)]
            nvml,
            #[cfg(windows)]
            nvml_init_error,
            capability,
        }
    }

    pub fn capability(&self) -> CollectorCapability {
        self.capability.clone()
    }

    pub fn collect(&mut self) -> Vec<GpuSnapshot> {
        let ts = now_ms();

        #[cfg(windows)]
        {
            match collect_windows_gpus(self.nvml.as_ref(), self.nvml_init_error.as_deref(), ts) {
                Ok(gpus) => {
                    self.capability.supported = !gpus.is_empty();
                    self.capability.availability = if gpus.is_empty() {
                        Availability::Unavailable
                    } else {
                        Availability::Available
                    };
                    if !gpus.is_empty() {
                        self.capability.last_success_ms = Some(ts);
                        self.capability.last_error = None;
                    }
                    gpus
                }
                Err(err) => {
                    tracing::warn!("DXGI GPU enumeration failed: {err}");
                    self.capability.availability = Availability::Error;
                    self.capability.last_error = Some(err);
                    Vec::new()
                }
            }
        }

        #[cfg(not(windows))]
        {
            let _ = ts;
            self.capability.supported = false;
            self.capability.availability = Availability::Unsupported;
            Vec::new()
        }
    }
}

impl Default for GpuProvider {
    fn default() -> Self {
        Self::new()
    }
}

/// Maps a PCI Vendor ID into a human-readable GPU vendor name.
pub fn vendor_name_from_pci_id(vendor_id: u32) -> String {
    match vendor_id {
        VENDOR_ID_NVIDIA => "NVIDIA".to_string(),
        VENDOR_ID_AMD | VENDOR_ID_AMD_ALT => "AMD".to_string(),
        VENDOR_ID_INTEL => "Intel".to_string(),
        VENDOR_ID_MICROSOFT => "Microsoft".to_string(),
        other => format!("Unknown (0x{other:04X})"),
    }
}

/// Classifies whether a GPU adapter is integrated (iGPU) vs discrete (dGPU) using
/// vendor ID, adapter name, and dedicated VRAM size.
pub fn classify_is_integrated(vendor_id: u32, name: &str, dedicated_vram_mb: f64) -> bool {
    let lower = name.to_ascii_lowercase();

    // Explicit discrete branding takes precedence
    if lower.contains("arc ")
        || lower.contains("rtx ")
        || lower.contains("gtx ")
        || lower.contains("rx ")
    {
        return false;
    }

    // Explicit integrated branding
    if lower.contains("uhd graphics")
        || lower.contains("hd graphics")
        || lower.contains("iris")
        || lower.contains("integrated")
        || lower.contains("radeon(tm) graphics")
        || lower.contains("radeon graphics")
        || lower.contains("vega 8")
        || lower.contains("vega 7")
        || lower.contains("vega 6")
        || lower.contains("vega 3")
        || lower.contains("780m")
        || lower.contains("680m")
        || lower.contains("890m")
    {
        return true;
    }

    match vendor_id {
        VENDOR_ID_INTEL => dedicated_vram_mb <= 1024.0,
        VENDOR_ID_AMD | VENDOR_ID_AMD_ALT => dedicated_vram_mb <= 1024.0,
        VENDOR_ID_NVIDIA => false,
        _ => dedicated_vram_mb <= 512.0,
    }
}

/// Converts a byte count to a megabyte `MetricReading`, returning `Unavailable` when zero
/// so unavailable VRAM is never misrepresented as `0 MB`.
pub fn bytes_to_mb_reading(
    bytes: u64,
    timestamp_ms: i64,
    source: &str,
    zero_note: &str,
) -> MetricReading {
    if bytes == 0 {
        MetricReading::unavailable(
            "MB",
            timestamp_ms,
            source,
            Availability::Unavailable,
            Some(zero_note.to_string()),
        )
    } else {
        let mb = (bytes as f64) / (1024.0 * 1024.0);
        MetricReading::available((mb * 10.0).round() / 10.0, "MB", timestamp_ms, source)
    }
}

/// Builds an honest DXGI-only `GpuSnapshot` where dynamic vendor telemetry is explicitly
/// marked `Unsupported` (or `Unavailable` when NVML was not loaded for an NVIDIA card).
pub fn build_dxgi_only_gpu_snapshot(
    id: String,
    name: String,
    vendor_id: u32,
    dedicated_vram_bytes: u64,
    shared_memory_bytes: u64,
    timestamp_ms: i64,
    telemetry_availability: Availability,
    telemetry_note: &str,
) -> GpuSnapshot {
    let vendor = vendor_name_from_pci_id(vendor_id);
    let dedicated_mb = (dedicated_vram_bytes as f64) / (1024.0 * 1024.0);
    let is_integrated = classify_is_integrated(vendor_id, &name, dedicated_mb);
    let note = Some(telemetry_note.to_string());

    let vram_total_mb = bytes_to_mb_reading(
        dedicated_vram_bytes,
        timestamp_ms,
        SOURCE_DXGI,
        "Adapter has no dedicated VRAM (uses shared system memory).",
    );
    let shared_memory_mb = bytes_to_mb_reading(
        shared_memory_bytes,
        timestamp_ms,
        SOURCE_DXGI,
        "Shared system memory limit not exposed by DXGI.",
    );

    GpuSnapshot {
        id,
        name,
        vendor,
        is_integrated,
        utilization_pct: MetricReading::unavailable(
            "%",
            timestamp_ms,
            SOURCE_DXGI,
            telemetry_availability,
            note.clone(),
        ),
        vram_used_mb: MetricReading::unavailable(
            "MB",
            timestamp_ms,
            SOURCE_DXGI,
            telemetry_availability,
            note.clone(),
        ),
        vram_total_mb,
        shared_memory_mb,
        temperature_c: MetricReading::unavailable(
            "°C",
            timestamp_ms,
            SOURCE_DXGI,
            telemetry_availability,
            note.clone(),
        ),
        power_w: MetricReading::unavailable(
            "W",
            timestamp_ms,
            SOURCE_DXGI,
            telemetry_availability,
            note.clone(),
        ),
        clock_mhz: MetricReading::unavailable(
            "MHz",
            timestamp_ms,
            SOURCE_DXGI,
            telemetry_availability,
            note,
        ),
        source: SOURCE_DXGI.to_string(),
        availability: Availability::Available,
    }
}

#[cfg(windows)]
fn init_nvml_safely() -> (Option<nvml_wrapper::Nvml>, Option<String>) {
    match std::panic::catch_unwind(nvml_wrapper::Nvml::init) {
        Ok(Ok(nvml)) => (Some(nvml), None),
        Ok(Err(err)) => {
            tracing::info!("NVML unavailable (non-fatal): {err}");
            (None, Some(err.to_string()))
        }
        Err(_) => {
            let msg =
                "NVML initialization panicked unexpectedly; isolated and disabled.".to_string();
            tracing::warn!("{msg}");
            (None, Some(msg))
        }
    }
}

#[cfg(windows)]
fn nvml_error_to_availability(err: &nvml_wrapper::error::NvmlError) -> Availability {
    use nvml_wrapper::error::NvmlError;
    match err {
        NvmlError::NotSupported => Availability::Unsupported,
        NvmlError::NoPermission => Availability::PermissionRequired,
        _ => Availability::Error,
    }
}

#[cfg(windows)]
fn collect_windows_gpus(
    nvml: Option<&nvml_wrapper::Nvml>,
    nvml_init_error: Option<&str>,
    ts: i64,
) -> Result<Vec<GpuSnapshot>, String> {
    use windows::Win32::Graphics::Dxgi::{
        CreateDXGIFactory1, IDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE,
    };

    // SAFETY: Standard COM factory creation via DXGI 1.1.
    let factory: IDXGIFactory1 =
        unsafe { CreateDXGIFactory1() }.map_err(|e| format!("CreateDXGIFactory1 failed: {e}"))?;

    let mut gpus = Vec::new();
    let mut adapter_index: u32 = 0;
    let mut nvidia_seen_index: u32 = 0;

    loop {
        // SAFETY: `EnumAdapters1` returns `Err(DXGI_ERROR_NOT_FOUND)` when no more adapters exist.
        let adapter = match unsafe { factory.EnumAdapters1(adapter_index) } {
            Ok(a) => a,
            Err(_) => break,
        };
        adapter_index += 1;

        // SAFETY: `GetDesc1` returns `DXGI_ADAPTER_DESC1` directly in `windows` 0.58.
        let Ok(desc) = (unsafe { adapter.GetDesc1() }) else {
            continue;
        };

        // Skip Microsoft Basic Render Driver / software-only adapters.
        let is_software = (desc.Flags & (DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32)) != 0;
        if is_software {
            continue;
        }

        let name_len = desc
            .Description
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(desc.Description.len());
        let name = String::from_utf16_lossy(&desc.Description[..name_len])
            .trim()
            .to_string();
        let display_name = if name.is_empty() {
            format!("GPU Adapter {}", gpus.len() + 1)
        } else {
            name
        };

        let id = format!(
            "gpu-{}-{:04x}-{:04x}",
            gpus.len(),
            desc.VendorId,
            desc.DeviceId
        );
        let dedicated_bytes = desc.DedicatedVideoMemory as u64;
        let shared_bytes = desc.SharedSystemMemory as u64;

        if desc.VendorId == VENDOR_ID_NVIDIA {
            let nv_idx = nvidia_seen_index;
            nvidia_seen_index += 1;

            if let Some(nvml_handle) = nvml {
                let enriched = build_nvidia_enriched_snapshot(
                    id,
                    display_name,
                    desc.VendorId,
                    dedicated_bytes,
                    shared_bytes,
                    nvml_handle,
                    nv_idx,
                    ts,
                );
                gpus.push(enriched);
            } else {
                let note = match nvml_init_error {
                    Some(reason) => format!(
                        "NVIDIA NVML could not be loaded ({reason}); displaying DXGI adapter metadata only."
                    ),
                    None => {
                        "NVIDIA NVML library (nvml.dll) not found; displaying DXGI adapter metadata only."
                            .to_string()
                    }
                };
                gpus.push(build_dxgi_only_gpu_snapshot(
                    id,
                    display_name,
                    desc.VendorId,
                    dedicated_bytes,
                    shared_bytes,
                    ts,
                    Availability::Unavailable,
                    &note,
                ));
            }
        } else {
            let vendor = vendor_name_from_pci_id(desc.VendorId);
            let note = format!(
                "{vendor} live GPU telemetry (utilization, temperature, power, clocks) is unsupported without a vendor telemetry provider in v1; displaying DXGI adapter metadata."
            );
            gpus.push(build_dxgi_only_gpu_snapshot(
                id,
                display_name,
                desc.VendorId,
                dedicated_bytes,
                shared_bytes,
                ts,
                Availability::Unsupported,
                &note,
            ));
        }
    }

    Ok(gpus)
}

#[cfg(windows)]
#[allow(clippy::too_many_arguments)]
fn build_nvidia_enriched_snapshot(
    id: String,
    name: String,
    vendor_id: u32,
    dedicated_vram_bytes: u64,
    shared_memory_bytes: u64,
    nvml: &nvml_wrapper::Nvml,
    nvidia_adapter_index: u32,
    ts: i64,
) -> GpuSnapshot {
    use nvml_wrapper::enum_wrappers::device::{Clock, TemperatureSensor};

    // Match NVML device by name first (handles multi-NVIDIA setups reliably), then fallback to index.
    let device = find_matching_nvml_device(nvml, &name, nvidia_adapter_index);

    let Some(dev) = device else {
        return build_dxgi_only_gpu_snapshot(
            id,
            name,
            vendor_id,
            dedicated_vram_bytes,
            shared_memory_bytes,
            ts,
            Availability::Unavailable,
            "Adapter was not matched to an active NVML device handle; showing DXGI metadata.",
        );
    };

    let utilization_pct = match dev.utilization_rates() {
        Ok(u) => MetricReading::available(u.gpu as f64, "%", ts, "NVIDIA NVML"),
        Err(e) => MetricReading::unavailable(
            "%",
            ts,
            "NVIDIA NVML",
            nvml_error_to_availability(&e),
            Some(format!("NVML utilization_rates failed: {e}")),
        ),
    };

    let (vram_used_mb, vram_total_mb) = match dev.memory_info() {
        Ok(mem) => (
            MetricReading::available(
                ((mem.used as f64 / (1024.0 * 1024.0)) * 10.0).round() / 10.0,
                "MB",
                ts,
                "NVIDIA NVML",
            ),
            bytes_to_mb_reading(
                mem.total,
                ts,
                "NVIDIA NVML",
                "NVML reported zero total VRAM.",
            ),
        ),
        Err(e) => (
            MetricReading::unavailable(
                "MB",
                ts,
                "NVIDIA NVML",
                nvml_error_to_availability(&e),
                Some(format!("NVML memory_info failed: {e}")),
            ),
            bytes_to_mb_reading(
                dedicated_vram_bytes,
                ts,
                SOURCE_DXGI,
                "Dedicated VRAM not reported.",
            ),
        ),
    };

    let shared_memory_mb = bytes_to_mb_reading(
        shared_memory_bytes,
        ts,
        SOURCE_DXGI,
        "Shared system memory limit not exposed by DXGI.",
    );

    let temperature_c = match dev.temperature(TemperatureSensor::Gpu) {
        Ok(temp) => MetricReading::available(temp as f64, "°C", ts, "NVIDIA NVML"),
        Err(e) => MetricReading::unavailable(
            "°C",
            ts,
            "NVIDIA NVML",
            nvml_error_to_availability(&e),
            Some(format!("NVML temperature failed: {e}")),
        ),
    };

    let power_w = match dev.power_usage() {
        Ok(mw) => {
            let watts = ((mw as f64 / 1000.0) * 10.0).round() / 10.0;
            MetricReading::available(watts, "W", ts, "NVIDIA NVML")
        }
        Err(e) => MetricReading::unavailable(
            "W",
            ts,
            "NVIDIA NVML",
            nvml_error_to_availability(&e),
            Some(format!("NVML power_usage failed: {e}")),
        ),
    };

    let clock_mhz = match dev.clock_info(Clock::Graphics) {
        Ok(mhz) if mhz > 0 => MetricReading::available(mhz as f64, "MHz", ts, "NVIDIA NVML"),
        Ok(_) => MetricReading::unavailable(
            "MHz",
            ts,
            "NVIDIA NVML",
            Availability::Unavailable,
            Some("GPU graphics clock reported as 0 MHz (likely suspended/idle).".to_string()),
        ),
        Err(e) => MetricReading::unavailable(
            "MHz",
            ts,
            "NVIDIA NVML",
            nvml_error_to_availability(&e),
            Some(format!("NVML clock_info failed: {e}")),
        ),
    };

    let dedicated_mb = (dedicated_vram_bytes as f64) / (1024.0 * 1024.0);
    let is_integrated = classify_is_integrated(vendor_id, &name, dedicated_mb);

    GpuSnapshot {
        id,
        name,
        vendor: vendor_name_from_pci_id(vendor_id),
        is_integrated,
        utilization_pct,
        vram_used_mb,
        vram_total_mb,
        shared_memory_mb,
        temperature_c,
        power_w,
        clock_mhz,
        source: SOURCE_DXGI_NVML.to_string(),
        availability: Availability::Available,
    }
}

#[cfg(windows)]
fn find_matching_nvml_device<'a>(
    nvml: &'a nvml_wrapper::Nvml,
    dxgi_name: &str,
    fallback_index: u32,
) -> Option<nvml_wrapper::Device<'a>> {
    let count = nvml.device_count().ok()?;
    let target_norm = dxgi_name.to_ascii_lowercase();

    for idx in 0..count {
        if let Ok(dev) = nvml.device_by_index(idx) {
            if let Ok(nv_name) = dev.name() {
                let nv_norm = nv_name.to_ascii_lowercase();
                if nv_norm == target_norm
                    || target_norm.contains(&nv_norm)
                    || nv_norm.contains(&target_norm)
                {
                    return Some(dev);
                }
            }
        }
    }

    if fallback_index < count {
        nvml.device_by_index(fallback_index).ok()
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vendor_pci_id_mapping_is_accurate() {
        assert_eq!(vendor_name_from_pci_id(VENDOR_ID_NVIDIA), "NVIDIA");
        assert_eq!(vendor_name_from_pci_id(VENDOR_ID_AMD), "AMD");
        assert_eq!(vendor_name_from_pci_id(VENDOR_ID_INTEL), "Intel");
        assert_eq!(vendor_name_from_pci_id(0x9999), "Unknown (0x9999)");
    }

    #[test]
    fn integrated_vs_discrete_classification() {
        assert!(classify_is_integrated(
            VENDOR_ID_INTEL,
            "Intel(R) Iris(R) Xe Graphics",
            128.0
        ));
        assert!(!classify_is_integrated(
            VENDOR_ID_INTEL,
            "Intel(R) Arc(TM) A770 Graphics",
            16_384.0
        ));
        assert!(classify_is_integrated(
            VENDOR_ID_AMD,
            "AMD Radeon(TM) Graphics",
            512.0
        ));
        assert!(!classify_is_integrated(
            VENDOR_ID_AMD,
            "AMD Radeon RX 7800 XT",
            16_384.0
        ));
        assert!(!classify_is_integrated(
            VENDOR_ID_NVIDIA,
            "NVIDIA GeForce RTX 4070 Laptop GPU",
            8192.0
        ));
    }

    #[test]
    fn dxgi_only_gpu_never_substitutes_zero_for_unsupported_telemetry() {
        let gpu = build_dxgi_only_gpu_snapshot(
            "gpu-0-8086-46a6".to_string(),
            "Intel(R) Iris(R) Xe Graphics".to_string(),
            VENDOR_ID_INTEL,
            128 * 1024 * 1024,
            8 * 1024 * 1024 * 1024,
            1_700_000_000_000,
            Availability::Unsupported,
            "Intel telemetry not configured in v1",
        );

        assert!(gpu.is_integrated);
        assert_eq!(gpu.vram_total_mb.value, Some(128.0));
        assert_eq!(gpu.shared_memory_mb.value, Some(8192.0));
        assert_eq!(gpu.utilization_pct.value, None);
        assert_eq!(gpu.utilization_pct.availability, Availability::Unsupported);
        assert_eq!(gpu.temperature_c.value, None);
        assert_eq!(gpu.power_w.value, None);
        assert_eq!(gpu.clock_mhz.value, None);
    }
}
