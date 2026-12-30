/**
 * Typed Tauri 2 IPC client for HardwareScope.
 *
 * When running inside the Tauri desktop shell (`'__TAURI_INTERNALS__' in window`),
 * every function invokes the corresponding Rust `#[tauri::command]` or subscribes
 * to native Tauri events.
 *
 * When running in a standalone browser (e.g., `npm run dev` or UI tests without Tauri),
 * a deterministic Preview Mode fallback is used with every reading explicitly labeled
 * `source: "Preview Mode (Browser)"`.
 */

import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import {
  EVENT_SNAPSHOT,
  EVENT_TIMELINE,
  type AppSettings,
  type Availability,
  type CollectorCapability,
  type ComponentType,
  type ExplainReport,
  type ExportFormat,
  type ExportPreview,
  type ExportRedactionOptions,
  type ExportSaveResult,
  type HardwareSnapshot,
  type HistoryPoint,
  type HistoryQuery,
  type HistoryResolution,
  type HistorySeries,
  type InventoryReport,
  type MetricReading,
  type SessionCompareRequest,
  type SessionComparison,
  type SessionSummary,
  type TimelineEvent,
  type WidgetSettings,
} from "../types/hardware";

/**
 * Exact Tauri command names shared between Rust (`src-tauri/src/lib.rs`)
 * and TypeScript (`src/lib/tauri.ts`).
 */
export const TAURI_COMMANDS = {
  getLiveSnapshot: "get_live_snapshot",
  getCapabilities: "get_capabilities",
  getMetricHistory: "get_metric_history",
  getTimelineEvents: "get_timeline_events",
  getExplainReport: "get_explain_report",
  getInventoryAndDiffs: "get_inventory_and_diffs",
  compareSessions: "compare_sessions",
  getSettings: "get_settings",
  updateSettings: "update_settings",
  generateExportPreview: "generate_export_preview",
  saveExportFile: "save_export_file",
  toggleWidgetWindow: "toggle_widget_window",
  setWidgetOptions: "set_widget_options",
  setWindowVisibility: "set_window_visibility",
  refreshNow: "refresh_now",
} as const;

/**
 * Exact Tauri event names emitted from the Rust monitoring backend.
 */
export const TAURI_EVENTS = {
  snapshot: EVENT_SNAPSHOT,
  timelineEvent: EVENT_TIMELINE,
} as const;

export const PREVIEW_SOURCE = "Preview Mode (Browser)";
const SETTINGS_STORAGE_KEY = "hardwarescope.preview.settings.v1";

/** Returns true when executing inside a Tauri 2 WebView runtime. */
export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

/** Default application settings matching `AppSettings::default()` in Rust. */
export function createDefaultSettings(): AppSettings {
  return {
    active_profile: "Everyday",
    theme: "Dark",
    start_with_windows: false,
    minimize_to_tray: true,
    widget: {
      enabled: false,
      always_on_top: true,
      opacity: 0.92,
      locked: false,
      metrics: ["cpu_usage", "ram_usage", "gpu_usage", "battery_charge"],
      x: null,
      y: null,
    },
    retention: {
      raw_hours: 24,
      minute_days: 7,
      hourly_days: 90,
    },
    polling: {
      cpu_ram_secs: 2,
      gpu_secs: 5,
      battery_secs: 15,
      storage_health_mins: 15,
      reduce_when_hidden: true,
    },
    alerts: {
      cpu_high_pct: 90,
      cpu_high_duration_secs: 60,
      ram_high_pct: 88,
      ram_high_duration_secs: 60,
      gpu_temp_high_c: 85,
      drive_temp_high_c: 60,
      battery_drain_high_w: 25,
      cooldown_secs: 300,
    },
  };
}

/** Default privacy-first export redaction options (serial numbers & hostname excluded). */
export function createDefaultRedactionOptions(): ExportRedactionOptions {
  return {
    exclude_serial_numbers: true,
    exclude_hostname: true,
    exclude_volume_paths: false,
    exclude_process_names: false,
  };
}

// ---------------------------------------------------------------------------
// Preview Mode (Browser) local state & deterministic realistic sample data
// ---------------------------------------------------------------------------

let previewTick = 0;
let previewSettings: AppSettings = loadPreviewSettings();
let previewWidgetVisible = false;
const previewSnapshotListeners = new Set<(snapshot: HardwareSnapshot) => void>();
const previewEventListeners = new Set<(event: TimelineEvent) => void>();

function loadPreviewSettings(): AppSettings {
  if (typeof window === "undefined") {
    return createDefaultSettings();
  }
  try {
    const raw = window.localStorage.getItem(SETTINGS_STORAGE_KEY);
    if (!raw) return createDefaultSettings();
    const parsed = JSON.parse(raw) as Partial<AppSettings>;
    const defaults = createDefaultSettings();
    return {
      ...defaults,
      ...parsed,
      widget: { ...defaults.widget, ...(parsed.widget ?? {}) },
      retention: { ...defaults.retention, ...(parsed.retention ?? {}) },
      polling: { ...defaults.polling, ...(parsed.polling ?? {}) },
      alerts: { ...defaults.alerts, ...(parsed.alerts ?? {}) },
    };
  } catch {
    return createDefaultSettings();
  }
}

function savePreviewSettings(next: AppSettings): void {
  previewSettings = next;
  if (typeof window === "undefined") return;
  try {
    window.localStorage.setItem(SETTINGS_STORAGE_KEY, JSON.stringify(next));
  } catch {
    // Ignore storage quota or private-browsing errors in preview mode.
  }
}

function reading(
  value: number,
  unit: string,
  timestampMs: number,
  note: string | null = null,
): MetricReading {
  return {
    value: Math.round(value * 10) / 10,
    unit,
    timestamp_ms: timestampMs,
    source: PREVIEW_SOURCE,
    availability: "Available",
    note,
  };
}

