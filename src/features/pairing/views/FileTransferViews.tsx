import { useRef, type PointerEvent, type ReactNode } from "react";
import { CheckIcon, FileIcon, FolderIcon, InfoIcon, NearbyShareIcon, SendIcon } from "../../../shared/ui/icons";
import type { FilePreview } from "../../../types";
import type { FileSendState, WindowsHandoff } from "../hooks/useFileTransfer";
import { isIOS } from "../../../shared/lib/platform";
import { BackButton } from "./BackButton";
import { QUICK_SHARE_DOWNLOAD_URL } from "../lib/view-model";
import { SearchingRow } from "./HostCodeView";
import { SyncSettingsToggle } from "./SyncSettingsToggle";

const TRANSFER_FILE_DISPLAY_NAME = "AI Usage Tracker accounts.aiutpair";
const DRAG_THRESHOLD_PX = 4;

function accounts(count: number): string {
  return count === 1 ? "1 account" : `${count} accounts`;
}

/** The steps of the file route, the ones done ticked and the current one marked. */
function TransferSteps({ steps, current }: { steps: ReactNode[]; current: number }) {
  return (
    <ol className="pairing-transfer-steps">
      {steps.map((step, index) => (
        <li key={index} className={index < current ? "is-done" : index === current ? "is-current" : ""}>
          <span className="pairing-transfer-step-mark" aria-hidden="true">
            {index < current ? <CheckIcon /> : index + 1}
          </span>
          <span>{step}</span>
        </li>
      ))}
    </ol>
  );
}

/**
 * Ways to send the file again: the share menu (where there is one) and a saved copy. An iPhone
 * saves from the share sheet (Save to Files), so it gets no separate Save.
 */
type SendStep = { title: string; desc: string };

function SendStepsCard({ steps, current }: { steps: SendStep[]; current: number }) {
  return (
    <ol className="pairing-send-steps">
      {steps.map((step, index) => {
        const done = index < current;
        const active = index === current;
        return (
          <li key={step.title} className={done ? "is-done" : active ? "is-current" : ""}>
            {/* Status, not numbers: the stepper above already counts the steps. */}
            <span className="pairing-send-step-mark" aria-hidden="true">
              {done ? <CheckIcon /> : active ? <SendIcon /> : index + 1}
            </span>
            <div className="pairing-send-step-copy">
              <strong className="pairing-send-step-title">{step.title}</strong>
              <span className="pairing-send-step-desc">{step.desc}</span>
            </div>
          </li>
        );
      })}
    </ol>
  );
}

/** Windows: Quick Share opened with the file in it; the rest happens there. */
function WindowsPreloadedCard() {
  return (
    <div className="pairing-why-card">
      <strong className="pairing-why-title">
        <NearbyShareIcon />
        <span>Pick your device in Quick Share</span>
      </strong>
      <p className="pairing-why-body">
        Quick Share opened with your encrypted file. Choose the other device there, then tap{" "}
        <strong>Add Accounts</strong> on it.
      </p>
    </div>
  );
}

/** Windows: Quick Share opened without the file, so the user drags it in, from here or File Explorer. */
function WindowsDragFallbackCard({
  busy,
  onDrag,
  onReveal,
}: {
  busy: boolean;
  onDrag: () => void;
  onReveal: () => void;
}) {
  const dragOriginRef = useRef<{ x: number; y: number } | null>(null);

  const handlePointerDown = (event: PointerEvent<HTMLDivElement>) => {
    if (busy || event.button !== 0) return;
    dragOriginRef.current = { x: event.clientX, y: event.clientY };
  };

  const handlePointerMove = (event: PointerEvent<HTMLDivElement>) => {
    const origin = dragOriginRef.current;
    if (!origin) return;
    if ((event.buttons & 1) === 0) {
      dragOriginRef.current = null;
      return;
    }
    const dx = event.clientX - origin.x;
    const dy = event.clientY - origin.y;
    if (Math.hypot(dx, dy) >= DRAG_THRESHOLD_PX) {
      dragOriginRef.current = null;
      onDrag();
    }
  };

  const clearOrigin = () => {
    dragOriginRef.current = null;
  };

  return (
    <div className="pairing-drag-card">
      <p className="pairing-drag-hint">
        Quick Share couldn&apos;t load the file automatically.{" "}
        <strong>Drag this file into the Quick Share window</strong>, or show it in Explorer and send it from there.
      </p>
      <div
        role="button"
        tabIndex={0}
        draggable={false}
        className="pairing-drag-chip"
        aria-label={`Drag ${TRANSFER_FILE_DISPLAY_NAME} into Quick Share`}
        onPointerDown={handlePointerDown}
        onPointerMove={handlePointerMove}
        onPointerUp={clearOrigin}
        onPointerCancel={clearOrigin}
        onKeyDown={(event) => {
          if (event.key === "Enter" || event.key === " ") {
            event.preventDefault();
            onReveal();
          }
        }}
      >
        <span className="pairing-drag-chip-icon" aria-hidden="true">
          <FileIcon />
        </span>
        <span className="pairing-drag-chip-copy">
          <strong className="pairing-drag-chip-name">{TRANSFER_FILE_DISPLAY_NAME}</strong>
          <span className="pairing-drag-chip-sub">Drag and drop into Quick Share</span>
        </span>
      </div>
      <button
        type="button"
        className="button ghost pairing-reveal-btn"
        disabled={busy}
        onClick={onReveal}
      >
        <FolderIcon />
        <span>Show file in Explorer</span>
      </button>
    </div>
  );
}

