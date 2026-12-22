import { useCallback, useEffect, useState } from "react";
import { bridgeApi } from "../../shared/lib/api";
import { useOnAppResume } from "../../shared/hooks/useOnAppResume";

/**
 * Whether the phone hides this app's alerts because its notifications are turned off. Checked while
 * an alert is on, and again on returning to the app, as the person may have just changed it in the
 * phone's settings. `checkPermission(true)` also asks for permission on an iPhone that has not
 * asked yet, and resolves to whether alerts can be shown. Computers never hide them.
 */
export function useAlertPermission(anyAlertOn: boolean): {
  alertsBlocked: boolean;
  checkPermission: (ask: boolean) => Promise<boolean>;
} {
  const [denied, setDenied] = useState(false);
  const checkPermission = useCallback(async (ask: boolean) => {
    // Without an answer, say nothing rather than warn for no reason.
    const allowed = await bridgeApi.alertNotificationsAllowed(ask).catch(() => true);
    setDenied(!allowed);
    return allowed;
  }, []);

  useEffect(() => {
    if (anyAlertOn) void checkPermission(false);
  }, [anyAlertOn, checkPermission]);
  useOnAppResume(() => {
    if (anyAlertOn) void checkPermission(false);
  });

  return { alertsBlocked: anyAlertOn && denied, checkPermission };
}
