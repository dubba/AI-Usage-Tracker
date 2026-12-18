import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { ReportError } from "../../shared/lib/errors";
import { bridgeApi } from "../../shared/lib/api";
import { logIgnored } from "../../shared/lib/log";
import type { AppSettings } from "../../types";

export function useAppSettings({ reportError, clearError }: { reportError: ReportError; clearError: (source: string) => void }) {
  const [appSettings, setAppSettings] = useState<AppSettings | null>(null);
  const [autostart, setAutostart] = useState(false);
  /** Which settings are mid-save, so only those controls disable while their requests run. */
  const [busyKeys, setBusyKeys] = useState<ReadonlySet<string>>(() => new Set());
  const [autostartBusy, setAutostartBusy] = useState(false);
  const autostartInFlight = useRef(false);
  // Each save answers with all the settings as that save left them. When two saves overlap, an
  // answer can predate the other save's change, so none of them is shown: the settings are read
  // again once the last one finishes.
  const savesInFlight = useRef(0);
  const overlapped = useRef(false);

  useEffect(() => {
    bridgeApi.getAppSettings().then(setAppSettings).catch((cause) => reportError("settings", cause, "Couldn't load app settings"));
    bridgeApi.getAutostart().then(setAutostart).catch((cause) => {
      // Unknown state; show it as off rather than blocking the settings screen.
      logIgnored("autostart status", cause);
      setAutostart(false);
    });
  }, [reportError]);

  /** Re-reads settings that may have been imported via device pairing. */
  const reloadFromBackend = useCallback(async () => {
    try {
      setAppSettings(await bridgeApi.getAppSettings());
      clearError("settings");
    } catch (cause) {
      reportError("settings", cause, "Couldn't reload settings after linking devices");
    }
    try {
      setAutostart(await bridgeApi.getAutostart());
    } catch (cause) {
      logIgnored("autostart status", cause);
    }
  }, [clearError, reportError]);

  /** A save function for one setting: marks it busy, stores the settings the backend returns, reports a failure. */
  const makeSaver = useCallback(
    <Value,>(busyKey: string, save: (value: Value) => Promise<AppSettings>, errorText: string) =>
      async (value: Value) => {
        setBusyKeys((current) => new Set(current).add(busyKey));
        savesInFlight.current += 1;
        if (savesInFlight.current > 1) overlapped.current = true;
        try {
          const saved = await save(value);
          if (!overlapped.current) setAppSettings(saved);
          clearError("settings");
        } catch (cause) {
          reportError("settings", cause, errorText);
        } finally {
          savesInFlight.current -= 1;
          setBusyKeys((current) => {
            const next = new Set(current);
            next.delete(busyKey);
            return next;
          });
          if (savesInFlight.current === 0 && overlapped.current) {
            overlapped.current = false;
            try {
              setAppSettings(await bridgeApi.getAppSettings());
            } catch (cause) {
              reportError("settings", cause, "Couldn't reload app settings");
            }
          }
        }
      },
    [clearError, reportError],
  );

  const saveAccountRefreshMinutes = useMemo(
    () => makeSaver("refresh", bridgeApi.setAccountRefreshMinutes, "Couldn't save the refresh interval"),
    [makeSaver],
  );
  const saveAutomaticUpdatesEnabled = useMemo(
    () => makeSaver("automatic", bridgeApi.setAutomaticUpdatesEnabled, "Couldn't save the automatic updates setting"),
    [makeSaver],
  );
  const saveIncludeBetaUpdates = useMemo(
    () => makeSaver("beta", bridgeApi.setIncludeBetaUpdates, "Couldn't save the beta updates setting"),
    [makeSaver],
  );

  const toggleAutostart = useCallback(async () => {
    // A second press before the first answer would ask for the same value again.
    if (autostartInFlight.current) return;
    autostartInFlight.current = true;
    setAutostartBusy(true);
    try {
      setAutostart(await bridgeApi.setAutostart(!autostart));
      clearError("autostart");
    } catch (cause) {
      reportError("autostart", cause, "Couldn't change the start-at-login setting");
    } finally {
      autostartInFlight.current = false;
      setAutostartBusy(false);
    }
  }, [autostart, clearError, reportError]);

  return {
    appSettings,
    autostart,
    autostartBusy,
    refreshIntervalBusy: busyKeys.has("refresh"),
    automaticUpdatesBusy: busyKeys.has("automatic"),
    includeBetaUpdatesBusy: busyKeys.has("beta"),
    reloadFromBackend,
    saveAccountRefreshMinutes,
    saveAutomaticUpdatesEnabled,
    saveIncludeBetaUpdates,
    toggleAutostart,
  };
}
