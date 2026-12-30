import React, { useEffect, useMemo, useState } from "react";
import {
  AlertTriangle,
  Battery,
  Cpu,
  Download,
  HardDrive,
  Info,
  MemoryStick,
  Monitor,
  RefreshCw,
  Sparkles,
} from "lucide-react";
import {
  AvailabilityPill,
  MetricCard,
  StatusBadge,
  formatBytes,
  formatClockMhz,
  formatDurationMinutes,
  formatPercent,
  formatRelativeTime,
  formatTemp,
  formatWatts,
  unavailableLabel,
  type NavRoute,
  type PageProps,
} from "../components";
import { getExplainReport, isReadingAvailable } from "../lib/tauri";
import type {
  ExplainReport,
  GpuSnapshot,
  HealthStatus,
  StorageDriveSnapshot,
  ViewProfile,
} from "../types/hardware";

interface ProfileMeta {
  title: string;
  tagline: string;
  order: Array<"cpu" | "gpu" | "ram" | "storage" | "battery">;
  accentHint: string;
}

const PROFILE_CONFIG: Record<ViewProfile, ProfileMeta> = {
  Everyday: {
    title: "Everyday Overview",
    tagline: "Balanced plain-language snapshot across processor, graphics, memory, storage, and battery.",
    order: ["cpu", "ram", "storage", "gpu", "battery"],
    accentHint: "Showing everyday health and workload highlights.",
  },
  Laptop: {
    title: "Laptop & Battery Focus",
    tagline: "Prioritizes battery charge, discharge rate, capacity health, and mobile thermal balance.",
    order: ["battery", "cpu", "gpu", "ram", "storage"],
    accentHint: "Highlighting battery discharge, power source, and active mobile workload.",
  },
  Gaming: {
    title: "Gaming & Performance Focus",
    tagline: "Front-loads dedicated GPU load, VRAM, thermals, and CPU frame-pacing headroom.",
    order: ["gpu", "cpu", "ram", "storage", "battery"],
    accentHint: "Highlighting dedicated GPU utilization, VRAM pressure, and thermal headroom.",
  },
  Storage: {
    title: "Storage Health & Capacity Focus",
    tagline: "Highlights drive health states, SMART/NVMe temperatures, wear estimates, and free volume space.",
    order: ["storage", "ram", "cpu", "gpu", "battery"],
    accentHint: "Highlighting 4-state drive health, temperatures, and mounted volume headroom.",
  },
  Developer: {
    title: "Developer & Build Workload Focus",
    tagline: "Emphasizes CPU saturation, physical & committed memory pressure, and disk I/O throughput.",
    order: ["cpu", "ram", "storage", "gpu", "battery"],
    accentHint: "Highlighting top processes, memory commit ratio, and sustained throughput.",
  },
};

function worstHealthStatus(statuses: HealthStatus[]): HealthStatus {
  if (statuses.includes("Warning")) return "Warning";
  if (statuses.includes("Attention")) return "Attention";
  if (statuses.includes("Normal")) return "Normal";
  return "Unknown";
}

function selectPrimaryGpu(gpus: GpuSnapshot[], profile: ViewProfile): GpuSnapshot | null {
  if (gpus.length === 0) return null;
  if (profile === "Gaming" || profile === "Developer") {
    const dedicated = gpus.find((g) => !g.is_integrated);
    if (dedicated) return dedicated;
  }
  const dedicatedActive = gpus.find(
    (g) => !g.is_integrated && isReadingAvailable(g.utilization_pct) && (g.utilization_pct.value ?? 0) >= 5,
  );
  if (dedicatedActive) return dedicatedActive;
  return gpus.find((g) => !g.is_integrated) ?? gpus[0];
}

function getHottestDrive(drives: StorageDriveSnapshot[]): StorageDriveSnapshot | null {
  const withTemp = drives.filter((d) => isReadingAvailable(d.temperature_c));
  if (withTemp.length === 0) return drives[0] ?? null;
  return withTemp.reduce((best, cur) =>
    (cur.temperature_c.value ?? -Infinity) > (best.temperature_c.value ?? -Infinity) ? cur : best,
  );
}

function cpuHealth(usage: number | null, highPct: number): HealthStatus {
  if (usage === null) return "Unknown";
  if (usage >= highPct) return "Warning";
  if (usage >= Math.max(70, highPct - 15)) return "Attention";
  return "Normal";
}

