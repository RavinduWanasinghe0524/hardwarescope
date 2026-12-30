import { useCallback, useEffect, useState } from "react";
import {
  createDefaultSettings,
  getLiveSnapshot,
  getSettings,
  isTauriRuntime,
  onSnapshot,
  onTimelineEvent,
  refreshNow,
  setWindowVisibility,
  toggleWidgetWindow,
  updateSettings,
} from "../lib/tauri";
import type {
  AppSettings,
  HardwareSnapshot,
  TimelineEvent,
  ViewProfile,
} from "../types/hardware";

export interface UseHardwareScopeResult {
  snapshot: HardwareSnapshot | null;
  settings: AppSettings;
  recentEvents: TimelineEvent[];
  isPreviewMode: boolean;
  isLoading: boolean;
  isRefreshing: boolean;
  error: string | null;
  lastUpdatedMs: number | null;
  updateAppSettings: (next: AppSettings) => Promise<void>;
  selectProfile: (profile: ViewProfile) => Promise<void>;
  toggleTheme: (currentResolved: "dark" | "light") => Promise<void>;
  triggerRefresh: () => Promise<void>;
  toggleWidget: () => Promise<void>;
}

/**
 * Primary telemetry controller hook for the HardwareScope main window.
 *
 * Handles:
 * - Initial settings + snapshot hydration
 * - Live snapshot & timeline event subscriptions
 * - Window visibility throttling via `document.visibilitychange` -> `setWindowVisibility`
 * - Settings updates, profile switching, manual refresh, and widget toggling
 */
export function useHardwareScope(): UseHardwareScopeResult {
  const isPreviewMode = !isTauriRuntime();
  const [snapshot, setSnapshot] = useState<HardwareSnapshot | null>(null);
  const [settings, setSettings] = useState<AppSettings>(() =>
    createDefaultSettings(),
  );
  const [recentEvents, setRecentEvents] = useState<TimelineEvent[]>([]);
  const [isLoading, setIsLoading] = useState(true);
  const [isRefreshing, setIsRefreshing] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [lastUpdatedMs, setLastUpdatedMs] = useState<number | null>(null);

  // Hydrate initial settings & snapshot + subscribe to live telemetry events.
  useEffect(() => {
    let disposed = false;
    let unlistenSnapshot: (() => void) | null = null;
    let unlistenTimeline: (() => void) | null = null;

    async function init() {
      try {
        const [loadedSettings, initialSnapshot] = await Promise.all([
          getSettings(),
          getLiveSnapshot(),
        ]);
        if (disposed) return;

        setSettings(loadedSettings);
        setSnapshot(initialSnapshot);
        setLastUpdatedMs(initialSnapshot.timestamp_ms);
        setError(null);
      } catch (err: unknown) {
        if (!disposed) {
          setError(
            err instanceof Error
              ? err.message
              : "Failed to initialize telemetry.",
          );
        }
      } finally {
        if (!disposed) {
          setIsLoading(false);
        }
      }

      try {
        const unsubSnap = await onSnapshot((nextSnapshot) => {
          if (disposed) return;
          setSnapshot(nextSnapshot);
          setLastUpdatedMs(nextSnapshot.timestamp_ms);
          setError(null);
        });
        if (disposed) {
          unsubSnap();
        } else {
          unlistenSnapshot = unsubSnap;
        }

        const unsubEvent = await onTimelineEvent((evt) => {
          if (disposed) return;
          setRecentEvents((prev) => [evt, ...prev].slice(0, 50));
        });
        if (disposed) {
          unsubEvent();
        } else {
          unlistenTimeline = unsubEvent;
        }
      } catch (err: unknown) {
        if (!disposed) {
          setError(
            err instanceof Error
              ? err.message
              : "Failed to subscribe to live updates.",
          );
        }
      }
    }

    void init();

    return () => {
      disposed = true;
      unlistenSnapshot?.();
      unlistenTimeline?.();
    };
  }, []);

  // Notify backend when window visibility changes so the scheduler can throttle polling.
  useEffect(() => {
    if (typeof document === "undefined") {
      return;
    }

    const syncVisibility = () => {
      void setWindowVisibility(!document.hidden).catch(() => {
        // Ignore visibility IPC errors during shutdown or preview mode.
      });
    };

    syncVisibility();
    document.addEventListener("visibilitychange", syncVisibility);

    return () => {
      document.removeEventListener("visibilitychange", syncVisibility);
    };
  }, []);

  const updateAppSettings = useCallback(async (next: AppSettings) => {
    setSettings(next);
    try {
      const persisted = await updateSettings(next);
      setSettings(persisted);
    } catch (err: unknown) {
      setError(
        err instanceof Error ? err.message : "Failed to save settings.",
      );
    }
  }, []);

  const selectProfile = useCallback(
    async (profile: ViewProfile) => {
      await updateAppSettings({
        ...settings,
        active_profile: profile,
      });
    },
    [settings, updateAppSettings],
  );

  const toggleTheme = useCallback(
    async (currentResolved: "dark" | "light") => {
      const nextTheme = currentResolved === "dark" ? "Light" : "Dark";
      await updateAppSettings({
        ...settings,
        theme: nextTheme,
      });
    },
    [settings, updateAppSettings],
  );

  const triggerRefresh = useCallback(async () => {
    setIsRefreshing(true);
    try {
      const nextSnap = await refreshNow();
      setSnapshot(nextSnap);
      setLastUpdatedMs(nextSnap.timestamp_ms);
      setError(null);
    } catch (err: unknown) {
      setError(
        err instanceof Error ? err.message : "Manual refresh failed.",
      );
    } finally {
      setIsRefreshing(false);
    }
  }, []);

  const toggleWidget = useCallback(async () => {
    try {
      const enabled = await toggleWidgetWindow();
      setSettings((prev) => ({
        ...prev,
        widget: {
          ...prev.widget,
          enabled,
        },
      }));
    } catch (err: unknown) {
      setError(
        err instanceof Error ? err.message : "Unable to toggle mini widget.",
      );
    }
  }, []);

  return {
    snapshot,
    settings,
    recentEvents,
    isPreviewMode,
    isLoading,
    isRefreshing,
    error,
    lastUpdatedMs,
    updateAppSettings,
    selectProfile,
    toggleTheme,
    triggerRefresh,
    toggleWidget,
  };
}
