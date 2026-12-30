import React, { useEffect, useState } from "react";
import {
  Bell,
  Database,
  LayoutGrid,
  Lock,
  Palette,
  Power,
  RotateCcw,
  Save,
  ShieldCheck,
  Sliders,
} from "lucide-react";
import type { PageProps } from "../components";
import {
  createDefaultSettings,
  setWidgetOptions,
  toggleWidgetWindow,
} from "../lib/tauri";
import type { AppSettings, ThemeMode, ViewProfile } from "../types/hardware";

const THEMES: ThemeMode[] = ["Dark", "Light", "System"];
const PROFILES: ViewProfile[] = ["Everyday", "Laptop", "Gaming", "Storage", "Developer"];
const WIDGET_METRIC_OPTIONS = [
  { id: "cpu_usage", label: "CPU Usage (%)" },
  { id: "ram_usage", label: "RAM Usage (%)" },
  { id: "gpu_usage", label: "GPU Utilization (%)" },
  { id: "gpu_temp", label: "GPU Temperature (°C)" },
  { id: "drive_temp", label: "SSD Temperature (°C)" },
  { id: "battery_charge", label: "Battery Charge (%)" },
  { id: "battery_discharge", label: "Battery Discharge (W)" },
];

export const SettingsPage: React.FC<PageProps> = ({ settings, onUpdateSettings }) => {
  const [draft, setDraft] = useState<AppSettings>(settings);
  const [saving, setSaving] = useState(false);
  const [statusMessage, setStatusMessage] = useState<string | null>(null);

  useEffect(() => {
    setDraft(settings);
  }, [settings]);

  const handleSave = async () => {
    setSaving(true);
    setStatusMessage(null);
    try {
      await onUpdateSettings(draft);
      await setWidgetOptions(draft.widget);
      setStatusMessage("Settings saved locally.");
    } catch (err) {
      setStatusMessage(err instanceof Error ? err.message : "Failed to save settings.");
    } finally {
      setSaving(false);
    }
  };

  const handleReset = () => {
    setDraft(createDefaultSettings());
    setStatusMessage("Defaults restored in editor — click Save Settings to apply.");
  };

  const handleToggleWidget = async () => {
    try {
      const enabled = await toggleWidgetWindow();
      const next: AppSettings = {
        ...draft,
        widget: { ...draft.widget, enabled },
      };
      setDraft(next);
      await onUpdateSettings(next);
      setStatusMessage(enabled ? "Mini widget shown." : "Mini widget hidden.");
    } catch (err) {
      setStatusMessage(err instanceof Error ? err.message : "Could not toggle mini widget.");
    }
  };

  const toggleWidgetMetric = (metricId: string) => {
    const exists = draft.widget.metrics.includes(metricId);
    const nextMetrics = exists
      ? draft.widget.metrics.filter((m) => m !== metricId)
      : [...draft.widget.metrics, metricId];
    setDraft({
      ...draft,
      widget: { ...draft.widget, metrics: nextMetrics },
    });
  };

  const sectionStyle: React.CSSProperties = {
    padding: "1.05rem 1.2rem",
    borderRadius: "12px",
    border: "1px solid var(--border-subtle, rgba(148,163,184,0.22))",
    background: "var(--bg-card, rgba(148,163,184,0.06))",
    display: "flex",
    flexDirection: "column",
    gap: "0.85rem",
  };

  const inputStyle: React.CSSProperties = {
    padding: "0.42rem 0.6rem",
    borderRadius: "7px",
    border: "1px solid var(--border-subtle, rgba(148,163,184,0.3))",
    background: "var(--bg-input, transparent)",
    color: "inherit",
    fontSize: "0.85rem",
    width: "100%",
    boxSizing: "border-box",
  };

  return (
    <div className="page-container" style={{ display: "flex", flexDirection: "column", gap: "1.15rem" }}>
      {/* Action Header */}
      <section
        style={{
          ...sectionStyle,
          flexDirection: "row",
          flexWrap: "wrap",
          justifyContent: "space-between",
          alignItems: "center",
        }}
      >
        <div>
          <h2 style={{ margin: 0, fontSize: "1.12rem" }}>Application Settings</h2>
          <div style={{ fontSize: "0.82rem", opacity: 0.78, marginTop: "0.2rem" }}>
            Configure appearance, adaptive polling intervals, SQLite retention, alert thresholds, and mini widget.
          </div>
        </div>
        <div style={{ display: "flex", alignItems: "center", gap: "0.5rem", flexWrap: "wrap" }}>
          {statusMessage && (
            <span style={{ fontSize: "0.8rem", color: "var(--accent, #14b8a6)", fontWeight: 600 }}>
              {statusMessage}
            </span>
          )}
          <button
            type="button"
            onClick={handleReset}
            style={{
              display: "inline-flex",
              alignItems: "center",
              gap: "0.35rem",
              padding: "0.44rem 0.8rem",
              borderRadius: "8px",
              border: "1px solid var(--border-subtle, rgba(148,163,184,0.3))",
              background: "transparent",
              color: "inherit",
              cursor: "pointer",
              fontSize: "0.82rem",
            }}
          >
            <RotateCcw size={14} />
            Reset Defaults
          </button>
          <button
            type="button"
            disabled={saving}
            onClick={() => void handleSave()}
            style={{
              display: "inline-flex",
              alignItems: "center",
              gap: "0.4rem",
              padding: "0.46rem 0.95rem",
              borderRadius: "8px",
              border: "none",
              background: "var(--accent, #0d9488)",
              color: "#ffffff",
              fontWeight: 600,
              cursor: "pointer",
              fontSize: "0.83rem",
            }}
          >
            <Save size={14} />
            {saving ? "Saving…" : "Save Settings"}
          </button>
        </div>
      </section>

      {/* Appearance & View Profile */}
      <section style={sectionStyle}>
        <strong style={{ fontSize: "0.96rem", display: "inline-flex", alignItems: "center", gap: "0.45rem" }}>
          <Palette size={17} color="#14b8a6" />
          Theme &amp; Default View Profile
        </strong>
        <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(240px, 1fr))", gap: "1rem" }}>
          <div>
            <div style={{ fontSize: "0.8rem", opacity: 0.8, marginBottom: "0.4rem" }}>Theme Mode</div>
            <div style={{ display: "flex", gap: "0.4rem" }}>
              {THEMES.map((t) => (
                <button
                  key={t}
                  type="button"
                  onClick={() => setDraft({ ...draft, theme: t })}
                  style={{
                    flex: 1,
                    padding: "0.42rem 0.65rem",
                    borderRadius: "7px",
                    border: "1px solid var(--border-subtle, rgba(148,163,184,0.3))",
                    background: draft.theme === t ? "var(--accent, #0d9488)" : "transparent",
                    color: draft.theme === t ? "#ffffff" : "inherit",
                    cursor: "pointer",
                    fontSize: "0.82rem",
                    fontWeight: 600,
                  }}
                >
                  {t}
                </button>
              ))}
            </div>
          </div>

          <label style={{ display: "flex", flexDirection: "column", gap: "0.35rem", fontSize: "0.8rem" }}>
            <span style={{ opacity: 0.8 }}>Default View Profile</span>
            <select
              value={draft.active_profile}
              onChange={(e) => setDraft({ ...draft, active_profile: e.target.value as ViewProfile })}
              style={inputStyle}
            >
              {PROFILES.map((p) => (
                <option key={p} value={p}>
                  {p}
                </option>
              ))}
            </select>
          </label>
        </div>
      </section>

      {/* Polling Intervals */}
      <section style={sectionStyle}>
        <strong style={{ fontSize: "0.96rem", display: "inline-flex", alignItems: "center", gap: "0.45rem" }}>
          <Sliders size={17} color="#38bdf8" />
          Adaptive Polling Intervals
        </strong>
        <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(180px, 1fr))", gap: "0.85rem" }}>
          <label style={{ display: "flex", flexDirection: "column", gap: "0.3rem", fontSize: "0.8rem" }}>
            <span style={{ opacity: 0.8 }}>CPU &amp; RAM (seconds)</span>
            <input
              type="number"
              min={1}
              max={60}
              value={draft.polling.cpu_ram_secs}
              onChange={(e) =>
                setDraft({
                  ...draft,
                  polling: { ...draft.polling, cpu_ram_secs: Math.max(1, Number(e.target.value) || 2) },
                })
              }
              style={inputStyle}
            />
          </label>
          <label style={{ display: "flex", flexDirection: "column", gap: "0.3rem", fontSize: "0.8rem" }}>
            <span style={{ opacity: 0.8 }}>GPU Telemetry (seconds)</span>
            <input
              type="number"
              min={1}
              max={60}
              value={draft.polling.gpu_secs}
              onChange={(e) =>
                setDraft({
                  ...draft,
                  polling: { ...draft.polling, gpu_secs: Math.max(1, Number(e.target.value) || 5) },
                })
              }
              style={inputStyle}
            />
          </label>
          <label style={{ display: "flex", flexDirection: "column", gap: "0.3rem", fontSize: "0.8rem" }}>
            <span style={{ opacity: 0.8 }}>Battery &amp; Power (seconds)</span>
            <input
              type="number"
              min={5}
              max={300}
              value={draft.polling.battery_secs}
              onChange={(e) =>
                setDraft({
                  ...draft,
                  polling: { ...draft.polling, battery_secs: Math.max(5, Number(e.target.value) || 15) },
                })
              }
              style={inputStyle}
            />
          </label>
          <label style={{ display: "flex", flexDirection: "column", gap: "0.3rem", fontSize: "0.8rem" }}>
            <span style={{ opacity: 0.8 }}>Storage Health / SMART (minutes)</span>
            <input
              type="number"
              min={5}
              max={180}
              value={draft.polling.storage_health_mins}
              onChange={(e) =>
                setDraft({
                  ...draft,
                  polling: { ...draft.polling, storage_health_mins: Math.max(5, Number(e.target.value) || 15) },
                })
              }
              style={inputStyle}
            />
          </label>
        </div>

        <label style={{ display: "inline-flex", alignItems: "center", gap: "0.55rem", fontSize: "0.84rem", cursor: "pointer" }}>
          <input
            type="checkbox"
            checked={draft.polling.reduce_when_hidden}
            onChange={(e) =>
              setDraft({
                ...draft,
                polling: { ...draft.polling, reduce_when_hidden: e.target.checked },
              })
            }
          />
          <span>Reduce polling frequency automatically when both dashboard and mini widget are hidden</span>
        </label>
      </section>

      {/* SQLite Retention Tiers */}
      <section style={sectionStyle}>
        <strong style={{ fontSize: "0.96rem", display: "inline-flex", alignItems: "center", gap: "0.45rem" }}>
          <Database size={17} color="#a78bfa" />
          SQLite Local Retention Tiers
        </strong>
        <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(200px, 1fr))", gap: "0.85rem" }}>
          <label style={{ display: "flex", flexDirection: "column", gap: "0.3rem", fontSize: "0.8rem" }}>
            <span style={{ opacity: 0.8 }}>Raw Samples (hours — default 24)</span>
            <input
              type="number"
              min={1}
              max={168}
              value={draft.retention.raw_hours}
              onChange={(e) =>
                setDraft({
                  ...draft,
                  retention: { ...draft.retention, raw_hours: Math.max(1, Number(e.target.value) || 24) },
                })
              }
              style={inputStyle}
            />
          </label>
          <label style={{ display: "flex", flexDirection: "column", gap: "0.3rem", fontSize: "0.8rem" }}>
            <span style={{ opacity: 0.8 }}>1-Minute Aggregates (days — default 7)</span>
            <input
              type="number"
              min={1}
              max={90}
              value={draft.retention.minute_days}
              onChange={(e) =>
                setDraft({
                  ...draft,
                  retention: { ...draft.retention, minute_days: Math.max(1, Number(e.target.value) || 7) },
                })
              }
              style={inputStyle}
            />
          </label>
          <label style={{ display: "flex", flexDirection: "column", gap: "0.3rem", fontSize: "0.8rem" }}>
            <span style={{ opacity: 0.8 }}>Hourly Aggregates (days — default 90)</span>
            <input
              type="number"
              min={7}
              max={730}
              value={draft.retention.hourly_days}
              onChange={(e) =>
                setDraft({
                  ...draft,
                  retention: { ...draft.retention, hourly_days: Math.max(7, Number(e.target.value) || 90) },
                })
              }
              style={inputStyle}
            />
          </label>
        </div>
      </section>

      {/* Alert Thresholds & Cooldowns */}
      <section style={sectionStyle}>
        <strong style={{ fontSize: "0.96rem", display: "inline-flex", alignItems: "center", gap: "0.45rem" }}>
          <Bell size={17} color="#f59e0b" />
          Alert Thresholds &amp; Sustained Cooldowns
        </strong>
        <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(185px, 1fr))", gap: "0.85rem" }}>
          <label style={{ display: "flex", flexDirection: "column", gap: "0.3rem", fontSize: "0.8rem" }}>
            <span style={{ opacity: 0.8 }}>CPU High (%)</span>
            <input
              type="number"
              min={50}
              max={100}
              value={draft.alerts.cpu_high_pct}
              onChange={(e) =>
                setDraft({ ...draft, alerts: { ...draft.alerts, cpu_high_pct: Number(e.target.value) || 90 } })
              }
              style={inputStyle}
            />
          </label>
          <label style={{ display: "flex", flexDirection: "column", gap: "0.3rem", fontSize: "0.8rem" }}>
            <span style={{ opacity: 0.8 }}>CPU Sustained (secs)</span>
            <input
              type="number"
              min={10}
              max={600}
              value={draft.alerts.cpu_high_duration_secs}
              onChange={(e) =>
                setDraft({
                  ...draft,
                  alerts: { ...draft.alerts, cpu_high_duration_secs: Number(e.target.value) || 60 },
                })
              }
              style={inputStyle}
            />
          </label>
          <label style={{ display: "flex", flexDirection: "column", gap: "0.3rem", fontSize: "0.8rem" }}>
            <span style={{ opacity: 0.8 }}>RAM High (%)</span>
            <input
              type="number"
              min={50}
              max={99}
              value={draft.alerts.ram_high_pct}
              onChange={(e) =>
                setDraft({ ...draft, alerts: { ...draft.alerts, ram_high_pct: Number(e.target.value) || 88 } })
              }
              style={inputStyle}
            />
          </label>
          <label style={{ display: "flex", flexDirection: "column", gap: "0.3rem", fontSize: "0.8rem" }}>
            <span style={{ opacity: 0.8 }}>RAM Sustained (secs)</span>
            <input
              type="number"
              min={10}
              max={600}
              value={draft.alerts.ram_high_duration_secs}
              onChange={(e) =>
                setDraft({
                  ...draft,
                  alerts: { ...draft.alerts, ram_high_duration_secs: Number(e.target.value) || 60 },
                })
              }
              style={inputStyle}
            />
          </label>
          <label style={{ display: "flex", flexDirection: "column", gap: "0.3rem", fontSize: "0.8rem" }}>
            <span style={{ opacity: 0.8 }}>GPU Temp High (°C)</span>
            <input
              type="number"
              min={50}
              max={110}
              value={draft.alerts.gpu_temp_high_c}
              onChange={(e) =>
                setDraft({ ...draft, alerts: { ...draft.alerts, gpu_temp_high_c: Number(e.target.value) || 85 } })
              }
              style={inputStyle}
            />
          </label>
          <label style={{ display: "flex", flexDirection: "column", gap: "0.3rem", fontSize: "0.8rem" }}>
            <span style={{ opacity: 0.8 }}>Drive Temp High (°C)</span>
            <input
              type="number"
              min={40}
              max={90}
              value={draft.alerts.drive_temp_high_c}
              onChange={(e) =>
                setDraft({ ...draft, alerts: { ...draft.alerts, drive_temp_high_c: Number(e.target.value) || 60 } })
              }
              style={inputStyle}
            />
          </label>
          <label style={{ display: "flex", flexDirection: "column", gap: "0.3rem", fontSize: "0.8rem" }}>
            <span style={{ opacity: 0.8 }}>High Battery Drain (W)</span>
            <input
              type="number"
              min={5}
              max={150}
              value={draft.alerts.battery_drain_high_w}
              onChange={(e) =>
                setDraft({
                  ...draft,
                  alerts: { ...draft.alerts, battery_drain_high_w: Number(e.target.value) || 25 },
                })
              }
              style={inputStyle}
            />
          </label>
          <label style={{ display: "flex", flexDirection: "column", gap: "0.3rem", fontSize: "0.8rem" }}>
            <span style={{ opacity: 0.8 }}>Alert Cooldown (secs)</span>
            <input
              type="number"
              min={30}
              max={3600}
              value={draft.alerts.cooldown_secs}
              onChange={(e) =>
                setDraft({ ...draft, alerts: { ...draft.alerts, cooldown_secs: Number(e.target.value) || 300 } })
              }
              style={inputStyle}
            />
          </label>
        </div>
      </section>

      {/* Mini Widget Preferences */}
      <section style={sectionStyle}>
        <div style={{ display: "flex", flexWrap: "wrap", justifyContent: "space-between", alignItems: "center", gap: "0.6rem" }}>
          <strong style={{ fontSize: "0.96rem", display: "inline-flex", alignItems: "center", gap: "0.45rem" }}>
            <LayoutGrid size={17} color="#14b8a6" />
            Floating Mini Widget Preferences
          </strong>
          <button
            type="button"
            onClick={() => void handleToggleWidget()}
            style={{
              padding: "0.38rem 0.85rem",
              borderRadius: "7px",
              border: "1px solid var(--accent, #14b8a6)",
              background: draft.widget.enabled ? "rgba(20, 184, 166, 0.16)" : "transparent",
              color: "inherit",
              fontWeight: 600,
              cursor: "pointer",
              fontSize: "0.8rem",
            }}
          >
            {draft.widget.enabled ? "Hide Mini Widget" : "Toggle / Show Mini Widget"}
          </button>
        </div>

        <div style={{ display: "flex", flexWrap: "wrap", gap: "0.9rem", alignItems: "center" }}>
          <label style={{ display: "inline-flex", alignItems: "center", gap: "0.45rem", fontSize: "0.84rem", cursor: "pointer" }}>
            <input
              type="checkbox"
              checked={draft.widget.always_on_top}
              onChange={(e) =>
                setDraft({ ...draft, widget: { ...draft.widget, always_on_top: e.target.checked } })
              }
            />
            <span>Always on top</span>
          </label>
          <label style={{ display: "inline-flex", alignItems: "center", gap: "0.45rem", fontSize: "0.84rem", cursor: "pointer" }}>
            <input
              type="checkbox"
              checked={draft.widget.locked}
              onChange={(e) => setDraft({ ...draft, widget: { ...draft.widget, locked: e.target.checked } })}
            />
            <span>Lock widget position</span>
          </label>
          <label style={{ display: "inline-flex", alignItems: "center", gap: "0.55rem", fontSize: "0.84rem" }}>
            <span>Opacity: {Math.round(draft.widget.opacity * 100)}%</span>
            <input
              type="range"
              min={0.45}
              max={1}
              step={0.05}
              value={draft.widget.opacity}
              onChange={(e) =>
                setDraft({ ...draft, widget: { ...draft.widget, opacity: Number(e.target.value) } })
              }
            />
          </label>
        </div>

        <div>
          <div style={{ fontSize: "0.8rem", opacity: 0.78, marginBottom: "0.45rem" }}>Visible Widget Metrics</div>
          <div style={{ display: "flex", flexWrap: "wrap", gap: "0.5rem" }}>
            {WIDGET_METRIC_OPTIONS.map((opt) => {
              const checked = draft.widget.metrics.includes(opt.id);
              return (
                <label
                  key={opt.id}
                  style={{
                    display: "inline-flex",
                    alignItems: "center",
                    gap: "0.4rem",
                    padding: "0.35rem 0.65rem",
                    borderRadius: "8px",
                    border: checked
                      ? "1px solid var(--accent, #14b8a6)"
                      : "1px solid var(--border-subtle, rgba(148,163,184,0.25))",
                    background: checked ? "rgba(20, 184, 166, 0.12)" : "transparent",
                    fontSize: "0.8rem",
                    cursor: "pointer",
                  }}
                >
                  <input
                    type="checkbox"
                    checked={checked}
                    onChange={() => toggleWidgetMetric(opt.id)}
                  />
                  <span>{opt.label}</span>
                </label>
              );
            })}
          </div>
        </div>
      </section>

      {/* Windows Startup & System Tray */}
      <section style={sectionStyle}>
        <strong style={{ fontSize: "0.96rem", display: "inline-flex", alignItems: "center", gap: "0.45rem" }}>
          <Power size={17} color="#22c55e" />
          Windows Startup &amp; System Tray
        </strong>
        <label style={{ display: "inline-flex", alignItems: "center", gap: "0.55rem", fontSize: "0.85rem", cursor: "pointer" }}>
          <input
            type="checkbox"
            checked={draft.start_with_windows}
            onChange={(e) => setDraft({ ...draft, start_with_windows: e.target.checked })}
          />
          <span>
            <strong>Start with Windows (Opt-In)</strong> — Disabled by default; launches quietly when you sign in.
          </span>
        </label>
        <label style={{ display: "inline-flex", alignItems: "center", gap: "0.55rem", fontSize: "0.85rem", cursor: "pointer" }}>
          <input
            type="checkbox"
            checked={draft.minimize_to_tray}
            onChange={(e) => setDraft({ ...draft, minimize_to_tray: e.target.checked })}
          />
          <span>Minimize to system tray when closing the main window</span>
        </label>
      </section>

      {/* Local-Only / Offline Privacy Guarantee Box */}
      <section
        style={{
          padding: "1.05rem 1.2rem",
          borderRadius: "12px",
          border: "1px solid rgba(34, 197, 94, 0.35)",
          background: "rgba(34, 197, 94, 0.08)",
          display: "flex",
          alignItems: "flex-start",
          gap: "0.7rem",
        }}
      >
        <ShieldCheck size={22} color="#22c55e" style={{ marginTop: "2px", flexShrink: 0 }} />
        <div style={{ fontSize: "0.85rem", lineHeight: 1.55 }}>
          <div style={{ display: "flex", alignItems: "center", gap: "0.4rem", fontWeight: 700, marginBottom: "0.25rem" }}>
            <Lock size={14} />
            Local-Only &amp; Offline Privacy Guarantee
          </div>
          HardwareScope operates <strong>100% locally on your Windows PC</strong> with zero cloud accounts, zero
          background analytics, and zero external telemetry transmissions. All sensor history and hardware inventory
          records stay inside your local SQLite database, and shared diagnostic exports redact drive serial numbers and
          hostnames by default.
        </div>
      </section>
    </div>
  );
};
