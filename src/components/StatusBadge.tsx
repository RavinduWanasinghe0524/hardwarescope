import type { HealthStatus } from "../types/hardware";

export interface StatusBadgeProps {
  status: HealthStatus;
  label?: string;
}

const STATUS_CLASS: Record<HealthStatus, string> = {
  Normal: "hs-status-badge--normal",
  Attention: "hs-status-badge--attention",
  Warning: "hs-status-badge--warning",
  Unknown: "hs-status-badge--unknown",
};

/**
 * Accessible 4-state health badge that always pairs color with an explicit text label.
 */
export function StatusBadge({ status, label }: StatusBadgeProps) {
  const displayText = label ?? status;
  return (
    <span
      className={`hs-status-badge ${STATUS_CLASS[status]}`}
      role="status"
      aria-label={`Status: ${displayText}`}
    >
      <span className="hs-status-badge-dot" aria-hidden="true" />
      <span>{displayText}</span>
    </span>
  );
}
