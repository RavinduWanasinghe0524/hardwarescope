import { useMemo, useState } from "react";
import {
  AppShell,
  ExportModal,
  type NavRoute,
  type PageProps,
} from "./components";
import { useHardwareScope } from "./hooks/useHardwareScope";
import { useTheme } from "./hooks/useTheme";
import {
  BatteryPage,
  CpuPage,
  ExplainPage,
  GpuPage,
  OverviewPage,
  RamPage,
  SensorsPage,
  SettingsPage,
  StoragePage,
  TimelinePage,
} from "./pages";
import type { HealthStatus } from "./types/hardware";

function computeHighestDriveAlert(
  statuses: HealthStatus[],
): HealthStatus {
  if (statuses.includes("Warning")) return "Warning";
  if (statuses.includes("Attention")) return "Attention";
  if (statuses.includes("Normal")) return "Normal";
  return "Unknown";
}

export function App() {
  const [activeRoute, setActiveRoute] = useState<NavRoute>("overview");
  const [exportOpen, setExportOpen] = useState(false);

  const {
    snapshot,
    settings,
    isPreviewMode,
    isRefreshing,
    error,
    lastUpdatedMs,
    updateAppSettings,
    selectProfile,
    toggleTheme,
    triggerRefresh,
    toggleWidget,
  } = useHardwareScope();

  const { resolvedTheme } = useTheme(settings.theme);

  const driveAlertLevel = useMemo(
    () =>
      computeHighestDriveAlert(
        snapshot?.drives.map((d) => d.health_status) ?? [],
      ),
    [snapshot],
  );

  const degradedCount = snapshot?.degraded_collectors.length ?? 0;

  const pageProps: PageProps = {
    snapshot,
    settings,
    activeProfile: settings.active_profile,
    isPreviewMode,
    onUpdateSettings: updateAppSettings,
    onNavigate: setActiveRoute,
    onOpenExport: () => setExportOpen(true),
    onRefreshNow: triggerRefresh,
  };

  const renderPage = () => {
    switch (activeRoute) {
      case "overview":
        return <OverviewPage {...pageProps} />;
      case "cpu":
        return <CpuPage {...pageProps} />;
      case "gpu":
        return <GpuPage {...pageProps} />;
      case "ram":
        return <RamPage {...pageProps} />;
      case "storage":
        return <StoragePage {...pageProps} />;
      case "battery":
        return <BatteryPage {...pageProps} />;
      case "sensors":
        return <SensorsPage {...pageProps} />;
      case "explain":
        return <ExplainPage {...pageProps} />;
      case "timeline":
        return <TimelinePage {...pageProps} />;
      case "settings":
        return <SettingsPage {...pageProps} />;
    }
  };

  return (
    <>
      <AppShell
        activeRoute={activeRoute}
        onNavigate={setActiveRoute}
        activeProfile={settings.active_profile}
        onSelectProfile={(profile) => {
          void selectProfile(profile);
        }}
        theme={settings.theme}
        resolvedTheme={resolvedTheme}
        onToggleTheme={() => {
          void toggleTheme(resolvedTheme);
        }}
        isPreviewMode={isPreviewMode}
        isRefreshing={isRefreshing}
        lastUpdatedMs={lastUpdatedMs}
        widgetEnabled={settings.widget.enabled}
        errorMessage={error}
        degradedCount={degradedCount}
        driveAlertLevel={driveAlertLevel}
        onRefreshNow={triggerRefresh}
        onToggleWidget={toggleWidget}
        onOpenExport={() => setExportOpen(true)}
      >
        {renderPage()}
      </AppShell>

      <ExportModal
        isOpen={exportOpen}
        onClose={() => setExportOpen(false)}
      />
    </>
  );
}

export default App;
