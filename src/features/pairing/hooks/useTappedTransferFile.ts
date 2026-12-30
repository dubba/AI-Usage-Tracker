import { useEffect, useEffectEvent, useRef } from "react";
import { pairingApi } from "../../../shared/lib/api";
import { logIgnored } from "../../../shared/lib/log";
import { isAndroid, isIOS, isMac } from "../../../shared/lib/platform";
import { listen } from "../../../shared/lib/listen";

/**
 * The window event Android, iOS and macOS dispatch when a transfer file is opened while the app is
 * running (`MainActivity.TRANSFER_FILE_TAPPED_EVENT` on Android, `RunEvent::Opened` on Apple). The
 * WebView sends no visibilitychange or focus event when the app comes back to the front, so this is
 * what notices a file then.
 */
export const TRANSFER_FILE_TAPPED_EVENT = "aiut-transfer-file-tapped";

/** How often iOS checks its app inbox while the receiver is showing a link code. */
const IOS_INBOX_POLL_MS = 500;

/**
 * Android, iOS and macOS: a Sync Devices transfer file opened from another app (Quick Share's
 * notification, AirDrop, Files, Finder) opens this app, which keeps the file until it is taken.
 * While `active`, this checks for one when it starts (a cold start from the file), when the native
 * layer says a file was opened, when the page becomes visible or focused, and (on iOS when `poll`
 * is set) twice a second while waiting for AirDrop, calling `onTapped` when one is waiting. Does
 * nothing on Windows or Linux.
 *
 * Coming back to the app is often noticed twice at once, and only the first to take the file gets
 * it. So one check runs at a time, until the file `onTapped` takes is dealt with: a second
 * `onTapped` would find no file and make the dialog drop the first one's answer.
 */
export function useTappedTransferFile(
  active: boolean,
  onTapped: () => void | Promise<void>,
  options?: { poll?: boolean },
) {
  const handleTapped = useEffectEvent(async () => {
    if (active) await onTapped();
  });
  const poll = Boolean(options?.poll) && isIOS();

  const checkingRef = useRef(false);
  /** Asked again during a check: look once more after it, in case another file came. */
  const askedAgainRef = useRef(false);
  const check = useEffectEvent(async () => {
    if (checkingRef.current) {
      askedAgainRef.current = true;
      return;
    }
    checkingRef.current = true;
    try {
      do {
        askedAgainRef.current = false;
        if (await pairingApi.tappedFilePending()) await handleTapped();
      } while (askedAgainRef.current);
    } catch (cause) {
      logIgnored("pairing.tappedFilePending", cause);
    } finally {
      checkingRef.current = false;
    }
  });

  useEffect(() => {
    if (!active || !(isAndroid() || isIOS() || isMac())) return;
    void check();
    const onVisible = () => {
      if (document.visibilityState === "visible") void check();
    };
    return listen(
      [document, "visibilitychange", onVisible],
      [window, "focus", onVisible],
      // The native layer says so itself; the page may not count as visible yet at that moment.
      [window, TRANSFER_FILE_TAPPED_EVENT, () => void check()],
    );
  }, [active]);

  useEffect(() => {
    if (!active || !poll) return;
    const timer = window.setInterval(() => void check(), IOS_INBOX_POLL_MS);
    return () => window.clearInterval(timer);
  }, [active, poll]);
}
