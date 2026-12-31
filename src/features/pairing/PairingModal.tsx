import { useCallback, useEffect, useEffectEvent, useReducer, useRef, useState } from "react";
import { cancelPairing, pairingApi } from "../../shared/lib/api";
import { ArrowDownIcon, ArrowUpIcon, FolderIcon, NearbyShareIcon, ShieldIcon } from "../../shared/ui/icons";
import { useFileTransfer } from "./hooks/useFileTransfer";
import { useIncomingFile } from "./hooks/useIncomingFile";
import { useTappedTransferFile } from "./hooks/useTappedTransferFile";
import { usePairingStatus } from "./hooks/usePairingStatus";
import { useVirtualKeyboard } from "../../shared/hooks/useVirtualKeyboard";
import { logIgnored } from "../../shared/lib/log";
import { openSafeUrl } from "../../shared/lib/safeUrl";
import { isIOS, isMobileDevice, isWindows } from "../../shared/lib/platform";
import { flowReducer, INITIAL_FLOW } from "./lib/flow-state";
import {
  hasOwnActionButtons as viewHasOwnActionButtons,
  isWaitingStatus,
  confirmFields,
  hasNearbyShare,
  hostWaitingFields,
  isLinkCode,
  isNetworkBlocked,
  nearbyShareName,
  networkAccessHelp,
  pairingHeader,
  receiveVisibilityHelp,
  type TextRun,
  type ActiveFlow,
  type IntendedRole,
  type ViewMode,
} from "./lib/view-model";
import { useLatestRequest } from "../../shared/hooks/useLatestRequest";
import { useOnAppResume } from "../../shared/hooks/useOnAppResume";
import { usePairingSession } from "./hooks/usePairingSession";
import { useDialogError } from "../../shared/hooks/useDialogError";
import { useModalA11y } from "../../shared/hooks/useModalA11y";
import { useModalClosePolicy } from "../../shared/hooks/useModalClosePolicy";
import { describeError } from "../../shared/lib/errors";
import type { SyncSummary } from "../../types";
import { ConfirmDialog } from "../../shared/ui/ConfirmDialog";
import { DialogError } from "../../shared/ui/DialogError";
import { ModalDialog } from "../../shared/ui/ModalDialog";
import { BackButton } from "./views/BackButton";
import { CodeEntryView } from "./views/CodeEntryView";
import { FileReceiveView, FileSendView } from "./views/FileTransferViews";
import { HostCodeView } from "./views/HostCodeView";
import { RoleSelectView, SecurityNote } from "./views/RoleSelectView";
import {
  ApplyingRolePanel,
  CompletedCard,
  ConnectingPanel,
  PeerConnectedPanel,
  ConfirmTransferCard,
  RoleFallbackView,
  TransferringPanel,
} from "./views/StatusPanels";

/** Wait after a view change before moving keyboard focus into it, so the new view has rendered. */
const FOCUS_DELAY_MS = 50;
/**
 * How long the sender's search for the receiver on the network lasts (`discovery::DISCOVERY_TIMEOUT`),
 * counted down on the code screen. When it ends with no one found, the accounts go by Quick Share or
 * AirDrop by themselves. Only the search's own end sends them: a timer of its own could cut off a
 * device answering late.
 */
const WIFI_SEARCH_SECS = 10;

const DISCOVERABLE_NOTE_ICON = (
  <span className="discoverable-note-icon" aria-hidden="true">
    <NearbyShareIcon />
  </span>
);

/** One line of help, with its bold parts and links. */
const TextRuns = ({ runs, onOpenLink }: { runs: readonly TextRun[]; onOpenLink?: (url: string) => void }) =>
  runs.map((run, index) => {
    if (typeof run === "string") return run;
    if ("strong" in run) return <strong key={index}>{run.strong}</strong>;
    return (
      <a
        key={index}
        href={run.url}
        onClick={(event) => {
          event.preventDefault();
          onOpenLink?.(run.url);
        }}
      >
        {run.link}
      </a>
    );
  });