function missingReading(
  unit: string,
  timestampMs: number,
  availability: Exclude<Availability, "Available">,
  note: string,
): MetricReading {
  return {
    value: null,
    unit,
    timestamp_ms: timestampMs,
    source: PREVIEW_SOURCE,
    availability,
    note,
  };
}

function buildPreviewCapabilities(now: number): CollectorCapability[] {
  return [
    {
      collector_id: "cpu_sysinfo",
      name: "CPU & Processes",
      component: "Cpu",
      supported: true,
      availability: "Available",
      poll_interval_secs: previewSettings.polling.cpu_ram_secs,
      source: PREVIEW_SOURCE,
      requires_elevation: false,
      last_success_ms: now,
      last_error: null,
      notes: "Simulated in browser preview mode.",
    },
    {
      collector_id: "ram_sysinfo",
      name: "Memory & Commit Charge",
      component: "Ram",
      supported: true,
      availability: "Available",
      poll_interval_secs: previewSettings.polling.cpu_ram_secs,
      source: PREVIEW_SOURCE,
      requires_elevation: false,
      last_success_ms: now,
      last_error: null,
      notes: null,
    },
    {
      collector_id: "gpu_nvml_dxgi",
      name: "Multi-GPU (DXGI + NVIDIA NVML)",
      component: "Gpu",
      supported: true,
      availability: "Available",
      poll_interval_secs: previewSettings.polling.gpu_secs,
      source: PREVIEW_SOURCE,
      requires_elevation: false,
      last_success_ms: now,
      last_error: null,
      notes: "Integrated GPU thermal sensor unavailable without vendor driver.",
    },
    {
      collector_id: "storage_io_smart",
      name: "Storage Throughput & SMART/NVMe Health",
      component: "Storage",
      supported: true,
      availability: "Available",
      poll_interval_secs: previewSettings.polling.storage_health_mins * 60,
      source: PREVIEW_SOURCE,
      requires_elevation: false,
      last_success_ms: now,
      last_error: null,
      notes: "SATA wear counter may require vendor SMART attribute support.",
    },
    {
      collector_id: "battery_win32",
      name: "Battery & Power Status",
      component: "Battery",
      supported: true,
      availability: "Available",
      poll_interval_secs: previewSettings.polling.battery_secs,
      source: PREVIEW_SOURCE,
      requires_elevation: false,
      last_success_ms: now,
      last_error: null,
      notes: null,
    },
    {
      collector_id: "fan_ec_sensors",
      name: "Fan RPM & Embedded Controller Sensors",
      component: "Sensor",
      supported: false,
      availability: "Unsupported",
      poll_interval_secs: 5,
      source: PREVIEW_SOURCE,
      requires_elevation: true,
      last_success_ms: null,
      last_error: "No supported fan tachometer interface exposed without vendor EC driver.",
      notes: "Unavailable sensors are never substituted with 0.",
    },
  ];
}

