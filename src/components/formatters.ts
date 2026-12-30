/**
 * Honest telemetry formatters for HardwareScope.
 *
 * Core invariant: NEVER substitute "0%", "0 °C", "0 W", or "0 MHz" when a reading
 * is null, undefined, non-finite, or marked unavailable/unsupported/permission-required.
 */

import type { Availability } from "../types/hardware";

/**
 * Returns an explicit human-readable label for a non-available reading state.
 */
export function unavailableLabel(availability?: Availability): string {
  switch (availability) {
    case "Unsupported":
      return "Unsupported";
    case "PermissionRequired":
      return "Admin required";
    case "Error":
      return "Sensor error";
    case "Unavailable":
    case "Available":
    default:
      return "Unavailable";
  }
}

function isUsableNumber(
  val: number | null | undefined,
  availability?: Availability,
): val is number {
  if (availability && availability !== "Available") {
    return false;
  }
  return typeof val === "number" && Number.isFinite(val);
}

/**
 * Formats a byte count into human-readable binary/SI-friendly units (B, KB, MB, GB, TB).
 * Returns "Unavailable" when null/undefined/non-finite.
 */
export function formatBytes(bytes: number | null | undefined): string {
  if (typeof bytes !== "number" || !Number.isFinite(bytes) || bytes < 0) {
    return "Unavailable";
  }
  if (bytes === 0) return "0 B";

  const units = ["B", "KB", "MB", "GB", "TB", "PB"];
  const base = 1024;
  const idx = Math.min(
    units.length - 1,
    Math.floor(Math.log(bytes) / Math.log(base)),
  );
  const value = bytes / Math.pow(base, idx);
  const decimals = idx === 0 ? 0 : value >= 100 ? 0 : value >= 10 ? 1 : 2;
  return `${value.toFixed(decimals)} ${units[idx]}`;
}

/**
 * Formats a percentage value honestly. Never displays "0%" for missing data.
 */
export function formatPercent(
  val: number | null | undefined,
  availability?: Availability,
): string {
  if (!isUsableNumber(val, availability)) {
    return unavailableLabel(availability);
  }
  const rounded = Math.round(val * 10) / 10;
  return `${rounded.toFixed(rounded % 1 === 0 ? 0 : 1)}%`;
}

/**
 * Formats a Celsius temperature reading honestly. Never displays "0 °C" for missing data.
 */
export function formatTemp(
  celsius: number | null | undefined,
  availability?: Availability,
): string {
  if (!isUsableNumber(celsius, availability)) {
    return unavailableLabel(availability);
  }
  const rounded = Math.round(celsius * 10) / 10;
  return `${rounded.toFixed(rounded % 1 === 0 ? 0 : 1)} °C`;
}

/**
 * Formats a power reading in Watts honestly. Never displays "0 W" for missing data.
 */
export function formatWatts(
  watts: number | null | undefined,
  availability?: Availability,
): string {
  if (!isUsableNumber(watts, availability)) {
    return unavailableLabel(availability);
  }
  const rounded = Math.round(watts * 10) / 10;
  return `${rounded.toFixed(1)} W`;
}

/**
 * Formats a clock frequency in MHz (switching to GHz at >= 1000 MHz for readability).
 */
export function formatClockMhz(
  mhz: number | null | undefined,
  availability?: Availability,
): string {
  if (!isUsableNumber(mhz, availability)) {
    return unavailableLabel(availability);
  }
  if (mhz >= 1000) {
    return `${(mhz / 1000).toFixed(2)} GHz`;
  }
  return `${Math.round(mhz)} MHz`;
}

/**
 * Formats a duration in minutes as e.g. "3h 42m" or "18m".
 */
export function formatDurationMinutes(mins: number | null | undefined): string {
  if (typeof mins !== "number" || !Number.isFinite(mins) || mins < 0) {
    return "Unavailable";
  }
  const totalMinutes = Math.round(mins);
  if (totalMinutes < 60) {
    return `${totalMinutes}m`;
  }
  const hours = Math.floor(totalMinutes / 60);
  const rem = totalMinutes % 60;
  return rem === 0 ? `${hours}h` : `${hours}h ${rem}m`;
}

/**
 * Formats an epoch timestamp (ms) relative to now (e.g. "Just now", "12s ago", "4m ago").
 */
export function formatRelativeTime(timestampMs: number): string {
  if (typeof timestampMs !== "number" || !Number.isFinite(timestampMs) || timestampMs <= 0) {
    return "Unknown time";
  }
  const diffSec = Math.round((Date.now() - timestampMs) / 1000);
  if (diffSec < 0) {
    return "Just now";
  }
  if (diffSec < 5) {
    return "Just now";
  }
  if (diffSec < 60) {
    return `${diffSec}s ago`;
  }
  const diffMin = Math.floor(diffSec / 60);
  if (diffMin < 60) {
    return `${diffMin}m ago`;
  }
  const diffHours = Math.floor(diffMin / 60);
  if (diffHours < 24) {
    return `${diffHours}h ago`;
  }
  const diffDays = Math.floor(diffHours / 24);
  return `${diffDays}d ago`;
}
