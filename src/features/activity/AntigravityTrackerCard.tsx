import type { Account, ActivityTracker } from "../../types";
import { ActivityCard, UsedTotal } from "./ActivityCard";
import type { ActivityPeriod } from "./activity-period";
import { antigravityFamilyLabel, sortAntigravityTrackers } from "./antigravity-models";
import { DailyBars } from "./DailyBars";

/**
 * One consolidated card for an Antigravity account: the shared header followed by each model group's
 * percentage used and daily usage chart (with its resets marked).
 */
export function AntigravityTrackerCard({
  account,
  trackers,
  dayStarts,
  period,
  onReconnect,
}: {
  account: Account;
  trackers: readonly ActivityTracker[];
  /** The local midnights the trackers' days were counted between. */
  dayStarts: readonly Date[];
  period: ActivityPeriod;
  onReconnect?: (account: Account) => void;
}) {
  return (
    <ActivityCard account={account} consolidated onReconnect={onReconnect}>
      <div className="activity-model-sections">
        {sortAntigravityTrackers(trackers).map((tracker) => {
          const modelName = antigravityFamilyLabel(tracker.windowLabel);
          return (
            <section key={tracker.windowId} className="activity-model-section" aria-label={modelName}>
              <div className="activity-model-head">
                <div className="activity-model-identity">
                  <h3 className="activity-model-name">{modelName}</h3>
                </div>
                <UsedTotal tracker={tracker} className="activity-model-total " />
              </div>
              <DailyBars name={`${account.label} ${modelName}`} {...tracker} dayStarts={dayStarts} period={period} />
            </section>
          );
        })}
      </div>
    </ActivityCard>
  );
}
