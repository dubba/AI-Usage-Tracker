import type { Account, ActivityTracker } from "../../types";
import { ActivityCard, UsedTotal } from "./ActivityCard";
import type { ActivityPeriod } from "./activity-period";
import { antigravityFamilyLabel } from "./antigravity-models";
import { DailyBars } from "./DailyBars";

/** One weekly limit of one account: who it is, how much is used, and the daily bars (with the resets marked). */
export function WeeklyTracker({
  tracker,
  account,
  dayStarts,
  period,
  onReconnect,
}: {
  tracker: ActivityTracker;
  account: Account;
  /** The local midnights the tracker's days were counted between. */
  dayStarts: readonly Date[];
  period: ActivityPeriod;
  onReconnect?: (account: Account) => void;
}) {
  const limitName = account.provider === "antigravity" ? antigravityFamilyLabel(tracker.windowLabel) : null;
  return (
    <ActivityCard account={account} limitName={limitName} total={<UsedTotal tracker={tracker} />} onReconnect={onReconnect}>
      <DailyBars
        name={limitName ? `${account.label} ${limitName}` : account.label}
        {...tracker}
        dayStarts={dayStarts}
        period={period}
      />
    </ActivityCard>
  );
}
