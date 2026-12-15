import { useCallback } from "react";
import type { ReportError } from "../../shared/lib/errors";
import { bridgeApi } from "../../shared/lib/api";
import { busyKey, REFRESH_ALL_KEY, type BusyTracker } from "../../shared/lib/busy";
import type { Account } from "../../types";

/** Per-account operations. Each one holds its own busy key and error source. */
export function useAccountActions({
  load,
  busy,
  reportError,
  clearError,
}: {
  load: () => Promise<unknown>;
  busy: BusyTracker;
  reportError: ReportError;
  clearError: (source: string) => void;
}) {
  const { begin, end, has } = busy;

  const refreshOne = useCallback(async (id: string) => {
    if (has(REFRESH_ALL_KEY)) return;
    const key = busyKey("refresh", id);
    if (!begin(key)) return;
    try {
      await bridgeApi.refreshAccount(id);
      await load();
      clearError(key);
    } catch (cause) {
      reportError(key, cause, "Couldn't refresh account");
    } finally {
      end(key);
    }
  }, [begin, end, has, load, clearError, reportError]);

  const refreshAll = useCallback(async () => {
    if (!begin(REFRESH_ALL_KEY)) return;
    try {
      await bridgeApi.refreshAll();
      await load();
      clearError(REFRESH_ALL_KEY);
    } catch (cause) {
      reportError(REFRESH_ALL_KEY, cause, "Couldn't refresh accounts");
    } finally {
      end(REFRESH_ALL_KEY);
    }
  }, [begin, end, load, clearError, reportError]);

  // Rename failures are shown inline on the card (the card catches the rethrow).
  const rename = useCallback(async (account: Account, label: string) => {
    const trimmed = label.trim();
    if (!trimmed || trimmed === account.label) return;
    const key = busyKey("rename", account.id);
    if (!begin(key)) return;
    try {
      await bridgeApi.renameAccount(account.id, trimmed);
      await load();
    } finally {
      end(key);
    }
  }, [begin, end, load]);

  /** `onStarted` runs once the removal is accepted, e.g. to close dialogs about this account. */
  const remove = useCallback(async (account: Account, onStarted?: () => void) => {
    const key = busyKey("remove", account.id);
    if (has(key)) return;
    onStarted?.();
    if (!begin(key)) return;
    try {
      await bridgeApi.removeAccount(account.id);
      await load();
      clearError(key);
    } catch (cause) {
      reportError(key, cause, `Couldn't remove ${account.label}`, "Couldn't remove an account");
    } finally {
      end(key);
    }
  }, [begin, end, has, load, clearError, reportError]);

  const redeemLimitReset = useCallback(async (id: string, grantId: string) => {
    if (has(REFRESH_ALL_KEY) || has(busyKey("refresh", id))) return;
    const key = busyKey("reset", id);
    if (!begin(key)) return;
    try {
      await bridgeApi.useLimitReset(id, grantId);
      await load();
      clearError(key);
    } catch (cause) {
      reportError(key, cause, "Couldn't use limit reset");
    } finally {
      end(key);
    }
  }, [begin, end, has, load, clearError, reportError]);

  return { refreshOne, refreshAll, rename, remove, redeemLimitReset };
}