export function PairingModal({
  open,
  onClose,
  onCompleted,
}: {
  open: boolean;
  onClose: () => void;
  onCompleted: () => void;
}) {
  const [{ viewMode, activeFlow, intendedRole }, dispatchFlow] = useReducer(flowReducer, INITIAL_FLOW);
  const { status, setStatus, remainingSecs, hasCompletedRef } = usePairingStatus(open);
  const [joinCodeInput, setJoinCodeInput] = useState("");
  const [busy, setBusy] = useState(false);
  const { error: errorMessage, setError: setErrorMessage } = useDialogError(viewMode);
  const [confirmedTransfer, setConfirmedTransfer] = useState(false);
  const [includeSettings, setIncludeSettings] = useState(true);
  const [isKeyboardOpen, setIsKeyboardOpen] = useVirtualKeyboard(open);

  // Every start of a session or join is a request; a newer one (or leaving the view) makes
  // an older one's answer moot.
  const request = useLatestRequest();

  const showView = useCallback(
    (view: ViewMode, flow?: ActiveFlow) => {
      request.cancel();
      setErrorMessage(null);
      dispatchFlow({ type: "show", view, flow });
    },
    [request, setErrorMessage],
  );

  const dialogRef = useRef<HTMLElement>(null);
  const roleAutoSelectedRef = useRef(false);

  // Every pairing failure goes through the friendly-message utility: what was being done,
  // a plain explanation, and the raw detail kept for Copy Diagnostics.
  const showError = (context: string, cause: unknown) => {
    setErrorMessage(describeError("pairing", context, cause));
  };
  const openLink = (url: string) =>
    void openSafeUrl(url).catch((cause) => showError("Couldn't open the page", cause));

  /** What the session and file actions share with this dialog. */
  const actionContext = { request, busy, setBusy, setStatus, setErrorMessage, showError };

  // `showError` and `startLinkCode` are new on every render. The effects below call them through
  // these effect events, so they always run the current ones without listing them as
  // dependencies and re-running on every render.
  const showErrorFromEffect = useEffectEvent((context: string, cause: unknown) => showError(context, cause));

  /** The receiver added the accounts of a file. */
  const completeWithFile = (summary: SyncSummary) => {
    hasCompletedRef.current = true;
    setStatus({ status: "completed", data: { summary } });
    onCompleted();
  };
  const fileTransfer = useFileTransfer({
    context: actionContext,
    acceptSettings: includeSettings,
    showView,
    onImported: completeWithFile,
  });
  // Where AirDrop or Quick Share can carry the file, a sender whose code finds no receiver on the
  // network sends the accounts that way by itself, and the receiver picks up the file that comes.
  const fileFallback = hasNearbyShare();
  const nearbyName = fileFallback ? nearbyShareName() : undefined;
  // The receiver waits for the file while it shows a link code.
  const watchingForFile =
    open &&
    fileFallback &&
    viewMode === "host" &&
    status.status === "hostWaiting" &&
    isLinkCode(hostWaitingFields(status)?.joinCode ?? "");
  // A file opened from Quick Share, AirDrop or Files: open it with the code shown.
  // On iOS, also poll the app inbox while showing a code in case AirDrop wrote it without firing Opened.
  // Once a file is open, a tap is on that same file (picked up from Downloads first): only take it.
  useTappedTransferFile(
    open,
    () => (viewMode === "file-receive" ? fileTransfer.discardTapped() : fileTransfer.openTapped()),
    { poll: watchingForFile },
  );
  const incoming = useIncomingFile({
    active: watchingForFile,
    // Dropped if the user left the code meanwhile: going back or closing discards the opened file.
    onOpened: (opened) => {
      if (open && viewMode === "host") fileTransfer.handleOpened(opened);
    },
    onError: (cause) => showError("Couldn't open the file that arrived", cause),
  });
  const fileAccess = incoming.needsAccess ? { needed: true, onAllow: incoming.requestAccess } : undefined;
  // Android asks for file access in a popup while the code shows, once per opening of Sync Devices:
  // Allow opens the system page; after Not Now a file still opens from Quick Share's Open button.
  const [fileAccessAsked, setFileAccessAsked] = useState(false);
  // Then, by itself, who may share with this device, so one on another account can send here:
  // once per opening of Sync Devices, after the file-access popup.
  // On Windows it depends on Quick Share, looked for until found: when Sync Devices opens, and on
  // coming back to the window, in case the popup's link was used to install it.
  const [quickShareInstalled, setQuickShareInstalled] = useState<boolean | null>(null);
  const lookForQuickShare = () => {
    if (!open || !isWindows() || quickShareInstalled) return;
    void pairingApi
      .quickShareInstalled()
      .catch((cause) => {
        logIgnored("pairing.quickShareInstalled", cause);
        return false;
      })
      .then(setQuickShareInstalled);
  };
  const lookOnOpen = useEffectEvent(lookForQuickShare);
  useEffect(() => lookOnOpen(), [open]);
  useOnAppResume(lookForQuickShare);
  const visibilityHelp = receiveVisibilityHelp(quickShareInstalled);
  const [receiveVisibilityAsked, setReceiveVisibilityAsked] = useState(false);
  // Mac and iPhone: the system keeps the app off the local network. The receiver is asked while its
  // code shows, before the other popups, until access is on; the sender when its search is refused.
  const [networkAccessDismissed, setNetworkAccessDismissed] = useState(false);
  const askReceiverNetwork = open && viewMode === "host" && isNetworkBlocked(status) && !networkAccessDismissed;
  const [refusedCode, setRefusedCode] = useState<string | null>(null);
  const askSenderNetwork = open && viewMode === "code" && refusedCode !== null;
  const askFileAccess =
    open &&
    viewMode === "host" &&
    status.status === "hostWaiting" &&
    Boolean(fileAccess?.needed) &&
    !fileAccessAsked &&
    !askReceiverNetwork;
  const askReceiveVisibility =
    watchingForFile &&
    Boolean(visibilityHelp) &&
    !receiveVisibilityAsked &&
    incoming.checked &&
    !askFileAccess &&
    !askReceiverNetwork;
  // Busy on the code screen with nothing connected yet: the network search for the typed code.
  const searchingForCode =
    fileFallback && open && viewMode === "code" && busy && status.status === "idle" && isLinkCode(joinCodeInput);
  // Seconds left in the search, counted down on the code screen. Its own end (not found) sends the
  // file; see `onSubmit` below.
  const [searchSecsLeft, setSearchSecsLeft] = useState(WIFI_SEARCH_SECS);
  useEffect(() => {
    if (!searchingForCode) return;
    let left = WIFI_SEARCH_SECS;
    const timer = setInterval(() => {
      left -= 1;
      setSearchSecsLeft(left);
      if (left <= 0) clearInterval(timer);
    }, 1000);
    return () => {
      clearInterval(timer);
      setSearchSecsLeft(WIFI_SEARCH_SECS);
    };
  }, [searchingForCode]);

  // Drops the state of any pairing in progress. `fileTransfer` is new every render, so the
  // open/close effect below calls this effect event instead of listing it and re-running on every
  // render.
  const discardSession = useEffectEvent(() => {
    hasCompletedRef.current = false;
    setStatus({ status: "idle" });
    fileTransfer.reset();
  });

  const handleClose = () => {
    if (status.status === "completed" && !hasCompletedRef.current) {
      hasCompletedRef.current = true;
      onCompleted();
    }
    cancelPairing();
    onClose();
  };

  // Shared close policy: while a transfer runs, no dismissal path (X, Escape,
  // backdrop, Cancel) may close the modal.
  const requestClose = useModalClosePolicy(status.status !== "transferring", handleClose);

  /** Abandon the current attempt and go to `view`: the role choice or (Try Again) the code entry. */
  const leaveAttempt = useCallback((view: ViewMode, flow: ActiveFlow = null) => {
    cancelPairing();
    request.cancel();
    setErrorMessage(null);
    setBusy(false);
    setStatus({ status: "idle" });
    showView(view, flow);
  }, [request, showView, setStatus, setErrorMessage]);

  const isWaitingState = isWaitingStatus(status.status);

  /**
   * One step back from the view that is showing: the rule behind every Back button and the
   * Escape key. Returns false when there is no earlier step (the first view, or a pairing that
   * has moved past choosing how to connect). The code screens follow the role choice directly.
   */
  const goBack = useCallback((): boolean => {
    if (!isWaitingState) return false;
    switch (viewMode) {
      case "host":
      case "code":
      case "file-receive": // The file used the code up: start over.
        leaveAttempt("select-role");
        return true;
      case "file-send":
        // Back to the code entry, with the code still typed.
        showView("code", "wifi");
        return true;
      case "select-role":
        return false;
    }
  }, [isWaitingState, viewMode, leaveAttempt, showView]);

  const handleEscape = useCallback(() => {
    if (errorMessage) {
      setErrorMessage(null);
      return;
    }
    if (!goBack()) requestClose();
  }, [errorMessage, goBack, requestClose, setErrorMessage]);

  useModalA11y(dialogRef, open, handleEscape);

  useEffect(() => {
    if (["confirmTransfer", "roleSelection", "failed", "transferring", "completed", "peerConnected"].includes(status.status)) {
      setBusy(false);
    }
    if (status.status !== "confirmTransfer") {
      setConfirmedTransfer(false);
    }
    if (status.status === "completed") {
      if (!hasCompletedRef.current) {
        hasCompletedRef.current = true;
        onCompleted();
      }
    }
  }, [status.status, onCompleted, hasCompletedRef]);

  // The backend sends a sentence for every pairing failure (`pairing::failure`); protocol detail
  // goes to its log, which Copy Diagnostics includes.
  const backendFailedError = status.status === "failed" ? status.data.error.message : null;

  // The failed status can be reported more than once; copy it into the banner once so the
  // timer is not restarted, and so Back to another step can hide it.
  useEffect(() => {
    if (backendFailedError == null) return;
    setErrorMessage(backendFailedError);
  }, [backendFailedError, setErrorMessage]);

  // Apply the role chosen in step 1 as soon as the devices have connected.
  useEffect(() => {
    if (!open) return;
    if (status.status !== "roleSelection") {
      roleAutoSelectedRef.current = false;
      return;
    }
    if (!intendedRole || roleAutoSelectedRef.current) return;
    roleAutoSelectedRef.current = true;
    setBusy(true);
    setErrorMessage(null);
    void pairingApi.selectRole(intendedRole).catch((err) => {
      showErrorFromEffect("Couldn't apply the send or receive role", err);
      roleAutoSelectedRef.current = false;
      setBusy(false);
    });
  }, [open, status.status, intendedRole, setErrorMessage]);

  // Focus management when the view or status changes so focus doesn't get lost. As on opening
  // (useModalA11y), focus rests on the dialog itself, never on a button such as Done or Try Again,
  // which would show a ring nobody asked for. The code field is the exception: it is typed into.
  useEffect(() => {
    if (!open) return;
    const container = dialogRef.current;
    if (!container) return;

    const timer = setTimeout(() => {
      if (!container.isConnected) return;
      const active = document.activeElement;
      const lost = !container.contains(active);
      if (!lost && active !== container) return;
      if (viewMode === "code" && !container.querySelector(".pairing-retry-btn")) {
        const input = container.querySelector<HTMLInputElement>("#pairing-join-code-input:not([disabled])");
        if (input) {
          input.focus({ preventScroll: true });
          return;
        }
      }
      if (lost) container.focus({ preventScroll: true, focusVisible: false });
    }, FOCUS_DELAY_MS);

    return () => clearTimeout(timer);
  }, [viewMode, status.status, open]);

  const { initHostSession, handleConnectByCode, handleSelectRole, handleConfirmTransfer } = usePairingSession({
    context: actionContext,
    roleAutoSelectedRef,
    acceptSettings: includeSettings,
    setConfirmed: setConfirmedTransfer,
  });

  // The sender sends as soon as the devices are connected: the other side agreed with its code, and
  // choosing Send was this side's consent. Without that choice nothing is sent by itself (the backend
  // refuses a joiner whose role conflicts with it, `host.rs`; this is the page's own check).
  const autoConfirmedRef = useRef<string | null>(null);
  const confirmSessionId = status.status === "confirmTransfer" ? confirmFields(status)?.sessionId : undefined;
  const confirmAsSender = status.status === "confirmTransfer" && confirmFields(status)?.isSender === true;
  const confirmAutomatically = useEffectEvent((sessionId: string) => void handleConfirmTransfer(sessionId, true));
  useEffect(() => {
    if (!open || !confirmAsSender || intendedRole !== "send" || confirmSessionId == null) return;
    if (autoConfirmedRef.current === confirmSessionId) return;
    autoConfirmedRef.current = confirmSessionId;
    confirmAutomatically(confirmSessionId);
  }, [open, confirmAsSender, intendedRole, confirmSessionId]);

  // Receiving is the safe side when nothing was chosen: a receiver never sends.
  const chosenRole: IntendedRole = intendedRole ?? "receive";

  // Start showing a link code, or entering one. A newer start (or leaving the view) makes an older
  // one's result moot.
  const startLinkCode = (action: "host" | "code", role: IntendedRole) => {
    // For the diagnostics log only: whether the phone was on Wi-Fi when the code screen opened.
    if (isMobileDevice()) void pairingApi.wifiEnabled().catch((cause) => logIgnored("pairing.wifiEnabled", cause));
    if (action === "host") {
      showView("host", "wifi");
      void initHostSession(role);
      return;
    }
    showView("code", "wifi");
    setJoinCodeInput("");
  };

  // On close: forget everything, so the next open starts at step 1.
  useEffect(() => {
    if (open) return;
    discardSession();
    setErrorMessage(null);
    setJoinCodeInput("");
    dispatchFlow({ type: "reset" });
    roleAutoSelectedRef.current = false;
    setBusy(false);
    setConfirmedTransfer(false);
    setIncludeSettings(true);
    setFileAccessAsked(false);
    setReceiveVisibilityAsked(false);
    setNetworkAccessDismissed(false);
    setRefusedCode(null);
    autoConfirmedRef.current = null;
    request.cancel();
  }, [open, setErrorMessage, request]);

  if (!open) return null;

  const handleDone = () => {
    if (!hasCompletedRef.current) {
      hasCompletedRef.current = true;
      onCompleted();
    }
    handleClose();
  };

  const hasOwnActionButtons = viewHasOwnActionButtons(status.status, viewMode);

  /** Try Again after a failure: start the same attempt over. */
  const retryAfterFailure = () => {
    setErrorMessage(null);
    void pairingApi
      .logRetry(intendedRole ?? "none", viewMode, activeFlow ?? "none")
      .catch((cause) => logIgnored("pairing.logRetry", cause));
    if (viewMode === "host") {
      void initHostSession(chosenRole);
    } else if (viewMode === "code") {
      // After a decline or cancel, start empty: letters left in the tiles read as a code to
      // type elsewhere. After a broken connection the other device may still show the same code.
      if (status.status === "failed" && status.data.error.code === "cancelled") setJoinCodeInput("");
      leaveAttempt("code", "wifi");
    } else {
      leaveAttempt("select-role");
    }
  };
  const { title: modalTitle, subtitle: modalSubtitle, step, showStepDots, role: roleBadge } = pairingHeader({
    status: status.status,
    viewMode,
    intendedRole,
    isSender: confirmFields(status)?.isSender,
    fileHandedOff: fileTransfer.sendState?.handedOff,
  });
  const confirm = confirmFields(status);

  return (
    <>
    <ModalDialog
      dialogRef={dialogRef}
      labelledBy="pairing-modal-title"
      className={`pairing-modal ${isWaitingState && viewMode === "code" ? "view-code-entry" : ""} ${
        isWaitingState && viewMode === "file-send" ? "view-file-send" : ""
      } ${isKeyboardOpen ? "keyboard-open" : ""}`}
      backdropClassName={isKeyboardOpen ? "keyboard-open" : ""}
      onClose={requestClose}
      closeDisabled={status.status === "transferring"}
    >
      {/* Status changes are visual; announce them for screen reader users. */}
      <div className="sr-only" role="status" aria-live="polite">
        {modalTitle}. {roleBadge ? `${roleBadge === "send" ? "Sending" : "Receiving"}. ` : ""}{modalSubtitle}
      </div>
      <div className="modal-kicker">
        Sync devices
        {roleBadge ? (
          <span className={`pairing-role-badge is-${roleBadge}`} aria-hidden="true">
            {roleBadge === "send" ? <ArrowUpIcon /> : <ArrowDownIcon />}
            <span>{roleBadge === "send" ? "Sending" : "Receiving"}</span>
          </span>
        ) : null}
      </div>
      <h2 id="pairing-modal-title">{modalTitle}</h2>
      {showStepDots ? (
        <ol className="pairing-step-dots" aria-label={`Step ${step} of 3`}>
          <li className={step === 1 ? "is-active" : step > 1 ? "is-complete" : ""}>Send/receive</li>
          <li className={step === 2 ? "is-active" : step > 2 ? "is-complete" : ""}>Connect</li>
          {/* Nothing is left to confirm once the transfer is done, so the last step is ticked too. */}
          <li className={status.status === "completed" ? "is-complete" : step === 3 ? "is-active" : ""}>Confirm</li>
        </ol>
      ) : null}
      <p className="pairing-subtitle">{modalSubtitle}</p>

      <div className="pairing-body">
        {isWaitingState && viewMode === "select-role" && (
          <RoleSelectView
            onChoose={(role) => {
              // The receiver shows the link code and the sender types it, so the device that
              // types it is the one that sends the file if the other isn't on the network.
              dispatchFlow({ type: "choose-role", role });
              startLinkCode(role === "send" ? "code" : "host", role);
            }}
          />
        )}

        {isWaitingState && viewMode === "host" && (
          <HostCodeView
            status={status}
            remainingSecs={remainingSecs}
            onRegenerate={() => void initHostSession(chosenRole)}
            nearbyName={nearbyName}
          />
        )}

        {isWaitingState && viewMode === "file-send" && fileTransfer.sendState && (
          <FileSendView
            state={fileTransfer.sendState}
            nearbyName={nearbyShareName()}
            canShare={fileTransfer.canShare}
            busy={busy}
            // Installed since, from the link there: Send again now works.
            windowsHandoff={
              fileTransfer.windowsHandoff === "not-installed" && quickShareInstalled
                ? null
                : fileTransfer.windowsHandoff
            }
            onOpenLink={openLink}
            onSendAgain={fileTransfer.sendAgain}
            onShare={fileTransfer.share}
            onShareSystem={fileTransfer.shareSystem}
            onDrag={fileTransfer.drag}
            onReveal={fileTransfer.reveal}
            onSave={fileTransfer.save}
            onBack={goBack}
            onDone={handleClose}
          />
        )}

        {isWaitingState && viewMode === "file-receive" && (
          <FileReceiveView
            preview={fileTransfer.preview}
            nearbyName={nearbyShareName()}
            busy={busy}
            awaitingConfirm={fileTransfer.awaitingConfirm}
            acceptSettings={includeSettings}
            onAcceptSettingsChange={setIncludeSettings}
            onConfirm={fileTransfer.confirmImport}
            onCancel={requestClose}
            onBack={goBack}
          />
        )}

        {isWaitingState && viewMode === "code" && (
          <CodeEntryView
            value={joinCodeInput}
            busy={busy}
            onChange={setJoinCodeInput}
            onSubmit={(code) =>
              void handleConnectByCode(
                code,
                () => {
                  // The search found no one on the network: the file goes by AirDrop or Quick Share
                  // by itself, and its share sheet opens.
                  if (!fileFallback) return false;
                  fileTransfer.send(code, true);
                  return true;
                },
                () => setRefusedCode(code),
              )
            }
            onBack={goBack}
            nearbyName={nearbyName}
            fallback={searchingForCode ? { secsLeft: searchSecsLeft, totalSecs: WIFI_SEARCH_SECS } : undefined}
            setKeyboardOpen={setIsKeyboardOpen}
          />
        )}

        {status.status === "clientConnecting" && <ConnectingPanel />}

        {status.status === "peerConnected" && <PeerConnectedPanel />}

        {/* Role selection is applied automatically from the choice in step 1; this is the fallback if none was made. */}
        {status.status === "roleSelection" && !intendedRole && (
          <RoleFallbackView busy={busy} onChoose={(role) => void handleSelectRole(role)} />
        )}

        {status.status === "roleSelection" && intendedRole && <ApplyingRolePanel role={intendedRole} />}

        {confirm && (
          <ConfirmTransferCard
            isSender={confirm.isSender}
            accountCount={confirm.accountCount}
            busy={busy}
            confirmed={confirmedTransfer}
            acceptSettings={includeSettings}
            onAcceptSettingsChange={setIncludeSettings}
            onConfirm={() => void handleConfirmTransfer(confirm.sessionId, true, confirm.isSender)}
            onCancel={() => void handleConfirmTransfer(confirm.sessionId, false, confirm.isSender)}
          />
        )}

        {status.status === "transferring" && <TransferringPanel />}

        {status.status === "completed" && <CompletedCard summary={status.data.summary} onDone={handleDone} />}
      </div>

      {/* Modal footer actions: only shown when the active view doesn't have inline action buttons */}
      {!hasOwnActionButtons && (
        <div
          className={`modal-actions${
            (isWaitingState && viewMode === "host") ||
            status.status === "failed"
              ? " pairing-host-actions"
              : ""
          }`}
        >
          {isWaitingState && viewMode === "host" ? (
            <BackButton onClick={goBack} />
          ) : null}
          {/* Step 1: the encryption note on the left, Cancel on the right. */}
          {isWaitingState && viewMode === "select-role" ? <SecurityNote /> : null}
          {status.status === "failed" ? (
            <>
              <BackButton onClick={() => leaveAttempt("select-role")} />
              {/* Styled as Connect to Device; the X in the header closes the dialog. */}
              <button type="button" className="button primary pairing-retry-btn" onClick={retryAfterFailure}>
                Try Again
              </button>
            </>
          ) : (
            <button
              type="button"
              className="button ghost"
              onClick={requestClose}
              disabled={status.status === "transferring"}
            >
              Cancel
            </button>
          )}
        </div>
      )}

      {errorMessage && (
        <DialogError message={errorMessage} onDismiss={() => setErrorMessage(null)} />
      )}
    </ModalDialog>
    <ConfirmDialog
      open={askReceiverNetwork || askSenderNetwork}
      kicker="Sync devices"
      className="discoverable-dialog"
      title="Allow Local Network"
      richBody
      body={
        <>
          {networkAccessHelp(askSenderNetwork).map((paragraph, index) => (
            <p key={index}><TextRuns runs={paragraph} /></p>
          ))}
        </>
      }
      splitActions
      cancelLabel={askSenderNetwork ? `Use ${nearbyName ?? "AirDrop"}` : "Not Now"}
      confirmLabel="Open Settings"
      confirmDanger={false}
      onConfirm={() => {
        // The receiver's popup stays until access is on; the sender presses Connect again.
        setRefusedCode(null);
        void pairingApi.openNetworkSettings().catch((cause) => showError("Couldn't open Settings", cause));
      }}
      onCancel={() => {
        if (refusedCode === null) {
          setNetworkAccessDismissed(true);
          return;
        }
        setRefusedCode(null);
        fileTransfer.send(refusedCode, true);
      }}
      onDismiss={() => {
        // Closing it sends nothing: the sender is back at the code.
        if (refusedCode === null) setNetworkAccessDismissed(true);
        else setRefusedCode(null);
      }}
    />
    <ConfirmDialog
      open={askFileAccess}
      kicker="Sync devices"
      className="file-access-dialog"
      title="Allow File Access"
      richBody
      body={
        <>
          <p className="file-access-subtitle">
            Automatically add accounts received through {nearbyName ?? "Quick Share"}.
          </p>
          <div className="file-access-card">
            <div className="file-access-row">
              <div className="file-access-row-head">
                <FolderIcon className="file-access-row-icon" />
                <span className="file-access-row-title">Why access is needed</span>
              </div>
              <p className="file-access-row-desc">
                AI Usage Tracker needs access to {nearbyName ?? "Quick Share"} files saved in Downloads to automatically sync your accounts.
                {isIOS() ? " On the next screen, open your Downloads folder and tap Open." : ""}
              </p>
            </div>
            <div className="file-access-row">
              <div className="file-access-row-head">
                <ShieldIcon className="file-access-row-icon" />
                <span className="file-access-row-title">Limited access</span>
              </div>
              <p className="file-access-row-desc">
                Only files used by Sync Devices are opened. Other files remain untouched.
              </p>
            </div>
          </div>
        </>
      }
      cancelLabel="Not Now"
      confirmLabel="Allow Access"
      confirmDanger={false}
      onConfirm={() => {
        setFileAccessAsked(true);
        fileAccess?.onAllow();
      }}
      onCancel={() => setFileAccessAsked(true)}
    />
    <ConfirmDialog
      open={askReceiveVisibility}
      kicker="Sync devices"
      className="discoverable-dialog"
      title="Make Device Discoverable"
      richBody
      body={
        <>
          {visibilityHelp?.paragraphs.map((paragraph, pIndex) => (
            <p key={pIndex}>
              <TextRuns runs={paragraph} onOpenLink={openLink} />
            </p>
          ))}
        </>
      }
      note={
        visibilityHelp?.note.length
          ? visibilityHelp.note.map((line, index) => (
              <span key={index} className="confirm-dialog-note-line">
                {index > 0 ? <br /> : null}
                <TextRuns runs={line} />
              </span>
            ))
          : undefined
      }
      noteTone={visibilityHelp?.noteTone}
      noteIcon={DISCOVERABLE_NOTE_ICON}
      splitActions
      cancelLabel="Not Now"
      confirmLabel={visibilityHelp?.openLabel ?? "Done"}
      confirmDanger={false}
      onConfirm={() => {
        setReceiveVisibilityAsked(true);
        if (!visibilityHelp?.openLabel) return;
        void pairingApi
          .openReceiveSettings()
          .catch((cause) => showError("Couldn't open the sharing settings", cause));
      }}
      onCancel={() => setReceiveVisibilityAsked(true)}
    />
    </>
  );
}
