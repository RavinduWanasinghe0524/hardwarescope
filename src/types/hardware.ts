/**
 * Canonical TypeScript data contracts for HardwareScope.
 *
 * Mirrors `src-tauri/src/models.rs` 1:1 across the Tauri IPC boundary.
 * All struct field names are `snake_case`; all union discriminants are `PascalCase`.
 *
 * Core honesty invariants:
 * - Never substitute `0` for unavailable readings (`value: number | null` + `availability`).
 * - Storage drive health is strictly 4-state: `Normal | Attention | Warning | Unknown`.
 * - Battery capacity health is `(full_charge_capacity / design_capacity) * 100` only when
 *   both values exist and are consistent; inconsistent readings set `inconsistent_reading: true`.
 * - Serial numbers are excluded from shared exports by default.
 */

export const EVENT_SNAPSHOT = "hardwarescope://snapshot" as const;
export const EVENT_TIMELINE = "hardwarescope://event" as const;

export type Availability =
  | "Available"
  | "Unavailable"
  | "Unsupported"
  | "PermissionRequired"
  | "Error";

export type HealthStatus = "Normal" | "Attention" | "Warning" | "Unknown";

export type ComponentType =
  | "Cpu"
  | "Gpu"
  | "Ram"
  | "Storage"
  | "Battery"
  | "Sensor"
  | "Power"
  | "System";

export type Severity = "Info" | "Attention" | "Warning" | "Critical";

export type PowerSource = "Ac" | "Battery" | "Unknown";

export type ChargingState =
  | "Charging"
  | "Discharging"
  | "Full"
  | "Idle"
  | "NotPresent"
  | "Unknown";

export type SensorCategory =
  | "Temperature"
  | "Fan"
  | "Voltage"
  | "Power"
  | "Clock"
  | "Other";

export interface MetricReading {
  value: number | null;
  unit: string;
  timestamp_ms: number;
  source: string;
  availability: Availability;
  note: string | null;
}

export interface CollectorCapability {
  collector_id: string;
  name: string;
  component: ComponentType;
  supported: boolean;
  availability: Availability;
  poll_interval_secs: number;
  source: string;
  requires_elevation: boolean;
  last_success_ms: number | null;
  last_error: string | null;
  notes: string | null;
}

export interface ProcessUsage {
  pid: number;
  name: string;
  cpu_usage_pct: number | null;
  memory_bytes: number | null;
}

export interface RamModuleInfo {
  slot: string | null;
  manufacturer: string | null;
  part_number: string | null;
  capacity_bytes: number | null;
  speed_mhz: number | null;
  memory_type: string | null;
}

export interface CpuSnapshot {
  model: string;
  cores: number;
  logical_processors: number;
  total_usage_pct: MetricReading;
  per_core_usage_pct: MetricReading[];
  clock_mhz: MetricReading;
  temperature_c: MetricReading;
  package_power_w: MetricReading;
  top_processes: ProcessUsage[];
  source: string;
  availability: Availability;
}

export interface GpuSnapshot {
  id: string;
  name: string;
  vendor: string;
  is_integrated: boolean;
  utilization_pct: MetricReading;
  vram_used_mb: MetricReading;
  vram_total_mb: MetricReading;
  shared_memory_mb: MetricReading;
  temperature_c: MetricReading;
  power_w: MetricReading;
  clock_mhz: MetricReading;
  source: string;
  availability: Availability;
}

export interface RamSnapshot {
  total_bytes: number;
  available_bytes: number;
  used_bytes: number;
  usage_pct: MetricReading;
  committed_bytes: MetricReading;
  commit_limit_bytes: MetricReading;
  modules: RamModuleInfo[];
  top_processes: ProcessUsage[];
  source: string;
  availability: Availability;
}

export interface StorageDriveSnapshot {
  id: string;
  model: string;
  interface_type: string;
  media_type: string;
  capacity_bytes: number | null;
  read_bytes_per_sec: MetricReading;
  write_bytes_per_sec: MetricReading;
  temperature_c: MetricReading;
  wear_pct: MetricReading;
  power_on_hours: MetricReading;
  error_count: MetricReading;
  nvme_warning: boolean | null;
  health_status: HealthStatus;
  health_reason: string;
  serial_number: string | null;
  source: string;
  availability: Availability;
}

export interface StorageVolumeSnapshot {
  mount_point: string;
  label: string;
  file_system: string;
  total_bytes: number;
  free_bytes: number;
  used_bytes: number;
  drive_id: string | null;
}

export interface BatterySnapshot {
  present: boolean;
  charge_pct: MetricReading;
  power_source: PowerSource;
  charging_state: ChargingState;
  remaining_minutes: MetricReading;
  design_capacity_mwh: MetricReading;
  full_charge_capacity_mwh: MetricReading;
  capacity_health_pct: MetricReading;
  discharge_rate_w: MetricReading;
  cycle_count: MetricReading;
  inconsistent_reading: boolean;
  note: string | null;
  source: string;
  availability: Availability;
}

export interface SensorSnapshot {
  id: string;
  name: string;
  category: SensorCategory;
  value: number | null;
  unit: string;
  limit_value: number | null;
  source: string;
  timestamp_ms: number;
  availability: Availability;
}

