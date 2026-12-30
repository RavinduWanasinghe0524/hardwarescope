import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(),
}));

import {
  PREVIEW_SOURCE,
  compareSessions,
  createDefaultRedactionOptions,
  createDefaultSettings,
  formatMetricReading,
  generateExportPreview,
  getExplainReport,
  getLiveSnapshot,
  getSettings,
  isReadingAvailable,
  isTauriRuntime,
  updateSettings,
} from "../lib/tauri";
import type { HealthStatus, MetricReading } from "../types/hardware";

const VALID_HEALTH_STATES: HealthStatus[] = ["Normal", "Attention", "Warning", "Unknown"];

describe("HardwareScope Browser Preview Adapter", () => {
  beforeEach(async () => {
    if (typeof window !== "undefined" && window.localStorage) {
      window.localStorage.clear();
    }
    await updateSettings(createDefaultSettings());
  });

  it("runs in Browser Preview Mode when __TAURI_INTERNALS__ is absent", () => {
    expect(isTauriRuntime()).toBe(false);
  });

  it("getLiveSnapshot returns honest preview telemetry without zero-substituting missing sensors", async () => {
    const snap = await getLiveSnapshot();

    expect(snap.timestamp_ms).toBeGreaterThan(0);
    expect(snap.cpu.source).toBe(PREVIEW_SOURCE);
    expect(snap.cpu.total_usage_pct.availability).toBe("Available");
    expect(snap.cpu.total_usage_pct.value).not.toBeNull();

    // Unavailable/permission-restricted sensors must have value: null (never 0)
    expect(snap.cpu.temperature_c.availability).toBe("PermissionRequired");
    expect(snap.cpu.temperature_c.value).toBeNull();

    const fanSensors = snap.sensors.filter((s) => s.category === "Fan");
    expect(fanSensors.length).toBeGreaterThan(0);
    for (const fan of fanSensors) {
      expect(fan.availability).not.toBe("Available");
      expect(fan.value).toBeNull();
    }

    // Drives use strictly 4-state health classification
    expect(snap.drives.length).toBeGreaterThan(0);
    for (const drive of snap.drives) {
      expect(VALID_HEALTH_STATES).toContain(drive.health_status);
      expect(drive.health_reason.length).toBeGreaterThan(0);
    }

    // Battery capacity health equals (full / design) * 100 rounded to 1 decimal
    if (
      snap.battery.present &&
      snap.battery.design_capacity_mwh.value &&
      snap.battery.full_charge_capacity_mwh.value
    ) {
      const expectedHealth =
        Math.round(
          (snap.battery.full_charge_capacity_mwh.value /
            snap.battery.design_capacity_mwh.value) *
            1000,
        ) / 10;
      expect(snap.battery.capacity_health_pct.value).toBe(expectedHealth);
    }
  });

  it("getExplainReport separates Workload and HardwareHealth insights with evidence and non-causal wording", async () => {
    const report = await getExplainReport(60);

    expect(report.window_minutes).toBe(60);
    expect(report.summary.length).toBeGreaterThan(0);
    expect(report.insights.length).toBeGreaterThan(0);

    const categories = new Set(report.insights.map((i) => i.category));
    expect(categories.has("Workload")).toBe(true);
    expect(categories.has("HardwareHealth")).toBe(true);

    for (const insight of report.insights) {
      expect(insight.time_range.length).toBeGreaterThan(0);
      expect(insight.evidence.length).toBeGreaterThan(0);
      expect(insight.explanation.toLowerCase()).not.toContain("caused battery drain");
    }
  });

  it("generateExportPreview redacts serial numbers and hostname by default across JSON, HTML, and CSV", async () => {
    const defaults = createDefaultRedactionOptions();
    expect(defaults.exclude_serial_numbers).toBe(true);
    expect(defaults.exclude_hostname).toBe(true);

    const snap = await getLiveSnapshot();
    const knownSerials = snap.drives
      .map((d) => d.serial_number)
      .filter((s): s is string => Boolean(s));
    expect(knownSerials.length).toBeGreaterThan(0);

    // JSON default export
    const jsonPreview = await generateExportPreview("Json");
    expect(jsonPreview.format).toBe("Json");
    expect(jsonPreview.redacted_fields).toContain("serial_number");
    expect(jsonPreview.redacted_fields).toContain("hostname");
    expect(jsonPreview.suggested_filename.endsWith(".json")).toBe(true);
    for (const serial of knownSerials) {
      expect(jsonPreview.content).not.toContain(serial);
    }
    const parsed = JSON.parse(jsonPreview.content) as {
      hostname: string;
      snapshot: { drives: Array<{ serial_number: string | null }> };
    };
    expect(parsed.hostname).toBe("[REDACTED]");
    for (const drive of parsed.snapshot.drives) {
      expect(drive.serial_number).toBeNull();
    }

    // HTML default export
    const htmlPreview = await generateExportPreview("Html");
    expect(htmlPreview.content).toContain("[REDACTED]");
    for (const serial of knownSerials) {
      expect(htmlPreview.content).not.toContain(serial);
    }

    // CSV default export
    const csvPreview = await generateExportPreview("Csv");
    expect(csvPreview.content.split("\n")[0]).toBe(
      "component,name,metric,value,unit,availability,source",
    );
    for (const serial of knownSerials) {
      expect(csvPreview.content).not.toContain(serial);
    }
  });

  it("generateExportPreview respects explicit opt-out and optional volume/process redaction", async () => {
    const unredacted = await generateExportPreview("Json", {
      exclude_serial_numbers: false,
      exclude_hostname: false,
      exclude_volume_paths: false,
      exclude_process_names: false,
    });
    expect(unredacted.redacted_fields).toEqual([]);
    expect(unredacted.content).toContain("DESKTOP-PREVIEW");
    expect(unredacted.content).toContain("S6Z2NX0T912345P");

    const strictRedacted = await generateExportPreview("Json", {
      exclude_serial_numbers: true,
      exclude_hostname: true,
      exclude_volume_paths: true,
      exclude_process_names: true,
    });
    expect(strictRedacted.redacted_fields).toEqual([
      "serial_number",
      "hostname",
      "volume_mount_points",
      "process_names",
    ]);
    expect(strictRedacted.content).not.toContain("Code.exe");
    expect(strictRedacted.content).not.toContain("C:\\\\");
    expect(strictRedacted.content).toContain("Volume-1");
    expect(strictRedacted.content).toContain("process-1");
  });

  it("compareSessions returns requested labels, accurate deltas, and null discharge delta for AC comparison", async () => {
    const now = Date.now();
    const res = await compareSessions({
      label_a: "Morning Battery",
      start_a_ms: now - 7_200_000,
      end_a_ms: now - 3_600_000,
      label_b: "Afternoon AC",
      start_b_ms: now - 3_600_000,
      end_b_ms: now,
    });

    expect(res.session_a.label).toBe("Morning Battery");
    expect(res.session_b.label).toBe("Afternoon AC");
    expect(res.cpu_delta_pct).toBe(
      Math.round(((res.session_b.avg_cpu_pct ?? 0) - (res.session_a.avg_cpu_pct ?? 0)) * 10) / 10,
    );
    expect(res.ram_delta_pct).toBe(
      Math.round(((res.session_b.avg_ram_pct ?? 0) - (res.session_a.avg_ram_pct ?? 0)) * 10) / 10,
    );
    expect(res.gpu_delta_pct).toBe(
      Math.round(((res.session_b.avg_gpu_pct ?? 0) - (res.session_a.avg_gpu_pct ?? 0)) * 10) / 10,
    );
    expect(res.session_b.avg_discharge_w).toBeNull();
    expect(res.discharge_delta_w).toBeNull();
    expect(res.notes.length).toBeGreaterThan(0);
  });

  it("updateSettings persists changes and getSettings returns them", async () => {
    const base = createDefaultSettings();
    const updated = {
      ...base,
      active_profile: "Gaming" as const,
      theme: "Light" as const,
      retention: {
        raw_hours: 48,
        minute_days: 14,
        hourly_days: 180,
      },
      widget: {
        ...base.widget,
        enabled: true,
        locked: true,
        opacity: 0.8,
        metrics: ["cpu_usage", "gpu_usage", "gpu_temp", "drive_temp"],
      },
    };

    const saved = await updateSettings(updated);
    expect(saved).toEqual(updated);

    const reloaded = await getSettings();
    expect(reloaded.active_profile).toBe("Gaming");
    expect(reloaded.theme).toBe("Light");
    expect(reloaded.retention.raw_hours).toBe(48);
    expect(reloaded.widget.locked).toBe(true);
    expect(reloaded.widget.metrics).toEqual([
      "cpu_usage",
      "gpu_usage",
      "gpu_temp",
      "drive_temp",
    ]);
  });

  it("isReadingAvailable and formatMetricReading distinguish genuine 0 from missing readings", () => {
    const zeroAvailable: MetricReading = {
      value: 0,
      unit: "count",
      timestamp_ms: Date.now(),
      source: PREVIEW_SOURCE,
      availability: "Available",
      note: null,
    };
    const missingPerm: MetricReading = {
      value: null,
      unit: "°C",
      timestamp_ms: Date.now(),
      source: PREVIEW_SOURCE,
      availability: "PermissionRequired",
      note: "Elevation needed",
    };
    const corruptedZeroUnsupported: MetricReading = {
      value: 0,
      unit: "RPM",
      timestamp_ms: Date.now(),
      source: PREVIEW_SOURCE,
      availability: "Unsupported",
      note: null,
    };

    expect(isReadingAvailable(zeroAvailable)).toBe(true);
    expect(formatMetricReading(zeroAvailable)).toBe("0 count");

    expect(isReadingAvailable(missingPerm)).toBe(false);
    expect(formatMetricReading(missingPerm)).toBe("Permission required");

    expect(isReadingAvailable(corruptedZeroUnsupported)).toBe(false);
    expect(formatMetricReading(corruptedZeroUnsupported)).toBe("Unsupported");
  });
});
