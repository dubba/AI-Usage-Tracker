import { useEffect, useMemo, useRef, useState } from "react";
import { bridgeApi } from "../../shared/lib/api";
import { useAsyncAction } from "../../shared/hooks/useAsyncAction";
import { describeError } from "../../shared/lib/errors";
import { BellIcon } from "../../shared/ui/icons";
import type { Account, UsageAlertSetting, UsageWindow } from "../../types";
import { CustomDropdown } from "../../shared/ui/CustomDropdown";
import { useDialogError } from "../../shared/hooks/useDialogError";
import { useModalA11y } from "../../shared/hooks/useModalA11y";
import { useModalClosePolicy, useEscapeOrClosePolicy } from "../../shared/hooks/useModalClosePolicy";
import { ModalDialog } from "../../shared/ui/ModalDialog";
import { DialogError } from "../../shared/ui/DialogError";
import { useAlertPermission } from "../alerts/useAlertPermission";

const THRESHOLDS = [10, 20, 30, 40, 50];
const WINDOW_ORDER = ["five_hour", "weekly", "monthly"] as const;
type AlertWindowId = typeof WINDOW_ORDER[number];

function canonicalWindowId(window: UsageWindow): AlertWindowId | null {
  return window.kind;
}

function windowLabel(windowId: AlertWindowId): { name: string; suffix: string } {
  switch (windowId) {
    case "five_hour":
      return { name: "5-Hour", suffix: "Limit" };
    case "weekly":
      return { name: "7-Day", suffix: "Limit" };
    case "monthly":
      return { name: "30-Day", suffix: "Limit" };
  }
}

function defaultSetting(windowId: AlertWindowId): UsageAlertSetting {
  return { windowId, enabled: false, thresholdPercent: 20 };
}

