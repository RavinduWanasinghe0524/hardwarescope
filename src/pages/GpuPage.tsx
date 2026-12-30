import React, { useEffect, useMemo, useState } from "react";
import { AlertCircle, Monitor } from "lucide-react";
import {
  AvailabilityPill,
  HistoryChart,
  MetricCard,
  formatClockMhz,
  formatPercent,
  formatRelativeTime,
  formatTemp,
  formatWatts,
  unavailableLabel,
  type PageProps,
} from "../components";
import { getMetricHistory, isReadingAvailable } from "../lib/tauri";
import type { GpuSnapshot, HealthStatus, HistoryPoint, MetricReading } from "../types/hardware";

const WINDOWS = [
  { label: "15m", mins: 15 },
  { label: "1h", mins: 60 },
  { label: "6h", mins: 360 },
];

function formatMbToGb(mb: number | null | undefined): string {
  if (mb === null || mb === undefined || !Number.isFinite(mb)) return "Unavailable";
  if (mb >= 1024) return `${(mb / 1024).toFixed(2)} GB`;
  return `${Math.round(mb)} MB`;
}

function collectMissingMetrics(gpu: GpuSnapshot): Array<{ label: string; reading: MetricReading }> {
  const checks: Array<{ label: string; reading: MetricReading }> = [
    { label: "Utilization", reading: gpu.utilization_pct },
    { label: "Dedicated VRAM Used", reading: gpu.vram_used_mb },
    { label: "Core Temperature", reading: gpu.temperature_c },
    { label: "Power Draw", reading: gpu.power_w },
    { label: "Core Clock", reading: gpu.clock_mhz },
  ];
  return checks.filter((c) => !isReadingAvailable(c.reading));
}

