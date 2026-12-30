import type React from "react";
import { useState } from "react";
import {
  Activity,
  BatteryCharging,
  Cpu,
  Download,
  Gauge,
  HardDrive,
  History,
  LayoutDashboard,
  MemoryStick,
  Menu,
  Monitor,
  Moon,
  PictureInPicture2,
  RefreshCw,
  Settings,
  Shield,
  Sparkles,
  Sun,
  Thermometer,
  X,
} from "lucide-react";
import type { HealthStatus, ThemeMode, ViewProfile } from "../types/hardware";
import { formatRelativeTime } from "./formatters";
import type { NavRoute } from "./index";

export interface AppShellProps {
  activeRoute: NavRoute;
  onNavigate: (route: NavRoute) => void;
  activeProfile: ViewProfile;
  onSelectProfile: (profile: ViewProfile) => void;
  theme: ThemeMode;
  resolvedTheme: "dark" | "light";
  onToggleTheme: () => void;
  isPreviewMode: boolean;
  isRefreshing: boolean;
  lastUpdatedMs: number | null;
  widgetEnabled: boolean;
  errorMessage: string | null;
  degradedCount: number;
  driveAlertLevel: HealthStatus;
  onRefreshNow: () => Promise<void>;
  onToggleWidget: () => Promise<void>;
  onOpenExport: () => void;
  children: React.ReactNode;
}

interface NavItemDef {
  route: NavRoute;
  label: string;
  icon: typeof LayoutDashboard;
}

const NAV_GROUPS: Array<{ title: string; items: NavItemDef[] }> = [
  {
    title: "Telemetry",
    items: [
      { route: "overview", label: "Overview", icon: LayoutDashboard },
      { route: "cpu", label: "CPU", icon: Cpu },
      { route: "gpu", label: "GPU", icon: Monitor },
      { route: "ram", label: "Memory (RAM)", icon: MemoryStick },
      { route: "storage", label: "Storage & SMART", icon: HardDrive },
      { route: "battery", label: "Battery & Power", icon: BatteryCharging },
      { route: "sensors", label: "Sensors & Capabilities", icon: Thermometer },
    ],
  },
  {
    title: "Diagnostics",
    items: [
      { route: "explain", label: "Explain My PC", icon: Sparkles },
      { route: "timeline", label: "Timeline & Inventory", icon: History },
    ],
  },
  {
    title: "Application",
    items: [{ route: "settings", label: "Settings", icon: Settings }],
  },
];

const ROUTE_TITLES: Record<NavRoute, string> = {
  overview: "System Overview",
  cpu: "CPU Telemetry",
  gpu: "GPU Telemetry",
  ram: "Memory & Commit Charge",
  storage: "Storage & Drive Health",
  battery: "Battery & Power",
  sensors: "Sensors & Capability Matrix",
  explain: "Explain My PC",
  timeline: "Timeline, Inventory & Sessions",
  settings: "Settings & Privacy",
};

const PROFILES: ViewProfile[] = [
  "Everyday",
  "Laptop",
  "Gaming",
  "Storage",
  "Developer",
];

/**
 * Main responsive desktop shell with sidebar navigation, profile switcher,
 * theme toggle, live status indicator, mini widget toggle, and export action.
 */
