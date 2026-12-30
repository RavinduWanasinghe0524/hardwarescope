import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  formatBytes,
  formatClockMhz,
  formatDurationMinutes,
  formatPercent,
  formatRelativeTime,
  formatTemp,
  formatWatts,
  unavailableLabel,
} from "../components/formatters";
import type { Availability } from "../types/hardware";

const NON_AVAILABLE_STATES: Array<{ state: Exclude<Availability, "Available">; label: string }> = [
  { state: "Unavailable", label: "Unavailable" },
  { state: "Unsupported", label: "Unsupported" },
  { state: "PermissionRequired", label: "Admin required" },
  { state: "Error", label: "Sensor error" },
];

describe("unavailableLabel", () => {
  it("maps every non-available state to an explicit human-readable label", () => {
    expect(unavailableLabel("Unsupported")).toBe("Unsupported");
    expect(unavailableLabel("PermissionRequired")).toBe("Admin required");
    expect(unavailableLabel("Error")).toBe("Sensor error");
    expect(unavailableLabel("Unavailable")).toBe("Unavailable");
    expect(unavailableLabel("Available")).toBe("Unavailable");
    expect(unavailableLabel(undefined)).toBe("Unavailable");
  });
});

describe("formatBytes", () => {
  it("returns Unavailable for null, undefined, non-finite, or negative inputs", () => {
    expect(formatBytes(null)).toBe("Unavailable");
    expect(formatBytes(undefined)).toBe("Unavailable");
    expect(formatBytes(Number.NaN)).toBe("Unavailable");
    expect(formatBytes(Number.POSITIVE_INFINITY)).toBe("Unavailable");
    expect(formatBytes(-1024)).toBe("Unavailable");
  });

  it("formats genuine zero and valid byte counts accurately", () => {
    expect(formatBytes(0)).toBe("0 B");
    expect(formatBytes(512)).toBe("512 B");
    expect(formatBytes(1024)).toBe("1.00 KB");
    expect(formatBytes(15 * 1024)).toBe("15.0 KB");
    expect(formatBytes(250 * 1024 * 1024)).toBe("250 MB");
    expect(formatBytes(16 * 1024 ** 3)).toBe("16.0 GB");
    expect(formatBytes(2 * 1024 ** 4)).toBe("2.00 TB");
  });
});

describe("formatPercent", () => {
  it("never substitutes 0% for null, undefined, or non-finite values", () => {
    expect(formatPercent(null)).toBe("Unavailable");
    expect(formatPercent(undefined)).toBe("Unavailable");
    expect(formatPercent(Number.NaN, "Available")).toBe("Unavailable");
    expect(formatPercent(Number.POSITIVE_INFINITY, "Available")).toBe("Unavailable");
  });

  it.each(NON_AVAILABLE_STATES)(
    "returns $label when availability is $state even if a numeric fallback is present",
    ({ state, label }) => {
      expect(formatPercent(null, state)).toBe(label);
      expect(formatPercent(0, state)).toBe(label);
      expect(formatPercent(42.5, state)).toBe(label);
    },
  );

  it("formats genuine 0% when Available and valid numbers accurately", () => {
    expect(formatPercent(0, "Available")).toBe("0%");
    expect(formatPercent(0)).toBe("0%");
    expect(formatPercent(50, "Available")).toBe("50%");
    expect(formatPercent(34.56, "Available")).toBe("34.6%");
    expect(formatPercent(100, "Available")).toBe("100%");
  });
});

describe("formatTemp", () => {
  it("never substitutes 0 °C for null, undefined, or non-finite values", () => {
    expect(formatTemp(null)).toBe("Unavailable");
    expect(formatTemp(undefined)).toBe("Unavailable");
    expect(formatTemp(Number.NaN, "Available")).toBe("Unavailable");
    expect(formatTemp(Number.NEGATIVE_INFINITY, "Available")).toBe("Unavailable");
  });

  it.each(NON_AVAILABLE_STATES)(
    "returns $label when availability is $state even if a numeric value is passed",
    ({ state, label }) => {
      expect(formatTemp(null, state)).toBe(label);
      expect(formatTemp(0, state)).toBe(label);
      expect(formatTemp(65, state)).toBe(label);
    },
  );

  it("formats genuine 0 °C when Available and valid temperatures accurately", () => {
    expect(formatTemp(0, "Available")).toBe("0 °C");
    expect(formatTemp(41, "Available")).toBe("41 °C");
    expect(formatTemp(54.34, "Available")).toBe("54.3 °C");
    expect(formatTemp(-4.2, "Available")).toBe("-4.2 °C");
  });
});

