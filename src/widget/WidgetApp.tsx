import { useCallback, useEffect, useMemo, useState } from "react";
import {
  ExternalLink,
  Gauge,
  Lock,
  Pin,
  PinOff,
  SlidersHorizontal,
  Unlock,
  X,
} from "lucide-react";
import {
  formatBytes,
  formatPercent,
  formatTemp,
  formatWatts,
} from "../components/formatters";
import { useTheme } from "../hooks/useTheme";
import {
  createDefaultSettings,
  getLiveSnapshot,
  getSettings,
  isTauriRuntime,
  onSnapshot,
  setWidgetOptions,
  toggleWidgetWindow,
} from "../lib/tauri";
import type {
  AppSettings,
  HardwareSnapshot,
  WidgetSettings,
} from "../types/hardware";

type WidgetMetricKey =
  | "cpu_usage"
  | "ram_usage"
  | "gpu_usage"
  | "gpu_temp"
  | "drive_temp"
  | "battery_charge"
  | "battery_discharge";

interface WidgetMetricChoice {
  key: WidgetMetricKey;
  label: string;
}

const METRIC_CHOICES: WidgetMetricChoice[] = [
  { key: "cpu_usage", label: "CPU" },
  { key: "ram_usage", label: "RAM" },
  { key: "gpu_usage", label: "GPU" },
  { key: "gpu_temp", label: "GPU Temp" },
  { key: "drive_temp", label: "SSD Temp" },
  { key: "battery_charge", label: "Battery" },
  { key: "battery_discharge", label: "Drain W" },
];

interface TileView {
  key: string;
  label: string;
  value: string;
  sub: string;
}

function buildMetricTile(
  key: string,
  snapshot: HardwareSnapshot | null,
): TileView {
  if (!snapshot) {
    return { key, label: key.toUpperCase(), value: "Loading...", sub: "" };
  }

  switch (key) {
    case "cpu_usage": {
      const tempText =
        snapshot.cpu.temperature_c.availability === "Available"
          ? formatTemp(
              snapshot.cpu.temperature_c.value,
              snapshot.cpu.temperature_c.availability,
            )
          : formatWatts(
              snapshot.cpu.package_power_w.value,
              snapshot.cpu.package_power_w.availability,
            );
      return {
        key,
        label: "CPU",
        value: formatPercent(
          snapshot.cpu.total_usage_pct.value,
          snapshot.cpu.total_usage_pct.availability,
        ),
        sub: tempText,
      };
    }

    case "gpu_usage": {
      const primaryGpu =
        snapshot.gpus.find((g) => !g.is_integrated) ?? snapshot.gpus[0];
      if (!primaryGpu) {
        return {
          key,
          label: "GPU",
          value: "Unavailable",
          sub: "No adapter",
        };
      }
      return {
        key,
        label: primaryGpu.is_integrated ? "iGPU" : "GPU",
        value: formatPercent(
          primaryGpu.utilization_pct.value,
          primaryGpu.utilization_pct.availability,
        ),
        sub: formatTemp(
          primaryGpu.temperature_c.value,
          primaryGpu.temperature_c.availability,
        ),
      };
    }

    case "gpu_temp": {
      const primaryGpu =
        snapshot.gpus.find((g) => !g.is_integrated) ?? snapshot.gpus[0];
      if (!primaryGpu) {
        return {
          key,
          label: "GPU Temp",
          value: "Unavailable",
          sub: "No adapter",
        };
      }
      return {
        key,
        label: "GPU Temp",
        value: formatTemp(
          primaryGpu.temperature_c.value,
          primaryGpu.temperature_c.availability,
        ),
        sub: primaryGpu.name,
      };
    }

    case "ram_usage": {
      return {
        key,
        label: "RAM",
        value: formatPercent(
          snapshot.ram.usage_pct.value,
          snapshot.ram.usage_pct.availability,
        ),
        sub: `${formatBytes(snapshot.ram.used_bytes)} / ${formatBytes(snapshot.ram.total_bytes)}`,
      };
    }

    case "drive_temp":
    case "storage_temp": {
      const primaryDrive = snapshot.drives[0];
      if (!primaryDrive) {
        return {
          key,
          label: "SSD Temp",
          value: "Unavailable",
          sub: "No drive",
        };
      }
      return {
        key,
        label: "SSD Temp",
        value: formatTemp(
          primaryDrive.temperature_c.value,
          primaryDrive.temperature_c.availability,
        ),
        sub: `Health: ${primaryDrive.health_status}`,
      };
    }

    case "battery_charge": {
      if (!snapshot.battery.present) {
        return {
          key,
          label: "Battery",
          value: "AC Power",
          sub: "No battery",
        };
      }
      const sub =
        snapshot.battery.charging_state === "Discharging"
          ? formatWatts(
              snapshot.battery.discharge_rate_w.value,
              snapshot.battery.discharge_rate_w.availability,
            )
          : snapshot.battery.charging_state;
      return {
        key,
        label: "Battery",
        value: formatPercent(
          snapshot.battery.charge_pct.value,
          snapshot.battery.charge_pct.availability,
        ),
        sub,
      };
    }

    case "battery_discharge": {
      if (!snapshot.battery.present) {
        return {
          key,
          label: "Drain",
          value: "AC Power",
          sub: "No battery",
        };
      }
      return {
        key,
        label: "Drain",
        value: formatWatts(
          snapshot.battery.discharge_rate_w.value,
          snapshot.battery.discharge_rate_w.availability,
        ),
        sub: snapshot.battery.charging_state,
      };
    }

    default:
      return {
        key,
        label: key,
        value: "Unavailable",
        sub: "",
      };
  }
}

