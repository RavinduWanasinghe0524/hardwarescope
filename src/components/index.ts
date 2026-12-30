import type {
  AppSettings,
  HardwareSnapshot,
  ViewProfile,
} from "../types/hardware";

export type NavRoute =
  | "overview"
  | "cpu"
  | "gpu"
  | "ram"
  | "storage"
  | "battery"
  | "sensors"
  | "explain"
  | "timeline"
  | "settings";

export interface PageProps {
  snapshot: HardwareSnapshot | null;
  settings: AppSettings;
  activeProfile: ViewProfile;
  isPreviewMode: boolean;
  onUpdateSettings: (next: AppSettings) => Promise<void>;
  onNavigate: (route: NavRoute) => void;
  onOpenExport: () => void;
  onRefreshNow: () => Promise<void>;
}

export { MetricCard, type MetricCardProps } from "./MetricCard";
export { StatusBadge, type StatusBadgeProps } from "./StatusBadge";
export { AvailabilityPill, type AvailabilityPillProps } from "./AvailabilityPill";
export { HistoryChart, type HistoryChartProps } from "./HistoryChart";
export { ExportModal, type ExportModalProps } from "./ExportModal";
export { AppShell, type AppShellProps } from "./AppShell";

export {
  formatBytes,
  formatPercent,
  formatTemp,
  formatWatts,
  formatClockMhz,
  formatDurationMinutes,
  formatRelativeTime,
  unavailableLabel,
} from "./formatters";
