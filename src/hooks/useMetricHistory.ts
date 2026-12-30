import { useCallback, useEffect, useState } from "react";
import { getMetricHistory } from "../lib/tauri";
import type {
  ComponentType,
  HistoryPoint,
  HistorySeries,
} from "../types/hardware";

export interface UseMetricHistoryOptions {
  component: ComponentType;
  componentId?: string | null;
  metricName: string;
  windowMinutes?: number;
  maxPoints?: number;
  enabled?: boolean;
  refreshTrigger?: number;
}

export interface UseMetricHistoryResult {
  series: HistorySeries | null;
  points: HistoryPoint[];
  unit: string;
  loading: boolean;
  error: string | null;
  reload: () => Promise<void>;
}

/**
 * Fetches time-series telemetry history from the local SQLite store (or Preview Mode).
 */
export function useMetricHistory({
  component,
  componentId = null,
  metricName,
  windowMinutes = 60,
  maxPoints = 90,
  enabled = true,
  refreshTrigger = 0,
}: UseMetricHistoryOptions): UseMetricHistoryResult {
  const [series, setSeries] = useState<HistorySeries | null>(null);
  const [loading, setLoading] = useState<boolean>(enabled);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    if (!enabled) return;
    setLoading(true);
    setError(null);
    const endMs = Date.now();
    const startMs = endMs - Math.max(1, windowMinutes) * 60_000;
    try {
      const result = await getMetricHistory({
        component,
        component_id: componentId,
        metric_name: metricName,
        start_ms: startMs,
        end_ms: endMs,
        max_points: maxPoints,
      });
      setSeries(result);
    } catch (err: unknown) {
      setError(
        err instanceof Error ? err.message : "Failed to load metric history.",
      );
    } finally {
      setLoading(false);
    }
  }, [component, componentId, metricName, windowMinutes, maxPoints, enabled]);

  useEffect(() => {
    void load();
  }, [load, refreshTrigger]);

  return {
    series,
    points: series?.points ?? [],
    unit: series?.unit ?? "",
    loading,
    error,
    reload: load,
  };
}