export function AppShell({
  activeRoute,
  onNavigate,
  activeProfile,
  onSelectProfile,
  theme,
  resolvedTheme,
  onToggleTheme,
  isPreviewMode,
  isRefreshing,
  lastUpdatedMs,
  widgetEnabled,
  errorMessage,
  degradedCount,
  driveAlertLevel,
  onRefreshNow,
  onToggleWidget,
  onOpenExport,
  children,
}: AppShellProps) {
  const [mobileNavOpen, setMobileNavOpen] = useState(false);

  const handleSelectNav = (route: NavRoute) => {
    onNavigate(route);
    setMobileNavOpen(false);
  };

  return (
    <div className="hs-app">
      {mobileNavOpen ? (
        <div
          className="hs-sidebar-scrim"
          onClick={() => setMobileNavOpen(false)}
          aria-hidden="true"
        />
      ) : null}

      <aside
        className={`hs-sidebar ${mobileNavOpen ? "is-open" : ""}`}
        aria-label="Primary navigation"
      >
        <div className="hs-brand">
          <div className="hs-brand-mark" aria-hidden="true">
            <Gauge size={17} />
          </div>
          <div className="hs-brand-text">
            <span className="hs-brand-title">HardwareScope</span>
            <span className="hs-brand-subtitle">Local Telemetry</span>
          </div>
          {mobileNavOpen ? (
            <button
              type="button"
              className="hs-btn hs-btn-ghost hs-btn-icon"
              style={{ marginLeft: "auto" }}
              onClick={() => setMobileNavOpen(false)}
              aria-label="Close navigation menu"
            >
              <X size={16} />
            </button>
          ) : null}
        </div>

        <nav className="hs-nav">
          {NAV_GROUPS.map((group) => (
            <div key={group.title} className="hs-nav-group">
              <div className="hs-nav-group-label">{group.title}</div>
              {group.items.map(({ route, label, icon: Icon }) => {
                const isActive = activeRoute === route;
                const showStorageDot =
                  route === "storage" &&
                  (driveAlertLevel === "Attention" ||
                    driveAlertLevel === "Warning");
                const showSensorDot = route === "sensors" && degradedCount > 0;

                return (
                  <button
                    key={route}
                    type="button"
                    className={`hs-nav-item ${isActive ? "is-active" : ""}`}
                    aria-current={isActive ? "page" : undefined}
                    onClick={() => handleSelectNav(route)}
                  >
                    <Icon size={15} />
                    <span className="hs-nav-item-label">{label}</span>
                    {showStorageDot ? (
                      <span
                        className={`hs-nav-dot ${
                          driveAlertLevel === "Warning"
                            ? "hs-nav-dot--warning"
                            : "hs-nav-dot--attention"
                        }`}
                        title={`Storage health: ${driveAlertLevel}`}
                      />
                    ) : null}
                    {showSensorDot ? (
                      <span
                        className="hs-nav-dot hs-nav-dot--attention"
                        title={`${degradedCount} degraded or unsupported collector(s)`}
                      />
                    ) : null}
                  </button>
                );
              })}
            </div>
          ))}
        </nav>

        <div className="hs-sidebar-footer">
          <div className="hs-sidebar-status-row">
            <span className="hs-live-indicator">
              <span
                className={[
                  "hs-live-pulse",
                  errorMessage
                    ? "is-error"
                    : isPreviewMode
                      ? "is-preview"
                      : "",
                ]
                  .filter(Boolean)
                  .join(" ")}
                aria-hidden="true"
              />
              <span>
                {errorMessage
                  ? "Collector error"
                  : isPreviewMode
                    ? "Preview Mode"
                    : "Live telemetry"}
              </span>
            </span>
            {lastUpdatedMs ? (
              <span className="tabular-nums">
                {formatRelativeTime(lastUpdatedMs)}
              </span>
            ) : null}
          </div>
          <div className="hs-sidebar-status-row">
            <span style={{ display: "inline-flex", alignItems: "center", gap: 4 }}>
              <Shield size={12} />
              Offline · Local-Only
            </span>
            <span>v0.1.0</span>
          </div>
        </div>
      </aside>

      <div className="hs-main-column">
        <header className="hs-topbar">
          <div className="hs-topbar-left">
            <button
              type="button"
              className="hs-btn hs-btn-ghost hs-btn-icon hs-mobile-menu-btn"
              onClick={() => setMobileNavOpen(true)}
              aria-label="Open navigation menu"
            >
              <Menu size={17} />
            </button>
            <h1 className="hs-topbar-title">{ROUTE_TITLES[activeRoute]}</h1>
            {isPreviewMode ? (
              <span
                className="hs-preview-badge"
                title="Running in browser preview mode without native Tauri backend"
              >
                <Activity size={11} />
                Preview Mode
              </span>
            ) : null}
          </div>

          <div className="hs-topbar-actions">
            <div
              className="hs-profile-switcher"
              role="group"
              aria-label="View profile"
            >
              {PROFILES.map((profile) => (
                <button
                  key={profile}
                  type="button"
                  className={`hs-profile-btn ${
                    activeProfile === profile ? "is-active" : ""
                  }`}
                  aria-pressed={activeProfile === profile}
                  onClick={() => onSelectProfile(profile)}
                >
                  {profile}
                </button>
              ))}
            </div>

            <button
              type="button"
              className="hs-btn hs-btn-icon"
              onClick={() => {
                void onRefreshNow();
              }}
              disabled={isRefreshing}
              title="Refresh sensors now"
              aria-label="Refresh sensors now"
            >
              <RefreshCw
                size={14}
                className={isRefreshing ? "hs-spin" : undefined}
              />
            </button>

            <button
              type="button"
              className="hs-btn hs-btn-icon"
              onClick={onToggleTheme}
              title={`Switch theme (Current: ${theme})`}
              aria-label={`Switch to ${resolvedTheme === "dark" ? "light" : "dark"} theme`}
            >
              {resolvedTheme === "dark" ? <Sun size={14} /> : <Moon size={14} />}
            </button>

            <button
              type="button"
              className={`hs-btn ${widgetEnabled ? "is-active" : ""}`}
              onClick={() => {
                void onToggleWidget();
              }}
              title="Toggle floating mini telemetry widget"
            >
              <PictureInPicture2 size={14} />
              <span>Widget</span>
            </button>

            <button
              type="button"
              className="hs-btn hs-btn-primary"
              onClick={onOpenExport}
            >
              <Download size={14} />
              <span>Export</span>
            </button>
          </div>
        </header>

        <main className="hs-content">
          <div className="hs-content-inner">
            {errorMessage ? (
              <div className="hs-banner hs-banner--warning" role="alert">
                <span>
                  Unable to fetch latest hardware snapshot: {errorMessage}
                </span>
              </div>
            ) : null}
            {children}
          </div>
        </main>
      </div>
    </div>
  );
}
