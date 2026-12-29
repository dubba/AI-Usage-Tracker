import { useId, type ReactNode } from "react";
import { usageTone } from "../../shared/lib/usage-logic";
import { ProviderIcon } from "../../shared/ui/ProviderIcon";
import type { Account, ActivityTracker } from "../../types";
import { accountEmail } from "./account-title";
import { formatDayPercent } from "./activity-format";
import { useTrackerUsage } from "./tracker-usage";

/**
 * The frame every Usage page card shares: grip, provider header (icon, name, plan pill, email) and the
 * sign-in notice. `consolidated` is the Antigravity card, which has one section per model group.
 */
export function ActivityCard({
  account,
  consolidated = false,
  limitName,
  total,
  onReconnect,
  children,
}: {
  account: Account;
  consolidated?: boolean;
  limitName?: string | null;
  total?: ReactNode;
  onReconnect?: (account: Account) => void;
  children: ReactNode;
}) {
  const titleId = useId();
  const email = accountEmail(account);
  const needsSignIn = account.health === "signed_out";
  const hasError = needsSignIn
    || Boolean(account.lastError)
    || !account.lastUsage
    || account.lastUsage.freshness !== "live";
  const part = consolidated ? "activity-consolidated" : "activity-card";

  return (
    <article
      className={`activity-card${consolidated ? " activity-card-consolidated" : ""}${needsSignIn ? " is-dimmed" : ""}${hasError ? " needs-attention" : ""}`}
      aria-labelledby={titleId}
      data-account-id={account.id}
      data-reorder-provider={account.provider}
      data-reorder-enabled="true"
      draggable={false}
    >
      <span className="reorder-grip" data-tooltip="Drag to reorder" aria-hidden="true" />
      <header className={`${part}-head`}>
        <span className={`activity-card-icon provider-${account.provider}`}>
          <ProviderIcon provider={account.provider} />
        </span>
        <div className={`${part}-identity`}>
          <div className="activity-consolidated-title-row">
            <h2 className="activity-card-title" id={titleId}>
              {account.label}
            </h2>
            {account.planDisplay ? <span className="activity-plan-pill">{account.planDisplay}</span> : null}
          </div>
          {email ? <p className="activity-consolidated-email">{email}</p> : null}
          {limitName ? <span className="activity-card-limit">{limitName}</span> : null}
        </div>
        {total}
      </header>
      {needsSignIn ? (
        <div className="activity-card-notice">
          <span>{account.lastError ?? "Sign in again to keep tracking this account."}</span>
          {onReconnect ? (
            <button type="button" className="button primary compact-button" onClick={() => onReconnect(account)}>
              {account.provider === "google_ai_studio" ? "Reconnect Cloud Usage" : "Sign in again"}
            </button>
          ) : null}
        </div>
      ) : null}
      {children}
    </article>
  );
}

/**
 * How much of one limit is used (unknown once it has reset). Toned by what is left, like the account
 * cards. The number itself is always what was used: this page is about consumption, and the daily
 * bars below count usage too.
 */
export function UsedTotal({ tracker, className = "" }: { tracker: ActivityTracker; className?: string }) {
  const { expired, used } = useTrackerUsage(tracker);
  const tone = usageTone(used == null ? null : 100 - used);
  const monthly = tracker.windowKind === "monthly";
  return (
    <div className={`activity-card-total ${className}tone-${tone}`}>
      <strong
        aria-label={
          expired
            ? "Usage unknown since reset"
            : used == null
              ? "Usage unknown"
              : `${formatDayPercent(used)} of the ${monthly ? "monthly" : "weekly"} limit used`
        }
      >
        {formatDayPercent(used)}
      </strong>
      <span className="activity-card-total-period" aria-hidden="true">
        {expired
          ? (monthly ? "month ended" : "week ended")
          : `${used == null ? "" : "used "}${monthly ? "this month" : "this week"}`}
      </span>
    </div>
  );
}