/**
 * Compact translucent floating mini telemetry widget.
 * Supports drag-to-move when unlocked, always-on-top, opacity slider,
 * quick metric toggles, and one-click return to the main dashboard.
 */
export function WidgetApp() {
  const [snapshot, setSnapshot] = useState<HardwareSnapshot | null>(null);
  const [settings, setSettings] = useState<AppSettings>(() =>
    createDefaultSettings(),
  );
  const [drawerOpen, setDrawerOpen] = useState(false);

  useTheme(settings.theme);

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | null = null;

    async function init() {
      try {
        const [loadedSettings, initialSnapshot] = await Promise.all([
          getSettings(),
          getLiveSnapshot(),
        ]);
        if (disposed) return;
        setSettings(loadedSettings);
        setSnapshot(initialSnapshot);
      } catch {
        // Keep defaults in case of transient startup errors.
      }

      try {
        const unsub = await onSnapshot((nextSnap) => {
          if (!disposed) {
            setSnapshot(nextSnap);
          }
        });
        if (disposed) {
          unsub();
        } else {
          unlisten = unsub;
        }
      } catch {
        // Ignore subscription errors during window teardown.
      }
    }

    void init();
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  const applyWidgetOptions = useCallback(async (nextWidget: WidgetSettings) => {
    setSettings((prev) => ({ ...prev, widget: nextWidget }));
    try {
      const updated = await setWidgetOptions(nextWidget);
      setSettings((prev) => ({ ...prev, widget: updated }));
    } catch {
      // Non-fatal in preview mode.
    }
  }, []);

  const toggleMetric = (key: WidgetMetricKey) => {
    const current = settings.widget.metrics;
    const exists = current.includes(key);
    if (exists && current.length <= 1) {
      return; // Always keep at least one metric visible.
    }
    const nextMetrics = exists
      ? current.filter((m) => m !== key)
      : [...current, key];
    void applyWidgetOptions({ ...settings.widget, metrics: nextMetrics });
  };

  const handleOpenDashboard = async () => {
    if (!isTauriRuntime()) {
      window.open("/", "_blank", "noopener,noreferrer");
      return;
    }
    try {
      const { WebviewWindow } = await import("@tauri-apps/api/webviewWindow");
      const mainWin = await WebviewWindow.getByLabel("main");
      if (mainWin) {
        await mainWin.show();
        await mainWin.unminimize();
        await mainWin.setFocus();
      }
    } catch {
      // Ignore if main window label differs.
    }
  };

  const tiles = useMemo(() => {
    const activeKeys =
      settings.widget.metrics.length > 0
        ? settings.widget.metrics
        : ["cpu_usage", "ram_usage", "gpu_usage", "battery_charge"];
    return activeKeys.map((key) => buildMetricTile(key, snapshot));
  }, [settings.widget.metrics, snapshot]);

  const { locked, always_on_top, opacity } = settings.widget;
  const clampedOpacity = Math.max(0.45, Math.min(1, opacity));

  return (
    <div
      className="hs-widget-shell"
      style={{ opacity: clampedOpacity }}
    >
      <div className="hs-widget-header">
        <div
          className={`hs-widget-drag-handle ${locked ? "is-locked" : ""}`}
          data-tauri-drag-region={locked ? undefined : ""}
          title={
            locked
              ? "Position locked — unlock to drag widget"
              : "Drag to reposition widget"
          }
        >
          <Gauge size={13} style={{ color: "var(--accent-primary)", flexShrink: 0 }} />
          <span className="hs-widget-brand">HardwareScope</span>
        </div>

        <div className="hs-widget-controls">
          <button
            type="button"
            className={`hs-widget-icon-btn ${locked ? "is-active" : ""}`}
            onClick={() => {
              void applyWidgetOptions({
                ...settings.widget,
                locked: !locked,
              });
            }}
            title={locked ? "Unlock widget position" : "Lock widget position"}
            aria-label={locked ? "Unlock widget position" : "Lock widget position"}
          >
            {locked ? <Lock size={12} /> : <Unlock size={12} />}
          </button>

          <button
            type="button"
            className={`hs-widget-icon-btn ${always_on_top ? "is-active" : ""}`}
            onClick={() => {
              void applyWidgetOptions({
                ...settings.widget,
                always_on_top: !always_on_top,
              });
            }}
            title={
              always_on_top ? "Disable always on top" : "Enable always on top"
            }
            aria-label="Toggle always on top"
          >
            {always_on_top ? <Pin size={12} /> : <PinOff size={12} />}
          </button>

          <button
            type="button"
            className={`hs-widget-icon-btn ${drawerOpen ? "is-active" : ""}`}
            onClick={() => setDrawerOpen((prev) => !prev)}
            title="Widget options"
            aria-label="Widget options"
          >
            <SlidersHorizontal size={12} />
          </button>

          <button
            type="button"
            className="hs-widget-icon-btn"
            onClick={() => {
              void handleOpenDashboard();
            }}
            title="Open main dashboard"
            aria-label="Open main dashboard"
          >
            <ExternalLink size={12} />
          </button>

          <button
            type="button"
            className="hs-widget-icon-btn"
            onClick={() => {
              void toggleWidgetWindow();
            }}
            title="Hide widget"
            aria-label="Hide widget"
          >
            <X size={12} />
          </button>
        </div>
      </div>

      <div className="hs-widget-metrics">
        {tiles.map((tile) => (
          <div key={tile.key} className="hs-widget-tile">
            <span className="hs-widget-tile-label">{tile.label}</span>
            <span className="hs-widget-tile-value">{tile.value}</span>
            {tile.sub ? (
              <span className="hs-widget-tile-sub" title={tile.sub}>
                {tile.sub}
              </span>
            ) : null}
          </div>
        ))}
      </div>

      {drawerOpen ? (
        <div className="hs-widget-settings-drawer">
          <label className="hs-widget-slider-row">
            <span>Opacity</span>
            <input
              type="range"
              min={0.45}
              max={1}
              step={0.05}
              value={clampedOpacity}
              onChange={(event) => {
                const nextOpacity = Number(event.target.value);
                void applyWidgetOptions({
                  ...settings.widget,
                  opacity: nextOpacity,
                });
              }}
            />
            <span className="mono tabular-nums">
              {Math.round(clampedOpacity * 100)}%
            </span>
          </label>

          <div className="hs-widget-toggles" role="group" aria-label="Widget metrics">
            {METRIC_CHOICES.map((choice) => {
              const active = settings.widget.metrics.includes(choice.key);
              return (
                <button
                  key={choice.key}
                  type="button"
                  className={`hs-widget-chip ${active ? "is-active" : ""}`}
                  onClick={() => toggleMetric(choice.key)}
                >
                  {choice.label}
                </button>
              );
            })}
          </div>
        </div>
      ) : null}

      <div className="hs-widget-footer">
        <span>{!isTauriRuntime() ? "Preview Mode" : "Live"}</span>
        <span>{locked ? "Locked" : "Draggable"}</span>
      </div>
    </div>
  );
}

export default WidgetApp;
