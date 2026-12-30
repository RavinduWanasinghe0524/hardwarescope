import React, { useEffect, useMemo, useState } from "react";
import { Info, MemoryStick } from "lucide-react";
import {
  AvailabilityPill,
  HistoryChart,
  MetricCard,
  StatusBadge,
  formatBytes,
  formatClockMhz,
  formatPercent,
  formatRelativeTime,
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

export const RamPage: React.FC<PageProps> = ({ snapshot, settings }) => {
  const [windowMins, setWindowMins] = useState<number>(15);
  const [history, setHistory] = useState<HistoryPoint[]>([]);

  useEffect(() => {
    let active = true;
    const now = Date.now();
    getMetricHistory({
      component: "Ram",
      component_id: null,
      metric_name: "ram_usage",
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

  const liveHistory = useMemo(() => {
    if (!snapshot) return history;
    const r = snapshot.ram.usage_pct;
    const lastTs = history.length > 0 ? history[history.length - 1].timestamp_ms : 0;
    if (r.timestamp_ms <= lastTs) return history;
    return [
      ...history.slice(-89),
      {
        timestamp_ms: r.timestamp_ms,
        value: isReadingAvailable(r) ? r.value : null,
        min_value: null,
        max_value: null,
        availability: r.availability,
      },
    ];
  }, [history, snapshot]);

  if (!snapshot) {
    return (
      <div className="page-container" style={{ padding: "1.5rem", opacity: 0.78 }}>
        Loading memory telemetry…
      </div>
    );
  }

  const { ram } = snapshot;
  const usageVal = isReadingAvailable(ram.usage_pct) ? ram.usage_pct.value : null;
  const availablePct = ram.total_bytes > 0 ? (ram.available_bytes / ram.total_bytes) * 100 : null;
  const commitAvail = isReadingAvailable(ram.committed_bytes) && isReadingAvailable(ram.commit_limit_bytes);
  const commitPct =
    commitAvail && (ram.commit_limit_bytes.value ?? 0) > 0
      ? ((ram.committed_bytes.value ?? 0) / (ram.commit_limit_bytes.value ?? 1)) * 100
      : null;

  // Sustained memory pressure indicator based on available memory & commit ratio
  const pressure: { status: HealthStatus; label: string; detail: string } = (() => {
    if (usageVal === null && availablePct === null) {
      return {
        status: "Unknown",
        label: "Unknown",
        detail: "Insufficient memory telemetry to evaluate pressure.",
      };
    }
    const lowAvail = availablePct !== null && availablePct <= 12;
    const highUsage = usageVal !== null && usageVal >= settings.alerts.ram_high_pct;
    const highCommit = commitPct !== null && commitPct >= 90;
    if ((lowAvail && highCommit) || highUsage || (commitPct !== null && commitPct >= 95)) {
      return {
        status: "Warning",
        label: "High Pressure",
        detail:
          "Low available physical RAM or near-saturated commit limit. Expect paging to disk if sustained.",
      };
    }
    if (
      (availablePct !== null && availablePct <= 22) ||
      (commitPct !== null && commitPct >= 80) ||
      (usageVal !== null && usageVal >= settings.alerts.ram_high_pct - 10)
    ) {
      return {
        status: "Attention",
        label: "Moderate Pressure",
        detail: "Headroom is narrowing; watch commit ratio if opening memory-heavy workloads.",
      };
    }
    return {
      status: "Normal",
      label: "Healthy Headroom",
      detail: "Plenty of available physical memory and safe commit margin.",
    };
  })();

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
          <div style={{ display: "flex", alignItems: "center", gap: "0.55rem" }}>
            <MemoryStick size={19} color="#a78bfa" />
            <h2 style={{ margin: 0, fontSize: "1.1rem" }}>System Memory ({formatBytes(ram.total_bytes)})</h2>
          </div>
          <div style={{ marginTop: "0.3rem", fontSize: "0.84rem", opacity: 0.8 }}>
            Source: {ram.source} · Alert threshold: {settings.alerts.ram_high_pct}% for{" "}
            {settings.alerts.ram_high_duration_secs}s
          </div>
        </div>
        <div style={{ display: "flex", alignItems: "center", gap: "0.6rem" }}>
          <StatusBadge status={pressure.status} label={pressure.label} />
          <span style={{ fontSize: "0.78rem", opacity: 0.72 }}>{formatRelativeTime(ram.usage_pct.timestamp_ms)}</span>
        </div>
      </section>

      {/* KPI Row */}
      <section
        style={{
          display: "grid",
          gridTemplateColumns: "repeat(auto-fit, minmax(215px, 1fr))",
          gap: "0.95rem",
        }}
      >
        <MetricCard
          title="Physical RAM Used"
          value={formatPercent(ram.usage_pct.value, ram.usage_pct.availability)}
          subtitle={`${formatBytes(ram.used_bytes)} / ${formatBytes(ram.total_bytes)}`}
          status={pressure.status}
          availability={ram.usage_pct.availability}
          source={ram.source}
          timestampMs={ram.usage_pct.timestamp_ms}
          accentColor="#a78bfa"
        />
        <MetricCard
          title="Available Physical RAM"
          value={formatBytes(ram.available_bytes)}
          subtitle={availablePct !== null ? `${availablePct.toFixed(1)}% immediately usable` : "Free + standby cache"}
          availability={ram.availability}
          source={ram.source}
          timestampMs={ram.usage_pct.timestamp_ms}
          accentColor="#14b8a6"
        />
        <MetricCard
          title="Committed Memory"
          value={
            commitAvail
              ? `${formatBytes(ram.committed_bytes.value)} / ${formatBytes(ram.commit_limit_bytes.value)}`
              : unavailableLabel(ram.committed_bytes.availability)
          }
          subtitle={commitPct !== null ? `${commitPct.toFixed(1)}% of OS commit limit` : "Virtual commit charge"}
          availability={ram.committed_bytes.availability}
          source={ram.committed_bytes.source}
          timestampMs={ram.committed_bytes.timestamp_ms}
          accentColor="#38bdf8"
        >
          {!commitAvail && (
            <div style={{ marginTop: "0.4rem" }}>
              <AvailabilityPill
                availability={ram.committed_bytes.availability}
                note={ram.committed_bytes.note}
              />
            </div>
          )}
        </MetricCard>
        <MetricCard
          title="Memory Pressure"
          value={pressure.label}
          subtitle={pressure.detail}
          status={pressure.status}
          accentColor="#f59e0b"
        />
      </section>

      {/* Physical & Commit Allocation Bars */}
      <section
        className="panel-card"
        style={{
          padding: "1rem 1.2rem",
          borderRadius: "12px",
          border: "1px solid var(--border-subtle, rgba(148,163,184,0.22))",
          background: "var(--bg-card, rgba(148,163,184,0.06))",
          display: "grid",
          gridTemplateColumns: "repeat(auto-fit, minmax(260px, 1fr))",
          gap: "1.1rem",
        }}
      >
        <div>
          <div style={{ display: "flex", justifyContent: "space-between", fontSize: "0.85rem", marginBottom: "0.4rem" }}>
            <strong>Physical Memory Breakdown</strong>
            <span style={{ fontVariantNumeric: "tabular-nums" }}>
              {formatBytes(ram.used_bytes)} used · {formatBytes(ram.available_bytes)} available
            </span>
          </div>
          <div style={{ height: "10px", borderRadius: "999px", background: "rgba(148,163,184,0.2)", overflow: "hidden" }}>
            {usageVal !== null && (
              <div
                style={{
                  width: `${Math.min(100, usageVal)}%`,
                  height: "100%",
                  background:
                    usageVal >= settings.alerts.ram_high_pct
                      ? "#ef4444"
                      : usageVal >= 75
                        ? "#f59e0b"
                        : "#a78bfa",
                }}
              />
            )}
          </div>
        </div>
        <div>
          <div style={{ display: "flex", justifyContent: "space-between", fontSize: "0.85rem", marginBottom: "0.4rem" }}>
            <strong>Commit Charge vs Limit</strong>
            <span style={{ fontVariantNumeric: "tabular-nums" }}>
              {commitPct !== null
                ? `${commitPct.toFixed(1)}% (${formatBytes(ram.committed_bytes.value)} / ${formatBytes(ram.commit_limit_bytes.value)})`
                : unavailableLabel(ram.committed_bytes.availability)}
            </span>
          </div>
          <div style={{ height: "10px", borderRadius: "999px", background: "rgba(148,163,184,0.2)", overflow: "hidden" }}>
            {commitPct !== null && (
              <div
                style={{
                  width: `${Math.min(100, commitPct)}%`,
                  height: "100%",
                  background: commitPct >= 90 ? "#ef4444" : commitPct >= 80 ? "#f59e0b" : "#38bdf8",
                }}
              />
            )}
          </div>
        </div>
      </section>

      {/* Usage History Chart */}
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
          <strong style={{ fontSize: "0.95rem" }}>Memory Usage History</strong>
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
          color="#a78bfa"
          height={210}
          limitValue={settings.alerts.ram_high_pct}
          emptyMessage="Waiting for memory history samples..."
        />
      </section>

      {/* Top Memory Users */}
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
          Top Memory Consumers
        </strong>
        {ram.top_processes.length === 0 ? (
          <p style={{ margin: 0, fontSize: "0.85rem", opacity: 0.75 }}>
            No per-process memory breakdown reported in this poll.
          </p>
        ) : (
          <div style={{ overflowX: "auto" }}>
            <table style={{ width: "100%", borderCollapse: "collapse", fontSize: "0.85rem" }}>
              <thead>
                <tr style={{ textAlign: "left", borderBottom: "1px solid var(--border-subtle, rgba(148,163,184,0.25))", opacity: 0.78 }}>
                  <th style={{ padding: "0.5rem 0.6rem" }}>Process</th>
                  <th style={{ padding: "0.5rem 0.6rem" }}>PID</th>
                  <th style={{ padding: "0.5rem 0.6rem", textAlign: "right" }}>Memory</th>
                  <th style={{ padding: "0.5rem 0.6rem", textAlign: "right" }}>Share of RAM</th>
                  <th style={{ padding: "0.5rem 0.6rem", textAlign: "right" }}>CPU %</th>
                </tr>
              </thead>
              <tbody>
                {ram.top_processes.map((proc) => {
                  const share =
                    proc.memory_bytes !== null && ram.total_bytes > 0
                      ? `${((proc.memory_bytes / ram.total_bytes) * 100).toFixed(1)}%`
                      : "Unavailable";
                  return (
                    <tr
                      key={proc.pid}
                      style={{ borderBottom: "1px solid var(--border-subtle, rgba(148,163,184,0.14))" }}
                    >
                      <td style={{ padding: "0.55rem 0.6rem", fontWeight: 500 }}>{proc.name}</td>
                      <td style={{ padding: "0.55rem 0.6rem", fontVariantNumeric: "tabular-nums", opacity: 0.75 }}>
                        {proc.pid}
                      </td>
                      <td style={{ padding: "0.55rem 0.6rem", textAlign: "right", fontVariantNumeric: "tabular-nums", fontWeight: 600 }}>
                        {formatBytes(proc.memory_bytes)}
                      </td>
                      <td style={{ padding: "0.55rem 0.6rem", textAlign: "right", fontVariantNumeric: "tabular-nums" }}>
                        {share}
                      </td>
                      <td style={{ padding: "0.55rem 0.6rem", textAlign: "right", fontVariantNumeric: "tabular-nums", opacity: 0.85 }}>
                        {proc.cpu_usage_pct !== null ? `${proc.cpu_usage_pct.toFixed(1)}%` : "Unavailable"}
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        )}
      </section>

      {/* Memory Module Details */}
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
          Installed Memory Modules (DIMMs)
        </strong>
        {ram.modules.length === 0 ? (
          <div style={{ display: "flex", alignItems: "flex-start", gap: "0.55rem", fontSize: "0.85rem", opacity: 0.82 }}>
            <Info size={16} color="#a78bfa" style={{ marginTop: "2px", flexShrink: 0 }} />
            <span>
              Physical DIMM module metadata (slot, manufacturer, part number, speed) was not exposed by the operating
              system or firmware on this system. HardwareScope leaves module fields blank rather than fabricating slot
              specifications.
            </span>
          </div>
        ) : (
          <div
            style={{
              display: "grid",
              gridTemplateColumns: "repeat(auto-fit, minmax(230px, 1fr))",
              gap: "0.75rem",
            }}
          >
            {ram.modules.map((mod, idx) => (
              <div
                key={`${mod.slot ?? "slot"}-${idx}`}
                style={{
                  padding: "0.8rem 0.95rem",
                  borderRadius: "10px",
                  border: "1px solid var(--border-subtle, rgba(148,163,184,0.2))",
                  background: "var(--bg-surface-elevated, rgba(148,163,184,0.04))",
                  fontSize: "0.83rem",
                  display: "flex",
                  flexDirection: "column",
                  gap: "0.25rem",
                }}
              >
                <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                  <strong>{mod.slot ?? `Module ${idx + 1}`}</strong>
                  <span style={{ opacity: 0.8, fontWeight: 600 }}>{mod.memory_type ?? "RAM"}</span>
                </div>
                <div>Capacity: <strong>{formatBytes(mod.capacity_bytes)}</strong></div>
                <div>
                  Speed:{" "}
                  <strong>
                    {mod.speed_mhz !== null ? formatClockMhz(mod.speed_mhz, "Available") : "Unavailable"}
                  </strong>
                </div>
                <div>Manufacturer: {mod.manufacturer ?? "Unavailable"}</div>
                <div style={{ opacity: 0.78, fontSize: "0.78rem" }}>
                  Part #: {mod.part_number ?? "Unavailable"}
                </div>
              </div>
            ))}
          </div>
        )}
      </section>
    </div>
  );
};
