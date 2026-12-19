import { useClock } from "../../shared/hooks/useClock";
import { atTime, timeOf } from "../../shared/lib/clock-boundaries";
import { isWindowExpired } from "../../shared/lib/usage-logic";
import type { ActivityTracker } from "../../types";

/**
 * How much of a tracker's limit is used now. Once the limit's reset time has passed (`expired`),
 * the last reading belongs to the previous week or month, so `used` is unknown until the next
 * refresh. The Usage page's weekly cards and Antigravity's model groups both read this.
 */
export function useTrackerUsage(tracker: ActivityTracker): { expired: boolean; used: number | null } {
  const expired = useClock(
    (now) => isWindowExpired(tracker.resetsAt, now),
    (now) => atTime(timeOf(tracker.resetsAt), now),
  );
  return { expired, used: expired ? null : tracker.currentUsedPercent };
}
