import React, { useEffect, useMemo, useState } from "react";
import { Cpu, Info, Thermometer, Zap } from "lucide-react";
import {
  AvailabilityPill,
  HistoryChart,
  MetricCard,
  formatBytes,
  formatClockMhz,
  formatPercent,
  formatRelativeTime,
  formatTemp,
  formatWatts,
  unavailableLabel,
  type PageProps,
} from "../components";
import { getMetricHistory, isReadingAvailable } from "../lib/tauri";
import type { HealthStatus, HistoryPoint } from "../types/hardware";

const WINDOWS = [
  { label: "15m", mins: 15 },
  { label: "1h", mins: 60 },
  { label: "6h", mins: 360 },
];

export const CpuPage: React.FC<PageProps> = ({ snapshot, settings }) => {
  const [windowMins, setWindowMins] = useState<number>(15);
  const [history, setHistory] = useState<HistoryPoint[]>([]);

  useEffect(() => {
    let active = true;
    const now = Date.now();
    getMetricHistory({
      component: "Cpu",
      component_id: null,
      metric_name: "cpu_usage",
      start_ms: now - windowMins * 60_000,
      end_ms: now,
      max_points: 90,
    })
      .then((series) => {
        if (active) setHistory(series.points);
      })
      .catch(() => {
        if (active) setHistory([]);
      });
    return () => {
      active = false;
    };
  }, [windowMins]);

  // Append live sample cleanly to the chart series
  const liveHistory = useMemo(() => {
    if (!snapshot) return history;
    const reading = snapshot.cpu.total_usage_pct;
    const lastTs = history.length > 0 ? history[history.length - 1].timestamp_ms : 0;
    if (reading.timestamp_ms <= lastTs) return history;
    return [
      ...history.slice(-89),
      {
        timestamp_ms: reading.timestamp_ms,
        value: isReadingAvailable(reading) ? reading.value : null,
        min_value: null,
        max_value: null,
        availability: reading.availability,
      },
    ];
  }, [history, snapshot]);

  if (!snapshot) {
    return (
      <div className="page-container" style={{ padding: "1.5rem", opacity: 0.78 }}>
        Loading CPU telemetry…
      </div>
    );
  }

  const { cpu } = snapshot;
  const totalVal = isReadingAvailable(cpu.total_usage_pct) ? cpu.total_usage_pct.value : null;
  const cpuStatus: HealthStatus =
    totalVal === null
      ? "Unknown"
      : totalVal >= settings.alerts.cpu_high_pct
        ? "Warning"
        : totalVal >= Math.max(70, settings.alerts.cpu_high_pct - 15)
          ? "Attention"
          : "Normal";

  return (
    <div className="page-container" style={{ display: "flex", flexDirection: "column", gap: "1.15rem" }}>
      {/* CPU Identity Banner */}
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
            <Cpu size={19} color="#14b8a6" />
            <h2 style={{ margin: 0, fontSize: "1.1rem" }}>{cpu.model}</h2>
          </div>
          <div style={{ marginTop: "0.3rem", fontSize: "0.85rem", opacity: 0.8 }}>
            {cpu.cores} Physical Cores · {cpu.logical_processors} Logical Processors · Source: {cpu.source}
          </div>
        </div>
        <div style={{ display: "flex", alignItems: "center", gap: "0.6rem" }}>
          <AvailabilityPill availability={cpu.availability} source={cpu.source} />
          <span style={{ fontSize: "0.78rem", opacity: 0.72 }}>
            {formatRelativeTime(cpu.total_usage_pct.timestamp_ms)}
          </span>
        </div>
      </section>

      {/* Primary KPI Row */}
      <section
        style={{
          display: "grid",
          gridTemplateColumns: "repeat(auto-fit, minmax(210px, 1fr))",
          gap: "0.95rem",
        }}
      >
        <MetricCard
          title="Total Utilization"
          value={formatPercent(cpu.total_usage_pct.value, cpu.total_usage_pct.availability)}
          subtitle={`Alert threshold: ${settings.alerts.cpu_high_pct}%`}
          status={cpuStatus}
          availability={cpu.total_usage_pct.availability}
          source={cpu.total_usage_pct.source}
          timestampMs={cpu.total_usage_pct.timestamp_ms}
          accentColor="#14b8a6"
        />
        <MetricCard
          title="Clock Speed"
          value={formatClockMhz(cpu.clock_mhz.value, cpu.clock_mhz.availability)}
          subtitle="Current reported frequency"
          availability={cpu.clock_mhz.availability}
          source={cpu.clock_mhz.source}
          timestampMs={cpu.clock_mhz.timestamp_ms}
          accentColor="#38bdf8"
        />
        <MetricCard
          title="CPU Temperature"
          value={formatTemp(cpu.temperature_c.value, cpu.temperature_c.availability)}
          subtitle={
            isReadingAvailable(cpu.temperature_c)
              ? "Package / die reading"
              : cpu.temperature_c.note ?? "Requires supported sensor provider"
          }
          availability={cpu.temperature_c.availability}
          source={cpu.temperature_c.source}
          timestampMs={cpu.temperature_c.timestamp_ms}
          accentColor="#f59e0b"
        >
          {!isReadingAvailable(cpu.temperature_c) && (
            <div style={{ marginTop: "0.45rem" }}>
              <AvailabilityPill
                availability={cpu.temperature_c.availability}
                note={cpu.temperature_c.note}
              />
            </div>
          )}
        </MetricCard>
        <MetricCard
          title="Package Power"
          value={formatWatts(cpu.package_power_w.value, cpu.package_power_w.availability)}
          subtitle={
            isReadingAvailable(cpu.package_power_w)
              ? "Estimated CPU package draw"
              : cpu.package_power_w.note ?? "Not exposed by current provider"
          }
          availability={cpu.package_power_w.availability}
          source={cpu.package_power_w.source}
          timestampMs={cpu.package_power_w.timestamp_ms}
          accentColor="#a78bfa"
        >
          {!isReadingAvailable(cpu.package_power_w) && (
            <div style={{ marginTop: "0.45rem" }}>
              <AvailabilityPill
                availability={cpu.package_power_w.availability}
                note={cpu.package_power_w.note}
              />
            </div>
          )}
        </MetricCard>
      </section>

      {/* Utilization History Chart */}
      <section
        className="panel-card"
        style={{
          padding: "1rem 1.2rem",
          borderRadius: "12px",
          border: "1px solid var(--border-subtle, rgba(148,163,184,0.22))",
          background: "var(--bg-card, rgba(148,163,184,0.06))",
        }}
      >
        <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: "0.75rem", flexWrap: "wrap", gap: "0.5rem" }}>
          <strong style={{ fontSize: "0.95rem" }}>CPU Utilization History</strong>
          <div style={{ display: "flex", gap: "0.35rem" }}>
            {WINDOWS.map((w) => (
              <button
                key={w.mins}
                type="button"
                onClick={() => setWindowMins(w.mins)}
                style={{
                  padding: "0.28rem 0.65rem",
                  borderRadius: "6px",
                  border: "1px solid var(--border-subtle, rgba(148,163,184,0.28))",
                  background: windowMins === w.mins ? "var(--accent, #0d9488)" : "transparent",
                  color: windowMins === w.mins ? "#ffffff" : "inherit",
                  cursor: "pointer",
                  fontSize: "0.78rem",
                  fontWeight: 600,
                }}
              >
                {w.label}
              </button>
            ))}
          </div>
        </div>
        <HistoryChart
          data={liveHistory}
          unit="%"
          color="#14b8a6"
          height={210}
          limitValue={settings.alerts.cpu_high_pct}
          emptyMessage="Waiting for CPU history samples..."
        />
      </section>

      {/* Per-Core Utilization Grid */}
      <section
        className="panel-card"
        style={{
          padding: "1rem 1.2rem",
          borderRadius: "12px",
          border: "1px solid var(--border-subtle, rgba(148,163,184,0.22))",
          background: "var(--bg-card, rgba(148,163,184,0.06))",
        }}
      >
        <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: "0.75rem" }}>
          <strong style={{ fontSize: "0.95rem" }}>Per-Core Utilization ({cpu.per_core_usage_pct.length} reported)</strong>
          <span style={{ fontSize: "0.78rem", opacity: 0.72 }}>Polling every {settings.polling.cpu_ram_secs}s</span>
        </div>
        {cpu.per_core_usage_pct.length === 0 ? (
          <p style={{ margin: 0, fontSize: "0.85rem", opacity: 0.75 }}>
            Per-core utilization breakdown is currently unavailable.
          </p>
        ) : (
          <div
            style={{
              display: "grid",
              gridTemplateColumns: "repeat(auto-fill, minmax(150px, 1fr))",
              gap: "0.65rem",
            }}
          >
            {cpu.per_core_usage_pct.map((core, idx) => {
              const avail = isReadingAvailable(core);
              const pct = avail ? Math.max(0, Math.min(100, core.value ?? 0)) : 0;
              const barColor =
                pct >= settings.alerts.cpu_high_pct
                  ? "#ef4444"
                  : pct >= 70
                    ? "#f59e0b"
                    : "#14b8a6";
              return (
                <div
                  key={idx}
                  style={{
                    padding: "0.6rem 0.75rem",
                    borderRadius: "8px",
                    border: "1px solid var(--border-subtle, rgba(148,163,184,0.18))",
                    background: "var(--bg-surface-elevated, rgba(148,163,184,0.04))",
                  }}
                >
                  <div style={{ display: "flex", justifyContent: "space-between", fontSize: "0.8rem", marginBottom: "0.35rem" }}>
                    <span style={{ opacity: 0.8 }}>Core {idx}</span>
                    <strong style={{ fontVariantNumeric: "tabular-nums" }}>
                      {avail ? formatPercent(core.value, core.availability) : unavailableLabel(core.availability)}
                    </strong>
                  </div>
                  <div
                    style={{
                      height: "6px",
                      borderRadius: "999px",
                      background: "rgba(148, 163, 184, 0.22)",
                      overflow: "hidden",
                    }}
                  >
                    {avail && (
                      <div
                        style={{
                          width: `${pct}%`,
                          height: "100%",
                          background: barColor,
                          transition: "width 250ms ease",
                        }}
                      />
                    )}
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </section>

      {/* Top Processes Table */}
      <section
        className="panel-card"
        style={{
          padding: "1rem 1.2rem",
          borderRadius: "12px",
          border: "1px solid var(--border-subtle, rgba(148,163,184,0.22))",
          background: "var(--bg-card, rgba(148,163,184,0.06))",
        }}
      >
        <strong style={{ fontSize: "0.95rem", display: "block", marginBottom: "0.75rem" }}>
          Top Processes by CPU Usage
        </strong>
        {cpu.top_processes.length === 0 ? (
          <p style={{ margin: 0, fontSize: "0.85rem", opacity: 0.75 }}>
            No per-process CPU usage data was returned in this sample.
          </p>
        ) : (
          <div style={{ overflowX: "auto" }}>
            <table style={{ width: "100%", borderCollapse: "collapse", fontSize: "0.85rem" }}>
              <thead>
                <tr style={{ textAlign: "left", borderBottom: "1px solid var(--border-subtle, rgba(148,163,184,0.25))", opacity: 0.78 }}>
                  <th style={{ padding: "0.5rem 0.6rem" }}>Process</th>
                  <th style={{ padding: "0.5rem 0.6rem" }}>PID</th>
                  <th style={{ padding: "0.5rem 0.6rem", textAlign: "right" }}>CPU %</th>
                  <th style={{ padding: "0.5rem 0.6rem", textAlign: "right" }}>Memory</th>
                </tr>
              </thead>
              <tbody>
                {cpu.top_processes.map((proc) => (
                  <tr
                    key={proc.pid}
                    style={{ borderBottom: "1px solid var(--border-subtle, rgba(148,163,184,0.14))" }}
                  >
                    <td style={{ padding: "0.55rem 0.6rem", fontWeight: 500 }}>{proc.name}</td>
                    <td style={{ padding: "0.55rem 0.6rem", fontVariantNumeric: "tabular-nums", opacity: 0.75 }}>
                      {proc.pid}
                    </td>
                    <td style={{ padding: "0.55rem 0.6rem", textAlign: "right", fontVariantNumeric: "tabular-nums", fontWeight: 600 }}>
                      {proc.cpu_usage_pct !== null ? `${proc.cpu_usage_pct.toFixed(1)}%` : "Unavailable"}
                    </td>
                    <td style={{ padding: "0.55rem 0.6rem", textAlign: "right", fontVariantNumeric: "tabular-nums" }}>
                      {formatBytes(proc.memory_bytes)}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </section>

      {/* Sustained Load Explanation Note */}
      <section
        style={{
          padding: "0.9rem 1.15rem",
          borderRadius: "12px",
          border: "1px solid var(--border-subtle, rgba(148,163,184,0.22))",
          background: "var(--bg-surface-elevated, rgba(148,163,184,0.05))",
          display: "flex",
          alignItems: "flex-start",
          gap: "0.65rem",
          fontSize: "0.84rem",
          lineHeight: 1.5,
        }}
      >
        <Info size={16} color="#14b8a6" style={{ marginTop: "2px", flexShrink: 0 }} />
        <div>
          <strong>Sustained Load Detection:</strong> Brief single-sample CPU spikes during app launches or builds are
          normal and do not trigger alerts. HardwareScope flags sustained CPU load only when utilization stays at or
          above <strong>{settings.alerts.cpu_high_pct}%</strong> for at least{" "}
          <strong>{settings.alerts.cpu_high_duration_secs} seconds</strong> (with a{" "}
          <strong>{settings.alerts.cooldown_secs}s</strong> alert cooldown).{" "}
          {!isReadingAvailable(cpu.temperature_c) && (
            <span style={{ display: "inline-flex", alignItems: "center", gap: "0.25rem" }}>
              <Thermometer size={13} /> CPU die temperature is currently{" "}
              <strong>{unavailableLabel(cpu.temperature_c.availability)}</strong> and never substituted with 0 °C.
            </span>
          )}{" "}
          {!isReadingAvailable(cpu.package_power_w) && (
            <span style={{ display: "inline-flex", alignItems: "center", gap: "0.25rem" }}>
              <Zap size={13} /> CPU package power is{" "}
              <strong>{unavailableLabel(cpu.package_power_w.availability)}</strong>.
            </span>
          )}
        </div>
      </section>
    </div>
  );
};
