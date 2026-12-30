import React, { useCallback, useEffect, useState } from "react";
import {
  ChevronDown,
  ChevronUp,
  Cpu,
  Download,
  HeartPulse,
  Info,
  RefreshCw,
  Sparkles,
} from "lucide-react";
import {
  StatusBadge,
  formatRelativeTime,
  type PageProps,
} from "../components";
import { getExplainReport } from "../lib/tauri";
import type { ExplainReport, HealthStatus, InsightItem, Severity } from "../types/hardware";

const WINDOWS = [
  { label: "15m", mins: 15 },
  { label: "1h", mins: 60 },
  { label: "6h", mins: 360 },
  { label: "24h", mins: 1440 },
];

function severityToHealthStatus(sev: Severity): HealthStatus {
  switch (sev) {
    case "Critical":
    case "Warning":
      return "Warning";
    case "Attention":
      return "Attention";
    default:
      return "Normal";
  }
}

const InsightCard: React.FC<{ item: InsightItem }> = ({ item }) => {
  const [expanded, setExpanded] = useState(true);

  return (
    <article
      style={{
        padding: "1rem 1.15rem",
        borderRadius: "10px",
        border: "1px solid var(--border-subtle, rgba(148,163,184,0.22))",
        background: "var(--bg-surface-elevated, rgba(148,163,184,0.05))",
        display: "flex",
        flexDirection: "column",
        gap: "0.55rem",
      }}
    >
      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "flex-start", gap: "0.65rem", flexWrap: "wrap" }}>
        <div style={{ display: "flex", alignItems: "center", gap: "0.55rem", flexWrap: "wrap" }}>
          <StatusBadge status={severityToHealthStatus(item.severity)} label={item.severity} />
          <strong style={{ fontSize: "0.95rem" }}>{item.title}</strong>
        </div>
        <span
          style={{
            fontSize: "0.75rem",
            padding: "0.18rem 0.55rem",
            borderRadius: "999px",
            background: "rgba(148, 163, 184, 0.16)",
            opacity: 0.9,
          }}
        >
          Window: {item.time_range}
        </span>
      </div>

      <p style={{ margin: 0, fontSize: "0.86rem", lineHeight: 1.55, opacity: 0.92 }}>{item.explanation}</p>

      {item.evidence.length > 0 && (
        <div>
          <button
            type="button"
            onClick={() => setExpanded((prev) => !prev)}
            style={{
              display: "inline-flex",
              alignItems: "center",
              gap: "0.3rem",
              background: "none",
              border: "none",
              color: "var(--accent, #14b8a6)",
              cursor: "pointer",
              padding: 0,
              fontSize: "0.8rem",
              fontWeight: 600,
            }}
          >
            {expanded ? <ChevronUp size={14} /> : <ChevronDown size={14} />}
            Evidence ({item.evidence.length})
          </button>
          {expanded && (
            <ul
              style={{
                margin: "0.45rem 0 0 1.15rem",
                padding: 0,
                fontSize: "0.81rem",
                opacity: 0.85,
                display: "flex",
                flexDirection: "column",
                gap: "0.25rem",
              }}
            >
              {item.evidence.map((ev, idx) => (
                <li key={idx}>{ev}</li>
              ))}
            </ul>
          )}
        </div>
      )}
    </article>
  );
};

