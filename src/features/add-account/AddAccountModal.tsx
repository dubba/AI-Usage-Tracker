import { useEffect, useRef, useState } from "react";
import { openSafeUrl } from "../../shared/lib/safeUrl";
import { bridgeApi } from "../../shared/lib/api";
import { commandError } from "../../shared/lib/errors";
import {
  defaultAccountName,
  emptyDraft,
  isAutoAccountName,
  strategyFor,
  type AddAccountDraft,
} from "./strategies";
import { useAsyncAction } from "../../shared/hooks/useAsyncAction";
import { isAndroid as detectAndroid, isIOS } from "../../shared/lib/platform";
import { PROVIDER_META } from "../../shared/lib/providers";
import { recoverFromStaleLogin } from "../../shared/lib/login-status";
import { useLoginAttempt, waitingStatus } from "../../shared/hooks/useLoginAttempt";
import type { Account, Provider } from "../../types";
import { GoogleAiStudioFields } from "./fields/GoogleAiStudioFields";
import { GrokFields } from "./fields/GrokFields";
import { OpenCodeFields } from "./fields/OpenCodeFields";
import type { FieldsProps } from "./fields/types";
import { CustomDropdown, type DropdownOption } from "../../shared/ui/CustomDropdown";
import { ProviderIcon } from "../../shared/ui/ProviderIcon";
import { useDialogError } from "../../shared/hooks/useDialogError";
import { useModalA11y } from "../../shared/hooks/useModalA11y";
import { useEscapeOrClosePolicy } from "../../shared/hooks/useModalClosePolicy";

import { ModalDialog } from "../../shared/ui/ModalDialog";
import { ConfirmDialog } from "../../shared/ui/ConfirmDialog";
import { useVirtualKeyboard } from "../../shared/hooks/useVirtualKeyboard";
import { DialogError } from "../../shared/ui/DialogError";

const PICKER_ORDER: Provider[] = ["anthropic", "antigravity", "openai", "grok", "opencode_go", "google_ai_studio"];

const providerDropdownOptions: DropdownOption<Provider>[] = PICKER_ORDER.map((id) => ({
  value: id,
  label: PROVIDER_META[id].connectLabel,
  detail: PROVIDER_META[id].connectDetail,
  icon: (
    <span className={`provider-dropdown-icon provider-${id}`}>
      <ProviderIcon provider={id} />
    </span>
  ),
}));

const connectLabel = (provider: Provider) => PROVIDER_META[provider].connectLabel;