function buildPreviewSnapshot(tickOffset = 0): HardwareSnapshot {
  const now = Date.now();
  const phase = (previewTick + tickOffset) * 0.45;
  const cpuTotal = Math.max(8, Math.min(92, 34 + Math.sin(phase) * 14 + Math.cos(phase * 0.5) * 6));
  const coreCount = 8;
  const perCore: MetricReading[] = Array.from({ length: coreCount }, (_, idx) => {
    const val = Math.max(
      4,
      Math.min(98, cpuTotal + Math.sin(phase + idx * 0.85) * 18 - (idx % 2 === 0 ? 4 : -4)),
    );
    return reading(val, "%", now);
  });

  const totalRam = 32 * 1024 * 1024 * 1024;
  const ramPct = Math.max(35, Math.min(86, 56 + Math.sin(phase * 0.35) * 5));
  const usedRam = Math.round((totalRam * ramPct) / 100);
  const availRam = totalRam - usedRam;
  const commitLimit = Math.round(totalRam * 1.25);
  const committed = Math.round(usedRam * 1.12);

  const dgpuUtil = Math.max(4, Math.min(96, 26 + Math.sin(phase * 0.7) * 16));
  const dgpuTemp = Math.max(40, Math.min(82, 54 + dgpuUtil * 0.22));
  const dgpuPower = Math.max(10, 14 + dgpuUtil * 0.65);

  const igpuUtil = Math.max(2, Math.min(45, 11 + Math.cos(phase * 0.6) * 6));

  const batteryCharge = Math.max(15, Math.min(100, 74 - ((previewTick + tickOffset) % 12) * 0.2));
  const dischargeW = Math.max(8.5, 16.4 + Math.sin(phase * 0.4) * 3.8);
  const designMwh = 56000;
  const fullMwh = 49840;
  const capacityHealthPct = Math.round((fullMwh / designMwh) * 1000) / 10; // 89.0%

  const readBps = Math.max(1.2e6, 24e6 + Math.sin(phase * 1.1) * 15e6);
  const writeBps = Math.max(0.5e6, 11e6 + Math.cos(phase * 0.9) * 7e6);

  return {
    timestamp_ms: now,
    cpu: {
      model: "AMD Ryzen 7 7840HS w/ Radeon 780M Graphics",
      cores: 8,
      logical_processors: 16,
      total_usage_pct: reading(cpuTotal, "%", now),
      per_core_usage_pct: perCore,
      clock_mhz: reading(3450 + Math.sin(phase) * 480, "MHz", now),
      temperature_c: missingReading(
        "°C",
        now,
        "PermissionRequired",
        "CPU die temperature requires an optional elevated hardware sensor provider on Windows.",
      ),
      package_power_w: reading(14.2 + cpuTotal * 0.22, "W", now),
      top_processes: [
        { pid: 4120, name: "Code.exe", cpu_usage_pct: 11.4, memory_bytes: 1_940_000_000 },
        { pid: 8832, name: "msedge.exe", cpu_usage_pct: 8.1, memory_bytes: 2_680_000_000 },
        { pid: 6204, name: "rust-analyzer.exe", cpu_usage_pct: 6.3, memory_bytes: 1_420_000_000 },
        { pid: 1944, name: "dwm.exe", cpu_usage_pct: 2.1, memory_bytes: 310_000_000 },
      ],
      source: PREVIEW_SOURCE,
      availability: "Available",
    },
    gpus: [
      {
        id: "gpu-0-integrated",
        name: "AMD Radeon 780M Graphics",
        vendor: "AMD",
        is_integrated: true,
        utilization_pct: reading(igpuUtil, "%", now),
        vram_used_mb: reading(412, "MB", now),
        vram_total_mb: reading(512, "MB", now),
        shared_memory_mb: reading(16384, "MB", now),
        temperature_c: missingReading(
          "°C",
          now,
          "Unsupported",
          "Integrated GPU thermal telemetry is not exposed via standard DXGI counters.",
        ),
        power_w: missingReading(
          "W",
          now,
          "Unsupported",
          "Integrated GPU power is reported within APU package power.",
        ),
        clock_mhz: missingReading(
          "MHz",
          now,
          "Unavailable",
          "Clock telemetry unavailable without vendor ADL provider.",
        ),
        source: PREVIEW_SOURCE,
        availability: "Available",
      },
      {
        id: "gpu-1-dedicated",
        name: "NVIDIA GeForce RTX 4060 Laptop GPU",
        vendor: "NVIDIA",
        is_integrated: false,
        utilization_pct: reading(dgpuUtil, "%", now),
        vram_used_mb: reading(2180 + Math.sin(phase) * 180, "MB", now),
        vram_total_mb: reading(8192, "MB", now),
        shared_memory_mb: reading(16384, "MB", now),
        temperature_c: reading(dgpuTemp, "°C", now),
        power_w: reading(dgpuPower, "W", now),
        clock_mhz: reading(1830 + Math.sin(phase) * 210, "MHz", now),
        source: PREVIEW_SOURCE,
        availability: "Available",
      },
    ],
    ram: {
      total_bytes: totalRam,
      available_bytes: availRam,
      used_bytes: usedRam,
      usage_pct: reading(ramPct, "%", now),
      committed_bytes: reading(committed, "B", now),
      commit_limit_bytes: reading(commitLimit, "B", now),
      modules: [
        {
          slot: "DIMM 0",
          manufacturer: "SK Hynix",
          part_number: "HMCG78AGBSA092N",
          capacity_bytes: 16 * 1024 * 1024 * 1024,
          speed_mhz: 5600,
          memory_type: "DDR5",
        },
        {
          slot: "DIMM 1",
          manufacturer: "SK Hynix",
          part_number: "HMCG78AGBSA092N",
          capacity_bytes: 16 * 1024 * 1024 * 1024,
          speed_mhz: 5600,
          memory_type: "DDR5",
        },
      ],
      top_processes: [
        { pid: 8832, name: "msedge.exe", cpu_usage_pct: 8.1, memory_bytes: 2_680_000_000 },
        { pid: 4120, name: "Code.exe", cpu_usage_pct: 11.4, memory_bytes: 1_940_000_000 },
        { pid: 6204, name: "rust-analyzer.exe", cpu_usage_pct: 6.3, memory_bytes: 1_420_000_000 },
        { pid: 5112, name: "node.exe", cpu_usage_pct: 1.7, memory_bytes: 920_000_000 },
      ],
      source: PREVIEW_SOURCE,
      availability: "Available",
    },
    drives: [
      {
        id: "drive-0-nvme",
        model: "Samsung SSD 990 PRO 1TB",
        interface_type: "NVMe",
        media_type: "SSD",
        capacity_bytes: 1_000_204_886_016,
        read_bytes_per_sec: reading(readBps, "B/s", now),
        write_bytes_per_sec: reading(writeBps, "B/s", now),
        temperature_c: reading(41 + Math.sin(phase * 0.25) * 2.5, "°C", now),
        wear_pct: reading(4, "%", now),
        power_on_hours: reading(1420, "h", now),
        error_count: reading(0, "count", now),
        nvme_warning: false,
        health_status: "Normal",
        health_reason: "No NVMe critical warnings, 0 media errors, wear at 4%.",
        serial_number: "S6Z2NX0T912345P",
        source: PREVIEW_SOURCE,
        availability: "Available",
      },
      {
        id: "drive-1-sata",
        model: "Crucial MX500 2TB SATA",
        interface_type: "SATA",
        media_type: "SSD",
        capacity_bytes: 2_000_398_934_016,
        read_bytes_per_sec: reading(readBps * 0.25, "B/s", now),
        write_bytes_per_sec: reading(writeBps * 0.18, "B/s", now),
        temperature_c: reading(35 + Math.cos(phase * 0.2) * 1.5, "°C", now),
        wear_pct: missingReading(
          "%",
          now,
          "Unavailable",
          "Drive did not expose standardized wear percentage via Windows storage query.",
        ),
        power_on_hours: reading(4890, "h", now),
        error_count: reading(2, "count", now),
        nvme_warning: null,
        health_status: "Attention",
        health_reason: "2 non-zero media/SMART error counter events observed; monitor for growth.",
        serial_number: "2214E62B9981",
        source: PREVIEW_SOURCE,
        availability: "Available",
      },
    ],
    volumes: [
      {
        mount_point: "C:\\",
        label: "Windows",
        file_system: "NTFS",
        total_bytes: 999_600_000_000,
        free_bytes: 412_000_000_000,
        used_bytes: 587_600_000_000,
        drive_id: "drive-0-nvme",
      },
      {
        mount_point: "D:\\",
        label: "Projects",
        file_system: "NTFS",
        total_bytes: 2_000_000_000_000,
        free_bytes: 1_240_000_000_000,
        used_bytes: 760_000_000_000,
        drive_id: "drive-1-sata",
      },
    ],
    battery: {
      present: true,
      charge_pct: reading(batteryCharge, "%", now),
      power_source: "Battery",
      charging_state: "Discharging",
      remaining_minutes: reading(Math.round((batteryCharge / 100) * 260), "min", now),
      design_capacity_mwh: reading(designMwh, "mWh", now),
      full_charge_capacity_mwh: reading(fullMwh, "mWh", now),
      capacity_health_pct: reading(capacityHealthPct, "%", now),
      discharge_rate_w: reading(dischargeW, "W", now),
      cycle_count: reading(148, "cycles", now),
      inconsistent_reading: false,
      note: null,
      source: PREVIEW_SOURCE,
      availability: "Available",
    },
    sensors: [
      {
        id: "sensor-gpu-core-temp",
        name: "RTX 4060 Core Temperature",
        category: "Temperature",
        value: Math.round(dgpuTemp * 10) / 10,
        unit: "°C",
        limit_value: 87,
        source: PREVIEW_SOURCE,
        timestamp_ms: now,
        availability: "Available",
      },
      {
        id: "sensor-nvme-temp",
        name: "Samsung 990 PRO Composite Temp",
        category: "Temperature",
        value: Math.round((41 + Math.sin(phase * 0.25) * 2.5) * 10) / 10,
        unit: "°C",
        limit_value: 70,
        source: PREVIEW_SOURCE,
        timestamp_ms: now,
        availability: "Available",
      },
      {
        id: "sensor-cpu-fan",
        name: "CPU Fan Speed",
        category: "Fan",
        value: null,
        unit: "RPM",
        limit_value: null,
        source: PREVIEW_SOURCE,
        timestamp_ms: now,
        availability: "Unsupported",
      },
      {
        id: "sensor-gpu-fan",
        name: "GPU Fan Speed",
        category: "Fan",
        value: null,
        unit: "RPM",
        limit_value: null,
        source: PREVIEW_SOURCE,
        timestamp_ms: now,
        availability: "Unavailable",
      },
      {
        id: "sensor-cpu-pkg-temp",
        name: "CPU Package Temperature",
        category: "Temperature",
        value: null,
        unit: "°C",
        limit_value: 95,
        source: PREVIEW_SOURCE,
        timestamp_ms: now,
        availability: "PermissionRequired",
      },
    ],
    power: {
      battery_discharge_w: reading(dischargeW, "W", now),
      cpu_package_w: reading(14.2 + cpuTotal * 0.22, "W", now),
      gpu_total_w: reading(dgpuPower, "W", now),
      power_source: "Battery",
      overlap_note:
        "Battery discharge reflects total system draw (CPU, GPU, display, storage, and conversion losses) and should not be summed with CPU/GPU component power.",
    },
    capabilities: buildPreviewCapabilities(now),
    degraded_collectors: ["fan_ec_sensors"],
  };
}

