/**
 * When a time-based label can next change. The shared clock (`useClock`) wakes a component only at
 * these moments instead of every second, so a card whose countdown reads "2h 8m" is looked at
 * once a minute, and a 7-day one ("6d 23h") once an hour. Each function returns a time in
 * milliseconds after `now`, or `Infinity` when the label never changes again.
 */

const SECOND = 1000;
const MINUTE = 60 * SECOND;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;

/** Milliseconds since the epoch for an ISO time, or NaN. */
export function timeOf(value: string | null | undefined): number {
  return value ? new Date(value).getTime() : Number.NaN;
}

/** `at` if it is still ahead of `now` (an expiry, a threshold), otherwise never. */
export function atTime(at: number, now: number): number {
  return Number.isFinite(at) && at > now ? at : Infinity;
}

/** The earliest of several change times; `Infinity` for none. */
export function soonest(times: Iterable<number>): number {
  let first = Infinity;
  for (const time of times) if (time < first) first = time;
  return first;
}

/**
 * The next change of `formatRemainingDuration(resetAt - now)`, as `resetCountdown` shows it:
 * hourly while it reads in days, every minute while it reads in hours or minutes, and at the 45,
 * 30, 15 and 0 second marks in the last minute. `windowSeconds` is the same cap `resetCountdown`
 * applies.
 */
export function nextCountdownChange(resetAt: number, now: number, windowSeconds?: number | null): number {
  const remaining = resetAt - now;
  if (!Number.isFinite(remaining) || remaining <= 0) return Infinity;
  if (windowSeconds && remaining >= windowSeconds * SECOND) return resetAt - windowSeconds * SECOND + 1;
  if (remaining >= DAY) return resetAt - Math.floor(remaining / HOUR) * HOUR + 1;
  if (remaining >= MINUTE) return resetAt - Math.floor(remaining / MINUTE) * MINUTE + 1;
  for (const mark of [45 * SECOND, 30 * SECOND, 15 * SECOND]) {
    if (remaining >= mark) return resetAt - mark + 1;
  }
  return resetAt;
}

/** The next change of `formatElapsed(now - since)`: each minute, then each hour, then each day. */
export function nextElapsedChange(since: number, now: number): number {
  if (!Number.isFinite(since)) return Infinity;
  const elapsed = Math.max(0, now - since);
  const step = elapsed < HOUR ? MINUTE : elapsed < DAY ? HOUR : DAY;
  return since + (Math.floor(elapsed / step) + 1) * step;
}

/** The next local midnight, when "Today" labels move on. */
export function nextLocalMidnight(now: number): number {
  const midnight = new Date(now);
  midnight.setHours(24, 0, 0, 0);
  return midnight.getTime();
}
