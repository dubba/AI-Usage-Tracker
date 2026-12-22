import { Suspense, useState } from "react";
import type { useUnprotectedSignIns } from "./useUnprotectedSignIns";
import type { AppUpdateState } from "../features/settings/settings-context";
import { busyKey, type BusyKeys } from "../shared/lib/busy";
import type { Account, AccountBucket } from "../types";
import {
  AccountAlertModal,
  AddAccountModal,
  BucketModal,
  GoogleAiStudioUsageModal,
  PairingModal,
  RemoveAccountModal,
  UnprotectedSignInsModal,
  UpdateNotesModal,
} from "./lazy-screens";
import type { ModalAction, ModalState } from "./modal-state";

/** Whether `value` is or ever was true. */
function useOnceTrue(value: boolean): boolean {
  const [was, setWas] = useState(value);
  if (value && !was) setWas(true);
  return was || value;
}

/**
 * Every dialog the app can show over the dashboard. Which one is open comes from `modal`
 * (see `modal-state.ts`); pairing and the update notes have state of their own because other
 * parts of the app open them. Each dialog's "done" callback is made by `App`.
 *
 * A dialog that keeps nothing between openings is only mounted while it is open, so a closed one
 * costs nothing on each render. Add account and Sync devices stay mounted from the first time they
 * are opened: closing them also ends a sign-in or pairing session they are running.
 *
 * Their code is loaded separately (`lazy-screens.ts`), so each has a `Suspense` of its own: one that
 * is still loading never hides another.
 */
export function AppModals({
  modal,
  dispatchModal,
  accounts,
  busy,
  openLink,
  onAccountAdded,
  onBucketSaved,
  onBucketDeleted,
  googleUsageAccount,
  onGoogleUsageClose,
  onGoogleUsageConnected,
  onAlertSaved,
  onRemoveAccount,
  unprotectedSignIns,
  pairing,
  update,
  onCloseUpdateNotes,
}: {
  modal: ModalState;
  dispatchModal: (action: ModalAction) => void;
  accounts: Account[];
  busy: BusyKeys;
  openLink: (url: string) => void;
  onAccountAdded: (account: Account) => Promise<void>;
  onBucketSaved: (bucket: AccountBucket) => Promise<void>;
  onBucketDeleted: (bucketId: string) => Promise<void>;
  googleUsageAccount: Account | null;
  onGoogleUsageClose: () => void;
  onGoogleUsageConnected: () => Promise<void>;
  onAlertSaved: () => Promise<void>;
  /** Removes `account`, calling `onStarted` once the removal is accepted. */
  onRemoveAccount: (account: Account, onStarted: () => void) => void;
  unprotectedSignIns: ReturnType<typeof useUnprotectedSignIns>;
  pairing: { open: boolean; onClose: () => void; onCompleted: () => void };
  update: AppUpdateState;
  onCloseUpdateNotes: () => void;
}) {
  const addModal = modal?.kind === "add" ? modal : null;
  const bucketModal = modal?.kind === "bucket" ? modal : null;
  const alertAccount = modal?.kind === "alert" ? modal.account : null;
  const accountToRemove = modal?.kind === "remove" ? modal.account : null;
  const close = (kind: NonNullable<ModalState>["kind"]) => () => dispatchModal({ type: "close", kind });

  const addOpened = useOnceTrue(addModal != null);
  const pairingOpened = useOnceTrue(pairing.open);

  return (
    <>
      {addOpened ? <Suspense fallback={null}><AddAccountModal
        open={addModal != null}
        initialLabel={addModal?.label ?? ""}
        initialProvider={addModal?.provider}
        reconnectAccountId={addModal?.reconnectAccountId}
        onClose={close("add")}
        onAdded={onAccountAdded}
      /></Suspense> : null}
      {bucketModal ? <Suspense fallback={null}><BucketModal
        open
        bucket={bucketModal.bucket ?? null}
        initialProvider={bucketModal.provider ?? null}
        accounts={accounts}
        initialConfirmDelete={bucketModal.confirmDelete ?? false}
        onClose={close("bucket")}
        onSaved={onBucketSaved}
        onDeleted={onBucketDeleted}
      /></Suspense> : null}
      {googleUsageAccount ? <Suspense fallback={null}><GoogleAiStudioUsageModal
        account={googleUsageAccount}
        onClose={onGoogleUsageClose}
        onConnected={onGoogleUsageConnected}
      /></Suspense> : null}
      {alertAccount ? <Suspense fallback={null}><AccountAlertModal account={alertAccount} onClose={close("alert")} onSaved={onAlertSaved} /></Suspense> : null}
      {accountToRemove ? <Suspense fallback={null}><RemoveAccountModal
        account={accountToRemove}
        busy={Boolean(accountToRemove && busy.has(busyKey("remove", accountToRemove.id)))}
        onClose={close("remove")}
        onConfirm={() => {
          onRemoveAccount(accountToRemove, close("remove"));
        }}
      /></Suspense> : null}
      {unprotectedSignIns.accounts?.length ? <Suspense fallback={null}><UnprotectedSignInsModal
        accounts={unprotectedSignIns.accounts}
        busy={unprotectedSignIns.busy}
        retryFailed={unprotectedSignIns.retryFailed}
        onRetry={() => void unprotectedSignIns.retry()}
        onRemove={() => void unprotectedSignIns.remove()}
        onClose={unprotectedSignIns.dismiss}
      /></Suspense> : null}
      {pairingOpened ? <Suspense fallback={null}><PairingModal
        open={pairing.open}
        onClose={pairing.onClose}
        onCompleted={pairing.onCompleted}
      /></Suspense> : null}
      {update.updateNotesOpen ? <Suspense fallback={null}><UpdateNotesModal
        open
        version={update.appUpdate?.availableVersion ?? update.pendingUpdateVersion ?? null}
        currentVersion={update.appUpdate?.currentVersion ?? null}
        releaseDate={update.appUpdate?.date}
        releaseNotes={update.appUpdate?.body}
        onClose={onCloseUpdateNotes}
        onInstallUpdate={() => void update.installUpdate()}
        onOpenLink={openLink}
        updateBusy={update.updateBusy}
        updatePercent={update.updateProgress?.percent ?? null}
        updateError={update.updateError}
      /></Suspense> : null}
    </>
  );
}
