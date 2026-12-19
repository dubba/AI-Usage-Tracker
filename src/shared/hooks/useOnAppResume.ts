import { useEffect, useEffectEvent } from "react";

/** A `focus` and a `visibilitychange` this close together are one return to the app. */
export const RESUME_COALESCE_MS = 1000;

/**
 * Calls `handler` when the window regains focus and when the page becomes visible again, e.g.
 * on returning to the app from another window or app. Returning usually fires both events, a
 * moment apart; they count as one resume, so `handler` runs once. The latest `handler` is
 * always the one called, without re-subscribing when its identity changes.
 */
export function useOnAppResume(handler: () => void): void {
  const onResume = useEffectEvent(handler);
  useEffect(() => {
    let lastResume = Number.NEGATIVE_INFINITY;
    const resume = () => {
      const now = Date.now();
      if (now - lastResume < RESUME_COALESCE_MS) return;
      lastResume = now;
      onResume();
    };
    const onVisibilityChange = () => {
      if (document.visibilityState === "visible") resume();
    };
    window.addEventListener("focus", resume);
    document.addEventListener("visibilitychange", onVisibilityChange);
    return () => {
      window.removeEventListener("focus", resume);
      document.removeEventListener("visibilitychange", onVisibilityChange);
    };
  }, []);
}
