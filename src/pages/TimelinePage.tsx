import React, { useEffect, useMemo, useState } from "react";
import {
  Clock,
  Eye,
  EyeOff,
  GitCompare,
  HardDrive,
  History,
  RefreshCw,
} from "lucide-react";
import {
  StatusBadge,
  formatRelativeTime,
  type PageProps,
} from "../components";
import {
  compareSessions,
  getInventoryAndDiffs,
  getTimelineEvents,
} from "../lib/tauri";
import type {
  HealthStatus,
  InventoryReport,
  SessionComparison,
  Severity,
  TimelineEvent,
} from "../types/hardware";

const SEVERITIES: Array<"All" | Severity> = ["All", "Info", "Attention", "Warning", "Critical"];

const COMPARE_PRESETS = [
  { id: "1h", label: "Last 1h vs Previous 1h", spanMs: 60 * 60_000, labelA: "Previous 1h", labelB: "Last 1h" },
  { id: "30m", label: "Last 30m vs Previous 30m", spanMs: 30 * 60_000, labelA: "Previous 30m", labelB: "Last 30m" },
  { id: "6h", label: "Last 6h vs Previous 6h", spanMs: 6 * 3600_000, labelA: "Previous 6h", labelB: "Last 6h" },
];

function severityToStatus(sev: Severity): HealthStatus {
  if (sev === "Critical" || sev === "Warning") return "Warning";
  if (sev === "Attention") return "Attention";
  return "Normal";
}

function fmtOpt(val: number | null, suffix: string, decimals = 1): string {
  if (val === null || !Number.isFinite(val)) return "Unavailable";
  return `${val.toFixed(decimals)}${suffix}`;
}

function fmtDelta(val: number | null, suffix: string): string {
  if (val === null || !Number.isFinite(val)) return "N/A";
  const sign = val > 0 ? "+" : "";
  return `${sign}${val.toFixed(1)}${suffix}`;
}

function maskSerial(serial: string): string {
  if (serial.length <= 4) return "••••";
  return `${"•".repeat(Math.max(4, serial.length - 4))}${serial.slice(-4)}`;
}

