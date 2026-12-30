import React, { useEffect, useState } from "react";
import { AlertTriangle, Battery, BatteryCharging, Info, Plug, Zap } from "lucide-react";
import {
  AvailabilityPill,
  HistoryChart,
  MetricCard,
  StatusBadge,
  formatDurationMinutes,
  formatPercent,
  formatRelativeTime,
  formatWatts,
  unavailableLabel,
  type PageProps,
} from "../components";
import { getMetricHistory, isReadingAvailable } from "../lib/tauri";
import type { Availability, HealthStatus, HistoryPoint } from "../types/hardware";

function formatMwh(val: number | null | undefined, availability: Availability): string {
  if (availability !== "Available" || val === null || val === undefined || !Number.isFinite(val)) {
    return unavailableLabel(availability);
  }
  return `${Math.round(val).toLocaleString()} mWh`;
}

export const BatteryPage: React.FC<PageProps> = ({ snapshot, settings }) => {
  const [dischargeHistory, setDischargeHistory] = useState<HistoryPoint[]>([]);
  const [cpuHistory, setCpuHistory] = useState<HistoryPoint[]>([]);

  useEffect(() => {
    let active = true;
    const now = Date.now();
    const startMs = now - 60 * 60_000;
    Promise.all([
      getMetricHistory({
        component: "Battery",
        component_id: null,
        metric_name: "battery_discharge",
        start_ms: startMs,
        end_ms: now,
        max_points: 90,
      }),
      getMetricHistory({
        component: "Cpu",
        component_id: null,
        metric_name: "cpu_usage",
        start_ms: startMs,
        end_ms: now,
        max_points: 90,
      }),
    ])
      .then(([dSeries, cSeries]) => {
        if (!active) return;
        setDischargeHistory(dSeries.points);
        setCpuHistory(cSeries.points);
      })
      .catch(() => {
        if (!active) return;
        setDischargeHistory([]);
        setCpuHistory([]);
      });
    return () => {
      active = false;
    };
  }, []);

  if (!snapshot) {
    return (
      <div className="page-container" style={{ padding: "1.5rem", opacity: 0.78 }}>
        Loading battery &amp; power telemetry…
      </div>
    );
  }

  const { battery, power, cpu, gpus } = snapshot;

  const powerSummaryPanel = (
    <section
      className="panel-card"
      style={{
        padding: "1.05rem 1.2rem",
        borderRadius: "12px",
        border: "1px solid var(--border-subtle, rgba(148,163,184,0.22))",
        background: "var(--bg-card, rgba(148,163,184,0.06))",
        display: "flex",
        flexDirection: "column",
        gap: "0.75rem",
      }}
    >
      <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", flexWrap: "wrap", gap: "0.5rem" }}>
        <strong style={{ fontSize: "0.95rem", display: "inline-flex", alignItems: "center", gap: "0.45rem" }}>
          <Zap size={16} color="#22c55e" />
          Power Summary (Component &amp; System Draw)
        </strong>
        <span style={{ fontSize: "0.8rem", opacity: 0.78 }}>
          Power Source: <strong>{power.power_source}</strong>
        </span>
      </div>

      <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(200px, 1fr))", gap: "0.8rem" }}>
        <div style={{ padding: "0.75rem 0.9rem", borderRadius: "10px", background: "var(--bg-surface-elevated, rgba(148,163,184,0.05))" }}>
          <div style={{ fontSize: "0.76rem", opacity: 0.75 }}>Total Battery Discharge</div>
          <div style={{ fontSize: "1.1rem", fontWeight: 700, fontVariantNumeric: "tabular-nums", marginTop: "0.2rem" }}>
            {battery.present
              ? formatWatts(power.battery_discharge_w.value, power.battery_discharge_w.availability)
              : "Not applicable (AC-only)"}
          </div>
          {battery.present && !isReadingAvailable(power.battery_discharge_w) && (
            <div style={{ marginTop: "0.35rem" }}>
              <AvailabilityPill
                availability={power.battery_discharge_w.availability}
                note={power.battery_discharge_w.note}
              />
            </div>
          )}
        </div>

        <div style={{ padding: "0.75rem 0.9rem", borderRadius: "10px", background: "var(--bg-surface-elevated, rgba(148,163,184,0.05))" }}>
          <div style={{ fontSize: "0.76rem", opacity: 0.75 }}>CPU Package Power</div>
          <div style={{ fontSize: "1.1rem", fontWeight: 700, fontVariantNumeric: "tabular-nums", marginTop: "0.2rem" }}>
            {formatWatts(power.cpu_package_w.value, power.cpu_package_w.availability)}
          </div>
          {!isReadingAvailable(power.cpu_package_w) && (
            <div style={{ marginTop: "0.35rem" }}>
              <AvailabilityPill availability={power.cpu_package_w.availability} note={power.cpu_package_w.note} />
            </div>
          )}
        </div>

        <div style={{ padding: "0.75rem 0.9rem", borderRadius: "10px", background: "var(--bg-surface-elevated, rgba(148,163,184,0.05))" }}>
          <div style={{ fontSize: "0.76rem", opacity: 0.75 }}>Supported GPU Total Power</div>
          <div style={{ fontSize: "1.1rem", fontWeight: 700, fontVariantNumeric: "tabular-nums", marginTop: "0.2rem" }}>
            {formatWatts(power.gpu_total_w.value, power.gpu_total_w.availability)}
          </div>
          {!isReadingAvailable(power.gpu_total_w) && (
            <div style={{ marginTop: "0.35rem" }}>
              <AvailabilityPill availability={power.gpu_total_w.availability} note={power.gpu_total_w.note} />
            </div>
          )}
        </div>
      </div>

      <div
        style={{
          padding: "0.65rem 0.85rem",
          borderRadius: "8px",
          background: "rgba(56, 189, 248, 0.08)",
          border: "1px solid rgba(56, 189, 248, 0.25)",
          fontSize: "0.82rem",
          display: "flex",
          alignItems: "flex-start",
          gap: "0.5rem",
          lineHeight: 1.45,
        }}
      >
        <Info size={15} color="#38bdf8" style={{ marginTop: "2px", flexShrink: 0 }} />
        <span>
          <strong>Power Overlap &amp; Coverage Disclaimer:</strong> {power.overlap_note}
        </span>
      </div>
    </section>
  );

  // Clean Desktop / AC-only state
  if (!battery.present) {
    return (
      <div className="page-container" style={{ display: "flex", flexDirection: "column", gap: "1.15rem" }}>
        <section
          className="panel-card"
          style={{
            padding: "2rem 1.5rem",
            borderRadius: "12px",
            border: "1px solid var(--border-subtle, rgba(148,163,184,0.22))",
            background: "var(--bg-card, rgba(148,163,184,0.06))",
            display: "flex",
            flexDirection: "column",
            alignItems: "flex-start",
            gap: "0.6rem",
          }}
        >
          <div style={{ display: "flex", alignItems: "center", gap: "0.6rem" }}>
            <Plug size={22} color="#14b8a6" />
            <h2 style={{ margin: 0, fontSize: "1.12rem" }}>No battery detected — desktop / AC-only system</h2>
          </div>
          <p style={{ margin: 0, fontSize: "0.88rem", opacity: 0.82, maxWidth: "66ch", lineHeight: 1.5 }}>
            Windows reports no installed battery on this machine. Battery charge, cycle count, and capacity wear metrics
            are omitted rather than showing placeholder zeros. Supported CPU and GPU component power readings remain
            available below.
          </p>
          <div style={{ display: "flex", gap: "0.6rem", marginTop: "0.25rem", fontSize: "0.8rem", opacity: 0.78 }}>
            <span>Power Source: <strong>{battery.power_source}</strong></span>
            <span>·</span>
            <span>Source: {battery.source}</span>
          </div>
        </section>

        {powerSummaryPanel}
      </div>
    );
  }

  const healthVal = isReadingAvailable(battery.capacity_health_pct) ? battery.capacity_health_pct.value : null;
  const healthStatus: HealthStatus = battery.inconsistent_reading
    ? "Attention"
    : healthVal === null
      ? "Unknown"
      : healthVal < 70
        ? "Warning"
        : healthVal < 82
          ? "Attention"
          : "Normal";

  const dischargeVal = isReadingAvailable(battery.discharge_rate_w) ? battery.discharge_rate_w.value : null;
  const dischargeStatus: HealthStatus =
    dischargeVal === null
      ? "Unknown"
      : dischargeVal >= settings.alerts.battery_drain_high_w
        ? "Attention"
        : "Normal";

  const dedicatedGpu = gpus.find((g) => !g.is_integrated) ?? gpus[0] ?? null;

  return (
    <div className="page-container" style={{ display: "flex", flexDirection: "column", gap: "1.15rem" }}>
      {/* Header Banner */}
      <section
        className="panel-card"
        style={{
          padding: "1.05rem 1.25rem",
          borderRadius: "12px",
          border: "1px solid var(--border-subtle, rgba(148,163,184,0.22))",
          background: "var(--bg-card, rgba(148,163,184,0.06))",
          display: "flex",
          flexWrap: "wrap",
          justifyContent: "space-between",
          alignItems: "center",
          gap: "0.75rem",
        }}
      >
        <div>
          <div style={{ display: "flex", alignItems: "center", gap: "0.55rem", flexWrap: "wrap" }}>
            {battery.charging_state === "Charging" ? (
              <BatteryCharging size={20} color="#22c55e" />
            ) : (
              <Battery size={20} color="#22c55e" />
            )}
            <h2 style={{ margin: 0, fontSize: "1.1rem" }}>
              Battery — {formatPercent(battery.charge_pct.value, battery.charge_pct.availability)}
            </h2>
            <span
              style={{
                fontSize: "0.74rem",
                fontWeight: 700,
                padding: "0.16rem 0.55rem",
                borderRadius: "999px",
                background:
                  battery.power_source === "Ac" ? "rgba(34, 197, 94, 0.16)" : "rgba(245, 158, 11, 0.16)",
                color: battery.power_source === "Ac" ? "#22c55e" : "#f59e0b",
              }}
            >
              {battery.power_source === "Ac" ? "AC Power" : battery.power_source === "Battery" ? "On Battery (DC)" : "Unknown Source"} ·{" "}
              {battery.charging_state}
            </span>
          </div>
          <div style={{ marginTop: "0.3rem", fontSize: "0.84rem", opacity: 0.8 }}>
            Source: {battery.source} · Poll interval: every {settings.polling.battery_secs}s · Updated{" "}
            {formatRelativeTime(battery.charge_pct.timestamp_ms)}
          </div>
        </div>
        <StatusBadge status={healthStatus} label={healthVal !== null ? `${healthVal.toFixed(1)}% Capacity` : "Health Unknown"} />
      </section>

      {/* Inconsistent Reading Warning Banner */}
      {(battery.inconsistent_reading || battery.note) && (
        <section
          role="alert"
          style={{
            padding: "0.9rem 1.15rem",
            borderRadius: "12px",
            border: "1px solid rgba(245, 158, 11, 0.45)",
            background: "rgba(245, 158, 11, 0.1)",
            display: "flex",
            alignItems: "flex-start",
            gap: "0.6rem",
            fontSize: "0.84rem",
            lineHeight: 1.45,
          }}
        >
          <AlertTriangle size={17} color="#f59e0b" style={{ marginTop: "2px", flexShrink: 0 }} />
          <div>
            <strong>
              {battery.inconsistent_reading
                ? "Inconsistent Battery Firmware Reading Flagged:"
                : "Battery Telemetry Note:"}
            </strong>{" "}
            {battery.note ??
              "Reported full-charge capacity appears inconsistent with design capacity (for example, exceeding design capacity or fluctuating abruptly). A battery gauge recalibration may be needed."}
          </div>
        </section>
      )}

      {/* Primary KPI Row */}
      <section
        style={{
          display: "grid",
          gridTemplateColumns: "repeat(auto-fit, minmax(210px, 1fr))",
          gap: "0.95rem",
        }}
      >
        <MetricCard
          title="Charge Level"
          value={formatPercent(battery.charge_pct.value, battery.charge_pct.availability)}
          subtitle={`${battery.charging_state} (${battery.power_source})`}
          availability={battery.charge_pct.availability}
          source={battery.source}
          timestampMs={battery.charge_pct.timestamp_ms}
          accentColor="#22c55e"
        />
        <MetricCard
          title="Estimated Time Remaining"
          value={
            isReadingAvailable(battery.remaining_minutes)
              ? formatDurationMinutes(battery.remaining_minutes.value)
              : unavailableLabel(battery.remaining_minutes.availability)
          }
          subtitle={battery.power_source === "Ac" ? "Connected to AC adapter" : "OS runtime estimate"}
          availability={battery.remaining_minutes.availability}
          source={battery.remaining_minutes.source}
          accentColor="#14b8a6"
        />
        <MetricCard
          title="Discharge Rate"
          value={formatWatts(battery.discharge_rate_w.value, battery.discharge_rate_w.availability)}
          subtitle={`High drain threshold: ${settings.alerts.battery_drain_high_w} W`}
          status={dischargeStatus}
          availability={battery.discharge_rate_w.availability}
          source={battery.discharge_rate_w.source}
          accentColor="#f59e0b"
        />
        <MetricCard
          title="Estimated Capacity Health"
          value={formatPercent(battery.capacity_health_pct.value, battery.capacity_health_pct.availability)}
          subtitle="Full-charge / Design capacity × 100"
          status={healthStatus}
          availability={battery.capacity_health_pct.availability}
          source={battery.capacity_health_pct.source}
          accentColor="#38bdf8"
        />
      </section>

      {/* Design vs Full-Charge Capacity & Cycle Count */}
      <section
        className="panel-card"
        style={{
          padding: "1.05rem 1.2rem",
          borderRadius: "12px",
          border: "1px solid var(--border-subtle, rgba(148,163,184,0.22))",
          background: "var(--bg-card, rgba(148,163,184,0.06))",
          display: "flex",
          flexDirection: "column",
          gap: "0.75rem",
        }}
      >
        <strong style={{ fontSize: "0.95rem" }}>Capacity Health &amp; Wear Details</strong>
        <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(180px, 1fr))", gap: "0.8rem", fontSize: "0.84rem" }}>
          <div style={{ padding: "0.7rem 0.85rem", borderRadius: "8px", background: "var(--bg-surface-elevated, rgba(148,163,184,0.05))" }}>
            <div style={{ fontSize: "0.75rem", opacity: 0.72 }}>Design Capacity</div>
            <div style={{ fontWeight: 700, marginTop: "0.2rem", fontVariantNumeric: "tabular-nums" }}>
              {formatMwh(battery.design_capacity_mwh.value, battery.design_capacity_mwh.availability)}
            </div>
          </div>
          <div style={{ padding: "0.7rem 0.85rem", borderRadius: "8px", background: "var(--bg-surface-elevated, rgba(148,163,184,0.05))" }}>
            <div style={{ fontSize: "0.75rem", opacity: 0.72 }}>Full-Charge Capacity</div>
            <div style={{ fontWeight: 700, marginTop: "0.2rem", fontVariantNumeric: "tabular-nums" }}>
              {formatMwh(battery.full_charge_capacity_mwh.value, battery.full_charge_capacity_mwh.availability)}
            </div>
          </div>
          <div style={{ padding: "0.7rem 0.85rem", borderRadius: "8px", background: "var(--bg-surface-elevated, rgba(148,163,184,0.05))" }}>
            <div style={{ fontSize: "0.75rem", opacity: 0.72 }}>Charge Cycle Count</div>
            <div style={{ fontWeight: 700, marginTop: "0.2rem", fontVariantNumeric: "tabular-nums" }}>
              {isReadingAvailable(battery.cycle_count) ? (
                `${Math.round(battery.cycle_count.value ?? 0).toLocaleString()} cycles`
              ) : (
                <AvailabilityPill availability={battery.cycle_count.availability} note={battery.cycle_count.note} />
              )}
            </div>
          </div>
        </div>
        {healthVal !== null && (
          <div>
            <div style={{ display: "flex", justifyContent: "space-between", fontSize: "0.8rem", marginBottom: "0.35rem" }}>
              <span>Retained Full-Charge Capacity</span>
              <strong style={{ fontVariantNumeric: "tabular-nums" }}>{healthVal.toFixed(1)}%</strong>
            </div>
            <div style={{ height: "9px", borderRadius: "999px", background: "rgba(148,163,184,0.2)", overflow: "hidden" }}>
              <div
                style={{
                  width: `${Math.max(0, Math.min(100, healthVal))}%`,
                  height: "100%",
                  background: healthVal < 70 ? "#ef4444" : healthVal < 82 ? "#f59e0b" : "#22c55e",
                }}
              />
            </div>
          </div>
        )}
      </section>

      {/* Discharge vs CPU/GPU Activity Correlation (Strictly Correlation, Never Causation) */}
      <section
        className="panel-card"
        style={{
          padding: "1.05rem 1.2rem",
          borderRadius: "12px",
          border: "1px solid var(--border-subtle, rgba(148,163,184,0.22))",
          background: "var(--bg-card, rgba(148,163,184,0.06))",
          display: "flex",
          flexDirection: "column",
          gap: "0.85rem",
        }}
      >
        <div>
          <strong style={{ fontSize: "0.95rem" }}>Battery Discharge vs CPU / GPU Activity (Observed Correlation)</strong>
          <p style={{ margin: "0.35rem 0 0", fontSize: "0.82rem", opacity: 0.82, lineHeight: 1.5 }}>
            <strong>Observed correlation only:</strong> Elevated battery discharge often coincides with CPU or dedicated
            GPU utilization, display brightness, radios, or thermal fan load. HardwareScope reports time-aligned
            activity and never claims that a specific application caused battery drain.
          </p>
        </div>

        <div style={{ display: "flex", flexWrap: "wrap", gap: "0.75rem", fontSize: "0.83rem" }}>
          <span style={{ padding: "0.4rem 0.75rem", borderRadius: "8px", background: "var(--bg-surface-elevated, rgba(148,163,184,0.06))" }}>
            Live Discharge: <strong>{formatWatts(battery.discharge_rate_w.value, battery.discharge_rate_w.availability)}</strong>
          </span>
          <span style={{ padding: "0.4rem 0.75rem", borderRadius: "8px", background: "var(--bg-surface-elevated, rgba(148,163,184,0.06))" }}>
            Live CPU Load: <strong>{formatPercent(cpu.total_usage_pct.value, cpu.total_usage_pct.availability)}</strong>
          </span>
          {dedicatedGpu && (
            <span style={{ padding: "0.4rem 0.75rem", borderRadius: "8px", background: "var(--bg-surface-elevated, rgba(148,163,184,0.06))" }}>
              {dedicatedGpu.name}:{" "}
              <strong>{formatPercent(dedicatedGpu.utilization_pct.value, dedicatedGpu.utilization_pct.availability)}</strong>
            </span>
          )}
        </div>

        <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(280px, 1fr))", gap: "1rem" }}>
          <HistoryChart
            title="Battery Discharge Rate (W) — Last 1h"
            data={dischargeHistory}
            unit="W"
            color="#f59e0b"
            height={190}
            limitValue={settings.alerts.battery_drain_high_w}
            emptyMessage="No battery discharge history recorded in the last hour."
          />
          <HistoryChart
            title="Observed CPU Utilization (%) — Last 1h"
            data={cpuHistory}
            unit="%"
            color="#14b8a6"
            height={190}
            emptyMessage="No CPU utilization history recorded in the last hour."
          />
        </div>
      </section>

      {/* Power Summary Panel */}
      {powerSummaryPanel}
    </div>
  );
};