export const GpuPage: React.FC<PageProps> = ({ snapshot, settings }) => {
  const [selectedGpuId, setSelectedGpuId] = useState<string | null>(null);
  const [windowMins, setWindowMins] = useState<number>(15);
  const [utilHistory, setUtilHistory] = useState<HistoryPoint[]>([]);
  const [tempHistory, setTempHistory] = useState<HistoryPoint[]>([]);

  const gpus = snapshot?.gpus ?? [];

  const activeGpu = useMemo(() => {
    if (gpus.length === 0) return null;
    if (selectedGpuId) {
      const found = gpus.find((g) => g.id === selectedGpuId);
      if (found) return found;
    }
    return gpus.find((g) => !g.is_integrated) ?? gpus[0];
  }, [gpus, selectedGpuId]);

  useEffect(() => {
    if (!activeGpu) return;
    let active = true;
    const now = Date.now();
    const startMs = now - windowMins * 60_000;

    Promise.all([
      getMetricHistory({
        component: "Gpu",
        component_id: activeGpu.id,
        metric_name: "gpu_usage",
        start_ms: startMs,
        end_ms: now,
        max_points: 90,
      }),
      getMetricHistory({
        component: "Gpu",
        component_id: activeGpu.id,
        metric_name: "gpu_temp",
        start_ms: startMs,
        end_ms: now,
        max_points: 90,
      }),
    ])
      .then(([uSeries, tSeries]) => {
        if (!active) return;
        setUtilHistory(uSeries.points);
        setTempHistory(tSeries.points);
      })
      .catch(() => {
        if (!active) return;
        setUtilHistory([]);
        setTempHistory([]);
      });

    return () => {
      active = false;
    };
  }, [activeGpu?.id, windowMins]);

  if (!snapshot) {
    return (
      <div className="page-container" style={{ padding: "1.5rem", opacity: 0.78 }}>
        Loading GPU telemetry…
      </div>
    );
  }

  if (!activeGpu) {
    return (
      <div className="page-container">
        <div
          className="panel-card"
          style={{
            padding: "1.5rem",
            borderRadius: "12px",
            border: "1px solid var(--border-subtle, rgba(148,163,184,0.22))",
            background: "var(--bg-card, rgba(148,163,184,0.06))",
          }}
        >
          <h2 style={{ margin: 0, fontSize: "1.05rem" }}>No Graphics Adapters Detected</h2>
          <p style={{ margin: "0.45rem 0 0", opacity: 0.8, fontSize: "0.88rem" }}>
            Neither NVIDIA NVML nor Windows DXGI returned an active graphics adapter.
          </p>
        </div>
      </div>
    );
  }

  const vramAvail = isReadingAvailable(activeGpu.vram_used_mb) && isReadingAvailable(activeGpu.vram_total_mb);
  const vramPct =
    vramAvail && (activeGpu.vram_total_mb.value ?? 0) > 0
      ? Math.min(100, ((activeGpu.vram_used_mb.value ?? 0) / (activeGpu.vram_total_mb.value ?? 1)) * 100)
      : null;

  const tempVal = isReadingAvailable(activeGpu.temperature_c) ? activeGpu.temperature_c.value : null;
  const tempStatus: HealthStatus =
    tempVal === null
      ? "Unknown"
      : tempVal >= settings.alerts.gpu_temp_high_c
        ? "Warning"
        : tempVal >= settings.alerts.gpu_temp_high_c - 8
          ? "Attention"
          : "Normal";

  const missingMetrics = collectMissingMetrics(activeGpu);

  return (
    <div className="page-container" style={{ display: "flex", flexDirection: "column", gap: "1.15rem" }}>
      {/* Multi-GPU Switcher */}
      {gpus.length > 1 && (
        <section
          aria-label="Graphics adapter selector"
          style={{ display: "flex", flexWrap: "wrap", gap: "0.65rem" }}
        >
          {gpus.map((gpu) => {
            const isSelected = gpu.id === activeGpu.id;
            return (
              <button
                key={gpu.id}
                type="button"
                onClick={() => setSelectedGpuId(gpu.id)}
                style={{
                  flex: "1 1 240px",
                  textAlign: "left",
                  padding: "0.8rem 1rem",
                  borderRadius: "10px",
                  border: isSelected
                    ? "1.5px solid var(--accent, #14b8a6)"
                    : "1px solid var(--border-subtle, rgba(148,163,184,0.22))",
                  background: isSelected
                    ? "rgba(20, 184, 166, 0.1)"
                    : "var(--bg-card, rgba(148,163,184,0.06))",
                  color: "inherit",
                  cursor: "pointer",
                }}
              >
                <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: "0.5rem" }}>
                  <strong style={{ fontSize: "0.9rem" }}>{gpu.name}</strong>
                  <span
                    style={{
                      fontSize: "0.7rem",
                      fontWeight: 700,
                      padding: "0.14rem 0.5rem",
                      borderRadius: "999px",
                      background: gpu.is_integrated ? "rgba(56, 189, 248, 0.16)" : "rgba(167, 139, 250, 0.18)",
                      color: gpu.is_integrated ? "#38bdf8" : "#a78bfa",
                    }}
                  >
                    {gpu.is_integrated ? "Integrated" : "Dedicated"}
                  </span>
                </div>
                <div style={{ marginTop: "0.3rem", fontSize: "0.78rem", opacity: 0.8, display: "flex", gap: "0.85rem" }}>
                  <span>Vendor: {gpu.vendor}</span>
                  <span>Load: {formatPercent(gpu.utilization_pct.value, gpu.utilization_pct.availability)}</span>
                  <span>
                    Temp:{" "}
                    {isReadingAvailable(gpu.temperature_c)
                      ? formatTemp(gpu.temperature_c.value, gpu.temperature_c.availability)
                      : unavailableLabel(gpu.temperature_c.availability)}
                  </span>
                </div>
              </button>
            );
          })}
        </section>
      )}

      {/* Selected GPU Identity Banner */}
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
            <Monitor size={19} color="#38bdf8" />
            <h2 style={{ margin: 0, fontSize: "1.1rem" }}>{activeGpu.name}</h2>
            <span
              style={{
                fontSize: "0.72rem",
                fontWeight: 700,
                padding: "0.16rem 0.55rem",
                borderRadius: "999px",
                background: activeGpu.is_integrated ? "rgba(56, 189, 248, 0.16)" : "rgba(167, 139, 250, 0.18)",
                color: activeGpu.is_integrated ? "#38bdf8" : "#a78bfa",
              }}
            >
              {activeGpu.is_integrated ? "Integrated GPU" : "Dedicated GPU"}
            </span>
          </div>
          <div style={{ marginTop: "0.3rem", fontSize: "0.84rem", opacity: 0.8 }}>
            Vendor: <strong>{activeGpu.vendor}</strong> · Telemetry Source: <strong>{activeGpu.source}</strong> · Polling
            every {settings.polling.gpu_secs}s
          </div>
        </div>
        <div style={{ display: "flex", alignItems: "center", gap: "0.6rem" }}>
          <AvailabilityPill availability={activeGpu.availability} source={activeGpu.source} />
          <span style={{ fontSize: "0.78rem", opacity: 0.72 }}>
            {formatRelativeTime(activeGpu.utilization_pct.timestamp_ms)}
          </span>
        </div>
      </section>

      {/* GPU KPI Cards */}
      <section
        style={{
          display: "grid",
          gridTemplateColumns: "repeat(auto-fit, minmax(210px, 1fr))",
          gap: "0.95rem",
        }}
      >
        <MetricCard
          title="GPU Utilization"
          value={formatPercent(activeGpu.utilization_pct.value, activeGpu.utilization_pct.availability)}
          subtitle="Core compute / 3D engine"
          availability={activeGpu.utilization_pct.availability}
          source={activeGpu.utilization_pct.source}
          timestampMs={activeGpu.utilization_pct.timestamp_ms}
          accentColor="#38bdf8"
        />
        <MetricCard
          title="GPU Temperature"
          value={formatTemp(activeGpu.temperature_c.value, activeGpu.temperature_c.availability)}
          subtitle={`Alert threshold: ${settings.alerts.gpu_temp_high_c} °C`}
          status={tempStatus}
          availability={activeGpu.temperature_c.availability}
          source={activeGpu.temperature_c.source}
          timestampMs={activeGpu.temperature_c.timestamp_ms}
          accentColor="#f59e0b"
        >
          {!isReadingAvailable(activeGpu.temperature_c) && (
            <div style={{ marginTop: "0.4rem" }}>
              <AvailabilityPill
                availability={activeGpu.temperature_c.availability}
                note={activeGpu.temperature_c.note}
              />
            </div>
          )}
        </MetricCard>
        <MetricCard
          title="GPU Power Draw"
          value={formatWatts(activeGpu.power_w.value, activeGpu.power_w.availability)}
          subtitle="Reported board / chip power"
          availability={activeGpu.power_w.availability}
          source={activeGpu.power_w.source}
          timestampMs={activeGpu.power_w.timestamp_ms}
          accentColor="#22c55e"
        >
          {!isReadingAvailable(activeGpu.power_w) && (
            <div style={{ marginTop: "0.4rem" }}>
              <AvailabilityPill availability={activeGpu.power_w.availability} note={activeGpu.power_w.note} />
            </div>
          )}
        </MetricCard>
        <MetricCard
          title="Core Clock"
          value={formatClockMhz(activeGpu.clock_mhz.value, activeGpu.clock_mhz.availability)}
          subtitle="Active graphics clock"
          availability={activeGpu.clock_mhz.availability}
          source={activeGpu.clock_mhz.source}
          timestampMs={activeGpu.clock_mhz.timestamp_ms}
          accentColor="#a78bfa"
        >
          {!isReadingAvailable(activeGpu.clock_mhz) && (
            <div style={{ marginTop: "0.4rem" }}>
              <AvailabilityPill availability={activeGpu.clock_mhz.availability} note={activeGpu.clock_mhz.note} />
            </div>
          )}
        </MetricCard>
      </section>

      {/* Dedicated VRAM & Shared Memory */}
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
          <div style={{ display: "flex", justifyContent: "space-between", fontSize: "0.86rem", marginBottom: "0.4rem" }}>
            <strong>Dedicated VRAM</strong>
            <span style={{ fontVariantNumeric: "tabular-nums" }}>
              {`${
                isReadingAvailable(activeGpu.vram_used_mb)
                  ? formatMbToGb(activeGpu.vram_used_mb.value)
                  : unavailableLabel(activeGpu.vram_used_mb.availability)
              } / ${
                isReadingAvailable(activeGpu.vram_total_mb)
                  ? formatMbToGb(activeGpu.vram_total_mb.value)
                  : unavailableLabel(activeGpu.vram_total_mb.availability)
              }${vramPct !== null ? ` (${vramPct.toFixed(0)}%)` : ""}`}
            </span>
          </div>
          <div style={{ height: "10px", borderRadius: "999px", background: "rgba(148,163,184,0.2)", overflow: "hidden" }}>
            {vramPct !== null && (
              <div
                style={{
                  width: `${vramPct}%`,
                  height: "100%",
                  background: vramPct >= 90 ? "#ef4444" : vramPct >= 75 ? "#f59e0b" : "#38bdf8",
                  transition: "width 250ms ease",
                }}
              />
            )}
          </div>
          {!vramAvail && (
            <div style={{ marginTop: "0.45rem" }}>
              <AvailabilityPill
                availability={
                  !isReadingAvailable(activeGpu.vram_used_mb)
                    ? activeGpu.vram_used_mb.availability
                    : activeGpu.vram_total_mb.availability
                }
                note={
                  !isReadingAvailable(activeGpu.vram_used_mb)
                    ? activeGpu.vram_used_mb.note
                    : activeGpu.vram_total_mb.note
                }
              />
            </div>
          )}
        </div>

        <div>
          <div style={{ display: "flex", justifyContent: "space-between", fontSize: "0.86rem", marginBottom: "0.4rem" }}>
            <strong>Shared System GPU Memory</strong>
            <span style={{ fontVariantNumeric: "tabular-nums" }}>
              {isReadingAvailable(activeGpu.shared_memory_mb)
                ? formatMbToGb(activeGpu.shared_memory_mb.value)
                : unavailableLabel(activeGpu.shared_memory_mb.availability)}
            </span>
          </div>
          <p style={{ margin: "0.35rem 0 0", fontSize: "0.8rem", opacity: 0.78, lineHeight: 1.45 }}>
            Windows DXGI allows graphics workloads to spill into shared system RAM when dedicated VRAM is full.
          </p>
        </div>
      </section>

      {/* Honest Unsupported-Metric Callout (AMD / Intel / Missing NVML) */}
      {missingMetrics.length > 0 && (
        <section
          role="note"
          style={{
            padding: "0.95rem 1.15rem",
            borderRadius: "12px",
            border: "1px solid rgba(56, 189, 248, 0.35)",
            background: "rgba(56, 189, 248, 0.08)",
            display: "flex",
            flexDirection: "column",
            gap: "0.45rem",
            fontSize: "0.84rem",
          }}
        >
          <div style={{ display: "flex", alignItems: "center", gap: "0.5rem" }}>
            <AlertCircle size={16} color="#38bdf8" />
            <strong>Partial Telemetry on {activeGpu.name} ({activeGpu.source})</strong>
          </div>
          <p style={{ margin: 0, opacity: 0.88, lineHeight: 1.45 }}>
            Some GPU sensors (such as temperature, power, or clocks on AMD/Intel adapters or systems without NVIDIA NVML)
            are not exposed via standard Windows DXGI. HardwareScope explicitly marks them unavailable and never
            displays 0:
          </p>
          <ul style={{ margin: "0.2rem 0 0 1.15rem", padding: 0, display: "flex", flexDirection: "column", gap: "0.25rem" }}>
            {missingMetrics.map((m) => (
              <li key={m.label}>
                <strong>{m.label}:</strong> {unavailableLabel(m.reading.availability)}
                {m.reading.note ? ` — ${m.reading.note}` : ""}
              </li>
            ))}
          </ul>
        </section>
      )}

      {/* GPU History Charts */}
      <section
        className="panel-card"
        style={{
          padding: "1rem 1.2rem",
          borderRadius: "12px",
          border: "1px solid var(--border-subtle, rgba(148,163,184,0.22))",
          background: "var(--bg-card, rgba(148,163,184,0.06))",
        }}
      >
        <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: "0.85rem", flexWrap: "wrap", gap: "0.5rem" }}>
          <strong style={{ fontSize: "0.95rem" }}>GPU Telemetry History — {activeGpu.name}</strong>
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
        <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(290px, 1fr))", gap: "1rem" }}>
          <HistoryChart
            title="Utilization (%)"
            data={utilHistory}
            unit="%"
            color="#38bdf8"
            height={195}
            emptyMessage="No GPU utilization history recorded for this adapter yet."
          />
          <HistoryChart
            title="Temperature (°C)"
            data={isReadingAvailable(activeGpu.temperature_c) ? tempHistory : []}
            unit="°C"
            color="#f59e0b"
            height={195}
            limitValue={settings.alerts.gpu_temp_high_c}
            emptyMessage={
              isReadingAvailable(activeGpu.temperature_c)
                ? "No GPU temperature history recorded yet."
                : `Temperature sensor is ${unavailableLabel(activeGpu.temperature_c.availability)} for this GPU.`
            }
          />
        </div>
      </section>
    </div>
  );
};
