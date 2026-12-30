import { useEffect, useState } from "react";
import type { ThemeMode } from "../types/hardware";

export type ResolvedTheme = "dark" | "light";

function getSystemTheme(): ResolvedTheme {
  if (
    typeof window !== "undefined" &&
    typeof window.matchMedia === "function"
  ) {
    return window.matchMedia("(prefers-color-scheme: light)").matches
      ? "light"
      : "dark";
  }
  return "dark";
}

/**
 * Resolves `Dark | Light | System` into an explicit `"dark" | "light"` theme
 * and applies `data-theme` to `document.documentElement`.
 */
export function useTheme(themeMode: ThemeMode): {
  resolvedTheme: ResolvedTheme;
} {
  const [systemTheme, setSystemTheme] = useState<ResolvedTheme>(() =>
    getSystemTheme(),
  );

  useEffect(() => {
    if (
      typeof window === "undefined" ||
      typeof window.matchMedia !== "function"
    ) {
      return;
    }

    const media = window.matchMedia("(prefers-color-scheme: light)");
    const update = () => {
      setSystemTheme(media.matches ? "light" : "dark");
    };

    update();
    media.addEventListener("change", update);
    return () => {
      media.removeEventListener("change", update);
    };
  }, []);

  const resolvedTheme: ResolvedTheme =
    themeMode === "Light"
      ? "light"
      : themeMode === "Dark"
        ? "dark"
        : systemTheme;

  useEffect(() => {
    if (typeof document !== "undefined") {
      document.documentElement.setAttribute("data-theme", resolvedTheme);
    }
  }, [resolvedTheme]);

  return { resolvedTheme };
}
