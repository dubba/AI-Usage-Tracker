import { useCallback, useEffect, useRef, useState } from "react";
import type { ReportError } from "../../shared/lib/errors";
import { bridgeApi } from "../../shared/lib/api";
import { withTimeout } from "../../shared/lib/async-utils";
import {
  CREDENTIAL_PROTECTION_ERROR_SOURCE,
  credentialProtectionAction,
  credentialProtectionMessage,
} from "./credential-protection";
import { isReordering, subscribeReordering } from "../../shared/lib/reorder-activity";
import { onDashboardResync } from "../../shared/lib/events";
import { publishSnapshot } from "./snapshot-store";
import { shareStructure } from "../../shared/lib/share-structure";
import { clearPendingAllOrder } from "../layout/dashboard-page-state";
import { useTauriEvent } from "../../shared/hooks/useTauriEvent";
import { useVisibleInterval } from "../../shared/hooks/useVisibleInterval";
import type { DashboardSnapshot } from "../../types";

const DASHBOARD_SYNC_INTERVAL_MS = 30 * 1000;
const LOAD_TIMEOUT_MS = 10_000;

/** Owns the dashboard snapshot: polling, startup refresh, and refresh-when-due on return. */
export function useDashboardData({
  reportError,
  clearError,
}: {
  reportError: ReportError;
  clearError: (source: string) => void;
}) {
  const [snapshot, setSnapshot] = useState<DashboardSnapshot | null>(null);
  // The snapshot on screen, for structural sharing with the next one (see `shareStructure`).
  const shownRef = useRef<DashboardSnapshot | null>(null);
  const refreshDueInFlightRef = useRef(false);
  const wasHiddenRef = useRef(false);
  const unprotectedCredentialsRef = useRef(0);
  const loadSkippedRef = useRef(false);
  // Loads can overlap (poll, focus, resync, user actions). Each gets a rising number and an answer
  // is shown only if nothing newer has been shown, so a slow old response cannot replace a newer one.
  const lastRequestRef = useRef(0);
  const lastShownRequestRef = useRef(0);

  /**
   * The only place the snapshot is fetched. Resolves to the snapshot, or null if it could not be
   * loaded. Also null, without fetching, while an item is being dragged (the screen is kept still);
   * the skipped load runs as soon as the drag has ended.
   */
  const load = useCallback(async (): Promise<DashboardSnapshot | null> => {
    if (isReordering()) {
      loadSkippedRef.current = true;
      return null;
    }
    loadSkippedRef.current = false;
    const requestId = ++lastRequestRef.current;
    try {
      const loaded = await withTimeout(
        bridgeApi.snapshot(),
        LOAD_TIMEOUT_MS,
        "Timed out loading accounts from the app backend.",
      );
      if (requestId < lastShownRequestRef.current) return loaded;
      lastShownRequestRef.current = requestId;
      // Unchanged accounts keep their objects, so their cards do not render again.
      const next = shareStructure(shownRef.current, loaded);
      shownRef.current = next;
      clearPendingAllOrder();
      setSnapshot(next);
      publishSnapshot(next);
      clearError("load");
      const unprotected = next.unprotectedCredentials ?? 0;
      const action = credentialProtectionAction(unprotectedCredentialsRef.current, unprotected);
      if (action !== "none") {
        unprotectedCredentialsRef.current = Math.max(0, Math.floor(unprotected));
        if (action === "clear") clearError(CREDENTIAL_PROTECTION_ERROR_SOURCE);
        else reportError(CREDENTIAL_PROTECTION_ERROR_SOURCE, credentialProtectionMessage(unprotected));
      }
      return next;
    } catch (cause) {
      // A newer answer is already on screen; this failure is no longer news.
      if (requestId < lastShownRequestRef.current) return null;
      reportError("load", cause);
      return null;
    }
  }, [clearError, reportError]);

  useEffect(() => {
    void load();
  }, [load]);
  // Polls only while the window is visible; on return the visibility handler below reloads and
  // refreshes whatever is due.
  useVisibleInterval(() => void load(), DASHBOARD_SYNC_INTERVAL_MS);

  // When the backend's automatic refresh loop finishes an account refresh wave, reload the snapshot.
  useTauriEvent("dashboard-refresh-finished", () => void load());

  // A load skipped during a drag would otherwise wait for the next poll.
  useEffect(
    () =>
      subscribeReordering((active) => {
        if (!active && loadSkippedRef.current) void load();
      }),
    [load],
  );

  const refreshAccountsIfDue = useCallback(async () => {
    if (refreshDueInFlightRef.current) return;
    refreshDueInFlightRef.current = true;
    try {
      const latest = await load();
      if (!latest) return;
      // The backend decides whether any account is a refresh interval old (`refresh_if_due`).
      if (!(await bridgeApi.refreshIfDue())) return;
      await load();
      clearError("refresh-due");
    } catch (cause) {
      reportError("refresh-due", cause, "Couldn't refresh accounts");
    } finally {
      refreshDueInFlightRef.current = false;
    }
  }, [load, clearError, reportError]);

  useEffect(() => {
    const onVisibility = () => {
      if (document.visibilityState === "hidden") {
        wasHiddenRef.current = true;
        return;
      }
      if (document.visibilityState === "visible" && wasHiddenRef.current) {
        wasHiddenRef.current = false;
        void refreshAccountsIfDue();
      }
    };
    document.addEventListener("visibilitychange", onVisibility);
    return () => document.removeEventListener("visibilitychange", onVisibility);
  }, [refreshAccountsIfDue]);

  // Something behind the scenes changed (reorder applied, paired-device layout arrived) or the window regained focus.
  useEffect(() => onDashboardResync(() => void load()), [load]);

  const updateSnapshot = useCallback(
    (action: React.SetStateAction<DashboardSnapshot | null>) => {
      lastShownRequestRef.current = ++lastRequestRef.current;
      setSnapshot((current) => {
        const proposed = typeof action === "function" ? action(current) : action;
        const next = proposed ? shareStructure(current, proposed) : proposed;
        shownRef.current = next;
        if (next) publishSnapshot(next);
        return next;
      });
    },
    [],
  );

  return { snapshot, setSnapshot: updateSnapshot, load };
}
