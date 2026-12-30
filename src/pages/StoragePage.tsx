import React, { useEffect, useMemo, useState } from "react";
import { AlertTriangle, HardDrive, ShieldAlert } from "lucide-react";
import {
  AvailabilityPill,
  HistoryChart,
  StatusBadge,
  formatBytes,
  formatPercent,
  formatRelativeTime,
  formatTemp,
  unavailableLabel,
  type PageProps,
} from "../components";
import { getMetricHistory, isReadingAvailable } from "../lib/tauri";
import type { Availability, HealthStatus, HistoryPoint, StorageVolumeSnapshot } from "../types/hardware";

function formatThroughput(bytesPerSec: number | null | undefined, availability: Availability): string {
  if (
    availability !== "Available" ||
    bytesPerSec === null ||
    bytesPerSec === undefined ||
    !Number.isFinite(bytesPerSec) ||
    bytesPerSec < 0
  ) {
    return unavailableLabel(availability);
  }
  return `${formatBytes(bytesPerSec)}/s`;
}

function volumeStatus(vol: StorageVolumeSnapshot): { status: HealthStatus; label: string } {
  if (vol.total_bytes <= 0) return { status: "Unknown", label: "Unknown" };
  const freeRatio = vol.free_bytes / vol.total_bytes;
  if (freeRatio < 0.1 || vol.free_bytes < 15 * 1024 * 1024 * 1024) {
    return { status: "Warning", label: "Low Space" };
  }
  if (freeRatio < 0.15) {
    return { status: "Attention", label: "Getting Full" };
  }
  return { status: "Normal", label: "Healthy" };
}

