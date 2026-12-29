import type { Dispatch, MutableRefObject, SetStateAction } from "react";
import { pairingApi } from "../../../shared/lib/api";
import { logIgnored } from "../../../shared/lib/log";
import type { useLatestRequest } from "../../../shared/hooks/useLatestRequest";
import type { PairingStatus } from "../../../types";
import { collectUiState } from "../../layout/ui-state";
import { cleanCode, isLinkCode, type IntendedRole } from "../lib/view-model";

/** The code the backend gave a failure: `not_found` when the search for the link code found no device. */
function failureCode(cause: unknown): unknown {
  return typeof cause === "object" && cause !== null ? (cause as { code?: unknown }).code : undefined;
}

/** What the session actions share with the dialog around them. */
export interface PairingActionContext {
  request: ReturnType<typeof useLatestRequest>;
  busy: boolean;
  setBusy: (busy: boolean) => void;
  setStatus: Dispatch<SetStateAction<PairingStatus>>;
  setErrorMessage: (message: string | null) => void;
  /** Shows a friendly error under the dialog (what was being done, then the cause). */
  showError: (context: string, cause: unknown) => void;
}

/**
 * The calls that start and steer a Wi-Fi pairing session: show a link code (host), join with a
 * code, apply the send/receive role, and confirm the transfer. Each begins a
 * request on `context.request`, so an answer that arrives after the user moved on is dropped.
 */
export function usePairingSession({
  context,
  roleAutoSelectedRef,
  acceptSettings,
  setConfirmed,
}: {
  context: PairingActionContext;
  roleAutoSelectedRef: MutableRefObject<boolean>;
  /** "Also sync settings and layout" on this device, if it receives. A sender always includes them. */
  acceptSettings: boolean;
  setConfirmed: (confirmed: boolean) => void;
}) {
  const { request, busy, setBusy, setStatus, setErrorMessage, showError } = context;

  /**
   * Start showing a link code for the other device to type. `role` is what this device's user
   * chose: the backend refuses a joiner that wants the same.
   */
  const initHostSession = async (role: IntendedRole) => {
    const ticket = request.begin();
    setBusy(true);
    setErrorMessage(null);
    try {
      const init = await pairingApi.startHost(role);
      if (!request.isLatest(ticket)) return;
      // An event for this session may have come first and said that the network is blocked.
      setStatus((current) => ({
        status: "hostWaiting",
        data: {
          ...init,
          networkBlocked:
            current.status === "hostWaiting" && current.data.sessionId === init.sessionId && current.data.networkBlocked,
        },
      }));
    } catch (err) {
      if (!request.isLatest(ticket)) return;
      showError("Couldn't start the pairing session", err);
    } finally {
      if (request.isLatest(ticket)) setBusy(false);
    }
  };

  /**
   * Join the session whose link code was typed. `onUnreachable` gets a search that found no one on
   * the network (the backend's `not_found`) and, if it handles it (returns true), replaces the error
   * message. `onNetworkOff` runs when the system does not let the app use the local network. Any other
   * failure is shown as it is.
   */
  const handleConnectByCode = async (typed: string, onUnreachable?: () => boolean, onNetworkOff?: () => void) => {
    const code = cleanCode(typed);
    if (!isLinkCode(code) || busy) return;
    const ticket = request.begin();
    setBusy(true);
    setErrorMessage(null);
    try {
      await pairingApi.startClientByCode(code);
    } catch (err) {
      if (!request.isLatest(ticket)) return;
      if (failureCode(err) === "not_found" && onUnreachable?.()) return;
      if (failureCode(err) === "network_access_off" && onNetworkOff) {
        onNetworkOff();
        return;
      }
      showError("Couldn't connect with that code", err);
    } finally {
      if (request.isLatest(ticket)) {
        setBusy(false);
      }
    }
  };

  const handleSelectRole = async (role: IntendedRole) => {
    const ticket = request.begin();
    setBusy(true);
    setErrorMessage(null);
    try {
      await pairingApi.selectRole(role);
    } catch (err) {
      if (!request.isLatest(ticket)) return;
      showError("Couldn't apply the send or receive role", err);
      roleAutoSelectedRef.current = false;
      setBusy(false);
    }
  };

  /** Confirm or decline the transfer on either the sending or receiving device. */
  const handleConfirmTransfer = async (sessionId: string, confirmed: boolean, isSender = true) => {
    if (confirmed) {
      setConfirmed(true);
    }
    const ticket = request.begin();
    setBusy(true);
    try {
      if (confirmed && isSender) {
        try {
          // Always sent: the receiver decides whether to take them.
          await pairingApi.setIncludeSettings(true);
          await pairingApi.setPendingUiState(collectUiState());
        } catch (cause) {
          // Pairing can still complete; the other device just won't receive settings or layout.
          logIgnored("pairing settings transfer", cause);
        }
      }
      await pairingApi.confirmTransfer(sessionId, confirmed, acceptSettings);
    } catch (err) {
      if (!request.isLatest(ticket)) return;
      showError("Couldn't start the transfer", err);
      setConfirmed(false);
    } finally {
      if (request.isLatest(ticket)) {
        setBusy(false);
      }
    }
  };

  return { initHostSession, handleConnectByCode, handleSelectRole, handleConfirmTransfer };
}