function buildPreviewHistory(query: HistoryQuery): HistorySeries {
  const spanMs = Math.max(60_000, query.end_ms - query.start_ms);
  const count = Math.min(query.max_points ?? 60, 120);
  const stepMs = Math.max(1000, Math.floor(spanMs / Math.max(1, count - 1)));
  const resolution: HistoryResolution =
    spanMs <= 24 * 3600_000 ? "Raw" : spanMs <= 7 * 86400_000 ? "Minute" : "Hourly";

  const unitMap: Record<string, string> = {
    cpu_usage: "%",
    ram_usage: "%",
    gpu_usage: "%",
    gpu_temp: "°C",
    battery_charge: "%",
    battery_discharge: "W",
    drive_temp: "°C",
    drive_read: "B/s",
    drive_write: "B/s",
  };
  const unit = unitMap[query.metric_name] ?? "%";

  const points: HistoryPoint[] = Array.from({ length: count }, (_, idx) => {
    const ts = query.start_ms + idx * stepMs;
    const t = idx * 0.35;
    let base = 40;
    let amp = 18;
    if (query.metric_name.includes("ram")) {
      base = 58;
      amp = 7;
    } else if (query.metric_name.includes("temp")) {
      base = 56;
      amp = 10;
    } else if (query.metric_name.includes("discharge")) {
      base = 17;
      amp = 5;
    } else if (query.metric_name.includes("battery_charge")) {
      base = 82 - (idx / count) * 14;
      amp = 0.6;
    } else if (query.metric_name.includes("read") || query.metric_name.includes("write")) {
      base = 18_000_000;
      amp = 12_000_000;
    }

    const val = Math.max(0, Math.round((base + Math.sin(t) * amp + Math.cos(t * 0.4) * (amp * 0.35)) * 10) / 10);
    return {
      timestamp_ms: ts,
      value: val,
      min_value: Math.max(0, Math.round((val - amp * 0.2) * 10) / 10),
      max_value: Math.round((val + amp * 0.2) * 10) / 10,
      availability: "Available",
    };
  });

  return {
    component: query.component,
    component_id: query.component_id,
    metric_name: query.metric_name,
    unit,
    resolution,
    points,
  };
}

