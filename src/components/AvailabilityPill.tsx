import type { Availability } from "../types/hardware";
import { unavailableLabel } from "./formatters";

export interface AvailabilityPillProps {
  availability: Availability;
  source?: string;
  note?: string | null;
}

function pillClass(availability: Availability): string {
  switch (availability) {
    case "Available":
      return "hs-availability-pill--available";
    case "Unsupported":
      return "hs-availability-pill--unsupported";
    case "PermissionRequired":
      return "hs-availability-pill--permission";
    case "Error":
      return "hs-availability-pill--error";
    case "Unavailable":
    default:
      return "hs-availability-pill--unavailable";
  }
}

/**
 * Honest telemetry availability indicator showing whether a reading is live,
 * unavailable, unsupported, requires elevation, or encountered a collector error.
 */
export function AvailabilityPill({
  availability,
  source,
  note,
}: AvailabilityPillProps) {
  const text =
    availability === "Available" ? "Available" : unavailableLabel(availability);
  const tooltip = [
    `State: ${text}`,
    source ? `Source: ${source}` : null,
    note ? note : null,
  ]
    .filter(Boolean)
    .join(" — ");

  return (
    <span
      className={`hs-availability-pill ${pillClass(availability)}`}
      title={tooltip}
    >
      <span>{text}</span>
      {source ? (
        <span className="hs-availability-source">· {source}</span>
      ) : null}
    </span>
  );
}