export interface PowerSnapshot {
  battery_discharge_w: MetricReading;
  cpu_package_w: MetricReading;
  gpu_total_w: MetricReading;
  power_source: PowerSource;
  overlap_note: string;
}

export interface HardwareSnapshot {
  timestamp_ms: number;
  cpu: CpuSnapshot;
  gpus: GpuSnapshot[];
  ram: RamSnapshot;
  drives: StorageDriveSnapshot[];
  volumes: StorageVolumeSnapshot[];
  battery: BatterySnapshot;
  sensors: SensorSnapshot[];
  power: PowerSnapshot;
  capabilities: CollectorCapability[];
  degraded_collectors: string[];
}

export type HistoryResolution = "Raw" | "Minute" | "Hourly";

export interface HistoryQuery {
  component: ComponentType;
  component_id: string | null;
  metric_name: string;
  start_ms: number;
  end_ms: number;
  max_points: number | null;
}

export interface HistoryPoint {
  timestamp_ms: number;
  value: number | null;
  min_value: number | null;
  max_value: number | null;
  availability: Availability;
}

export interface HistorySeries {
  component: ComponentType;
  component_id: string | null;
  metric_name: string;
  unit: string;
  resolution: HistoryResolution;
  points: HistoryPoint[];
}

export interface TimelineEvent {
  id: string;
  timestamp_ms: number;
  event_type: string;
  severity: Severity;
  title: string;
  details: string;
  component_id: string | null;
  evidence: string[];
}

export type InsightCategory = "Workload" | "HardwareHealth";

export interface InsightItem {
  id: string;
  category: InsightCategory;
  severity: Severity;
  title: string;
  explanation: string;
  time_range: string;
  evidence: string[];
  component_id: string | null;
}

export interface ExplainReport {
  generated_at_ms: number;
  window_minutes: number;
  summary: string;
  insights: InsightItem[];
  notes: string[];
}

export interface HardwareInventoryItem {
  id: string;
  component: ComponentType;
  name: string;
  identifier: string | null;
  serial_number: string | null;
  specs: Record<string, string>;
  first_seen_ms: number;
  last_seen_ms: number;
}

export type InventoryChangeType = "Added" | "Removed" | "Changed";

export interface InventoryDiff {
  id: string;
  timestamp_ms: number;
  change_type: InventoryChangeType;
  component: ComponentType;
  item_name: string;
  previous_value: string | null;
  current_value: string | null;
  summary: string;
}

export interface InventoryReport {
  captured_at_ms: number;
  items: HardwareInventoryItem[];
  diffs: InventoryDiff[];
}

export interface SessionCompareRequest {
  label_a: string;
  start_a_ms: number;
  end_a_ms: number;
  label_b: string;
  start_b_ms: number;
  end_b_ms: number;
}

export interface SessionSummary {
  label: string;
  start_ms: number;
  end_ms: number;
  sample_count: number;
  avg_cpu_pct: number | null;
  max_cpu_pct: number | null;
  avg_ram_pct: number | null;
  max_ram_pct: number | null;
  avg_gpu_pct: number | null;
  max_gpu_temp_c: number | null;
  avg_discharge_w: number | null;
  estimated_energy_wh: number | null;
  power_source_summary: string;
}

export interface SessionComparison {
  session_a: SessionSummary;
  session_b: SessionSummary;
  cpu_delta_pct: number | null;
  ram_delta_pct: number | null;
  gpu_delta_pct: number | null;
  discharge_delta_w: number | null;
  notes: string[];
}

export type ViewProfile =
  | "Everyday"
  | "Laptop"
  | "Gaming"
  | "Storage"
  | "Developer";

export type ThemeMode = "Dark" | "Light" | "System";

export interface WidgetSettings {
  enabled: boolean;
  always_on_top: boolean;
  opacity: number;
  locked: boolean;
  metrics: string[];
  x: number | null;
  y: number | null;
}

export interface RetentionSettings {
  raw_hours: number;
  minute_days: number;
  hourly_days: number;
}

export interface PollingSettings {
  cpu_ram_secs: number;
  gpu_secs: number;
  battery_secs: number;
  storage_health_mins: number;
  reduce_when_hidden: boolean;
}

export interface AlertThresholds {
  cpu_high_pct: number;
  cpu_high_duration_secs: number;
  ram_high_pct: number;
  ram_high_duration_secs: number;
  gpu_temp_high_c: number;
  drive_temp_high_c: number;
  battery_drain_high_w: number;
  cooldown_secs: number;
}

export interface AppSettings {
  active_profile: ViewProfile;
  theme: ThemeMode;
  start_with_windows: boolean;
  minimize_to_tray: boolean;
  widget: WidgetSettings;
  retention: RetentionSettings;
  polling: PollingSettings;
  alerts: AlertThresholds;
}

export type ExportFormat = "Csv" | "Json" | "Html";

export interface ExportRedactionOptions {
  exclude_serial_numbers: boolean;
  exclude_hostname: boolean;
  exclude_volume_paths: boolean;
  exclude_process_names: boolean;
}

export interface ExportPreview {
  format: ExportFormat;
  content: string;
  redacted_fields: string[];
  suggested_filename: string;
}

export interface ExportSaveResult {
  path: string;
  bytes_written: number;
  redacted_fields: string[];
}
