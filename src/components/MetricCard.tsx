import type React from "react";
import type { Availability, HealthStatus } from "../types/hardware";
import { AvailabilityPill } from "./AvailabilityPill";
import { StatusBadge } from "./StatusBadge";
import { formatRelativeTime } from "./formatters";

export interface MetricCardProps {
  title: string;
  value: string;
  subtitle?: string;
  status?: HealthStatus;
  availability?: Availability;
  source?: string;
  timestampMs?: number;
  onClick?: () => void;
  children?: React.ReactNode;
  compact?: boolean;
  accentColor?: string;
}

/**
 * Precision telemetry card displaying a primary hardware metric, semantic status,
 * optional child breakdown, and provenance metadata (source + timestamp).
 */
export function MetricCard({
  title,
  value,
  subtitle,
  status,
  availability,
  source,
  timestampMs,
  onClick,
  children,
  compact = false,
  accentColor,
}: MetricCardProps) {
  const isUnavailable = availability != null && availability !== "Available";
  const isInteractive = typeof onClick === "function";

  const handleKeyDown = (event: React.KeyboardEvent<HTMLDivElement>) => {
    if (!isInteractive) return;
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      onClick();
    }
  };

  const hasFooter = Boolean(source || timestampMs != null);

  return (
    <div
      className={[
        "hs-metric-card",
        compact ? "is-compact" : "",
        isInteractive ? "is-clickable" : "",
      ]
        .filter(Boolean)
        .join(" ")}
      onClick={onClick}
      onKeyDown={handleKeyDown}
      role={isInteractive ? "button" : undefined}
      tabIndex={isInteractive ? 0 : undefined}
    >
      {accentColor ? (
        <div
          className="hs-metric-card-accent"
          style={{ background: accentColor }}
          aria-hidden="true"
        />
      ) : null}

      <div className="hs-metric-card-header">
        <span className="hs-metric-card-title">{title}</span>
        {status ? (
          <StatusBadge status={status} />
        ) : isUnavailable && availability ? (
          <AvailabilityPill availability={availability} />
        ) : null}
      </div>

      <div
        className={[
          "hs-metric-card-value",
          isUnavailable ? "is-unavailable" : "",
        ]
          .filter(Boolean)
          .join(" ")}
      >
        {value}
      </div>

      {subtitle ? <div className="hs-metric-card-subtitle">{subtitle}</div> : null}

      {children ? <div className="hs-metric-card-body">{children}</div> : null}

      {hasFooter ? (
        <div className="hs-metric-card-footer">
          <span className="hs-metric-card-source" title={source}>
            {source ?? ""}
          </span>
          {timestampMs != null ? (
            <span className="tabular-nums">{formatRelativeTime(timestampMs)}</span>
          ) : null}
        </div>
      ) : null}
    </div>
  );
}