function ramHealth(usage: number | null, highPct: number): HealthStatus {
  if (usage === null) return "Unknown";
  if (usage >= highPct) return "Warning";
  if (usage >= Math.max(75, highPct - 12)) return "Attention";
  return "Normal";
}

function gpuHealth(gpu: GpuSnapshot | null, tempHighC: number): HealthStatus {
  if (!gpu) return "Unknown";
  const temp = isReadingAvailable(gpu.temperature_c) ? gpu.temperature_c.value : null;
  if (temp !== null) {
    if (temp >= tempHighC) return "Warning";
    if (temp >= tempHighC - 8) return "Attention";
    return "Normal";
  }
  return isReadingAvailable(gpu.utilization_pct) ? "Normal" : "Unknown";
}

export const OverviewPage: React.FC<PageProps> = ({
  snapshot,
  settings,
  activeProfile,
  isPreviewMode,
  onNavigate,
  onOpenExport,
  onRefreshNow,
}) => {
  const [explain, setExplain] = useState<ExplainReport | null>(null);
  const [loadingExplain, setLoadingExplain] = useState(false);

  useEffect(() => {
    let active = true;
    setLoadingExplain(true);
    getExplainReport(60)
      .then((report) => {
        if (active) setExplain(report);
      })
      .catch(() => {
        if (active) setExplain(null);
      })
      .finally(() => {
        if (active) setLoadingExplain(false);
      });
    return () => {
      active = false;
    };
  }, [snapshot?.timestamp_ms]);

  const profileMeta = PROFILE_CONFIG[activeProfile];

  const primaryGpu = useMemo(
    () => (snapshot ? selectPrimaryGpu(snapshot.gpus, activeProfile) : null),
    [snapshot, activeProfile],
  );

  const storageSummary = useMemo(() => {
    if (!snapshot) return null;
    const status = worstHealthStatus(snapshot.drives.map((d) => d.health_status));
    const hottest = getHottestDrive(snapshot.drives);
    const lowSpaceVolumes = snapshot.volumes.filter((v) => {
      if (v.total_bytes <= 0) return false;
      const freeRatio = v.free_bytes / v.total_bytes;
      return freeRatio < 0.12 || v.free_bytes < 15 * 1024 * 1024 * 1024;
    });
    return { status, hottest, lowSpaceVolumes };
  }, [snapshot]);

  const degradedCaps = useMemo(() => {
    if (!snapshot) return [];
    return snapshot.capabilities.filter(
      (c) => !c.supported || c.availability !== "Available" || snapshot.degraded_collectors.includes(c.collector_id),
    );
  }, [snapshot]);

  if (!snapshot) {
    return (
      <div className="page-container" style={{ display: "flex", flexDirection: "column", gap: "1rem" }}>
        <div
          className="panel-card"
          style={{
            padding: "2rem",
            borderRadius: "12px",
            border: "1px solid var(--border-subtle, rgba(148,163,184,0.22))",
            background: "var(--bg-card, rgba(148,163,184,0.06))",
            display: "flex",
            alignItems: "center",
            justifyContent: "space-between",
            gap: "1rem",
          }}
        >
          <div>
            <h2 style={{ margin: 0, fontSize: "1.15rem" }}>Waiting for initial hardware telemetry…</h2>
            <p style={{ margin: "0.4rem 0 0", opacity: 0.75, fontSize: "0.9rem" }}>
              Collectors are initializing locally on this machine. No data leaves your device.
            </p>
          </div>
          <button
            type="button"
            className="btn-secondary"
            onClick={() => void onRefreshNow()}
            style={{
              display: "inline-flex",
              alignItems: "center",
              gap: "0.45rem",
              padding: "0.5rem 0.9rem",
              borderRadius: "8px",
              border: "1px solid var(--border-subtle, rgba(148,163,184,0.3))",
              background: "transparent",
              color: "inherit",
              cursor: "pointer",
            }}
          >
            <RefreshCw size={15} />
            Refresh
          </button>
        </div>
      </div>
    );
  }

  const { cpu, gpus, ram, drives, volumes, battery } = snapshot;

  const commitRatioPct =
    isReadingAvailable(ram.committed_bytes) &&
    isReadingAvailable(ram.commit_limit_bytes) &&
    (ram.commit_limit_bytes.value ?? 0) > 0
      ? ((ram.committed_bytes.value ?? 0) / (ram.commit_limit_bytes.value ?? 1)) * 100
      : null;

  const batteryStatus: HealthStatus = !battery.present
    ? "Normal"
    : battery.inconsistent_reading
      ? "Attention"
      : isReadingAvailable(battery.charge_pct) && (battery.charge_pct.value ?? 100) <= 15 && battery.power_source === "Battery"
        ? "Warning"
        : isReadingAvailable(battery.discharge_rate_w) &&
            (battery.discharge_rate_w.value ?? 0) >= settings.alerts.battery_drain_high_w
          ? "Attention"
          : "Normal";

  const cardsMap: Record<"cpu" | "gpu" | "ram" | "storage" | "battery", React.ReactNode> = {
    cpu: (
      <MetricCard
        key="cpu"
        title="CPU"
        value={formatPercent(cpu.total_usage_pct.value, cpu.total_usage_pct.availability)}
        subtitle={`${cpu.model} · ${cpu.cores}C / ${cpu.logical_processors}T`}
        status={cpuHealth(
          isReadingAvailable(cpu.total_usage_pct) ? cpu.total_usage_pct.value : null,
          settings.alerts.cpu_high_pct,
        )}
        availability={cpu.total_usage_pct.availability}
        source={cpu.source}
        timestampMs={cpu.total_usage_pct.timestamp_ms}
        onClick={() => onNavigate("cpu")}
        accentColor="#14b8a6"
      >
        <div style={{ display: "flex", flexWrap: "wrap", gap: "0.5rem 1rem", marginTop: "0.55rem", fontSize: "0.82rem" }}>
          <span>
            Clock: <strong>{formatClockMhz(cpu.clock_mhz.value, cpu.clock_mhz.availability)}</strong>
          </span>
          <span style={{ display: "inline-flex", alignItems: "center", gap: "0.35rem" }}>
            Temp:{" "}
            {isReadingAvailable(cpu.temperature_c) ? (
              <strong>{formatTemp(cpu.temperature_c.value, cpu.temperature_c.availability)}</strong>
            ) : (
              <AvailabilityPill
                availability={cpu.temperature_c.availability}
                note={cpu.temperature_c.note}
              />
            )}
          </span>
          {activeProfile === "Developer" && cpu.top_processes[0] && (
            <span style={{ opacity: 0.85 }}>
              Top: <strong>{cpu.top_processes[0].name}</strong> (
              {cpu.top_processes[0].cpu_usage_pct !== null
                ? `${cpu.top_processes[0].cpu_usage_pct.toFixed(1)}%`
                : "N/A"}
              )
            </span>
          )}
        </div>
      </MetricCard>
    ),
    gpu: (
      <MetricCard
        key="gpu"
        title={gpus.length > 1 ? `GPU (${gpus.length} adapters)` : "GPU"}
        value={
          primaryGpu
            ? formatPercent(primaryGpu.utilization_pct.value, primaryGpu.utilization_pct.availability)
            : "No GPU detected"
        }
        subtitle={
          primaryGpu
            ? `${primaryGpu.name} (${primaryGpu.is_integrated ? "Integrated" : "Dedicated"})`
            : "No graphics adapter reported"
        }
        status={gpuHealth(primaryGpu, settings.alerts.gpu_temp_high_c)}
        availability={primaryGpu?.availability ?? "Unavailable"}
        source={primaryGpu?.source}
        timestampMs={primaryGpu?.utilization_pct.timestamp_ms}
        onClick={() => onNavigate("gpu")}
        accentColor="#38bdf8"
      >
        {primaryGpu && (
          <div style={{ display: "flex", flexWrap: "wrap", gap: "0.5rem 1rem", marginTop: "0.55rem", fontSize: "0.82rem" }}>
            <span style={{ display: "inline-flex", alignItems: "center", gap: "0.35rem" }}>
              Temp:{" "}
              {isReadingAvailable(primaryGpu.temperature_c) ? (
                <strong>{formatTemp(primaryGpu.temperature_c.value, primaryGpu.temperature_c.availability)}</strong>
              ) : (
                <AvailabilityPill
                  availability={primaryGpu.temperature_c.availability}
                  note={primaryGpu.temperature_c.note}
                />
              )}
            </span>
            <span>
              VRAM:{" "}
              <strong>
                {isReadingAvailable(primaryGpu.vram_used_mb) && isReadingAvailable(primaryGpu.vram_total_mb)
                  ? `${((primaryGpu.vram_used_mb.value ?? 0) / 1024).toFixed(1)} / ${((primaryGpu.vram_total_mb.value ?? 0) / 1024).toFixed(1)} GB`
                  : unavailableLabel(primaryGpu.vram_used_mb.availability)}
              </strong>
            </span>
            {gpus.length > 1 && (
              <span style={{ opacity: 0.8 }}>
                +{gpus.length - 1} secondary GPU
              </span>
            )}
          </div>
        )}
      </MetricCard>
    ),
    ram: (
      <MetricCard
        key="ram"
        title="RAM"
        value={formatPercent(ram.usage_pct.value, ram.usage_pct.availability)}
        subtitle={`${formatBytes(ram.used_bytes)} used of ${formatBytes(ram.total_bytes)}`}
        status={ramHealth(
          isReadingAvailable(ram.usage_pct) ? ram.usage_pct.value : null,
          settings.alerts.ram_high_pct,
        )}
        availability={ram.usage_pct.availability}
        source={ram.source}
        timestampMs={ram.usage_pct.timestamp_ms}
        onClick={() => onNavigate("ram")}
        accentColor="#a78bfa"
      >
        <div style={{ display: "flex", flexWrap: "wrap", gap: "0.5rem 1rem", marginTop: "0.55rem", fontSize: "0.82rem" }}>
          <span>
            Available: <strong>{formatBytes(ram.available_bytes)}</strong>
          </span>
          <span>
            Commit:{" "}
            <strong>
              {commitRatioPct !== null
                ? `${commitRatioPct.toFixed(0)}%`
                : unavailableLabel(ram.committed_bytes.availability)}
            </strong>
          </span>
        </div>
      </MetricCard>
    ),
    storage: (
      <MetricCard
        key="storage"
        title={`SSD / Storage (${drives.length})`}
        value={
          storageSummary?.hottest && isReadingAvailable(storageSummary.hottest.temperature_c)
            ? formatTemp(
                storageSummary.hottest.temperature_c.value,
                storageSummary.hottest.temperature_c.availability,
              )
            : storageSummary?.status ?? "Unknown"
        }
        subtitle={
          drives.length > 0
            ? `${drives[0].model}${drives.length > 1 ? ` + ${drives.length - 1} more` : ""}`
            : "No physical drives reported"
        }
        status={storageSummary?.status ?? "Unknown"}
        availability={drives[0]?.availability ?? "Unavailable"}
        source={drives[0]?.source}
        timestampMs={drives[0]?.temperature_c.timestamp_ms}
        onClick={() => onNavigate("storage")}
        accentColor="#f59e0b"
      >
        <div style={{ display: "flex", flexWrap: "wrap", alignItems: "center", gap: "0.5rem 0.85rem", marginTop: "0.55rem", fontSize: "0.82rem" }}>
          <StatusBadge status={storageSummary?.status ?? "Unknown"} />
          <span>{volumes.length} volume{volumes.length === 1 ? "" : "s"}</span>
          {storageSummary && storageSummary.lowSpaceVolumes.length > 0 && (
            <span style={{ color: "var(--status-warning, #f59e0b)", fontWeight: 600 }}>
              {storageSummary.lowSpaceVolumes.length} low free space
            </span>
          )}
        </div>
      </MetricCard>
    ),
    battery: (
      <MetricCard
        key="battery"
        title="Battery & Power"
        value={
          battery.present
            ? formatPercent(battery.charge_pct.value, battery.charge_pct.availability)
            : "No battery detected"
        }
        subtitle={
          battery.present
            ? `${battery.power_source === "Ac" ? "AC Power" : battery.power_source === "Battery" ? "On Battery" : "Unknown Source"} · ${battery.charging_state}`
            : "Desktop / AC-only system"
        }
        status={batteryStatus}
        availability={battery.availability}
        source={battery.source}
        timestampMs={battery.charge_pct.timestamp_ms}
        onClick={() => onNavigate("battery")}
        accentColor="#22c55e"
      >
        {battery.present ? (
          <div style={{ display: "flex", flexWrap: "wrap", gap: "0.5rem 1rem", marginTop: "0.55rem", fontSize: "0.82rem" }}>
            <span>
              Discharge:{" "}
              <strong>
                {isReadingAvailable(battery.discharge_rate_w)
                  ? formatWatts(battery.discharge_rate_w.value, battery.discharge_rate_w.availability)
                  : unavailableLabel(battery.discharge_rate_w.availability)}
              </strong>
            </span>
            <span>
              Health:{" "}
              <strong>
                {isReadingAvailable(battery.capacity_health_pct)
                  ? formatPercent(battery.capacity_health_pct.value, battery.capacity_health_pct.availability)
                  : unavailableLabel(battery.capacity_health_pct.availability)}
              </strong>
            </span>
            {isReadingAvailable(battery.remaining_minutes) && (
              <span>
                Est. left: <strong>{formatDurationMinutes(battery.remaining_minutes.value)}</strong>
              </span>
            )}
          </div>
        ) : (
          <div style={{ marginTop: "0.55rem", fontSize: "0.82rem", opacity: 0.78 }}>
            System power source: <strong>{battery.power_source}</strong>
          </div>
        )}
      </MetricCard>
    ),
  };

  const workloadInsightsCount = explain?.insights.filter((i) => i.category === "Workload").length ?? 0;
  const healthInsightsCount = explain?.insights.filter((i) => i.category === "HardwareHealth").length ?? 0;

  return (
    <div className="page-container" style={{ display: "flex", flexDirection: "column", gap: "1.15rem" }}>
      {/* Profile Context Strip */}
      <section
        className="panel-card"
        style={{
          padding: "0.95rem 1.2rem",
          borderRadius: "12px",
          border: "1px solid var(--border-subtle, rgba(148,163,184,0.22))",
          background: "var(--bg-card, rgba(148,163,184,0.06))",
          display: "flex",
          flexWrap: "wrap",
          alignItems: "center",
          justifyContent: "space-between",
          gap: "0.75rem",
        }}
      >
        <div style={{ display: "flex", flexDirection: "column", gap: "0.2rem" }}>
          <div style={{ display: "flex", alignItems: "center", gap: "0.55rem", flexWrap: "wrap" }}>
            <span
              style={{
                fontSize: "0.72rem",
                fontWeight: 700,
                textTransform: "uppercase",
                letterSpacing: "0.06em",
                padding: "0.18rem 0.55rem",
                borderRadius: "999px",
                background: "rgba(20, 184, 166, 0.16)",
                color: "var(--accent, #14b8a6)",
              }}
            >
              Profile: {activeProfile}
            </span>
            <strong style={{ fontSize: "1rem" }}>{profileMeta.title}</strong>
            {isPreviewMode && (
              <span
                style={{
                  fontSize: "0.72rem",
                  padding: "0.15rem 0.5rem",
                  borderRadius: "999px",
                  border: "1px solid rgba(245, 158, 11, 0.4)",
                  color: "#f59e0b",
                }}
              >
                Preview Mode (Browser)
              </span>
            )}
          </div>
          <span style={{ fontSize: "0.85rem", opacity: 0.8 }}>{profileMeta.tagline}</span>
        </div>

        <div style={{ display: "flex", alignItems: "center", gap: "0.6rem", fontSize: "0.8rem", opacity: 0.82 }}>
          <span>Updated {formatRelativeTime(snapshot.timestamp_ms)}</span>
          <button
            type="button"
            onClick={onOpenExport}
            style={{
              display: "inline-flex",
              alignItems: "center",
              gap: "0.4rem",
              padding: "0.4rem 0.75rem",
              borderRadius: "8px",
              border: "1px solid var(--border-subtle, rgba(148,163,184,0.3))",
              background: "transparent",
              color: "inherit",
              cursor: "pointer",
              fontSize: "0.8rem",
            }}
          >
            <Download size={14} />
            Export Report
          </button>
        </div>
      </section>

      {/* Core 5 Telemetry Cards (Ordered by Active Profile) */}
      <section
        aria-label="Core hardware telemetry"
        style={{
          display: "grid",
          gridTemplateColumns: "repeat(auto-fit, minmax(270px, 1fr))",
          gap: "1rem",
        }}
      >
        {profileMeta.order.map((key) => cardsMap[key])}
      </section>

      {/* Quick Explain My PC Highlight Strip */}
      <section
        className="panel-card"
        style={{
          padding: "1.05rem 1.2rem",
          borderRadius: "12px",
          border: "1px solid rgba(20, 184, 166, 0.32)",
          background: "var(--bg-card, rgba(20, 184, 166, 0.06))",
          display: "flex",
          flexDirection: "column",
          gap: "0.65rem",
        }}
      >
        <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", flexWrap: "wrap", gap: "0.5rem" }}>
          <div style={{ display: "flex", alignItems: "center", gap: "0.5rem" }}>
            <Sparkles size={17} color="#14b8a6" />
            <h3 style={{ margin: 0, fontSize: "0.98rem" }}>Explain My PC — 60-Minute Deterministic Summary</h3>
          </div>
          <div style={{ display: "flex", alignItems: "center", gap: "0.5rem" }}>
            <span style={{ fontSize: "0.78rem", opacity: 0.8 }}>
              {workloadInsightsCount} Workload · {healthInsightsCount} Hardware Health
            </span>
            <button
              type="button"
              onClick={() => onNavigate("explain")}
              style={{
                padding: "0.38rem 0.78rem",
                borderRadius: "8px",
                border: "none",
                background: "var(--accent, #0d9488)",
                color: "#ffffff",
                fontWeight: 600,
                fontSize: "0.8rem",
                cursor: "pointer",
              }}
            >
              Open Full Report
            </button>
          </div>
        </div>
        <p style={{ margin: 0, fontSize: "0.88rem", lineHeight: 1.5, opacity: 0.9 }}>
          {loadingExplain && !explain
            ? "Evaluating local telemetry rules over the last 60 minutes…"
            : explain?.summary ?? "No deterministic insights generated for the current window yet."}
        </p>
        {explain && explain.insights.length > 0 && (
          <div style={{ display: "flex", flexWrap: "wrap", gap: "0.5rem" }}>
            {explain.insights.slice(0, 3).map((ins) => (
              <button
                key={ins.id}
                type="button"
                onClick={() => onNavigate("explain")}
                style={{
                  display: "inline-flex",
                  alignItems: "center",
                  gap: "0.45rem",
                  padding: "0.35rem 0.65rem",
                  borderRadius: "8px",
                  border: "1px solid var(--border-subtle, rgba(148,163,184,0.25))",
                  background: "var(--bg-surface-elevated, rgba(148,163,184,0.08))",
                  color: "inherit",
                  fontSize: "0.79rem",
                  cursor: "pointer",
                }}
              >
                <span style={{ fontWeight: 700, color: ins.category === "HardwareHealth" ? "#f59e0b" : "#14b8a6" }}>
                  {ins.category === "HardwareHealth" ? "Health" : "Workload"}
                </span>
                <span>{ins.title}</span>
              </button>
            ))}
          </div>
        )}
      </section>

      {/* Profile-Adaptive Quick Focus Panel */}
      <section
        style={{
          display: "grid",
          gridTemplateColumns: "repeat(auto-fit, minmax(290px, 1fr))",
          gap: "1rem",
        }}
      >
        <div
          className="panel-card"
          style={{
            padding: "1rem 1.15rem",
            borderRadius: "12px",
            border: "1px solid var(--border-subtle, rgba(148,163,184,0.22))",
            background: "var(--bg-card, rgba(148,163,184,0.06))",
          }}
        >
          <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", marginBottom: "0.65rem" }}>
            <strong style={{ fontSize: "0.92rem", display: "inline-flex", alignItems: "center", gap: "0.4rem" }}>
              <Cpu size={15} /> Top Active Processes
            </strong>
            <button
              type="button"
              onClick={() => onNavigate(activeProfile === "Developer" ? "ram" : "cpu")}
              style={{ background: "none", border: "none", color: "var(--accent, #14b8a6)", cursor: "pointer", fontSize: "0.78rem" }}
            >
              Inspect →
            </button>
          </div>
          {cpu.top_processes.length === 0 ? (
            <p style={{ margin: 0, fontSize: "0.84rem", opacity: 0.72 }}>No process telemetry reported in this poll.</p>
          ) : (
            <div style={{ display: "flex", flexDirection: "column", gap: "0.45rem" }}>
              {cpu.top_processes.slice(0, 4).map((proc) => (
                <div
                  key={proc.pid}
                  style={{
                    display: "flex",
                    justifyContent: "space-between",
                    alignItems: "center",
                    fontSize: "0.83rem",
                    paddingBottom: "0.35rem",
                    borderBottom: "1px solid var(--border-subtle, rgba(148,163,184,0.14))",
                  }}
                >
                  <span style={{ fontWeight: 500 }}>{proc.name}</span>
                  <span style={{ fontVariantNumeric: "tabular-nums", opacity: 0.85 }}>
                    {proc.cpu_usage_pct !== null ? `${proc.cpu_usage_pct.toFixed(1)}% CPU` : "CPU N/A"} ·{" "}
                    {formatBytes(proc.memory_bytes)}
                  </span>
                </div>
              ))}
            </div>
          )}
        </div>

        <div
          className="panel-card"
          style={{
            padding: "1rem 1.15rem",
            borderRadius: "12px",
            border: "1px solid var(--border-subtle, rgba(148,163,184,0.22))",
            background: "var(--bg-card, rgba(148,163,184,0.06))",
          }}
        >
          <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", marginBottom: "0.65rem" }}>
            <strong style={{ fontSize: "0.92rem", display: "inline-flex", alignItems: "center", gap: "0.4rem" }}>
              <HardDrive size={15} /> Quick Navigation
            </strong>
            <span style={{ fontSize: "0.75rem", opacity: 0.72 }}>{profileMeta.accentHint}</span>
          </div>
          <div style={{ display: "grid", gridTemplateColumns: "repeat(2, minmax(0, 1fr))", gap: "0.5rem" }}>
            {(
              [
                { route: "cpu", label: "CPU & Cores", icon: <Cpu size={14} /> },
                { route: "gpu", label: "GPUs & VRAM", icon: <Monitor size={14} /> },
                { route: "ram", label: "Memory & Commit", icon: <MemoryStick size={14} /> },
                { route: "storage", label: "Drives & SMART", icon: <HardDrive size={14} /> },
                { route: "battery", label: "Battery & Power", icon: <Battery size={14} /> },
                { route: "sensors", label: "Sensors & Matrix", icon: <Info size={14} /> },
              ] as Array<{ route: NavRoute; label: string; icon: React.ReactNode }>
            ).map((item) => (
              <button
                key={item.route}
                type="button"
                onClick={() => onNavigate(item.route)}
                style={{
                  display: "inline-flex",
                  alignItems: "center",
                  gap: "0.45rem",
                  padding: "0.5rem 0.65rem",
                  borderRadius: "8px",
                  border: "1px solid var(--border-subtle, rgba(148,163,184,0.22))",
                  background: "var(--bg-surface-elevated, rgba(148,163,184,0.05))",
                  color: "inherit",
                  cursor: "pointer",
                  fontSize: "0.81rem",
                  textAlign: "left",
                }}
              >
                {item.icon}
                <span>{item.label}</span>
              </button>
            ))}
          </div>
        </div>
      </section>

      {/* Degraded / Unsupported Collector Notice */}
      {degradedCaps.length > 0 && (
        <section
          role="status"
          style={{
            padding: "0.9rem 1.15rem",
            borderRadius: "12px",
            border: "1px solid rgba(245, 158, 11, 0.35)",
            background: "rgba(245, 158, 11, 0.08)",
            display: "flex",
            flexWrap: "wrap",
            alignItems: "center",
            justifyContent: "space-between",
            gap: "0.75rem",
          }}
        >
          <div style={{ display: "flex", alignItems: "flex-start", gap: "0.6rem" }}>
            <AlertTriangle size={17} color="#f59e0b" style={{ marginTop: "2px", flexShrink: 0 }} />
            <div style={{ fontSize: "0.84rem" }}>
              <strong>
                {degradedCaps.length} collector{degradedCaps.length === 1 ? "" : "s"} currently unavailable or unsupported:
              </strong>{" "}
              {degradedCaps.map((c) => `${c.name} (${unavailableLabel(c.availability)})`).join(", ")}. Unavailable metrics
              are explicitly labeled and never replaced with 0.
            </div>
          </div>
          <button
            type="button"
            onClick={() => onNavigate("sensors")}
            style={{
              padding: "0.38rem 0.72rem",
              borderRadius: "8px",
              border: "1px solid rgba(245, 158, 11, 0.45)",
              background: "transparent",
              color: "inherit",
              cursor: "pointer",
              fontSize: "0.79rem",
              fontWeight: 600,
            }}
          >
            View Capability Matrix
          </button>
        </section>
      )}
    </div>
  );
};
