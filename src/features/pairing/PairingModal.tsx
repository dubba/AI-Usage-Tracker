import { useCallback, useEffect, useEffectEvent, useReducer, useRef, useState } from "react";
import { cancelPairing, pairingApi } from "../../shared/lib/api";
import { ArrowDownIcon, ArrowLeftIcon, ArrowUpIcon, FolderIcon, NearbyShareIcon, ShieldIcon } from "../../shared/ui/icons";
import { useAirgapCapture } from "./hooks/useAirgapCapture";
import { useAirgapFlow } from "./hooks/useAirgapFlow";
import { useFileTransfer } from "./hooks/useFileTransfer";
import { useIncomingFile } from "./hooks/useIncomingFile";
import { useTappedTransferFile } from "./hooks/useTappedTransferFile";
import { usePairingStatus } from "./hooks/usePairingStatus";
import { useQrScanner } from "./hooks/useQrScanner";
import { useVirtualKeyboard } from "../../shared/hooks/useVirtualKeyboard";
import { useSyncOtherWays } from "../../shared/hooks/usePreferences";
import { logIgnored } from "../../shared/lib/log";
import { isIOS, isMobileDevice } from "../../shared/lib/platform";
import { flowReducer, INITIAL_FLOW } from "./lib/flow-state";
import {
  hasOwnActionButtons as viewHasOwnActionButtons,
  isWaitingStatus,
  confirmFields,
  hasNearbyShare,
  hostWaitingFields,
  isLinkCode,
  nearbyShareName,
  pairingHeader,
  receiveVisibilityHelp,
  type ActiveFlow,
  type IntendedRole,
  type ViewMode,
} from "./lib/view-model";
import { isAirgapFrameCode } from "./lib/airgap-frame";
import { useLatestRequest } from "../../shared/hooks/useLatestRequest";
import { usePairingSession } from "./hooks/usePairingSession";
import { useDialogError } from "../../shared/hooks/useDialogError";
import { useModalA11y } from "../../shared/hooks/useModalA11y";
import { useModalClosePolicy } from "../../shared/hooks/useModalClosePolicy";
import { describeError } from "../../shared/lib/errors";
import type { SyncSummary } from "../../types";
import { ConfirmDialog } from "../../shared/ui/ConfirmDialog";
import { DialogError } from "../../shared/ui/DialogError";
import { ModalDialog } from "../../shared/ui/ModalDialog";
import { AirgapSenderView } from "./views/AirgapSenderView";
import { CodeEntryView } from "./views/CodeEntryView";
import { FileReceiveView, FileSendView } from "./views/FileTransferViews";
import { HostCodeView } from "./views/HostCodeView";
import { ModeSelectView } from "./views/ModeSelectView";
import { RoleSelectView, SecurityNote } from "./views/RoleSelectView";
import { ScannerView } from "./views/ScannerView";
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
  const { error: airgapPrepareError, setError: setAirgapPrepareError } = useDialogError(viewMode);
  const [confirmedTransfer, setConfirmedTransfer] = useState(false);
  const [includeSettings, setIncludeSettings] = useState(true);
  const [isKeyboardOpen, setIsKeyboardOpen] = useVirtualKeyboard(open);
  const [scannerRestartKey, setScannerRestartKey] = useState(0);
  // "Other ways to connect" (an older version's six digits, the QR codes) is hidden unless
  // Settings > Device Sync shows it.
  const [otherWaysShown] = useSyncOtherWays();
  /** The code shown is six digits, for a device with an older version (Other ways to connect). */
  const [legacyHost, setLegacyHost] = useState(false);

  // Every start of a session, join or export is a request; a newer one (or leaving the view) makes
  // an older one's answer moot.
  const request = useLatestRequest();

  /** Hides the dialog's own error messages (the camera's message is the scanner hook's). */
  const clearAllErrors = useCallback(() => {
    setErrorMessage(null);
    setAirgapPrepareError(null);
  }, [setErrorMessage, setAirgapPrepareError]);

  const showView = useCallback(
    (view: ViewMode, flow?: ActiveFlow) => {
      request.cancel();
      clearAllErrors();
      dispatchFlow({ type: "show", view, flow });
    },
    [request, clearAllErrors],
  );

  const dialogRef = useRef<HTMLElement>(null);
  const roleAutoSelectedRef = useRef(false);

  // Every pairing failure goes through the friendly-message utility: what was being done,
  // a plain explanation, and the raw detail kept for Copy Diagnostics.
  const showError = (context: string, cause: unknown) => {
    setErrorMessage(describeError("pairing", context, cause));
  };

  /** What the session and air-gap actions share with this dialog. */
  const actionContext = { request, busy, setBusy, setStatus, setErrorMessage, showError };

  // `showError` and `startLinkCode` are new on every render. The effects below call them through
  // these effect events, so they always run the current ones without listing them as
  // dependencies and re-running on every render.
  const showErrorFromEffect = useEffectEvent((context: string, cause: unknown) => showError(context, cause));

  const capture = useAirgapCapture({
    active: open && viewMode === "scanner",
    onVerifyStart: () => setErrorMessage(null),
    onVerifyError: (cause) => showError("Couldn't verify the scanned frames", cause),
    onRescan: () => setScannerRestartKey((key) => key + 1),
  });

  const {
    videoRef,
    videoReady,
    setVideoReady,
    availableCameras,
    isFrontCamera,
    cameraError,
    cameraFailed,
    clearCameraError,
    stopCamera,
    handleScannerTap,
    handleSwitchCamera,
  } = useQrScanner({
    active: viewMode === "scanner" && open,
    restartKey: scannerRestartKey,
    onDecoded: (code, controls) => {
      if (isAirgapFrameCode(code)) capture.addFrame(code, controls.stopCamera);
    },
    // A scanned code that could not be acted on is dropped.
    onError: (cause) => logIgnored("pairing.scan", cause),
  });

  const { airgapExport, clearExport, player, startAirgapSender, handleAirgapImport } = useAirgapFlow({
    context: actionContext,
    senderViewActive: viewMode === "airgap-sender",
    acceptSettings: includeSettings,
    capture,
    stopCamera,
    showView,
    setAirgapPrepareError,
    setStatus,
    hasCompletedRef,
    onCompleted,
  });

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
  // The receiver waits for the file while it shows a twelve-letter code (six digits are Wi-Fi only).
  const watchingForFile =
    open &&
    fileFallback &&
    viewMode === "host" &&
    status.status === "hostWaiting" &&
    isLinkCode(hostWaitingFields(status)?.joinCode ?? "");
  // A file opened from Quick Share, AirDrop or Files: open it with the code shown.
  // On iOS, also poll the app inbox while showing a code in case AirDrop wrote it without firing Opened.
  useTappedTransferFile(open, () => void fileTransfer.openTapped(), { poll: watchingForFile });
  const incoming = useIncomingFile({
    active: watchingForFile,
    onOpened: fileTransfer.handleOpened,
    onError: (cause) => showError("Couldn't open the file that arrived", cause),
  });
  const fileAccess = incoming.needsAccess ? { needed: true, onAllow: incoming.requestAccess } : undefined;
  // Android asks for file access in a popup while the code shows, once per opening of Sync Devices:
  // Allow opens the system page; after Not Now a file still opens from Quick Share's Open button.
  const [fileAccessAsked, setFileAccessAsked] = useState(false);
  // Then, by itself, who may share with this device, so one on another account can send here:
  // once per opening of Sync Devices, after the file-access popup.
  const visibilityHelp = receiveVisibilityHelp();
  const [receiveVisibilityAsked, setReceiveVisibilityAsked] = useState(false);
  const askFileAccess =
    open && viewMode === "host" && status.status === "hostWaiting" && Boolean(fileAccess?.needed) && !fileAccessAsked;
  const askReceiveVisibility =
    watchingForFile &&
    Boolean(visibilityHelp) &&
    !receiveVisibilityAsked &&
    incoming.checked &&
    !askFileAccess;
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

  // Drops the camera and the state of any pairing in progress. `stopCamera` and `capture` are new
  // every render, so the open/close effect below calls this effect event instead of listing them
  // and re-running on every render.
  const discardSession = useEffectEvent(() => {
    hasCompletedRef.current = false;
    setStatus({ status: "idle" });
    capture.resetAll();
    stopCamera();
    fileTransfer.reset();
  });

  const handleClose = () => {
    stopCamera();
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

  /**
   * Abandon the current attempt and go to `view`: the role choice, the other ways to connect, or
   * (Try Again) the code entry.
   */
  const leaveAttempt = useCallback((view: ViewMode, flow: ActiveFlow = null) => {
    cancelPairing();
    request.cancel();
    clearAllErrors();
    setBusy(false);
    setStatus({ status: "idle" });
    showView(view, flow);
  }, [request, showView, setStatus, clearAllErrors]);

  const isWaitingState = isWaitingStatus(status.status);

  /**
   * One step back from the view that is showing: the rule behind every Back button and the
   * Escape key. Returns false when there is no earlier step (the first view, or a pairing that
   * has moved past choosing how to connect). The code screens follow the role choice directly;
   * the QR screens are reached from the other ways to connect.
   */
  const goBack = useCallback((): boolean => {
    if (!isWaitingState) return false;
    switch (viewMode) {
      case "select-mode":
      case "host":
      case "code":
        leaveAttempt("select-role");
        return true;
      case "scanner":
        stopCamera();
        capture.clearCapture();
        leaveAttempt("select-mode");
        return true;
      case "airgap-sender":
        clearExport();
        capture.clearCapture();
        leaveAttempt("select-mode");
        return true;
      case "file-send":
        // Back to the code entry, with the code still typed.
        showView("code", "wifi");
        return true;
      case "file-receive":
        // The file used the code up: start over.
        leaveAttempt("select-role");
        return true;
      case "select-role":
        return false;
    }
  }, [isWaitingState, viewMode, leaveAttempt, stopCamera, capture, clearExport, showView]);

  const handleEscape = useCallback(() => {
    if (errorMessage || airgapPrepareError || cameraError) {
      clearAllErrors();
      clearCameraError();
      return;
    }
    if (!goBack()) requestClose();
  }, [errorMessage, airgapPrepareError, cameraError, goBack, requestClose, clearAllErrors, clearCameraError]);

  useModalA11y(dialogRef, open, handleEscape);

  useEffect(() => {
    if (
      status.status === "confirmTransfer" ||
      status.status === "roleSelection" ||
      status.status === "failed" ||
      status.status === "transferring" ||
      status.status === "completed" ||
      status.status === "peerConnected"
    ) {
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

  // The failed status is polled every 800ms; copy it into the banner once so the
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

  // Start showing a link code (six digits for an older version when `legacy`), or entering one. A
  // newer start (or leaving the view) makes an older one's result moot.
  const startLinkCode = (action: "host" | "code", role: IntendedRole, legacy = false) => {
    // For the diagnostics log only: whether the phone was on Wi-Fi when the code screen opened.
    if (isMobileDevice()) void pairingApi.wifiEnabled().catch((cause) => logIgnored("pairing.wifiEnabled", cause));
    if (action === "host") {
      setLegacyHost(legacy);
      showView("host", "wifi");
      void initHostSession(role, legacy);
      return;
    }
    showView("code", "wifi");
    setJoinCodeInput("");
  };

  // On close: forget everything, so the next open starts at step 1.
  useEffect(() => {
    if (open) return;
    discardSession();
    clearAllErrors();
    setJoinCodeInput("");
    dispatchFlow({ type: "reset" });
    roleAutoSelectedRef.current = false;
    setBusy(false);
    setConfirmedTransfer(false);
    setIncludeSettings(true);
    setLegacyHost(false);
    setFileAccessAsked(false);
    setReceiveVisibilityAsked(false);
    clearExport();
    autoConfirmedRef.current = null;
    request.cancel();
  }, [open, clearAllErrors, request, clearExport]);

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
    if (activeFlow === "airgap") {
      void startAirgapSender();
    } else if (viewMode === "host") {
      void initHostSession(chosenRole, legacyHost);
    } else if (viewMode === "code") {
      // After a decline or cancel, start empty: letters left in the tiles read as a code to
      // type elsewhere. After a broken connection the other device may still show the same code.
      if (status.status === "failed" && status.data.error.code === "cancelled") setJoinCodeInput("");
      leaveAttempt("code", "wifi");
    } else {
      leaveAttempt("select-mode");
    }
  };
  const showSwitchCamera = availableCameras.length > 1 || isMobileDevice() || Boolean(import.meta.env?.DEV);
  const { title: modalTitle, subtitle: modalSubtitle, step, showStepDots, role: roleBadge } = pairingHeader({
    status: status.status,
    viewMode,
    activeFlow,
    intendedRole,
    airgapVerifyPrompt: capture.verifyPrompt,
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

        {isWaitingState && viewMode === "select-mode" && (
          <ModeSelectView
            intendedRole={intendedRole}
            onShowCode={() => startLinkCode("host", chosenRole, true)}
            onEnterCode={() => startLinkCode("code", chosenRole)}
            onShowQr={() => {
              dispatchFlow({ type: "set-flow", flow: "airgap" });
              void startAirgapSender();
            }}
            onScan={() => {
              dispatchFlow({ type: "set-flow", flow: "wifi" });
              void pairingApi.ensureCameraPermission()
                .catch((cause) => logIgnored("pairing.cameraPermission", cause))
                .finally(() => showView("scanner"));
            }}
          />
        )}

        {isWaitingState && viewMode === "host" && (
          <HostCodeView
            status={status}
            remainingSecs={remainingSecs}
            onRegenerate={() => void initHostSession(chosenRole, legacyHost)}
            onOtherWays={otherWaysShown ? () => leaveAttempt("select-mode") : undefined}
            nearbyName={nearbyName}
          />
        )}

        {isWaitingState && viewMode === "file-send" && fileTransfer.sendState && (
          <FileSendView
            state={fileTransfer.sendState}
            nearbyName={nearbyShareName()}
            canShare={fileTransfer.canShare}
            busy={busy}
            onSendAgain={fileTransfer.sendAgain}
            onShare={fileTransfer.share}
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

        {isWaitingState && viewMode === "scanner" && (
          <ScannerView
            airgapVerifyPrompt={capture.verifyPrompt}
            airgapTotalChunks={capture.total}
            airgapCaptureSecs={capture.captureSecs}
            airgapVerifying={capture.verifying}
            airgapAccountCount={capture.accountCount}
            airgapImporting={capture.importing}
            airgapCapturedChunks={capture.chunks}
            acceptSettings={includeSettings}
            onAcceptSettingsChange={setIncludeSettings}
            cameraError={cameraError}
            cameraFailed={cameraFailed}
            isFrontCamera={isFrontCamera}
            videoReady={videoReady}
            showSwitchCamera={showSwitchCamera}
            videoRef={videoRef}
            setVideoReady={setVideoReady}
            onScannerTap={() => void handleScannerTap()}
            onSwitchCamera={() => void handleSwitchCamera()}
            onRetryCamera={() => {
              clearCameraError();
              setScannerRestartKey((key) => key + 1);
            }}
            onAirgapBack={() => {
              capture.rescan();
              showView("scanner");
              setScannerRestartKey((key) => key + 1);
            }}
            onAirgapImport={() => void handleAirgapImport()}
            onBack={goBack}
          />
        )}

        {isWaitingState && viewMode === "code" && (
          <CodeEntryView
            value={joinCodeInput}
            busy={busy}
            allowLegacy={otherWaysShown}
            onChange={setJoinCodeInput}
            onSubmit={(code) =>
              void handleConnectByCode(code, () => {
                // The search found no one on the network: the file goes by AirDrop or Quick Share
                // by itself, and its share sheet opens.
                if (!fileFallback || !isLinkCode(code)) return false;
                fileTransfer.send(code, true);
                return true;
              })
            }
            onBack={goBack}
            onOtherWays={otherWaysShown ? () => leaveAttempt("select-mode") : undefined}
            nearbyName={nearbyName}
            fallback={searchingForCode ? { secsLeft: searchSecsLeft, totalSecs: WIFI_SEARCH_SECS } : undefined}
            setKeyboardOpen={setIsKeyboardOpen}
          />
        )}

        {isWaitingState && viewMode === "airgap-sender" && (
          <AirgapSenderView
            exportData={airgapExport}
            busy={busy}
            error={airgapPrepareError}
            onDismissError={() => setAirgapPrepareError(null)}
            frameIndex={player.frameIndex}
            playing={player.playing}
            speed={player.speed}
            onTogglePlaying={player.togglePlaying}
            onToggleSpeed={player.toggleSpeed}
            onDone={handleClose}
            onRetry={() => void startAirgapSender()}
            onBack={goBack}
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
            (isWaitingState && (viewMode === "host" || viewMode === "select-mode")) ||
            status.status === "failed"
              ? " pairing-host-actions"
              : ""
          }`}
        >
          {isWaitingState && (viewMode === "select-mode" || viewMode === "host") ? (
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

      {errorMessage && !airgapPrepareError && (
        <DialogError message={errorMessage} onDismiss={() => setErrorMessage(null)} />
      )}
    </ModalDialog>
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
              {paragraph.map((run, rIndex) =>
                typeof run === "string" ? run : <strong key={rIndex}>{run.strong}</strong>,
              )}
            </p>
          ))}
        </>
      }
      note={
        visibilityHelp?.note.length
          ? visibilityHelp.note.map((line, index) => (
              <span key={index} className="confirm-dialog-note-line">
                {index > 0 ? <br /> : null}
                {line.map((run, rIndex) =>
                  typeof run === "string" ? run : <strong key={rIndex}>{run.strong}</strong>,
                )}
              </span>
            ))
          : undefined
      }
      noteTone={visibilityHelp?.noteTone}
      noteIcon={
        <span className="discoverable-note-icon" aria-hidden="true">
          <NearbyShareIcon />
        </span>
      }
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
    <ConfirmDialog
      open={open && fileTransfer.quickShareFallback}
      kicker="Sync devices"
      className="discoverable-dialog"
      title="Quick Share Not Available"
      richBody
      body={
        <>
          <p>
            Couldn&apos;t open <strong>Google Quick Share</strong> for Windows, so the{" "}
            <strong>Windows Share</strong> panel was opened instead.
          </p>
          <p>
            Windows&apos; built-in Nearby sharing only sees other Windows PCs. To send to an Android
            phone, install <strong>Quick Share for Windows</strong> or save the file and drag it
            into Quick Share.
          </p>
        </>
      }
      note="You can still use the Windows Share panel for another Windows PC, or save the file below."
      noteTone="inline"
      noteIcon={
        <span className="discoverable-note-icon" aria-hidden="true">
          <NearbyShareIcon />
        </span>
      }
      splitActions
      cancelLabel="Close"
      confirmLabel="Save to a File"
      confirmDanger={false}
      onConfirm={() => {
        fileTransfer.dismissQuickShareFallback();
        fileTransfer.save();
      }}
      onCancel={fileTransfer.dismissQuickShareFallback}
    />
    </>
  );
}

function BackButton({ onClick }: { onClick: () => void }) {
  return (
    <button type="button" className="button ghost button-tertiary pairing-back-btn" onClick={onClick}>
      <ArrowLeftIcon />
      <span>Back</span>
    </button>
  );
}