/** Windows: neither Google nor Samsung Quick Share is installed. */
function WindowsNotInstalledCard({
  busy,
  onOpenLink,
  onSave,
  onShareSystem,
}: {
  busy: boolean;
  onOpenLink: (url: string) => void;
  onSave: () => void;
  onShareSystem: () => void;
}) {
  return (
    <div className="pairing-why-card pairing-fallback-card">
      <strong className="pairing-why-title">
        <InfoIcon />
        <span>Quick Share for Windows wasn&apos;t found</span>
      </strong>
      <p className="pairing-why-body">
        To send to an Android device, install{" "}
        <a
          href={QUICK_SHARE_DOWNLOAD_URL}
          onClick={(event) => {
            event.preventDefault();
            onOpenLink(QUICK_SHARE_DOWNLOAD_URL);
          }}
        >
          Quick Share for Windows
        </a>{" "}
        or save the file and move it manually. Sending to another Windows PC? Use <strong>Windows Share</strong>{" "}
        below.
      </p>
      <div className="pairing-fallback-actions">
        <button type="button" className="button primary" disabled={busy} onClick={onSave}>
          <FileIcon />
          <span>Save to a File</span>
        </button>
        <button type="button" className="button ghost" disabled={busy} onClick={onShareSystem}>
          <NearbyShareIcon />
          <span>Open Windows Share</span>
        </button>
      </div>
    </div>
  );
}

