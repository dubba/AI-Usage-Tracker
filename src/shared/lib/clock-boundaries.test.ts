import { describe, expect, it } from "vitest";
import {
  atTime,
  nextCountdownChange,
  nextElapsedChange,
  nextLocalMidnight,
  soonest,
} from "./clock-boundaries";
import { formatElapsed, resetCountdown } from "./format";

const SECOND = 1000;
const MINUTE = 60 * SECOND;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;
const RESET = new Date("2026-12-20T14:29:37.250Z").getTime();

/**
 * The label must read the same from `start` up to just before its next change, and differ at the
 * change itself (so the clock neither misses a change nor wakes for nothing).
 */
function expectExactBoundaries(label: (now: number) => unknown, next: (now: number) => number, starts: number[]) {
  for (const start of starts) {
    const change = next(start);
    expect(change).toBeGreaterThan(start);
    if (!Number.isFinite(change)) continue;
    expect(label(change - 1)).toBe(label(start));
    expect(label(change)).not.toBe(label(start));
  }
}

function spread(from: number, to: number, step: number): number[] {
  const times = [];
  for (let at = from; at < to; at += step) times.push(at);
  return times;
}

describe("nextCountdownChange", () => {
  const countdown = (windowSeconds?: number) => (now: number) =>
    resetCountdown(new Date(RESET).toISOString(), now, windowSeconds);

  it("matches the countdown in days, hours, minutes and the last minute", () => {
    const starts = [
      ...spread(RESET - 9 * DAY, RESET - DAY, 7 * HOUR + 13 * SECOND),
      ...spread(RESET - DAY, RESET - MINUTE, 17 * MINUTE + 3 * SECOND),
      ...spread(RESET - MINUTE, RESET, 1700),
    ];
    expectExactBoundaries(countdown(), (now) => nextCountdownChange(RESET, now), starts);
  });

  it("wakes hourly for a reading in days and once a minute below that", () => {
    expect(nextCountdownChange(RESET, RESET - 3 * DAY - 30 * MINUTE) - (RESET - 3 * DAY - 30 * MINUTE)).toBe(30 * MINUTE + 1);
    expect(nextCountdownChange(RESET, RESET - 2 * HOUR - 10 * SECOND) - (RESET - 2 * HOUR - 10 * SECOND)).toBe(10 * SECOND + 1);
  });

  it("follows the window-length cap", () => {
    const fiveHours = 5 * 3600;
    const starts = spread(RESET - 7 * HOUR, RESET - 4 * HOUR, 11 * MINUTE + 7 * SECOND);
    const next = (now: number) => nextCountdownChange(RESET, now, fiveHours);
    for (const start of starts) {
      const change = next(start);
      expect(countdown(fiveHours)(change - 1)).toBe(countdown(fiveHours)(start));
    }
  });

  it("never changes again once the reset has passed", () => {
    expect(nextCountdownChange(RESET, RESET)).toBe(Infinity);
    expect(nextCountdownChange(Number.NaN, RESET)).toBe(Infinity);
  });
});

describe("nextElapsedChange", () => {
  const since = RESET;
  it("matches formatElapsed through minutes, hours and days", () => {
    const starts = [
      ...spread(since - 5 * MINUTE, since + HOUR, 3 * MINUTE + 7 * SECOND),
      ...spread(since + HOUR, since + DAY, 2 * HOUR + 11 * MINUTE),
      ...spread(since + DAY, since + 9 * DAY, 13 * HOUR),
    ];
    expectExactBoundaries((now) => formatElapsed(now - since), (now) => nextElapsedChange(since, now), starts);
  });
});

describe("atTime, soonest and nextLocalMidnight", () => {
  it("keeps future times only and picks the earliest", () => {
    expect(atTime(RESET, RESET - 1)).toBe(RESET);
    expect(atTime(RESET, RESET)).toBe(Infinity);
    expect(soonest([5, 3, Infinity])).toBe(3);
    expect(soonest([])).toBe(Infinity);
  });

  it("finds the next local midnight", () => {
    const noon = new Date(2026, 11, 18, 12, 0, 0).getTime();
    expect(nextLocalMidnight(noon)).toBe(new Date(2026, 11, 19, 0, 0, 0).getTime());
    expect(nextLocalMidnight(new Date(2026, 11, 19, 0, 0, 0).getTime())).toBe(new Date(2026, 11, 20).getTime());
  });
});