export const TimelinePage: React.FC<PageProps> = () => {
  const [events, setEvents] = useState<TimelineEvent[]>([]);
  const [inventory, setInventory] = useState<InventoryReport | null>(null);
  const [severityFilter, setSeverityFilter] = useState<"All" | Severity>("All");
  const [typeFilter, setTypeFilter] = useState<string>("All");
  const [revealSerials, setRevealSerials] = useState<boolean>(false);

  const [presetId, setPresetId] = useState<string>("1h");
  const [labelA, setLabelA] = useState<string>("Session A (Earlier / Battery)");
  const [labelB, setLabelB] = useState<string>("Session B (Recent / AC)");
  const [comparison, setComparison] = useState<SessionComparison | null>(null);
  const [comparing, setComparing] = useState<boolean>(false);

  const loadData = async () => {
    try {
      const [evts, inv] = await Promise.all([getTimelineEvents(null, 120), getInventoryAndDiffs()]);
      setEvents(evts);
      setInventory(inv);
    } catch {
      // keep previous state on transient error
    }
  };

  useEffect(() => {
    void loadData();
  }, []);

  const runComparison = async (presetKey = presetId, customA = labelA, customB = labelB) => {
    const preset = COMPARE_PRESETS.find((p) => p.id === presetKey) ?? COMPARE_PRESETS[0];
    const now = Date.now();
    setComparing(true);
    try {
      const result = await compareSessions({
        label_a: customA.trim() || preset.labelA,
        start_a_ms: now - preset.spanMs * 2,
        end_a_ms: now - preset.spanMs,
        label_b: customB.trim() || preset.labelB,
        start_b_ms: now - preset.spanMs,
        end_b_ms: now,
      });
      setComparison(result);
    } catch {
      setComparison(null);
    } finally {
      setComparing(false);
    }
  };

  useEffect(() => {
    void runComparison("1h", labelA, labelB);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const eventTypes = useMemo(() => {
    const set = new Set<string>();
    events.forEach((e) => set.add(e.event_type));
    return ["All", ...Array.from(set).sort()];
  }, [events]);

  const filteredEvents = useMemo(() => {
    return events.filter((e) => {
      if (severityFilter !== "All" && e.severity !== severityFilter) return false;
      if (typeFilter !== "All" && e.event_type !== typeFilter) return false;
      return true;
    });
  }, [events, severityFilter, typeFilter]);

  return (
    <div className="page-container" style={{ display: "flex", flexDirection: "column", gap: "1.2rem" }}>
      {/* 1. Chronological Timeline Events */}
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
        <div style={{ display: "flex", flexWrap: "wrap", justifyContent: "space-between", alignItems: "center", gap: "0.65rem" }}>
          <h2 style={{ margin: 0, fontSize: "1.05rem", display: "inline-flex", alignItems: "center", gap: "0.45rem" }}>
            <History size={18} color="#14b8a6" />
            Chronological Timeline Events ({filteredEvents.length})
          </h2>
          <button
            type="button"
            onClick={() => void loadData()}
            style={{
              display: "inline-flex",
              alignItems: "center",
              gap: "0.35rem",
              padding: "0.35rem 0.7rem",
              borderRadius: "7px",
              border: "1px solid var(--border-subtle, rgba(148,163,184,0.28))",
              background: "transparent",
              color: "inherit",
              cursor: "pointer",
              fontSize: "0.78rem",
            }}
          >
            <RefreshCw size={13} />
            Refresh
          </button>
        </div>

        {/* Severity & Event Type Filters */}
        <div style={{ display: "flex", flexWrap: "wrap", alignItems: "center", gap: "0.75rem" }}>
          <div style={{ display: "flex", flexWrap: "wrap", gap: "0.3rem", alignItems: "center" }}>
            <span style={{ fontSize: "0.78rem", opacity: 0.75, marginRight: "0.2rem" }}>Severity:</span>
            {SEVERITIES.map((sev) => (
              <button
                key={sev}
                type="button"
                onClick={() => setSeverityFilter(sev)}
                style={{
                  padding: "0.25rem 0.6rem",
                  borderRadius: "6px",
                  border: "1px solid var(--border-subtle, rgba(148,163,184,0.28))",
                  background: severityFilter === sev ? "var(--accent, #0d9488)" : "transparent",
                  color: severityFilter === sev ? "#ffffff" : "inherit",
                  cursor: "pointer",
                  fontSize: "0.76rem",
                  fontWeight: 600,
                }}
              >
                {sev}
              </button>
            ))}
          </div>

          <label style={{ display: "inline-flex", alignItems: "center", gap: "0.4rem", fontSize: "0.78rem" }}>
            <span style={{ opacity: 0.75 }}>Type:</span>
            <select
              value={typeFilter}
              onChange={(e) => setTypeFilter(e.target.value)}
              style={{
                padding: "0.28rem 0.55rem",
                borderRadius: "6px",
                border: "1px solid var(--border-subtle, rgba(148,163,184,0.3))",
                background: "var(--bg-input, transparent)",
                color: "inherit",
                fontSize: "0.78rem",
              }}
            >
              {eventTypes.map((t) => (
                <option key={t} value={t}>
                  {t}
                </option>
              ))}
            </select>
          </label>
        </div>

        {filteredEvents.length === 0 ? (
          <p style={{ margin: 0, fontSize: "0.86rem", opacity: 0.75 }}>
            No timeline events match the current severity/type filter.
          </p>
        ) : (
          <div style={{ display: "flex", flexDirection: "column", gap: "0.65rem" }}>
            {filteredEvents.map((evt) => (
              <div
                key={evt.id}
                style={{
                  padding: "0.85rem 1rem",
                  borderRadius: "10px",
                  border: "1px solid var(--border-subtle, rgba(148,163,184,0.2))",
                  background: "var(--bg-surface-elevated, rgba(148,163,184,0.04))",
                  display: "flex",
                  flexDirection: "column",
                  gap: "0.4rem",
                }}
              >
                <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", flexWrap: "wrap", gap: "0.5rem" }}>
                  <div style={{ display: "flex", alignItems: "center", gap: "0.5rem", flexWrap: "wrap" }}>
                    <StatusBadge status={severityToStatus(evt.severity)} label={evt.severity} />
                    <strong style={{ fontSize: "0.92rem" }}>{evt.title}</strong>
                    <code
                      style={{
                        fontSize: "0.72rem",
                        padding: "0.12rem 0.45rem",
                        borderRadius: "5px",
                        background: "rgba(148,163,184,0.16)",
                      }}
                    >
                      {evt.event_type}
                    </code>
                  </div>
                  <span style={{ fontSize: "0.76rem", opacity: 0.75, display: "inline-flex", alignItems: "center", gap: "0.3rem" }}>
                    <Clock size={12} />
                    {formatRelativeTime(evt.timestamp_ms)} ({new Date(evt.timestamp_ms).toLocaleTimeString()})
                  </span>
                </div>
                <p style={{ margin: 0, fontSize: "0.84rem", opacity: 0.88, lineHeight: 1.45 }}>{evt.details}</p>
                {evt.evidence.length > 0 && (
                  <div style={{ display: "flex", flexWrap: "wrap", gap: "0.35rem", marginTop: "0.15rem" }}>
                    {evt.evidence.map((ev, idx) => (
                      <span
                        key={idx}
                        style={{
                          fontSize: "0.74rem",
                          padding: "0.16rem 0.5rem",
                          borderRadius: "6px",
                          background: "rgba(148,163,184,0.14)",
                        }}
                      >
                        {ev}
                      </span>
                    ))}
                  </div>
                )}
              </div>
            ))}
          </div>
        )}
      </section>

      {/* 2. Hardware Inventory & Historical Diffs */}
      <section
        className="panel-card"
        style={{
          padding: "1.05rem 1.2rem",
          borderRadius: "12px",
          border: "1px solid var(--border-subtle, rgba(148,163,184,0.22))",
          background: "var(--bg-card, rgba(148,163,184,0.06))",
          display: "flex",
          flexDirection: "column",
          gap: "0.9rem",
        }}
      >
        <div style={{ display: "flex", flexWrap: "wrap", justifyContent: "space-between", alignItems: "center", gap: "0.65rem" }}>
          <div>
            <h2 style={{ margin: 0, fontSize: "1.05rem", display: "inline-flex", alignItems: "center", gap: "0.45rem" }}>
              <HardDrive size={18} color="#38bdf8" />
              Hardware Inventory &amp; Changes
            </h2>
            <div style={{ fontSize: "0.78rem", opacity: 0.76, marginTop: "0.2rem" }}>
              Serial numbers are masked in the UI by default and excluded from shared exports unless explicitly enabled.
            </div>
          </div>

          <button
            type="button"
            onClick={() => setRevealSerials((prev) => !prev)}
            style={{
              display: "inline-flex",
              alignItems: "center",
              gap: "0.4rem",
              padding: "0.36rem 0.75rem",
              borderRadius: "7px",
              border: "1px solid var(--border-subtle, rgba(148,163,184,0.3))",
              background: "transparent",
              color: "inherit",
              cursor: "pointer",
              fontSize: "0.78rem",
            }}
          >
            {revealSerials ? <EyeOff size={14} /> : <Eye size={14} />}
            {revealSerials ? "Mask Serial Numbers" : "Reveal Serial Numbers"}
          </button>
        </div>

        {/* Detected Inventory Items */}
        {!inventory || inventory.items.length === 0 ? (
          <p style={{ margin: 0, fontSize: "0.85rem", opacity: 0.75 }}>No hardware inventory snapshot captured yet.</p>
        ) : (
          <div style={{ overflowX: "auto" }}>
            <table style={{ width: "100%", borderCollapse: "collapse", fontSize: "0.83rem" }}>
              <thead>
                <tr style={{ textAlign: "left", borderBottom: "1px solid var(--border-subtle, rgba(148,163,184,0.25))", opacity: 0.78 }}>
                  <th style={{ padding: "0.5rem 0.6rem" }}>Component</th>
                  <th style={{ padding: "0.5rem 0.6rem" }}>Name</th>
                  <th style={{ padding: "0.5rem 0.6rem" }}>Specs</th>
                  <th style={{ padding: "0.5rem 0.6rem" }}>Serial Number</th>
                  <th style={{ padding: "0.5rem 0.6rem", textAlign: "right" }}>First Seen</th>
                </tr>
              </thead>
              <tbody>
                {inventory.items.map((item) => (
                  <tr
                    key={item.id}
                    style={{ borderBottom: "1px solid var(--border-subtle, rgba(148,163,184,0.14))" }}
                  >
                    <td style={{ padding: "0.55rem 0.6rem", fontWeight: 600 }}>{item.component}</td>
                    <td style={{ padding: "0.55rem 0.6rem" }}>
                      <div>{item.name}</div>
                      {item.identifier && (
                        <div style={{ fontSize: "0.74rem", opacity: 0.68 }}>{item.identifier}</div>
                      )}
                    </td>
                    <td style={{ padding: "0.55rem 0.6rem" }}>
                      <div style={{ display: "flex", flexWrap: "wrap", gap: "0.3rem" }}>
                        {Object.entries(item.specs).map(([k, v]) => (
                          <span
                            key={k}
                            style={{
                              fontSize: "0.74rem",
                              padding: "0.14rem 0.45rem",
                              borderRadius: "5px",
                              background: "rgba(148,163,184,0.14)",
                            }}
                          >
                            {k}: {v}
                          </span>
                        ))}
                      </div>
                    </td>
                    <td style={{ padding: "0.55rem 0.6rem", fontFamily: "monospace", fontSize: "0.8rem" }}>
                      {item.serial_number
                        ? revealSerials
                          ? item.serial_number
                          : maskSerial(item.serial_number)
                        : "—"}
                    </td>
                    <td style={{ padding: "0.55rem 0.6rem", textAlign: "right", opacity: 0.78 }}>
                      {new Date(item.first_seen_ms).toLocaleDateString()}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}

        {/* Historical Inventory Diffs */}
        <div>
          <strong style={{ fontSize: "0.9rem", display: "block", marginBottom: "0.55rem" }}>
            Detected Hardware Inventory Changes ({inventory?.diffs.length ?? 0})
          </strong>
          {!inventory || inventory.diffs.length === 0 ? (
            <p style={{ margin: 0, fontSize: "0.83rem", opacity: 0.75 }}>
              No hardware additions, removals, or capacity changes detected across saved snapshots.
            </p>
          ) : (
            <div style={{ display: "flex", flexDirection: "column", gap: "0.5rem" }}>
              {inventory.diffs.map((diff) => (
                <div
                  key={diff.id}
                  style={{
                    padding: "0.7rem 0.9rem",
                    borderRadius: "8px",
                    background: "var(--bg-surface-elevated, rgba(148,163,184,0.05))",
                    border: "1px solid var(--border-subtle, rgba(148,163,184,0.18))",
                    fontSize: "0.82rem",
                    display: "flex",
                    justifyContent: "space-between",
                    flexWrap: "wrap",
                    gap: "0.5rem",
                  }}
                >
                  <div>
                    <span
                      style={{
                        fontWeight: 700,
                        marginRight: "0.45rem",
                        color:
                          diff.change_type === "Added"
                            ? "#22c55e"
                            : diff.change_type === "Removed"
                              ? "#ef4444"
                              : "#f59e0b",
                      }}
                    >
                      [{diff.change_type}]
                    </span>
                    <strong>{diff.item_name}</strong> ({diff.component}) — {diff.summary}
                    {(diff.previous_value || diff.current_value) && (
                      <div style={{ fontSize: "0.76rem", opacity: 0.78, marginTop: "0.2rem" }}>
                        {diff.previous_value ?? "None"} → {diff.current_value ?? "Removed"}
                      </div>
                    )}
                  </div>
                  <span style={{ opacity: 0.72, fontSize: "0.76rem" }}>{formatRelativeTime(diff.timestamp_ms)}</span>
                </div>
              ))}
            </div>
          )}
        </div>
      </section>

      {/* 3. Session Comparison Panel */}
      <section
        className="panel-card"
        style={{
          padding: "1.05rem 1.2rem",
          borderRadius: "12px",
          border: "1px solid var(--border-subtle, rgba(148,163,184,0.22))",
          background: "var(--bg-card, rgba(148,163,184,0.06))",
          display: "flex",
          flexDirection: "column",
          gap: "0.9rem",
        }}
      >
        <div style={{ display: "flex", flexWrap: "wrap", justifyContent: "space-between", alignItems: "center", gap: "0.65rem" }}>
          <h2 style={{ margin: 0, fontSize: "1.05rem", display: "inline-flex", alignItems: "center", gap: "0.45rem" }}>
            <GitCompare size={18} color="#a78bfa" />
            Session Comparison (e.g., AC vs Battery / Recent Windows)
          </h2>
          <div style={{ display: "flex", flexWrap: "wrap", gap: "0.35rem" }}>
            {COMPARE_PRESETS.map((p) => (
              <button
                key={p.id}
                type="button"
                onClick={() => {
                  setPresetId(p.id);
                  void runComparison(p.id, labelA, labelB);
                }}
                style={{
                  padding: "0.28rem 0.65rem",
                  borderRadius: "6px",
                  border: "1px solid var(--border-subtle, rgba(148,163,184,0.28))",
                  background: presetId === p.id ? "var(--accent, #0d9488)" : "transparent",
                  color: presetId === p.id ? "#ffffff" : "inherit",
                  cursor: "pointer",
                  fontSize: "0.76rem",
                  fontWeight: 600,
                }}
              >
                {p.label}
              </button>
            ))}
          </div>
        </div>

        <div style={{ display: "flex", flexWrap: "wrap", gap: "0.65rem", alignItems: "flex-end" }}>
          <label style={{ display: "flex", flexDirection: "column", gap: "0.25rem", flex: "1 1 200px", fontSize: "0.78rem" }}>
            <span style={{ opacity: 0.78 }}>Session A Label</span>
            <input
              type="text"
              value={labelA}
              onChange={(e) => setLabelA(e.target.value)}
              style={{
                padding: "0.42rem 0.65rem",
                borderRadius: "7px",
                border: "1px solid var(--border-subtle, rgba(148,163,184,0.3))",
                background: "var(--bg-input, transparent)",
                color: "inherit",
                fontSize: "0.83rem",
              }}
            />
          </label>
          <label style={{ display: "flex", flexDirection: "column", gap: "0.25rem", flex: "1 1 200px", fontSize: "0.78rem" }}>
            <span style={{ opacity: 0.78 }}>Session B Label</span>
            <input
              type="text"
              value={labelB}
              onChange={(e) => setLabelB(e.target.value)}
              style={{
                padding: "0.42rem 0.65rem",
                borderRadius: "7px",
                border: "1px solid var(--border-subtle, rgba(148,163,184,0.3))",
                background: "var(--bg-input, transparent)",
                color: "inherit",
                fontSize: "0.83rem",
              }}
            />
          </label>
          <button
            type="button"
            disabled={comparing}
            onClick={() => void runComparison(presetId, labelA, labelB)}
            style={{
              padding: "0.46rem 0.9rem",
              borderRadius: "7px",
              border: "none",
              background: "var(--accent, #0d9488)",
              color: "#ffffff",
              fontWeight: 600,
              fontSize: "0.82rem",
              cursor: "pointer",
            }}
          >
            {comparing ? "Comparing…" : "Compare Sessions"}
          </button>
        </div>

        {comparison && (
          <>
            <div style={{ overflowX: "auto" }}>
              <table style={{ width: "100%", borderCollapse: "collapse", fontSize: "0.83rem" }}>
                <thead>
                  <tr style={{ textAlign: "left", borderBottom: "1px solid var(--border-subtle, rgba(148,163,184,0.25))", opacity: 0.78 }}>
                    <th style={{ padding: "0.5rem 0.6rem" }}>Metric</th>
                    <th style={{ padding: "0.5rem 0.6rem", textAlign: "right" }}>{comparison.session_a.label}</th>
                    <th style={{ padding: "0.5rem 0.6rem", textAlign: "right" }}>{comparison.session_b.label}</th>
                    <th style={{ padding: "0.5rem 0.6rem", textAlign: "right" }}>Delta (B − A)</th>
                  </tr>
                </thead>
                <tbody style={{ fontVariantNumeric: "tabular-nums" }}>
                  <tr style={{ borderBottom: "1px solid var(--border-subtle, rgba(148,163,184,0.14))" }}>
                    <td style={{ padding: "0.5rem 0.6rem" }}>Power Source</td>
                    <td style={{ padding: "0.5rem 0.6rem", textAlign: "right" }}>{comparison.session_a.power_source_summary}</td>
                    <td style={{ padding: "0.5rem 0.6rem", textAlign: "right" }}>{comparison.session_b.power_source_summary}</td>
                    <td style={{ padding: "0.5rem 0.6rem", textAlign: "right", opacity: 0.7 }}>—</td>
                  </tr>
                  <tr style={{ borderBottom: "1px solid var(--border-subtle, rgba(148,163,184,0.14))" }}>
                    <td style={{ padding: "0.5rem 0.6rem" }}>Samples Recorded</td>
                    <td style={{ padding: "0.5rem 0.6rem", textAlign: "right" }}>{comparison.session_a.sample_count}</td>
                    <td style={{ padding: "0.5rem 0.6rem", textAlign: "right" }}>{comparison.session_b.sample_count}</td>
                    <td style={{ padding: "0.5rem 0.6rem", textAlign: "right", opacity: 0.7 }}>—</td>
                  </tr>
                  <tr style={{ borderBottom: "1px solid var(--border-subtle, rgba(148,163,184,0.14))" }}>
                    <td style={{ padding: "0.5rem 0.6rem" }}>Avg / Max CPU</td>
                    <td style={{ padding: "0.5rem 0.6rem", textAlign: "right" }}>
                      {fmtOpt(comparison.session_a.avg_cpu_pct, "%")} / {fmtOpt(comparison.session_a.max_cpu_pct, "%")}
                    </td>
                    <td style={{ padding: "0.5rem 0.6rem", textAlign: "right" }}>
                      {fmtOpt(comparison.session_b.avg_cpu_pct, "%")} / {fmtOpt(comparison.session_b.max_cpu_pct, "%")}
                    </td>
                    <td style={{ padding: "0.5rem 0.6rem", textAlign: "right", fontWeight: 600 }}>
                      {fmtDelta(comparison.cpu_delta_pct, "%")}
                    </td>
                  </tr>
                  <tr style={{ borderBottom: "1px solid var(--border-subtle, rgba(148,163,184,0.14))" }}>
                    <td style={{ padding: "0.5rem 0.6rem" }}>Avg / Max RAM</td>
                    <td style={{ padding: "0.5rem 0.6rem", textAlign: "right" }}>
                      {fmtOpt(comparison.session_a.avg_ram_pct, "%")} / {fmtOpt(comparison.session_a.max_ram_pct, "%")}
                    </td>
                    <td style={{ padding: "0.5rem 0.6rem", textAlign: "right" }}>
                      {fmtOpt(comparison.session_b.avg_ram_pct, "%")} / {fmtOpt(comparison.session_b.max_ram_pct, "%")}
                    </td>
                    <td style={{ padding: "0.5rem 0.6rem", textAlign: "right", fontWeight: 600 }}>
                      {fmtDelta(comparison.ram_delta_pct, "%")}
                    </td>
                  </tr>
                  <tr style={{ borderBottom: "1px solid var(--border-subtle, rgba(148,163,184,0.14))" }}>
                    <td style={{ padding: "0.5rem 0.6rem" }}>Avg GPU / Max Temp</td>
                    <td style={{ padding: "0.5rem 0.6rem", textAlign: "right" }}>
                      {fmtOpt(comparison.session_a.avg_gpu_pct, "%")} / {fmtOpt(comparison.session_a.max_gpu_temp_c, " °C")}
                    </td>
                    <td style={{ padding: "0.5rem 0.6rem", textAlign: "right" }}>
                      {fmtOpt(comparison.session_b.avg_gpu_pct, "%")} / {fmtOpt(comparison.session_b.max_gpu_temp_c, " °C")}
                    </td>
                    <td style={{ padding: "0.5rem 0.6rem", textAlign: "right", fontWeight: 600 }}>
                      {fmtDelta(comparison.gpu_delta_pct, "%")}
                    </td>
                  </tr>
                  <tr style={{ borderBottom: "1px solid var(--border-subtle, rgba(148,163,184,0.14))" }}>
                    <td style={{ padding: "0.5rem 0.6rem" }}>Avg Discharge / Est. Energy</td>
                    <td style={{ padding: "0.5rem 0.6rem", textAlign: "right" }}>
                      {fmtOpt(comparison.session_a.avg_discharge_w, " W")} / {fmtOpt(comparison.session_a.estimated_energy_wh, " Wh")}
                    </td>
                    <td style={{ padding: "0.5rem 0.6rem", textAlign: "right" }}>
                      {fmtOpt(comparison.session_b.avg_discharge_w, " W")} / {fmtOpt(comparison.session_b.estimated_energy_wh, " Wh")}
                    </td>
                    <td style={{ padding: "0.5rem 0.6rem", textAlign: "right", fontWeight: 600 }}>
                      {fmtDelta(comparison.discharge_delta_w, " W")}
                    </td>
                  </tr>
                </tbody>
              </table>
            </div>

            {comparison.notes.length > 0 && (
              <ul style={{ margin: "0 0 0 1.15rem", padding: 0, fontSize: "0.8rem", opacity: 0.82 }}>
                {comparison.notes.map((n, idx) => (
                  <li key={idx}>{n}</li>
                ))}
              </ul>
            )}
          </>
        )}
      </section>
    </div>
  );
};