/** Sender: the accounts are encrypted with the code into one file, which goes out by itself. */
export function FileSendView({
  state,
  nearbyName,
  canShare,
  busy,
  windowsHandoff = null,
  onOpenLink,
  onSendAgain,
  onShare,
  onShareSystem,
  onDrag,
  onReveal,
  onSave,
  onBack,
  onDone,
}: {
  state: FileSendState;
  nearbyName: string;
  canShare: boolean;
  busy: boolean;
  windowsHandoff?: WindowsHandoff | null;
  /** Opens a web page in the browser. */
  onOpenLink: (url: string) => void;
  /** Makes and sends the file again, after it failed. */
  onSendAgain: () => void;
  onShare: () => void;
  /** Windows: opens the native Windows Share panel. */
  onShareSystem?: () => void;
  /** Windows: drags the file out of the window. */
  onDrag?: () => void;
  /** Windows: shows the file in File Explorer. */
  onReveal?: () => void;
  onSave: () => void;
  /** Back to the code entry. */
  onBack: () => void;
  onDone: () => void;
}) {
  const selectDesc =
    windowsHandoff === "drag"
      ? "Drag the file below into Quick Share, then pick your device"
      : windowsHandoff === "not-installed"
        ? "Save the file or open Windows Share below"
        : `Choose it in the ${nearbyName} menu`;
  const steps: SendStep[] = [
    { title: "Accounts encrypted", desc: "File protected with your link code" },
    { title: "Select the other device", desc: selectDesc },
    { title: "Accept and confirm", desc: "Accept the file there, then tap Add Accounts" },
  ];
  if (state.made) {
    return (
      <div className="pairing-panel-status pairing-file-view pairing-file-send-view">
        {/* Step 3 is never ticked here: the other device does not report back over a file. */}
        <SendStepsCard steps={steps} current={state.handedOff ? 2 : 1} />
        {windowsHandoff === "preloaded" ? (
          <WindowsPreloadedCard />
        ) : windowsHandoff === "drag" && onDrag && onReveal ? (
          <WindowsDragFallbackCard busy={busy} onDrag={onDrag} onReveal={onReveal} />
        ) : windowsHandoff === "not-installed" && onShareSystem ? (
          <WindowsNotInstalledCard busy={busy} onOpenLink={onOpenLink} onSave={onSave} onShareSystem={onShareSystem} />
        ) : state.notOnNetwork ? (
          <div className="pairing-why-card">
            <strong className="pairing-why-title">
              <InfoIcon />
              <span>Why {nearbyName}?</span>
            </strong>
            <p className="pairing-why-body">
              Sync directly between nearby devices. Ideal when they can&apos;t find each other over Wi-Fi or when a VPN
              gets in the way.
            </p>
          </div>
        ) : null}
        {isIOS() || windowsHandoff === "not-installed" ? null : (
          <button type="button" className="pairing-file-save-link" disabled={busy} onClick={onSave}>
            <FileIcon />
            <span>Save to a file instead</span>
          </button>
        )}
        {/* Done is the one filled button; sending again is the quieter way back. */}
        <div
          className={`pairing-nav-row pairing-file-send-actions${
            canShare && windowsHandoff !== "not-installed" ? "" : " is-single"
          }`}
        >
          {canShare && windowsHandoff !== "not-installed" ? (
            <button
              type="button"
              className="button pairing-nearby-btn pairing-send-again-btn"
              aria-label={`Send again via ${nearbyName}`}
              disabled={busy}
              onClick={onShare}
            >
              <NearbyShareIcon />
              <span>Send again</span>
            </button>
          ) : null}
          <button type="button" className="button primary pairing-send-done-btn" onClick={onDone}>
            Done
          </button>
        </div>
      </div>
    );
  }
  return (
    <div className="pairing-panel-status pairing-file-view pairing-file-send-view">
      <SendStepsCard steps={steps} current={0} />
      {busy ? (
        <SearchingRow>Encrypting the accounts with the code…</SearchingRow>
      ) : (
        <div className="pairing-nav-row">
          <BackButton onClick={onBack} />
          <button type="button" className="button primary" onClick={onSendAgain}>
            Try Again
          </button>
        </div>
      )}
    </div>
  );
}

/** Receiver: the file arrived and opened with the code; its accounts are added once the user confirms here. */
export function FileReceiveView({
  preview,
  nearbyName,
  busy,
  awaitingConfirm,
  acceptSettings,
  onAcceptSettingsChange,
  onConfirm,
  onCancel,
  onBack,
}: {
  preview: FilePreview | null;
  nearbyName: string;
  busy: boolean;
  /** The file opened; its accounts are added only once the user agrees here. */
  awaitingConfirm: boolean;
  /** "Also sync settings and layout", shown beside Add Accounts. */
  acceptSettings: boolean;
  onAcceptSettingsChange: (accept: boolean) => void;
  /** Add the accounts. */
  onConfirm: () => void;
  /** Add nothing and close Sync Devices (which drops the opened file). */
  onCancel: () => void;
  /** Back to the role choice (the code is used up). */
  onBack: () => void;
}) {
  const steps = [
    <>File received via {nearbyName}</>,
    preview ? `Adding ${accounts(preview.accountCount)}` : "Adding the accounts",
  ];
  if (awaitingConfirm && preview) {
    return (
      <div className="pairing-panel-status pairing-file-view">
        <TransferSteps steps={steps} current={1} />
        <p className="pairing-add-question">
          Are you sure you want to add {preview.accountCount === 1 ? "this account" : `these ${accounts(preview.accountCount)}`}{" "}
          from the other device?
        </p>
        <SyncSettingsToggle checked={acceptSettings} onChange={onAcceptSettingsChange} />
        <div className="pairing-nav-row is-end">
          <button type="button" className="button ghost" onClick={onCancel}>
            Cancel
          </button>
          <button type="button" className="button primary" onClick={onConfirm}>
            Add Accounts
          </button>
        </div>
      </div>
    );
  }
  return (
    <div className="pairing-panel-status pairing-file-view">
      <TransferSteps steps={steps} current={1} />
      {busy && preview ? (
        <SearchingRow>Adding {accounts(preview.accountCount)}…</SearchingRow>
      ) : busy ? null : (
        <div className="pairing-nav-row is-single">
          <BackButton onClick={onBack} />
        </div>
      )}
    </div>
  );
}
