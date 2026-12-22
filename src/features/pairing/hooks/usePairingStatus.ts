import { useCallback, useEffect, useRef, useState, type SetStateAction } from "react";
import { pairingApi } from "../../../shared/lib/api";
import { PAIRING_STATUS_EVENT } from "../../../shared/lib/events";
import { logIgnored } from "../../../shared/lib/log";
import { subscribeTauriEvent } from "../../../shared/lib/tauri-event";
import { useOnAppResume } from "../../../shared/hooks/useOnAppResume";
import { useVisibleInterval } from "../../../shared/hooks/useVisibleInterval";
import type { PairingStatus } from "../../../types";
import { waitingExpiresAt } from "../lib/view-model";

/** A slow check in case an event was missed. */
const SAFETY_CHECK_MS = 15_000;
/** The check when the events cannot be listened to. */
const FALLBACK_CHECK_MS = 3_000;

/**
 * The backend's pairing status while the dialog is open, plus the seconds left on a code being
 * shown. The backend sends every change as a `pairing-status` event; the status is also asked for
 * once those can arrive, on returning to the app, and every so often in case one was missed. Once
 * completed it stays completed, so a late answer cannot undo it.
 */
export function usePairingStatus(open: boolean) {
  const [status, setShownStatus] = useState<PairingStatus>({ status: "idle" });
  const [remainingSecs, setRemainingSecs] = useState<number | null>(null);
  const [eventsUnavailable, setEventsUnavailable] = useState(false);
  const hasCompletedRef = useRef(false);
  // Counts the statuses set, so an answer asked for before the newest one is not shown over it.
  const setCountRef = useRef(0);

  const setStatus = useCallback((next: SetStateAction<PairingStatus>) => {
    setCountRef.current += 1;
    setShownStatus(next);
  }, []);

  const setFromBackend = useCallback(
    (next: PairingStatus) => {
      setStatus((prev) => (hasCompletedRef.current && prev.status === "completed" ? prev : next));
    },
    [setStatus],
  );

  const check = useCallback(async () => {
    const setCount = setCountRef.current;
    try {
      const current = await pairingApi.status();
      if (setCountRef.current === setCount) setFromBackend(current);
    } catch (cause) {
      // The next event or check brings the status.
      logIgnored("pairing.status", cause);
    }
  }, [setFromBackend]);

  useEffect(() => {
    if (!open) return;
    setEventsUnavailable(false);
    return subscribeTauriEvent<PairingStatus>(PAIRING_STATUS_EVENT, setFromBackend, {
      // Whatever changed before the first event could arrive.
      onReady: () => void check(),
      onUnavailable: () => setEventsUnavailable(true),
    });
  }, [open, check, setFromBackend]);

  useVisibleInterval(() => void check(), eventsUnavailable ? FALLBACK_CHECK_MS : SAFETY_CHECK_MS, { enabled: open });
  useOnAppResume(() => {
    if (open) void check();
  });

  const expiresAt = waitingExpiresAt(status);
  useEffect(() => {
    if (!expiresAt) {
      setRemainingSecs(null);
      return;
    }

    const updateCountdown = () => {
      const nowSecs = Math.floor(Date.now() / 1000);
      setRemainingSecs(Math.max(0, expiresAt - nowSecs));
    };

    updateCountdown();
    const interval = setInterval(updateCountdown, 1000);
    return () => clearInterval(interval);
  }, [expiresAt]);

  return { status, setStatus, remainingSecs, hasCompletedRef };
}
