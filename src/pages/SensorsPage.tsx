import React, { useMemo, useState } from "react";
import { Fan, Info, ShieldCheck, Thermometer } from "lucide-react";
import {
  AvailabilityPill,
  formatRelativeTime,
  unavailableLabel,
  type PageProps,
} from "../components";
import type { SensorCategory } from "../types/hardware";

const CATEGORIES: Array<"All" | SensorCategory> = [
  "All",
  "Temperature",
  "Fan",
  "Power",
  "Voltage",
  "Clock",
  "Other",
];

function formatPollInterval(secs: number): string {
  if (secs >= 60 && secs % 60 === 0) {
    return `${secs / 60}m`;
  }
  return `${secs}s`;
}

export const SensorsPage: React.FC<PageProps> = ({ snapshot }) => {
  const [categoryFilter, setCategoryFilter] = useState<"All" | SensorCategory>("All");

  const sensors = snapshot?.sensors ?? [];
  const capabilities = snapshot?.capabilities ?? [];

  const filteredSensors = useMemo(() => {
    if (categoryFilter === "All") return sensors;
    return sensors.filter((s) => s.category === categoryFilter);
  }, [sensors, categoryFilter]);

  if (!snapshot) {
    return (
      <div className="page-container" style={{ padding: "1.5rem", opacity: 0.78 }}>
        Loading sensors &amp; hardware capability matrix…
      </div>
    );
  }

  return (
    <div className="page-container" style={{ display: "flex", flexDirection: "column", gap: "1.15rem" }}>
      {/* Explicit Scope & Optional Provider Notice */}
      <section
        role="note"
        style={{
          padding: "0.95rem 1.15rem",
          borderRadius: "12px",
          border: "1px solid rgba(56, 189, 248, 0.35)",
          background: "rgba(56, 189, 248, 0.08)",
          display: "flex",
          alignItems: "flex-start",
          gap: "0.65rem",
          fontSize: "0.84rem",
          lineHeight: 1.5,
        }}
      >
        <Info size={17} color="#38bdf8" style={{ marginTop: "2px", flexShrink: 0 }} />
        <div>
          <strong>Read-Only Sensor Policy:</strong> Fan speed control and overclocking are outside v1. CPU package,
          motherboard, and EC fan RPM sensors on Windows may require an optional elevated/vendor sensor provider.
          Unsupported or permission-restricted sensors are clearly marked below and never substituted with 0.
        </div>
      </section>

      {/* Supported Temperatures & Fan RPMs Section */}
      <section
        className="panel-card"
        style={{
          padding: "1.05rem 1.2rem",
          borderRadius: "12px",
          border: "1px solid var(--border-subtle, rgba(148,163,184,0.22))",
          background: "var(--bg-card, rgba(148,163,184,0.06))",
        }}
      >
        <div
          style={{
            display: "flex",
            flexWrap: "wrap",
            justifyContent: "space-between",
            alignItems: "center",
            gap: "0.65rem",
            marginBottom: "0.85rem",
          }}
        >
          <h2 style={{ margin: 0, fontSize: "1.02rem", display: "inline-flex", alignItems: "center", gap: "0.45rem" }}>
            <Thermometer size={18} color="#f59e0b" />
            Temperatures &amp; Fan Sensors ({filteredSensors.length})
          </h2>
          <div style={{ display: "flex", flexWrap: "wrap", gap: "0.35rem" }}>
            {CATEGORIES.map((cat) => (
              <button
                key={cat}
                type="button"
                onClick={() => setCategoryFilter(cat)}
                style={{
                  padding: "0.28rem 0.65rem",
                  borderRadius: "6px",
                  border: "1px solid var(--border-subtle, rgba(148,163,184,0.28))",
                  background: categoryFilter === cat ? "var(--accent, #0d9488)" : "transparent",
                  color: categoryFilter === cat ? "#ffffff" : "inherit",
                  cursor: "pointer",
                  fontSize: "0.78rem",
                  fontWeight: 600,
                }}
              >
                {cat}
              </button>
            ))}
          </div>
        </div>

        {filteredSensors.length === 0 ? (
          <p style={{ margin: 0, fontSize: "0.86rem", opacity: 0.78 }}>
            No sensors reported in the &ldquo;{categoryFilter}&rdquo; category on this system.
          </p>
        ) : (
          <div style={{ overflowX: "auto" }}>
            <table style={{ width: "100%", borderCollapse: "collapse", fontSize: "0.84rem" }}>
              <thead>
                <tr style={{ textAlign: "left", borderBottom: "1px solid var(--border-subtle, rgba(148,163,184,0.25))", opacity: 0.78 }}>
                  <th style={{ padding: "0.55rem 0.6rem" }}>Sensor</th>
                  <th style={{ padding: "0.55rem 0.6rem" }}>Category</th>
                  <th style={{ padding: "0.55rem 0.6rem", textAlign: "right" }}>Reading</th>
                  <th style={{ padding: "0.55rem 0.6rem", textAlign: "right" }}>Device Limit</th>
                  <th style={{ padding: "0.55rem 0.6rem" }}>Availability</th>
                  <th style={{ padding: "0.55rem 0.6rem" }}>Source</th>
                  <th style={{ padding: "0.55rem 0.6rem", textAlign: "right" }}>Updated</th>
                </tr>
              </thead>
              <tbody>
                {filteredSensors.map((sensor) => {
                  const isAvail =
                    sensor.availability === "Available" &&
                    sensor.value !== null &&
                    Number.isFinite(sensor.value);
                  const hasLimit =
                    sensor.limit_value !== null && Number.isFinite(sensor.limit_value);
                  const nearLimit =
                    isAvail &&
                    hasLimit &&
                    (sensor.limit_value as number) > 0 &&
                    (sensor.value as number) >= (sensor.limit_value as number) * 0.9;
                  return (
                    <tr
                      key={sensor.id}
                      style={{ borderBottom: "1px solid var(--border-subtle, rgba(148,163,184,0.14))" }}
                    >
                      <td style={{ padding: "0.6rem", fontWeight: 500 }}>
                        <span style={{ display: "inline-flex", alignItems: "center", gap: "0.4rem" }}>
                          {sensor.category === "Fan" ? (
                            <Fan size={14} opacity={0.75} />
                          ) : (
                            <Thermometer size={14} opacity={0.75} />
                          )}
                          {sensor.name}
                        </span>
                      </td>
                      <td style={{ padding: "0.6rem", opacity: 0.82 }}>{sensor.category}</td>
                      <td
                        style={{
                          padding: "0.6rem",
                          textAlign: "right",
                          fontVariantNumeric: "tabular-nums",
                          fontWeight: 600,
                          color: nearLimit ? "#f59e0b" : "inherit",
                        }}
                      >
                        {isAvail
                          ? `${sensor.value?.toFixed(1).replace(/\.0$/, "")} ${sensor.unit}`
                          : unavailableLabel(sensor.availability)}
                      </td>
                      <td style={{ padding: "0.6rem", textAlign: "right", fontVariantNumeric: "tabular-nums", opacity: 0.82 }}>
                        {hasLimit
                          ? `${(sensor.limit_value as number).toFixed(1).replace(/\.0$/, "")} ${sensor.unit}`
                          : "Not reported"}
                      </td>
                      <td style={{ padding: "0.6rem" }}>
                        <AvailabilityPill availability={sensor.availability} />
                      </td>
                      <td style={{ padding: "0.6rem", opacity: 0.82 }}>{sensor.source}</td>
                      <td style={{ padding: "0.6rem", textAlign: "right", opacity: 0.75 }}>
                        {formatRelativeTime(sensor.timestamp_ms)}
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        )}
      </section>

      {/* Full Hardware Capability Matrix */}
      <section
        className="panel-card"
        style={{
          padding: "1.05rem 1.2rem",
          borderRadius: "12px",
          border: "1px solid var(--border-subtle, rgba(148,163,184,0.22))",
          background: "var(--bg-card, rgba(148,163,184,0.06))",
        }}
      >
        <div style={{ marginBottom: "0.85rem" }}>
          <h2 style={{ margin: 0, fontSize: "1.02rem", display: "inline-flex", alignItems: "center", gap: "0.45rem" }}>
            <ShieldCheck size={18} color="#14b8a6" />
            Hardware Capability Matrix ({capabilities.length} Collectors)
          </h2>
          <p style={{ margin: "0.3rem 0 0", fontSize: "0.82rem", opacity: 0.78 }}>
            Exact status, polling cadence, elevation requirement, and diagnostic notes for every local collector.
          </p>
        </div>

        {capabilities.length === 0 ? (
          <p style={{ margin: 0, fontSize: "0.86rem", opacity: 0.78 }}>No collector capability records available.</p>
        ) : (
          <div style={{ overflowX: "auto" }}>
            <table style={{ width: "100%", borderCollapse: "collapse", fontSize: "0.83rem" }}>
              <thead>
                <tr style={{ textAlign: "left", borderBottom: "1px solid var(--border-subtle, rgba(148,163,184,0.25))", opacity: 0.78 }}>
                  <th style={{ padding: "0.55rem 0.6rem" }}>Collector</th>
                  <th style={{ padding: "0.55rem 0.6rem" }}>Component</th>
                  <th style={{ padding: "0.55rem 0.6rem" }}>Status</th>
                  <th style={{ padding: "0.55rem 0.6rem" }}>Interval</th>
                  <th style={{ padding: "0.55rem 0.6rem" }}>Admin Required</th>
                  <th style={{ padding: "0.55rem 0.6rem" }}>Last Success</th>
                  <th style={{ padding: "0.55rem 0.6rem" }}>Notes / Error</th>
                </tr>
              </thead>
              <tbody>
                {capabilities.map((cap) => (
                  <tr
                    key={cap.collector_id}
                    style={{ borderBottom: "1px solid var(--border-subtle, rgba(148,163,184,0.14))" }}
                  >
                    <td style={{ padding: "0.6rem" }}>
                      <div style={{ fontWeight: 600 }}>{cap.name}</div>
                      <div style={{ fontSize: "0.74rem", opacity: 0.68 }}>{cap.source}</div>
                    </td>
                    <td style={{ padding: "0.6rem" }}>{cap.component}</td>
                    <td style={{ padding: "0.6rem" }}>
                      <AvailabilityPill availability={cap.availability} />
                    </td>
                    <td style={{ padding: "0.6rem", fontVariantNumeric: "tabular-nums" }}>
                      {formatPollInterval(cap.poll_interval_secs)}
                    </td>
                    <td style={{ padding: "0.6rem" }}>
                      {cap.requires_elevation ? (
                        <span style={{ color: "#f59e0b", fontWeight: 600 }}>Yes (Admin)</span>
                      ) : (
                        <span style={{ opacity: 0.8 }}>Standard User</span>
                      )}
                    </td>
                    <td style={{ padding: "0.6rem", opacity: 0.78 }}>
                      {cap.last_success_ms !== null ? formatRelativeTime(cap.last_success_ms) : "Never"}
                    </td>
                    <td style={{ padding: "0.6rem", maxWidth: "340px", lineHeight: 1.4 }}>
                      {cap.last_error && (
                        <div style={{ color: "#f59e0b", marginBottom: cap.notes ? "0.2rem" : 0 }}>
                          {cap.last_error}
                        </div>
                      )}
                      {cap.notes && <div style={{ opacity: 0.82 }}>{cap.notes}</div>}
                      {!cap.last_error && !cap.notes && <span style={{ opacity: 0.6 }}>—</span>}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </section>
    </div>
  );
};