function buildPreviewTimeline(sinceMs?: number | null, limit?: number | null): TimelineEvent[] {
  const now = Date.now();
  const events: TimelineEvent[] = [
    {
      id: "evt-preview-1",
      timestamp_ms: now - 4 * 60_000,
      event_type: "gpu_workload_spike",
      severity: "Info",
      title: "Dedicated GPU woke for active workload",
      details: "RTX 4060 Laptop GPU utilization rose above 40% while on battery power.",
      component_id: "gpu-1-dedicated",
      evidence: ["GPU utilization peaked at 46.2%", "Battery discharge increased to 24.8 W"],
    },
    {
      id: "evt-preview-2",
      timestamp_ms: now - 22 * 60_000,
      event_type: "storage_health",
      severity: "Attention",
      title: "Non-zero SMART error count on Crucial MX500",
      details: "2 error events reported by SATA drive. Keep backups current and watch for new errors.",
      component_id: "drive-1-sata",
      evidence: ["Error counter: 2", "Power-on hours: 4,890 h", "Health state: Attention"],
    },
    {
      id: "evt-preview-3",
      timestamp_ms: now - 55 * 60_000,
      event_type: "power_source_change",
      severity: "Info",
      title: "Switched from AC power to Battery",
      details: "System transitioned to battery discharge at 88% charge.",
      component_id: "battery",
      evidence: ["Previous source: Ac", "Current source: Battery", "Charge: 88%"],
    },
    {
      id: "evt-preview-4",
      timestamp_ms: now - 90 * 60_000,
      event_type: "collector_degraded",
      severity: "Info",
      title: "Fan RPM collector unavailable on this system",
      details: "No supported EC fan sensor interface detected; fan speed displayed as Unsupported.",
      component_id: "fan_ec_sensors",
      evidence: ["Collector: fan_ec_sensors", "Availability: Unsupported"],
    },
  ];

  const filtered = sinceMs != null ? events.filter((e) => e.timestamp_ms >= sinceMs) : events;
  return limit != null ? filtered.slice(0, limit) : filtered;
}

function buildPreviewExplainReport(windowMinutes = 60): ExplainReport {
  const now = Date.now();
  return {
    generated_at_ms: now,
    window_minutes: windowMinutes,
    summary:
      "System workload is moderate with occasional dedicated GPU wakeups on battery. One secondary SATA drive is flagged Attention due to 2 historical error counter entries.",
    insights: [
      {
        id: "ins-workload-battery-gpu",
        category: "Workload",
        severity: "Attention",
        title: "Higher battery discharge coincides with dedicated GPU activity",
        explanation:
          "Elevated battery discharge overlapped with active RTX 4060 utilization. Correlation is observed in the window; confirm whether background apps are keeping the dedicated GPU awake.",
        time_range: `Last ${windowMinutes} minutes`,
        evidence: [
          "Avg discharge during dGPU activity: 21.6 W vs 12.4 W baseline",
          "RTX 4060 active for 14% of sampled intervals",
        ],
        component_id: "gpu-1-dedicated",
      },
      {
        id: "ins-health-sata-errors",
        category: "HardwareHealth",
        severity: "Attention",
        title: "Crucial MX500 reports non-zero error counter",
        explanation:
          "SMART telemetry shows 2 recorded errors. HardwareScope does not predict failure dates; monitor whether this counter increases over upcoming intervals.",
        time_range: "Latest storage health poll",
        evidence: [
          "Drive: Crucial MX500 2TB SATA",
          "Error counter: 2",
          "Health classification: Attention",
        ],
        component_id: "drive-1-sata",
      },
      {
        id: "ins-health-battery-cap",
        category: "HardwareHealth",
        severity: "Info",
        title: "Battery retains 89.0% of original design capacity",
        explanation:
          "Estimated from firmware full charge capacity (49,840 mWh) divided by design capacity (56,000 mWh) after 148 charge cycles.",
        time_range: "Latest battery poll",
        evidence: [
          "Full charge capacity: 49,840 mWh",
          "Design capacity: 56,000 mWh",
          "Cycle count: 148",
        ],
        component_id: "battery",
      },
    ],
    notes: [
      "Preview Mode (Browser): deterministic sample data is shown because the native Tauri backend is not attached.",
      "Fan RPM and CPU package temperature sensors are unavailable in this profile and are excluded from thermal rules.",
    ],
  };
}

function buildPreviewInventory(): InventoryReport {
  const now = Date.now();
  const weekAgo = now - 7 * 86_400_000;
  return {
    captured_at_ms: now,
    items: [
      {
        id: "inv-cpu-0",
        component: "Cpu",
        name: "AMD Ryzen 7 7840HS w/ Radeon 780M Graphics",
        identifier: "AMD64 Family 25 Model 116",
        serial_number: null,
        specs: {
          cores: "8 physical / 16 logical",
          architecture: "x86_64",
        },
        first_seen_ms: weekAgo,
        last_seen_ms: now,
      },
      {
        id: "inv-gpu-1",
        component: "Gpu",
        name: "NVIDIA GeForce RTX 4060 Laptop GPU",
        identifier: "PCI\\VEN_10DE&DEV_28E0",
        serial_number: null,
        specs: {
          vram: "8192 MB",
          type: "Dedicated",
        },
        first_seen_ms: weekAgo,
        last_seen_ms: now,
      },
      {
        id: "inv-drive-0",
        component: "Storage",
        name: "Samsung SSD 990 PRO 1TB",
        identifier: "NVMe-0",
        serial_number: "S6Z2NX0T912345P",
        specs: {
          interface: "NVMe",
          media_type: "SSD",
          capacity: "1.00 TB",
        },
        first_seen_ms: weekAgo,
        last_seen_ms: now,
      },
      {
        id: "inv-drive-1",
        component: "Storage",
        name: "Crucial MX500 2TB SATA",
        identifier: "SATA-1",
        serial_number: "2214E62B9981",
        specs: {
          interface: "SATA",
          media_type: "SSD",
          capacity: "2.00 TB",
        },
        first_seen_ms: now - 2 * 86_400_000,
        last_seen_ms: now,
      },
    ],
    diffs: [
      {
        id: "diff-preview-1",
        timestamp_ms: now - 2 * 86_400_000,
        change_type: "Added",
        component: "Storage",
        item_name: "Crucial MX500 2TB SATA",
        previous_value: null,
        current_value: "2.00 TB SATA SSD",
        summary: "New storage drive detected during startup inventory scan.",
      },
    ],
  };
}

