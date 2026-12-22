import { listen } from "@tauri-apps/api/event";
import { logIgnored } from "./log";

// Unsubscribing can fail if the listener is already gone (e.g. during teardown); that is never actionable.
function safeUnlisten(unlisten: () => void): void {
  try {
    void Promise.resolve(unlisten()).catch(() => {});
  } catch {
    // ignore
  }
}

/**
 * Listens to a Tauri event until the returned function is called, also when that happens before
 * `listen` has resolved (a bare `listen(...).then(fn => unlisten = fn)` keeps such a listener for
 * good). `onReady` runs once events arrive, the moment to ask for anything missed before it;
 * `onUnavailable` runs instead if listening failed (which is logged).
 */
export function subscribeTauriEvent<T>(
  event: string,
  handler: (payload: T) => void,
  { onReady, onUnavailable }: { onReady?: () => void; onUnavailable?: () => void } = {},
): () => void {
  let cancelled = false;
  let unlisten: (() => void) | undefined;
  listen<T>(event, (incoming) => {
    if (!cancelled) handler(incoming.payload);
  }).then(
    (fn) => {
      if (cancelled) {
        safeUnlisten(fn);
        return;
      }
      unlisten = fn;
      onReady?.();
    },
    (cause) => {
      logIgnored(`listen ${event}`, cause);
      if (!cancelled) onUnavailable?.();
    },
  );
  return () => {
    cancelled = true;
    if (unlisten) safeUnlisten(unlisten);
    unlisten = undefined;
  };
}
