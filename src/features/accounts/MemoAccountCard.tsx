import { memo, useMemo } from "react";
import { busyKey, REFRESH_ALL_KEY, type BusyKeys } from "../../shared/lib/busy";
import type { Account } from "../../types";
import { AccountDashboardCard } from "./AccountDashboardCard";

/**
 * What a card can ask the page to do, each told which account. The page passes one object that
 * never changes, so a card's props change only when its own account or flags do.
 */
export type AccountCardActions = {
  onRefresh: (account: Account) => void;
  onReconnect: (account: Account) => void;
  onConnectGoogleUsage: (account: Account) => void;
  onRename: (account: Account, label: string) => Promise<void>;
  onRemove: (account: Account) => void;
  onNotifications: (account: Account) => void;
  onUseLimitReset: (account: Account, grantId: string) => void;
  onMove: (account: Account, delta: -1 | 1) => void;
};

const CARD_OPERATIONS = ["refresh", "rename", "remove", "reset"];

/**
 * The busy keys a card reads, as one string ("" when idle), so a refresh of one account does not
 * re-render every other card.
 */
export function cardBusyKeys(busy: BusyKeys, accountId: string): string {
  const keys = CARD_OPERATIONS.map((operation) => busyKey(operation, accountId)).filter((key) => busy.has(key));
  if (busy.has(REFRESH_ALL_KEY)) keys.push(REFRESH_ALL_KEY);
  return keys.join("\n");
}

/**
 * An account card that renders only when something it shows changed: its account object (kept
 * when the data is unchanged, see `shareStructure`), its busy keys or its flags.
 */
export const MemoAccountCard = memo(function MemoAccountCard({
  pageId,
  account,
  compact,
  busyKeys,
  actions,
  canUseLimitReset,
  canMoveUp,
  canMoveDown,
  canMove,
  signInUnprotected,
  highlighted,
}: {
  pageId: string;
  account: Account;
  compact: boolean;
  busyKeys: string;
  actions: AccountCardActions;
  canUseLimitReset: boolean;
  canMoveUp: boolean;
  canMoveDown: boolean;
  canMove: boolean;
  signInUnprotected: boolean;
  highlighted: boolean;
}) {
  const busy = useMemo<BusyKeys>(() => new Set(busyKeys ? busyKeys.split("\n") : []), [busyKeys]);
  return (
    <AccountDashboardCard
      pageId={pageId}
      account={account}
      compact={compact}
      busy={busy}
      onRefresh={() => actions.onRefresh(account)}
      onReconnect={() => actions.onReconnect(account)}
      onConnectGoogleUsage={() => actions.onConnectGoogleUsage(account)}
      onRename={(label) => actions.onRename(account, label)}
      onRemove={() => actions.onRemove(account)}
      onNotifications={() => actions.onNotifications(account)}
      onUseLimitReset={canUseLimitReset ? (grantId) => actions.onUseLimitReset(account, grantId) : undefined}
      canMoveUp={canMoveUp}
      canMoveDown={canMoveDown}
      onMove={canMove ? (delta) => actions.onMove(account, delta) : undefined}
      signInUnprotected={signInUnprotected}
      highlighted={highlighted}
    />
  );
});