export const StoragePage: React.FC<PageProps> = ({ snapshot, settings }) => {
  const [selectedDriveId, setSelectedDriveId] = useState<string | null>(null);
  const [tempHistory, setTempHistory] = useState<HistoryPoint[]>([]);

  const drives = snapshot?.drives ?? [];
  const volumes = snapshot?.volumes ?? [];

  const activeDrive = useMemo(() => {
    if (drives.length === 0) return null;
    if (selectedDriveId) {
      const found = drives.find((d) => d.id === selectedDriveId);
      if (found) return found;
    }
    return drives[0];
  }, [drives, selectedDriveId]);

  useEffect(() => {
    if (!activeDrive) return;
    let active = true;
    const now = Date.now();
    getMetricHistory({
      component: "Storage",
      component_id: activeDrive.id,
      metric_name: "drive_temp",
      start_ms: now - 6 * 3600_000,
      end_ms: now,
      max_points: 90,
    })
      .then((series) => {
        if (active) setTempHistory(series.points);
      })
      .catch(() => {
        if (active) setTempHistory([]);
      });
    return () => {
      active = false;
    };
  }, [activeDrive?.id]);

  if (!snapshot) {
    return (
      <div className="page-container" style={{ padding: "1.5rem", opacity: 0.78 }}>
        Loading storage &amp; SMART telemetry…
      </div>
    );
  }

  return (
    <div className="page-container" style={{ display: "flex", flexDirection: "column", gap: "1.15rem" }}>
      {/* Explicit Honest-Data Notice */}
      <section
        role="note"
        style={{
          padding: "0.95rem 1.15rem",
          borderRadius: "12px",
          border: "1px solid rgba(245, 158, 11, 0.38)",
          background: "rgba(245, 158, 11, 0.08)",
          display: "flex",
          alignItems: "flex-start",
          gap: "0.65rem",
          fontSize: "0.85rem",
          lineHeight: 1.5,
        }}
      >
        <ShieldAlert size={18} color="#f59e0b" style={{ marginTop: "2px", flexShrink: 0 }} />
        <div>
          <strong>Honest Storage Telemetry Notice:</strong> Wear is a device-reported estimate. HardwareScope never
          invents a health percentage when data is unavailable, and a drive may fail without prior warning.
        </div>
      </section>

      {/* Physical Drives Section */}
      <section style={{ display: "flex", flexDirection: "column", gap: "0.85rem" }}>
        <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", flexWrap: "wrap", gap: "0.5rem" }}>
          <h2 style={{ margin: 0, fontSize: "1.05rem", display: "inline-flex", alignItems: "center", gap: "0.45rem" }}>
            <HardDrive size={18} color="#f59e0b" />
            Physical Drives ({drives.length})
          </h2>
          <span style={{ fontSize: "0.8rem", opacity: 0.78 }}>
            SMART / NVMe health poll interval: <strong>Every {settings.polling.storage_health_mins} min</strong> ·
            Throughput poll: <strong>{settings.polling.cpu_ram_secs}s</strong>
          </span>
        </div>

        {drives.length === 0 ? (
          <div
            className="panel-card"
            style={{
              padding: "1.2rem",
              borderRadius: "12px",
              border: "1px solid var(--border-subtle, rgba(148,163,184,0.22))",
              background: "var(--bg-card, rgba(148,163,184,0.06))",
              fontSize: "0.88rem",
            }}
          >
            No physical drives were reported by the Windows storage collector.
          </div>
        ) : (
          <div style={{ display: "flex", flexDirection: "column", gap: "0.9rem" }}>
            {drives.map((drive) => {
              const isSelected = activeDrive?.id === drive.id;
              return (
                <div
                  key={drive.id}
                  onClick={() => setSelectedDriveId(drive.id)}
                  className="panel-card"
                  style={{
                    padding: "1.05rem 1.2rem",
                    borderRadius: "12px",
                    border: isSelected
                      ? "1.5px solid var(--accent, #14b8a6)"
                      : "1px solid var(--border-subtle, rgba(148,163,184,0.22))",
                    background: "var(--bg-card, rgba(148,163,184,0.06))",
                    cursor: "pointer",
                  }}
                >
                  <div
                    style={{
                      display: "flex",
                      flexWrap: "wrap",
                      justifyContent: "space-between",
                      alignItems: "flex-start",
                      gap: "0.65rem",
                      marginBottom: "0.75rem",
                    }}
                  >
                    <div>
                      <div style={{ display: "flex", alignItems: "center", gap: "0.55rem", flexWrap: "wrap" }}>
                        <strong style={{ fontSize: "1rem" }}>{drive.model}</strong>
                        <span
                          style={{
                            fontSize: "0.72rem",
                            fontWeight: 700,
                            padding: "0.14rem 0.5rem",
                            borderRadius: "999px",
                            background: "rgba(148, 163, 184, 0.18)",
                          }}
                        >
                          {drive.interface_type} · {drive.media_type}
                        </span>
                        <StatusBadge status={drive.health_status} />
                      </div>
                      <div style={{ marginTop: "0.28rem", fontSize: "0.82rem", opacity: 0.82 }}>
                        Capacity: <strong>{formatBytes(drive.capacity_bytes)}</strong> · Source:{" "}
                        <strong>{drive.source}</strong> · Updated {formatRelativeTime(drive.temperature_c.timestamp_ms)}
                      </div>
                    </div>
                    <AvailabilityPill availability={drive.availability} source={drive.source} />
                  </div>

                  {/* Health Reason */}
                  <div
                    style={{
                      padding: "0.55rem 0.75rem",
                      borderRadius: "8px",
                      background:
                        drive.health_status === "Warning"
                          ? "rgba(239, 68, 68, 0.12)"
                          : drive.health_status === "Attention"
                            ? "rgba(245, 158, 11, 0.1)"
                            : "var(--bg-surface-elevated, rgba(148,163,184,0.06))",
                      fontSize: "0.82rem",
                      marginBottom: "0.85rem",
                      display: "flex",
                      alignItems: "center",
                      gap: "0.45rem",
                    }}
                  >
                    {drive.health_status !== "Normal" && <AlertTriangle size={14} color="#f59e0b" />}
                    <span>{drive.health_reason}</span>
                  </div>

                  {/* SMART & Live I/O Counters Grid */}
                  <div
                    style={{
                      display: "grid",
                      gridTemplateColumns: "repeat(auto-fit, minmax(150px, 1fr))",
                      gap: "0.65rem",
                      fontSize: "0.82rem",
                    }}
                  >
                    <div style={{ padding: "0.55rem 0.7rem", borderRadius: "8px", background: "var(--bg-surface-elevated, rgba(148,163,184,0.05))" }}>
                      <div style={{ opacity: 0.72, fontSize: "0.75rem" }}>Read / Write</div>
                      <div style={{ fontWeight: 600, fontVariantNumeric: "tabular-nums", marginTop: "0.2rem" }}>
                        {formatThroughput(drive.read_bytes_per_sec.value, drive.read_bytes_per_sec.availability)} /{" "}
                        {formatThroughput(drive.write_bytes_per_sec.value, drive.write_bytes_per_sec.availability)}
                      </div>
                    </div>

                    <div style={{ padding: "0.55rem 0.7rem", borderRadius: "8px", background: "var(--bg-surface-elevated, rgba(148,163,184,0.05))" }}>
                      <div style={{ opacity: 0.72, fontSize: "0.75rem" }}>Temperature</div>
                      <div style={{ fontWeight: 600, fontVariantNumeric: "tabular-nums", marginTop: "0.2rem" }}>
                        {isReadingAvailable(drive.temperature_c) ? (
                          formatTemp(drive.temperature_c.value, drive.temperature_c.availability)
                        ) : (
                          <AvailabilityPill availability={drive.temperature_c.availability} note={drive.temperature_c.note} />
                        )}
                      </div>
                    </div>

                    <div style={{ padding: "0.55rem 0.7rem", borderRadius: "8px", background: "var(--bg-surface-elevated, rgba(148,163,184,0.05))" }}>
                      <div style={{ opacity: 0.72, fontSize: "0.75rem" }}>Wear (Device Est.)</div>
                      <div style={{ fontWeight: 600, fontVariantNumeric: "tabular-nums", marginTop: "0.2rem" }}>
                        {isReadingAvailable(drive.wear_pct) ? (
                          formatPercent(drive.wear_pct.value, drive.wear_pct.availability)
                        ) : (
                          <AvailabilityPill availability={drive.wear_pct.availability} note={drive.wear_pct.note} />
                        )}
                      </div>
                    </div>

                    <div style={{ padding: "0.55rem 0.7rem", borderRadius: "8px", background: "var(--bg-surface-elevated, rgba(148,163,184,0.05))" }}>
                      <div style={{ opacity: 0.72, fontSize: "0.75rem" }}>Power-On Hours</div>
                      <div style={{ fontWeight: 600, fontVariantNumeric: "tabular-nums", marginTop: "0.2rem" }}>
                        {isReadingAvailable(drive.power_on_hours) ? (
                          `${Math.round(drive.power_on_hours.value ?? 0).toLocaleString()} h`
                        ) : (
                          <AvailabilityPill availability={drive.power_on_hours.availability} note={drive.power_on_hours.note} />
                        )}
                      </div>
                    </div>

                    <div style={{ padding: "0.55rem 0.7rem", borderRadius: "8px", background: "var(--bg-surface-elevated, rgba(148,163,184,0.05))" }}>
                      <div style={{ opacity: 0.72, fontSize: "0.75rem" }}>SMART / Media Errors</div>
                      <div style={{ fontWeight: 600, fontVariantNumeric: "tabular-nums", marginTop: "0.2rem" }}>
                        {isReadingAvailable(drive.error_count) ? (
                          Math.round(drive.error_count.value ?? 0).toLocaleString()
                        ) : (
                          <AvailabilityPill availability={drive.error_count.availability} note={drive.error_count.note} />
                        )}
                      </div>
                    </div>

                    <div style={{ padding: "0.55rem 0.7rem", borderRadius: "8px", background: "var(--bg-surface-elevated, rgba(148,163,184,0.05))" }}>
                      <div style={{ opacity: 0.72, fontSize: "0.75rem" }}>NVMe Critical Warning</div>
                      <div style={{ fontWeight: 600, marginTop: "0.2rem" }}>
                        {drive.nvme_warning === true
                          ? "Active Warning"
                          : drive.nvme_warning === false
                            ? "Clear"
                            : "Not applicable / N/A"}
                      </div>
                    </div>
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </section>

      {/* Selected Drive Temperature History */}
      {activeDrive && (
        <section
          className="panel-card"
          style={{
            padding: "1rem 1.2rem",
            borderRadius: "12px",
            border: "1px solid var(--border-subtle, rgba(148,163,184,0.22))",
            background: "var(--bg-card, rgba(148,163,184,0.06))",
          }}
        >
          <HistoryChart
            title={`Temperature History — ${activeDrive.model} (Last 6h)`}
            data={isReadingAvailable(activeDrive.temperature_c) ? tempHistory : []}
            unit="°C"
            color="#f59e0b"
            height={190}
            limitValue={settings.alerts.drive_temp_high_c}
            emptyMessage={
              isReadingAvailable(activeDrive.temperature_c)
                ? "No historical temperature samples for this drive yet."
                : `Drive temperature is ${unavailableLabel(activeDrive.temperature_c.availability)}.`
            }
          />
        </section>
      )}

      {/* Mounted Volumes Section */}
      <section
        className="panel-card"
        style={{
          padding: "1rem 1.2rem",
          borderRadius: "12px",
          border: "1px solid var(--border-subtle, rgba(148,163,184,0.22))",
          background: "var(--bg-card, rgba(148,163,184,0.06))",
        }}
      >
        <strong style={{ fontSize: "0.95rem", display: "block", marginBottom: "0.8rem" }}>
          Mounted Volumes ({volumes.length})
        </strong>
        {volumes.length === 0 ? (
          <p style={{ margin: 0, fontSize: "0.85rem", opacity: 0.75 }}>No mounted volumes detected.</p>
        ) : (
          <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(260px, 1fr))", gap: "0.85rem" }}>
            {volumes.map((vol) => {
              const usedPct = vol.total_bytes > 0 ? Math.min(100, (vol.used_bytes / vol.total_bytes) * 100) : 0;
              const badge = volumeStatus(vol);
              return (
                <div
                  key={vol.mount_point}
                  style={{
                    padding: "0.85rem 1rem",
                    borderRadius: "10px",
                    border: "1px solid var(--border-subtle, rgba(148,163,184,0.2))",
                    background: "var(--bg-surface-elevated, rgba(148,163,184,0.04))",
                  }}
                >
                  <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: "0.5rem", marginBottom: "0.35rem" }}>
                    <div>
                      <strong>{vol.mount_point}</strong>{" "}
                      <span style={{ opacity: 0.8 }}>{vol.label || "Local Disk"}</span>
                    </div>
                    <StatusBadge status={badge.status} label={badge.label} />
                  </div>
                  <div style={{ fontSize: "0.78rem", opacity: 0.76, marginBottom: "0.5rem" }}>
                    Filesystem: {vol.file_system} · Free: <strong>{formatBytes(vol.free_bytes)}</strong> of{" "}
                    {formatBytes(vol.total_bytes)}
                  </div>
                  <div style={{ height: "8px", borderRadius: "999px", background: "rgba(148,163,184,0.22)", overflow: "hidden" }}>
                    <div
                      style={{
                        width: `${usedPct}%`,
                        height: "100%",
                        background:
                          badge.status === "Warning"
                            ? "#ef4444"
                            : badge.status === "Attention"
                              ? "#f59e0b"
                              : "#14b8a6",
                      }}
                    />
                  </div>
                  <div style={{ marginTop: "0.35rem", fontSize: "0.76rem", opacity: 0.75, fontVariantNumeric: "tabular-nums" }}>
                    {usedPct.toFixed(1)}% used ({formatBytes(vol.used_bytes)})
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </section>
    </div>
  );
};