export const ExplainPage: React.FC<PageProps> = ({ onOpenExport }) => {
  const [windowMins, setWindowMins] = useState<number>(60);
  const [report, setReport] = useState<ExplainReport | null>(null);
  const [loading, setLoading] = useState<boolean>(true);
  const [error, setError] = useState<string | null>(null);

  const loadReport = useCallback(async (mins: number) => {
    setLoading(true);
    setError(null);
    try {
      const data = await getExplainReport(mins);
      setReport(data);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to generate local Explain My PC report.");
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void loadReport(windowMins);
  }, [windowMins, loadReport]);

  const workloadInsights = report?.insights.filter((i) => i.category === "Workload") ?? [];
  const healthInsights = report?.insights.filter((i) => i.category === "HardwareHealth") ?? [];

  return (
    <div className="page-container" style={{ display: "flex", flexDirection: "column", gap: "1.15rem" }}>
      {/* Header & Window Controls */}
      <section
        className="panel-card"
        style={{
          padding: "1.1rem 1.25rem",
          borderRadius: "12px",
          border: "1px solid rgba(20, 184, 166, 0.35)",
          background: "var(--bg-card, rgba(20, 184, 166, 0.06))",
          display: "flex",
          flexDirection: "column",
          gap: "0.75rem",
        }}
      >
        <div style={{ display: "flex", flexWrap: "wrap", justifyContent: "space-between", alignItems: "center", gap: "0.75rem" }}>
          <div>
            <div style={{ display: "flex", alignItems: "center", gap: "0.55rem" }}>
              <Sparkles size={20} color="#14b8a6" />
              <h2 style={{ margin: 0, fontSize: "1.12rem" }}>Explain My PC — Deterministic Diagnostics</h2>
            </div>
            <div style={{ marginTop: "0.25rem", fontSize: "0.82rem", opacity: 0.8 }}>
              100% local rule-based evaluation · No AI hallucination · Every finding cites exact time range &amp;
              evidence
            </div>
          </div>

          <div style={{ display: "flex", flexWrap: "wrap", alignItems: "center", gap: "0.45rem" }}>
            {WINDOWS.map((w) => (
              <button
                key={w.mins}
                type="button"
                onClick={() => setWindowMins(w.mins)}
                style={{
                  padding: "0.35rem 0.72rem",
                  borderRadius: "7px",
                  border: "1px solid var(--border-subtle, rgba(148,163,184,0.3))",
                  background: windowMins === w.mins ? "var(--accent, #0d9488)" : "transparent",
                  color: windowMins === w.mins ? "#ffffff" : "inherit",
                  cursor: "pointer",
                  fontSize: "0.8rem",
                  fontWeight: 600,
                }}
              >
                {w.label}
              </button>
            ))}
            <button
              type="button"
              onClick={() => void loadReport(windowMins)}
              disabled={loading}
              style={{
                display: "inline-flex",
                alignItems: "center",
                gap: "0.35rem",
                padding: "0.36rem 0.75rem",
                borderRadius: "7px",
                border: "1px solid var(--border-subtle, rgba(148,163,184,0.3))",
                background: "transparent",
                color: "inherit",
                cursor: "pointer",
                fontSize: "0.8rem",
              }}
            >
              <RefreshCw size={14} />
              Re-evaluate
            </button>
            <button
              type="button"
              onClick={onOpenExport}
              style={{
                display: "inline-flex",
                alignItems: "center",
                gap: "0.4rem",
                padding: "0.38rem 0.85rem",
                borderRadius: "7px",
                border: "none",
                background: "var(--accent, #0d9488)",
                color: "#ffffff",
                cursor: "pointer",
                fontSize: "0.8rem",
                fontWeight: 600,
              }}
            >
              <Download size={14} />
              Export Redacted Report
            </button>
          </div>
        </div>

        {error ? (
          <div style={{ color: "#ef4444", fontSize: "0.86rem" }}>{error}</div>
        ) : (
          <div
            style={{
              padding: "0.8rem 1rem",
              borderRadius: "10px",
              background: "var(--bg-surface-elevated, rgba(148,163,184,0.08))",
              fontSize: "0.9rem",
              lineHeight: 1.55,
            }}
          >
            {loading && !report ? (
              <span>Running deterministic rules over the last {windowMins} minutes…</span>
            ) : (
              <>
                <strong>Plain-Language Summary:</strong> {report?.summary}
                {report && (
                  <div style={{ marginTop: "0.35rem", fontSize: "0.76rem", opacity: 0.72 }}>
                    Evaluated window: Last {report.window_minutes} min · Generated{" "}
                    {formatRelativeTime(report.generated_at_ms)}
                  </div>
                )}
              </>
            )}
          </div>
        )}
      </section>

      {/* Split Insights: Workload vs Hardware Health */}
      <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(340px, 1fr))", gap: "1.1rem" }}>
        {/* Workload Insights */}
        <section
          className="panel-card"
          style={{
            padding: "1.05rem 1.2rem",
            borderRadius: "12px",
            border: "1px solid var(--border-subtle, rgba(148,163,184,0.22))",
            background: "var(--bg-card, rgba(148,163,184,0.06))",
            display: "flex",
            flexDirection: "column",
            gap: "0.8rem",
          }}
        >
          <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between" }}>
            <h3 style={{ margin: 0, fontSize: "0.98rem", display: "inline-flex", alignItems: "center", gap: "0.45rem" }}>
              <Cpu size={17} color="#14b8a6" />
              Workload Insights ({workloadInsights.length})
            </h3>
            <span style={{ fontSize: "0.75rem", opacity: 0.72 }}>Activity &amp; resource pressure</span>
          </div>
          {workloadInsights.length === 0 ? (
            <p style={{ margin: 0, fontSize: "0.85rem", opacity: 0.78 }}>
              No sustained CPU, RAM, GPU, or battery workload anomalies detected in this window.
            </p>
          ) : (
            workloadInsights.map((item) => <InsightCard key={item.id} item={item} />)
          )}
        </section>

        {/* Hardware Health Insights */}
        <section
          className="panel-card"
          style={{
            padding: "1.05rem 1.2rem",
            borderRadius: "12px",
            border: "1px solid var(--border-subtle, rgba(148,163,184,0.22))",
            background: "var(--bg-card, rgba(148,163,184,0.06))",
            display: "flex",
            flexDirection: "column",
            gap: "0.8rem",
          }}
        >
          <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between" }}>
            <h3 style={{ margin: 0, fontSize: "0.98rem", display: "inline-flex", alignItems: "center", gap: "0.45rem" }}>
              <HeartPulse size={17} color="#f59e0b" />
              Hardware Health Insights ({healthInsights.length})
            </h3>
            <span style={{ fontSize: "0.75rem", opacity: 0.72 }}>Drives, battery wear &amp; limits</span>
          </div>
          {healthInsights.length === 0 ? (
            <p style={{ margin: 0, fontSize: "0.85rem", opacity: 0.78 }}>
              No hardware health warnings or degradation notices reported in this window.
            </p>
          ) : (
            healthInsights.map((item) => <InsightCard key={item.id} item={item} />)
          )}
        </section>
      </div>

      {/* Diagnostic Notes */}
      {report && report.notes.length > 0 && (
        <section
          style={{
            padding: "0.9rem 1.15rem",
            borderRadius: "12px",
            border: "1px solid var(--border-subtle, rgba(148,163,184,0.22))",
            background: "var(--bg-surface-elevated, rgba(148,163,184,0.05))",
            fontSize: "0.82rem",
          }}
        >
          <div style={{ display: "flex", alignItems: "center", gap: "0.45rem", fontWeight: 600, marginBottom: "0.4rem" }}>
            <Info size={15} color="#14b8a6" />
            Evaluation Notes &amp; Coverage
          </div>
          <ul style={{ margin: "0 0 0 1.15rem", padding: 0, display: "flex", flexDirection: "column", gap: "0.25rem", opacity: 0.85 }}>
            {report.notes.map((n, idx) => (
              <li key={idx}>{n}</li>
            ))}
          </ul>
        </section>
      )}
    </div>
  );
};