export function AddAccountModal({
  open,
  initialLabel,
  initialProvider,
  reconnectAccountId,
  onClose,
  onAdded,
}: {
  open: boolean;
  initialLabel?: string;
  initialProvider?: Provider;
  reconnectAccountId?: string;
  onClose: () => void;
  onAdded: (account: Account) => void;
}) {
  // Android or iOS by operating system. Not `isMobileDevice()`: that is also true for touch-screen laptops.
  const isAndroid = detectAndroid();
  const isMobileOs = isAndroid || isIOS();
  const [draft, setDraft] = useState<AddAccountDraft>(() => emptyDraft("anthropic"));
  const { error, setError } = useDialogError(open);
  const { busy, setBusy, run } = useAsyncAction({ source: "add-account", setError });
  const { busy: modelsBusy, setBusy: setModelsBusy, run: runModels } = useAsyncAction({ source: "add-account", setError });
  const [confirmingDiscard, setConfirmingDiscard] = useState(false);
  const [baselineLabel, setBaselineLabel] = useState("");
  const [isKeyboardOpen, setIsKeyboardOpen] = useVirtualKeyboard(open);
  const dialogRef = useRef<HTMLElement>(null);
  const connectInFlightRef = useRef(false);
  const providerLocked = Boolean(initialProvider && initialLabel?.trim());
  const { provider } = draft;
  const strategy = strategyFor(provider);
  const { status, setStatus, attemptIdRef, closeRequestedRef, adopt, retry: retryAttempt, abandon } = useLoginAttempt({
    active: open,
    onStatus: (next) => {
      if (next.status === "complete" && next.account) {
        connectInFlightRef.current = false;
        onAdded(next.account);
        return;
      }
      if (next.status === "failed") {
        connectInFlightRef.current = false;
        setBusy(false);
        setError(next.message ?? `${connectLabel(provider)} authentication failed.`);
      }
    },
  });

  const update = (patch: Partial<AddAccountDraft>) => setDraft((current) => ({ ...current, ...patch }));

  useEffect(() => {
    connectInFlightRef.current = false;
    if (!open) {
      setDraft(emptyDraft("anthropic"));
      setModelsBusy(false);
      setBusy(false);
      setError(null);
      setConfirmingDiscard(false);
    } else {
      const nextProvider = initialProvider ?? "anthropic";
      setDraft(emptyDraft(nextProvider, initialLabel?.trim() || defaultAccountName(nextProvider)));
      setBaselineLabel(initialLabel?.trim() || defaultAccountName(nextProvider));
      setModelsBusy(false);
    }
  }, [open, initialLabel, initialProvider, providerLocked, setError, setBusy, setModelsBusy]);

  const closeModal = () => {
    connectInFlightRef.current = false;
    abandon();
    setBusy(false);
    setIsKeyboardOpen(false);
    document.documentElement.style.removeProperty("--visual-keyboard-height");
    onClose();
  };

  // This dialog can always be closed: closing abandons any login attempt in flight
  // (closeModal handles the cleanup), so no busy guard is needed. Typed-in but
  // unsaved credentials first ask whether to discard them.
  const draftDirty =
    [draft.email, draft.workspaceId, draft.authCookie, draft.grokCookie, draft.apiKey].some(
      (value) => value.trim() !== "",
    ) ||
    draft.selectedModels.length > 0 ||
    draft.label !== baselineLabel;
  const requestClose = () => {
    if (attemptIdRef.current || !draftDirty) {
      closeModal();
    } else {
      setConfirmingDiscard(true);
    }
  };

  const dismissError = () => {
    setError(null);
    if (status?.status === "failed") {
      setStatus(null);
    }
  };

  const handleEscape = useEscapeOrClosePolicy(Boolean(error), dismissError, requestClose);
  useModalA11y(dialogRef, open && !confirmingDiscard, handleEscape);

  if (!open) return null;

  const changeProvider = (nextProvider: Provider) => {
    connectInFlightRef.current = false;
    setDraft((current) => emptyDraft(
      nextProvider,
      isAutoAccountName(current.label, current.provider) ? defaultAccountName(nextProvider) : current.label,
    ));
    setModelsBusy(false);
    setStatus(null);
    setError(null);
  };

  const loadGoogleModels = async () => {
    const key = draft.apiKey.trim();
    if (!key) {
      setError("Enter a Google AI Studio API key first.");
      return;
    }

    await runModels(
      async () => {
        const probe = await bridgeApi.testGoogleAiStudioKey(key);
        const models = (probe.lastUsage?.windows ?? []).map((model) => ({
          name: model.id,
          label: model.label,
        }));
        if (!models.length) {
          update({ availableModels: [], selectedModels: [] });
          setError("Google returned no models that can be tracked with this key.");
          return;
        }
        const availableNames = new Set(models.map((model) => model.name));
        setDraft((current) => ({
          ...current,
          availableModels: models,
          selectedModels: current.selectedModels.filter((name) => availableNames.has(name)),
        }));
      },
      "Couldn't load models for this key",
      { onError: () => update({ availableModels: [], selectedModels: [] }) },
    );
  };

  /** Starts a browser or private-window sign-in and waits for the backend to report its result. */
  const startSignIn = async (name: string) => {
    const startLogin = () => bridgeApi.startLogin(name, provider, strategy.signInEmail(draft), reconnectAccountId);
    let start;
    try {
      start = await startLogin();
    } catch (cause) {
      // Another sign-in is still running (a window left open, or a stale attempt): cancel it once and retry.
      if (commandError(cause)?.code !== "login_in_progress" || attemptIdRef.current) {
        throw cause;
      }
      await recoverFromStaleLogin();
      start = await startLogin();
    }
    if (!(await adopt(start.attemptId, waitingStatus(start.attemptId, strategy.signInStartMessage)))) return;
    if (strategy.opensBrowser && start.authorizationUrl.trim()) {
      await openSafeUrl(start.authorizationUrl);
    }
  };

  const begin = async () => {
    if (connectInFlightRef.current) return;
    const problem = strategy.validate(draft);
    if (problem) {
      setError(problem);
      return;
    }

    connectInFlightRef.current = true;
    const succeeded = await run(
      async () => {
        const name = draft.label.trim() || defaultAccountName(provider);
        if (strategy.connectMode(draft) === "sign-in") {
          await startSignIn(name);
        } else {
          onAdded(await strategy.connectDirect!(draft, name, reconnectAccountId));
        }
      },
      "Couldn't connect the account",
      { keepBusyOnSuccess: true, isCurrent: () => !closeRequestedRef.current },
    );

    if (!succeeded || strategy.connectMode(draft) !== "sign-in") {
      connectInFlightRef.current = false;
    }
  };

  const retry = () => {
    if (connectInFlightRef.current) return;
    if (retryAttempt((attemptId) => waitingStatus(attemptId, "Reconnecting to the sign-in…"))) {
      connectInFlightRef.current = true;
      setError(null);
      setBusy(true);
      return;
    }
    void begin();
  };

  const fieldProps: FieldsProps = { draft, update, setError, busy, isMobileOs };
  const providerFields = (() => {
    switch (provider) {
      case "google_ai_studio":
        return <GoogleAiStudioFields {...fieldProps} modelsBusy={modelsBusy} onLoadModels={() => void loadGoogleModels()} />;
      case "grok":
        return <GrokFields {...fieldProps} />;
      case "opencode_go":
        return <OpenCodeFields {...fieldProps} />;
      default:
        return null;
    }
  })();

  const providerCopy = strategy.description({ isMobileOs, isAndroid });

  return (
    <ModalDialog
      dialogRef={dialogRef}
      labelledBy="add-account-title"
      className={`provider-connection-modal ${isKeyboardOpen ? "keyboard-open" : ""}`}
      backdropClassName={isKeyboardOpen ? "keyboard-open" : ""}
      onClose={requestClose}
    
      afterDialog={
        <>
        <ConfirmDialog
          open={confirmingDiscard}
          kicker="Unsaved changes"
          title="Discard what you entered?"
          body="The sign-in details you typed haven't been saved and will be lost."
          confirmLabel="Discard Changes"
          onConfirm={() => {
            setConfirmingDiscard(false);
            closeModal();
          }}
          onCancel={() => setConfirmingDiscard(false)}
        />
        </>
      }
    >
      <div className="modal-kicker">Provider connection</div>
      <h2 id="add-account-title">{providerLocked ? `Reconnect ${connectLabel(provider)}` : "Add AI Account"}</h2>
      <p>{providerLocked ? providerCopy : "Choose a provider, name the account, and enter its secure connection details."}</p>

      <label className="field-label" htmlFor="account-provider">Provider</label>
      <CustomDropdown<Provider>
        id="account-provider"
        aria-label="Provider"
        value={provider}
        options={providerDropdownOptions}
        onChange={changeProvider}
        disabled={busy || modelsBusy || providerLocked}
      />

      <label className="field-label field-spaced" htmlFor="account-label">Account name</label>
      <input
        id="account-label"
        className="text-input"
        value={draft.label}
        onChange={(event) => update({ label: event.target.value })}
        placeholder={defaultAccountName(provider)}
        disabled={busy || modelsBusy}
      />

      {strategy.wantsEmailHint ? (
        <>
          <label className="field-label field-spaced" htmlFor="account-email">Account email (optional)</label>
          <input
            id="account-email"
            className="text-input"
            type="email"
            value={draft.email}
            onChange={(event) => update({ email: event.target.value })}
            placeholder="you@example.com"
            autoComplete="email"
            spellCheck={false}
            disabled={busy || modelsBusy}
          />
          <div className="credential-note">Enter an email to sign in with a specific account instead of reusing your active browser session.</div>
        </>
      ) : null}

      {providerFields}

      {/* The providers offer no narrower sign-in, so say what this one is used for (L-73). */}
      {strategy.connectMode(draft) === "api-key" ? null : (
        <div className="credential-note sign-in-scope-note">
          This sign-in can allow more than the app needs. The app uses it only to read your plan and usage, and to use a limit reset when you confirm one.
        </div>
      )}

      {status?.status === "waiting" ? (
        <div className="waiting-panel">
          <span className="spinner" />
          {strategy.waitingText(status.message)}
        </div>
      ) : null}
      <div className="modal-actions is-split">
        <button type="button" className="button ghost button-tertiary" onClick={requestClose}>Cancel</button>
        {status?.status === "failed" && error ? (
          <button type="button" className="button primary" onClick={retry} disabled={busy || modelsBusy}>
            Retry
          </button>
        ) : (
          <button type="button"
            className="button primary"
            onClick={begin}
            disabled={busy || modelsBusy || !strategy.isReady(draft)}
          >
            {strategy.actionLabel(draft, busy)}
          </button>
        )}
      </div>
      {error ? <DialogError message={error} onDismiss={dismissError} /> : null}
    </ModalDialog>
  );
}