function buildPreviewSessionComparison(req: SessionCompareRequest): SessionComparison {
  const sessionA: SessionSummary = {
    label: req.label_a,
    start_ms: req.start_a_ms,
    end_ms: req.end_a_ms,
    sample_count: 180,
    avg_cpu_pct: 28.4,
    max_cpu_pct: 64.2,
    avg_ram_pct: 54.1,
    max_ram_pct: 61.8,
    avg_gpu_pct: 12.5,
    max_gpu_temp_c: 58.0,
    avg_discharge_w: 14.2,
    estimated_energy_wh: 7.1,
    power_source_summary: "Battery (100% of samples)",
  };
  const sessionB: SessionSummary = {
    label: req.label_b,
    start_ms: req.start_b_ms,
    end_ms: req.end_b_ms,
    sample_count: 180,
    avg_cpu_pct: 41.9,
    max_cpu_pct: 84.5,
    avg_ram_pct: 62.7,
    max_ram_pct: 71.4,
    avg_gpu_pct: 36.2,
    max_gpu_temp_c: 73.5,
    avg_discharge_w: null,
    estimated_energy_wh: null,
    power_source_summary: "AC (100% of samples)",
  };
  return {
    session_a: sessionA,
    session_b: sessionB,
    cpu_delta_pct: Math.round((41.9 - 28.4) * 10) / 10,
    ram_delta_pct: Math.round((62.7 - 54.1) * 10) / 10,
    gpu_delta_pct: Math.round((36.2 - 12.5) * 10) / 10,
    discharge_delta_w: null,
    notes: [
      "Battery discharge delta is omitted because Session B ran on AC power.",
      "Energy estimate (Wh) is computed only when continuous discharge wattage coverage exists.",
    ],
  };
}

function buildPreviewExport(
  format: ExportFormat,
  redaction: ExportRedactionOptions,
  windowMinutes = 60,
): ExportPreview {
  const snapshot = buildPreviewSnapshot();
  const explain = buildPreviewExplainReport(windowMinutes);
  const redactedFields: string[] = [];

  if (redaction.exclude_serial_numbers) redactedFields.push("serial_number");
  if (redaction.exclude_hostname) redactedFields.push("hostname");
  if (redaction.exclude_volume_paths) redactedFields.push("volume_mount_points");
  if (redaction.exclude_process_names) redactedFields.push("process_names");

  const sanitizedSnapshot: HardwareSnapshot = {
    ...snapshot,
    drives: snapshot.drives.map((d) => ({
      ...d,
      serial_number: redaction.exclude_serial_numbers ? null : d.serial_number,
    })),
    volumes: snapshot.volumes.map((v, idx) => ({
      ...v,
      mount_point: redaction.exclude_volume_paths ? `Volume-${idx + 1}` : v.mount_point,
      label: redaction.exclude_volume_paths ? "[REDACTED]" : v.label,
    })),
    cpu: {
      ...snapshot.cpu,
      top_processes: snapshot.cpu.top_processes.map((p, idx) => ({
        ...p,
        name: redaction.exclude_process_names ? `process-${idx + 1}` : p.name,
      })),
    },
    ram: {
      ...snapshot.ram,
      top_processes: snapshot.ram.top_processes.map((p, idx) => ({
        ...p,
        name: redaction.exclude_process_names ? `process-${idx + 1}` : p.name,
      })),
    },
  };

  const timestampSlug = new Date(snapshot.timestamp_ms).toISOString().replace(/[:.]/g, "-");
  const ext = format.toLowerCase();
  const suggestedFilename = `hardwarescope-report-${timestampSlug}.${ext}`;

  if (format === "Json") {
    const payload = {
      generator: "HardwareScope 0.1.0",
      mode: PREVIEW_SOURCE,
      hostname: redaction.exclude_hostname ? "[REDACTED]" : "DESKTOP-PREVIEW",
      redacted_fields: redactedFields,
      snapshot: sanitizedSnapshot,
      explain_report: explain,
    };
    return {
      format,
      content: JSON.stringify(payload, null, 2),
      redacted_fields: redactedFields,
      suggested_filename: suggestedFilename,
    };
  }

  if (format === "Csv") {
    const rows = [
      "component,name,metric,value,unit,availability,source",
      `Cpu,"${sanitizedSnapshot.cpu.model}",total_usage_pct,${sanitizedSnapshot.cpu.total_usage_pct.value ?? ""},%,${sanitizedSnapshot.cpu.total_usage_pct.availability},"${PREVIEW_SOURCE}"`,
      `Ram,"System Memory",usage_pct,${sanitizedSnapshot.ram.usage_pct.value ?? ""},%,${sanitizedSnapshot.ram.usage_pct.availability},"${PREVIEW_SOURCE}"`,
      ...sanitizedSnapshot.gpus.map(
        (g) =>
          `Gpu,"${g.name}",utilization_pct,${g.utilization_pct.value ?? ""},%,${g.utilization_pct.availability},"${PREVIEW_SOURCE}"`,
      ),
      ...sanitizedSnapshot.drives.map(
        (d) =>
          `Storage,"${d.model}",health_status,${d.health_status},state,${d.availability},"${PREVIEW_SOURCE}"`,
      ),
      `Battery,"System Battery",capacity_health_pct,${sanitizedSnapshot.battery.capacity_health_pct.value ?? ""},%,${sanitizedSnapshot.battery.capacity_health_pct.availability},"${PREVIEW_SOURCE}"`,
    ];
    return {
      format,
      content: rows.join("\n"),
      redacted_fields: redactedFields,
      suggested_filename: suggestedFilename,
    };
  }

  const html = `<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <title>HardwareScope Diagnostic Report</title>
  <style>
    body { font-family: system-ui, sans-serif; margin: 2rem; color: #0f172a; background: #f8fafc; }
    .card { background: #fff; border: 1px solid #e2e8f0; border-radius: 10px; padding: 1rem 1.25rem; margin-bottom: 1rem; }
    .muted { color: #64748b; font-size: 0.9rem; }
    code { background: #f1f5f9; padding: 0.15rem 0.35rem; border-radius: 4px; }
  </style>
</head>
<body>
  <h1>HardwareScope Report</h1>
  <p class="muted">Source: ${PREVIEW_SOURCE} | Host: ${redaction.exclude_hostname ? "[REDACTED]" : "DESKTOP-PREVIEW"} | Redacted: ${redactedFields.join(", ") || "None"}</p>
  <div class="card">
    <h2>Summary</h2>
    <p>${explain.summary}</p>
  </div>
  <div class="card">
    <h2>Hardware Overview</h2>
    <ul>
      <li>CPU: ${sanitizedSnapshot.cpu.model} — ${sanitizedSnapshot.cpu.total_usage_pct.value ?? "N/A"}%</li>
      <li>RAM: ${sanitizedSnapshot.ram.usage_pct.value ?? "N/A"}% used</li>
      <li>Battery: ${sanitizedSnapshot.battery.charge_pct.value ?? "N/A"}% (Capacity health: ${sanitizedSnapshot.battery.capacity_health_pct.value ?? "N/A"}%)</li>
      ${sanitizedSnapshot.drives.map((d) => `<li>Drive: ${d.model} — Health: <strong>${d.health_status}</strong> (${d.health_reason})${d.serial_number ? ` [S/N: ${d.serial_number}]` : ""}</li>`).join("")}
    </ul>
  </div>
</body>
</html>`;

  return {
    format,
    content: html,
    redacted_fields: redactedFields,
    suggested_filename: suggestedFilename,
  };
}