export function AccountAlertModal({
  account,
  onClose,
  onSaved,
}: {
  account: Account | null;
  onClose: () => void;
  onSaved: () => void;
}) {
  const [settings, setSettings] = useState<UsageAlertSetting[]>([]);
  // The defaults shown before the saved settings arrive must never be saved
  // over them, so editing and saving wait for a successful read.
  const [loadState, setLoadState] = useState<"loading" | "loaded" | "failed">("loading");
  const [loadAttempt, setLoadAttempt] = useState(0);
  const loading = loadState === "loading";
  const loaded = loadState === "loaded";
  const { error, setError } = useDialogError(account?.id);
  const { busy: saving, setBusy: setSaving, run } = useAsyncAction({ source: "alerts", setError });
  const dialogRef = useRef<HTMLElement>(null);
  const requestClose = useModalClosePolicy(!saving, onClose);
  const handleEscape = useEscapeOrClosePolicy(Boolean(error), () => setError(null), requestClose);
  useModalA11y(dialogRef, account != null, handleEscape);

  const anyAlertOn = loaded && settings.some((setting) => setting.enabled);
  const { alertsBlocked, checkPermission } = useAlertPermission(anyAlertOn);
  // Saved, and the dialog stayed open to say that the alerts will not be seen.
  const [savedButBlocked, setSavedButBlocked] = useState(false);

  const availableWindows = useMemo(() => {
    const available = new Set<AlertWindowId>();
    for (const window of account?.lastUsage?.windows ?? []) {
      const windowId = canonicalWindowId(window);
      if (windowId) available.add(windowId);
    }
    return WINDOW_ORDER.filter((windowId) => available.has(windowId));
  }, [account]);

  useEffect(() => {
    if (!account) {
      setSettings([]);
      setError(null);
      setLoadState("loading");
      setSaving(false);
      return;
    }

    let cancelled = false;
    setLoadState("loading");
    setError(null);
    void bridgeApi.getAccountAlerts(account.id)
      .then((saved) => {
        if (cancelled) return;
        setSettings(availableWindows.map((windowId) => saved.find((setting) => setting.windowId === windowId) ?? defaultSetting(windowId)));
        setLoadState("loaded");
      })
      .catch((cause) => {
        if (cancelled) return;
        setError(describeError("alerts", "Couldn't load the alert settings", cause));
        setLoadState("failed");
      });
    return () => { cancelled = true; };
  }, [account, availableWindows, loadAttempt, setError, setSaving]);

  if (!account) return null;

  const updateSetting = (windowId: AlertWindowId, update: Partial<UsageAlertSetting>) => {
    setSettings((current) => current.map((setting) => setting.windowId === windowId ? { ...setting, ...update } : setting));
  };

  const save = async () => {
    await run(async () => {
      await bridgeApi.saveAccountAlerts(account.id, settings);
      const alreadyWarned = alertsBlocked;
      if (anyAlertOn && !(await checkPermission(true)) && !alreadyWarned) {
        setSavedButBlocked(true);
        return;
      }
      onSaved();
    }, "Couldn't save the alert settings");
  };

  const openNotificationSettings = async () => {
    await run(() => bridgeApi.openNotificationSettings(), "Couldn't open the notification settings");
  };

  return (
    <ModalDialog dialogRef={dialogRef} labelledBy="alert-settings-title" className="alert-settings-modal notification-only-modal" onClose={requestClose} closeDisabled={saving}>
      <div className="modal-kicker">Account alerts</div>
      <h2 id="alert-settings-title">Usage Notifications</h2>
      <p>Choose when to notify you about the 5-hour, 7-day, and 30-day limits for <strong>{account.label}</strong>.</p>

      <section className="account-settings-section">
        {loading ? <div className="waiting-panel"><span className="spinner" />Loading notification settings…</div> : null}

        {loadState === "failed" ? (
          <div className="alert-empty-state compact-alert-empty">
            <BellIcon />
            <strong>Couldn't load your notification settings</strong>
            <span>Nothing can be changed until they load, so your saved choices stay as they are.</span>
            <button type="button" className="button ghost" onClick={() => setLoadAttempt((attempt) => attempt + 1)}>
              Try Again
            </button>
          </div>
        ) : null}

        {loaded && availableWindows.length ? (
          <div className="alert-window-list">
            {availableWindows.map((windowId) => {
              const setting = settings.find((candidate) => candidate.windowId === windowId) ?? defaultSetting(windowId);
              const label = windowLabel(windowId);
              return (
                <div className={`alert-window-row ${setting.enabled ? "enabled" : ""}`} key={windowId}>
                  <label className="alert-window-toggle">
                    <input
                      type="checkbox"
                      checked={setting.enabled}
                      disabled={saving}
                      onChange={(event) => updateSetting(windowId, { enabled: event.target.checked })}
                    />
                    <span className="alert-checkbox" />
                    <span>
                      <strong className="alert-window-label">
                        <span className="alert-window-name">{label.name}</span>
                        <span className="alert-window-suffix">{label.suffix}</span>
                      </strong>
                    </span>
                  </label>
                  <div className="alert-threshold">
                    <span>At or below</span>
                    <CustomDropdown<number>
                      aria-label="Alert threshold"
                      value={setting.thresholdPercent}
                      disabled={!setting.enabled || saving}
                      options={THRESHOLDS.map((threshold) => ({
                        value: threshold,
                        label: `${threshold}% remaining`,
                      }))}
                      onChange={(threshold) => updateSetting(windowId, { thresholdPercent: threshold })}
                    />
                  </div>
                </div>
              );
            })}
          </div>
        ) : null}

        {loaded && !availableWindows.length ? (
          <div className="alert-empty-state compact-alert-empty">
            <BellIcon />
            <strong>No 5-hour, 7-day, or 30-day limits detected yet</strong>
            <span>Refresh this account so the app can detect its available usage windows.</span>
          </div>
        ) : null}
      </section>

      {alertsBlocked ? (
        <div className="alert-blocked-note" role="alert">
          <span>
            {savedButBlocked ? "Your alerts are saved, but notifications" : "Notifications"} are turned off for this app, so this phone won't show them.
          </span>
          <button type="button" className="button ghost" disabled={saving} onClick={() => void openNotificationSettings()}>
            Open Settings
          </button>
        </div>
      ) : null}

      <div className="credential-note alert-notification-note">
        Alerts use your OS notifications and notify at your threshold, then again at 15%, 5%, and 0% per quota period.
      </div>
      <div className="modal-actions">
        <button type="button" className="button ghost" onClick={requestClose} disabled={saving}>{savedButBlocked ? "Close" : "Cancel"}</button>
        <button type="button" className="button primary" onClick={() => void save()} disabled={!loaded || saving || !availableWindows.length}>{saving ? "Saving…" : "Save Notifications"}</button>
      </div>
      {error ? <DialogError message={error} onDismiss={() => setError(null)} /> : null}
    </ModalDialog>
  );
}
