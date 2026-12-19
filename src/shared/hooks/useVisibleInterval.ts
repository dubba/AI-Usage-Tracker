import { useEffect, useEffectEvent } from "react";

/**
 * Calls `callback` every `intervalMs` while the page is visible, and not at all while it is hidden
 * (minimized, in the tray, another app in front on a phone). With `catchUp`, returning after at
 * least one interval has gone by calls it straight away; without, the caller has its own resume
 * handling. The latest `callback` is always the one called. `enabled: false` stops it.
 */
export function useVisibleInterval(
  callback: () => void,
  intervalMs: number,
  { enabled = true, catchUp = false }: { enabled?: boolean; catchUp?: boolean } = {},
): void {
  const run = useEffectEvent(callback);
  useEffect(() => {
    if (!enabled) return;
    let timer: number | undefined;
    let lastRun = Date.now();
    const tick = () => {
      lastRun = Date.now();
      run();
    };
    const start = () => {
      window.clearInterval(timer);
      timer = window.setInterval(tick, intervalMs);
    };
    const onVisibilityChange = () => {
      if (document.visibilityState === "hidden") {
        window.clearInterval(timer);
        timer = undefined;
        return;
      }
      if (timer !== undefined) return;
      if (catchUp && Date.now() - lastRun >= intervalMs) tick();
      start();
    };
    if (document.visibilityState !== "hidden") start();
    document.addEventListener("visibilitychange", onVisibilityChange);
    return () => {
      window.clearInterval(timer);
      document.removeEventListener("visibilitychange", onVisibilityChange);
    };
  }, [enabled, intervalMs, catchUp]);
}