// ---------------------------------------------------------------------------
// Public Typed IPC Command Wrappers
// ---------------------------------------------------------------------------

/** Fetches the latest cached hardware snapshot from the backend. */
export async function getLiveSnapshot(): Promise<HardwareSnapshot> {
  if (!isTauriRuntime()) {
    return buildPreviewSnapshot();
  }
  return invoke<HardwareSnapshot>(TAURI_COMMANDS.getLiveSnapshot);
}

/** Fetches the capability and health status of every hardware collector. */
export async function getCapabilities(): Promise<CollectorCapability[]> {
  if (!isTauriRuntime()) {
    return buildPreviewCapabilities(Date.now());
  }
  return invoke<CollectorCapability[]>(TAURI_COMMANDS.getCapabilities);
}

/** Queries historical metric points from SQLite across raw/minute/hourly tiers. */
export async function getMetricHistory(query: HistoryQuery): Promise<HistorySeries> {
  if (!isTauriRuntime()) {
    return buildPreviewHistory(query);
  }
  return invoke<HistorySeries>(TAURI_COMMANDS.getMetricHistory, { query });
}

/** Fetches recorded timeline events (alerts, power changes, inventory diffs, degraded collectors). */
export async function getTimelineEvents(
  sinceMs?: number | null,
  limit?: number | null,
): Promise<TimelineEvent[]> {
  if (!isTauriRuntime()) {
    return buildPreviewTimeline(sinceMs, limit);
  }
  return invoke<TimelineEvent[]>(TAURI_COMMANDS.getTimelineEvents, {
    sinceMs: sinceMs ?? null,
    limit: limit ?? null,
  });
}

/** Runs the deterministic local Explain My PC rules engine over the requested time window. */
export async function getExplainReport(windowMinutes = 60): Promise<ExplainReport> {
  if (!isTauriRuntime()) {
    return buildPreviewExplainReport(windowMinutes);
  }
  return invoke<ExplainReport>(TAURI_COMMANDS.getExplainReport, { windowMinutes });
}

/** Returns persisted hardware inventory items and detected change diffs. */
export async function getInventoryAndDiffs(): Promise<InventoryReport> {
  if (!isTauriRuntime()) {
    return buildPreviewInventory();
  }
  return invoke<InventoryReport>(TAURI_COMMANDS.getInventoryAndDiffs);
}

/** Compares two historical monitoring windows side-by-side. */
export async function compareSessions(
  request: SessionCompareRequest,
): Promise<SessionComparison> {
  if (!isTauriRuntime()) {
    return buildPreviewSessionComparison(request);
  }
  return invoke<SessionComparison>(TAURI_COMMANDS.compareSessions, { request });
}

/** Reads persisted application settings. */
export async function getSettings(): Promise<AppSettings> {
  if (!isTauriRuntime()) {
    return loadPreviewSettings();
  }
  return invoke<AppSettings>(TAURI_COMMANDS.getSettings);
}

/** Persists updated application settings and applies runtime side effects (polling, tray, autostart). */
export async function updateSettings(settings: AppSettings): Promise<AppSettings> {
  if (!isTauriRuntime()) {
    savePreviewSettings(settings);
    return settings;
  }
  return invoke<AppSettings>(TAURI_COMMANDS.updateSettings, { settings });
}