describe("formatWatts", () => {
  it("never substitutes 0.0 W for null, undefined, or non-finite values", () => {
    expect(formatWatts(null)).toBe("Unavailable");
    expect(formatWatts(undefined)).toBe("Unavailable");
    expect(formatWatts(Number.NaN, "Available")).toBe("Unavailable");
  });

  it.each(NON_AVAILABLE_STATES)(
    "returns $label when availability is $state even if a numeric value is passed",
    ({ state, label }) => {
      expect(formatWatts(null, state)).toBe(label);
      expect(formatWatts(0, state)).toBe(label);
      expect(formatWatts(18.5, state)).toBe(label);
    },
  );

  it("formats genuine 0.0 W when Available and valid wattages accurately", () => {
    expect(formatWatts(0, "Available")).toBe("0.0 W");
    expect(formatWatts(16.44, "Available")).toBe("16.4 W");
    expect(formatWatts(25, "Available")).toBe("25.0 W");
  });
});

describe("formatClockMhz", () => {
  it("never substitutes 0 MHz for null, undefined, or non-finite values", () => {
    expect(formatClockMhz(null)).toBe("Unavailable");
    expect(formatClockMhz(undefined)).toBe("Unavailable");
    expect(formatClockMhz(Number.NaN, "Available")).toBe("Unavailable");
  });

  it.each(NON_AVAILABLE_STATES)(
    "returns $label when availability is $state even if a numeric value is passed",
    ({ state, label }) => {
      expect(formatClockMhz(null, state)).toBe(label);
      expect(formatClockMhz(0, state)).toBe(label);
      expect(formatClockMhz(3200, state)).toBe(label);
    },
  );

  it("formats genuine 0 MHz, sub-GHz MHz, and GHz frequencies accurately", () => {
    expect(formatClockMhz(0, "Available")).toBe("0 MHz");
    expect(formatClockMhz(850.6, "Available")).toBe("851 MHz");
    expect(formatClockMhz(1000, "Available")).toBe("1.00 GHz");
    expect(formatClockMhz(3450, "Available")).toBe("3.45 GHz");
  });
});

describe("formatDurationMinutes", () => {
  it("returns Unavailable for null, undefined, negative, or non-finite values", () => {
    expect(formatDurationMinutes(null)).toBe("Unavailable");
    expect(formatDurationMinutes(undefined)).toBe("Unavailable");
    expect(formatDurationMinutes(-10)).toBe("Unavailable");
    expect(formatDurationMinutes(Number.NaN)).toBe("Unavailable");
  });

  it("formats genuine 0 minutes, minutes-only, exact hours, and mixed durations", () => {
    expect(formatDurationMinutes(0)).toBe("0m");
    expect(formatDurationMinutes(18)).toBe("18m");
    expect(formatDurationMinutes(60)).toBe("1h");
    expect(formatDurationMinutes(222)).toBe("3h 42m");
  });
});

describe("formatRelativeTime", () => {
  const BASE_NOW = 1_750_000_000_000;

  beforeEach(() => {
    vi.useFakeTimers();
    vi.setSystemTime(BASE_NOW);
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("handles invalid timestamps without throwing", () => {
    expect(formatRelativeTime(0)).toBe("Unknown time");
    expect(formatRelativeTime(-500)).toBe("Unknown time");
    expect(formatRelativeTime(Number.NaN)).toBe("Unknown time");
  });

  it("formats recent, seconds, minutes, hours, and days accurately", () => {
    expect(formatRelativeTime(BASE_NOW + 5_000)).toBe("Just now");
    expect(formatRelativeTime(BASE_NOW - 2_000)).toBe("Just now");
    expect(formatRelativeTime(BASE_NOW - 12_000)).toBe("12s ago");
    expect(formatRelativeTime(BASE_NOW - 4 * 60_000)).toBe("4m ago");
    expect(formatRelativeTime(BASE_NOW - 3 * 3600_000)).toBe("3h ago");
    expect(formatRelativeTime(BASE_NOW - 2 * 86_400_000)).toBe("2d ago");
  });
});