/** Generates a redacted CSV, JSON, or HTML export preview before writing to disk. */
export async function generateExportPreview(
  format: ExportFormat,
  redaction: ExportRedactionOptions = createDefaultRedactionOptions(),
  windowMinutes = 60,
): Promise<ExportPreview> {
  if (!isTauriRuntime()) {
    return buildPreviewExport(format, redaction, windowMinutes);
  }
  return invoke<ExportPreview>(TAURI_COMMANDS.generateExportPreview, {
    format,
    redaction,
    windowMinutes,
  });
}

/** Saves an export report to disk (or triggers a local browser download in Preview Mode). */
export async function saveExportFile(
  format: ExportFormat,
  redaction: ExportRedactionOptions = createDefaultRedactionOptions(),
  windowMinutes = 60,
  path?: string | null,
): Promise<ExportSaveResult> {
  if (!isTauriRuntime()) {
    const preview = buildPreviewExport(format, redaction, windowMinutes);
    const bytesWritten = new TextEncoder().encode(preview.content).byteLength;
    if (typeof document !== "undefined" && typeof URL.createObjectURL === "function") {
      try {
        const mime =
          format === "Json"
            ? "application/json"
            : format === "Csv"
              ? "text/csv"
              : "text/html";
        const blob = new Blob([preview.content], { type: mime });
        const url = URL.createObjectURL(blob);
        const anchor = document.createElement("a");
        anchor.href = url;
        anchor.download = preview.suggested_filename;
        anchor.click();
        URL.revokeObjectURL(url);
      } catch {
        // Ignore DOM download errors in headless test environments.
      }
    }
    return {
      path: path ?? preview.suggested_filename,
      bytes_written: bytesWritten,
      redacted_fields: preview.redacted_fields,
    };
  }
  return invoke<ExportSaveResult>(TAURI_COMMANDS.saveExportFile, {
    format,
    redaction,
    windowMinutes,
    path: path ?? null,
  });
}

/** Toggles visibility of the compact floating mini widget window and returns the new visibility state. */
export async function toggleWidgetWindow(): Promise<boolean> {
  if (!isTauriRuntime()) {
    previewWidgetVisible = !previewWidgetVisible;
    savePreviewSettings({
      ...previewSettings,
      widget: { ...previewSettings.widget, enabled: previewWidgetVisible },
    });
    return previewWidgetVisible;
  }
  return invoke<boolean>(TAURI_COMMANDS.toggleWidgetWindow);
}

/** Applies live widget options (always-on-top, opacity, lock, selected metrics, position). */
export async function setWidgetOptions(options: WidgetSettings): Promise<WidgetSettings> {
  if (!isTauriRuntime()) {
    previewWidgetVisible = options.enabled;
    savePreviewSettings({ ...previewSettings, widget: options });
    return options;
  }
  return invoke<WidgetSettings>(TAURI_COMMANDS.setWidgetOptions, { options });
}

/** Notifies the backend whether the main window is visible so polling can throttle when hidden. */
export async function setWindowVisibility(visible: boolean): Promise<void> {
  if (!isTauriRuntime()) {
    return;
  }
  await invoke<void>(TAURI_COMMANDS.setWindowVisibility, { visible });
}

/** Triggers an immediate out-of-band collector refresh and returns the updated snapshot. */
export async function refreshNow(): Promise<HardwareSnapshot> {
  if (!isTauriRuntime()) {
    previewTick += 1;
    const snap = buildPreviewSnapshot();
    previewSnapshotListeners.forEach((cb) => cb(snap));
    return snap;
  }
  return invoke<HardwareSnapshot>(TAURI_COMMANDS.refreshNow);
}

// ---------------------------------------------------------------------------
// Public Typed Event Subscriptions
// ---------------------------------------------------------------------------

/** Subscribes to live `hardwarescope://snapshot` updates. Returns an unlisten function. */
export async function onSnapshot(
  callback: (snapshot: HardwareSnapshot) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    previewSnapshotListeners.add(callback);
    const intervalMs = Math.max(1000, previewSettings.polling.cpu_ram_secs * 1000);
    const timer = window.setInterval(() => {
      previewTick += 1;
      callback(buildPreviewSnapshot());
    }, intervalMs);
    return () => {
      previewSnapshotListeners.delete(callback);
      window.clearInterval(timer);
    };
  }
  return listen<HardwareSnapshot>(TAURI_EVENTS.snapshot, (event) => {
    callback(event.payload);
  });
}

/** Subscribes to live `hardwarescope://event` timeline notifications. Returns an unlisten function. */
export async function onTimelineEvent(
  callback: (event: TimelineEvent) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    previewEventListeners.add(callback);
    return () => {
      previewEventListeners.delete(callback);
    };
  }
  return listen<TimelineEvent>(TAURI_EVENTS.timelineEvent, (event) => {
    callback(event.payload);
  });
}

/** Helper to check whether a metric reading has a valid finite numeric value. */
export function isReadingAvailable(reading: MetricReading | null | undefined): boolean {
  return (
    reading != null &&
    reading.availability === "Available" &&
    reading.value !== null &&
    Number.isFinite(reading.value)
  );
}

/** Formats a MetricReading honestly, never substituting 0 for unavailable sensors. */
export function formatMetricReading(
  reading: MetricReading | null | undefined,
  decimals = 1,
): string {
  if (!reading) return "Unavailable";
  if (reading.availability === "Available" && reading.value !== null && Number.isFinite(reading.value)) {
    const formatted = reading.value.toFixed(decimals).replace(/\.0+$/, "");
    return reading.unit ? `${formatted} ${reading.unit}` : formatted;
  }
  switch (reading.availability) {
    case "Unsupported":
      return "Unsupported";
    case "PermissionRequired":
      return "Permission required";
    case "Error":
      return "Sensor error";
    default:
      return "Unavailable";
  }
}

export type { UnlistenFn };
export type { ComponentType };
