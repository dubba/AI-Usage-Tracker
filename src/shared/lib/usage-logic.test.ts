import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  accountWindowRemaining,
  canonicalWindow,
  groupAlert,
  groupAverage,
  grokBotAverage,
  cardWindows,
  isWindowExpired,
  lowLimitEntries,
  lowLimitSummary,
  nextResetSummary,
  nextResetSummaryChange,
  nextWindowExpiry,
  windowLimitName,
  orderedWindows,
  usageTone,
  windowLength,
} from "./usage-logic";
import type { Account, UsageSnapshot, UsageWindow } from "../../types";
import { makeAccount } from "../../test-utils/accounts";

const NOW = new Date("2026-09-29T12:00:00.000Z").getTime();
const MINUTE = 60_000;
const HOUR = 60 * MINUTE;

const KINDS = ["five_hour", "weekly", "monthly"] as const;

/** A window whose kind is the one its id names, unless the test says otherwise. */
function win(overrides: Partial<UsageWindow> = {}): UsageWindow {
  const id = overrides.id ?? "five_hour";
  return {
    id: "five_hour",
    label: "5 hour limit",
    usedPercent: 20,
    remainingPercent: 80,
    resetsAt: null,
    windowSeconds: null,
    kind: KINDS.find((kind) => kind === id) ?? null,
    ...overrides,
  };
}

function usage(overrides: Partial<UsageSnapshot> = {}): UsageSnapshot {
  return {
    plan: null,
    email: null,
    windows: [win()],
    creditsUsd: null,
    unlimitedCredits: false,
    fetchedAt: new Date(NOW).toISOString(),
    freshness: "live",
    source: "test",
    limitResets: [],
    ...overrides,
  };
}

function account(overrides: Partial<Account> = {}): Account {
  const at = new Date(NOW).toISOString();
  return makeAccount({ id: "a1", createdAt: at, updatedAt: at, lastUsage: usage(), health: "live", ...overrides });
}

beforeEach(() => {
  vi.useFakeTimers();
  vi.setSystemTime(NOW);
});

afterEach(() => {
  vi.useRealTimers();
});

describe("windowLimitName", () => {
  it("names a window by its kind", () => {
    expect(windowLimitName(win({ id: "five_hour" }))).toBe("5-hour");
    expect(windowLimitName(win({ id: "weekly" }))).toBe("7-day");
    expect(windowLimitName(win({ id: "monthly" }))).toBe("30-day");
  });

  it("falls back to its length in seconds, and to nothing", () => {
    expect(windowLimitName(win({ id: "x", windowSeconds: 3 * 86400 }))).toBe("3-day");
    expect(windowLimitName(win({ id: "x", windowSeconds: 2 * 3600 }))).toBe("2-hour");
    expect(windowLimitName(win({ id: "x" }))).toBeNull();
  });
});

describe("nextResetSummary", () => {
  it("reports no upcoming reset when nothing is scheduled", () => {
    expect(nextResetSummary([account()], NOW)).toEqual({ account: null, limit: null, value: "—", resetsAt: null, provider: null, window: null });
    expect(nextResetSummary([], NOW)).toEqual({ account: null, limit: null, value: "—", resetsAt: null, provider: null, window: null });
  });

  it("picks the earliest future reset across accounts and windows", () => {
    const soon = new Date(NOW + 2 * HOUR).toISOString();
    const later = new Date(NOW + 5 * HOUR).toISOString();
    const accounts = [
      account({ id: "a", label: "Later", lastUsage: usage({ windows: [win({ resetsAt: later })] }) }),
      account({
        id: "b",
        label: "Sooner",
        lastUsage: usage({ windows: [win({ resetsAt: later }), win({ id: "weekly", resetsAt: soon })] }),
      }),
    ];
    expect(nextResetSummary(accounts, NOW)).toMatchObject({ account: "Sooner", limit: "7-day", value: "2h 0m", resetsAt: soon });
  });

  it("ignores resets in the past and invalid dates", () => {
    const accounts = [
      account({
        lastUsage: usage({
          windows: [
            win({ resetsAt: new Date(NOW - HOUR).toISOString() }),
            win({ resetsAt: "garbage" }),
          ],
        }),
      }),
    ];
    expect(nextResetSummary(accounts, NOW).account).toBeNull();
  });
});

describe("nextResetSummaryChange / nextWindowExpiry", () => {
  const soon = NOW + 2 * HOUR + 20_000;
  const later = NOW + 5 * HOUR;
  const accounts = () => [
    account({ id: "a", label: "Later", lastUsage: usage({ windows: [win({ resetsAt: new Date(later).toISOString() })] }) }),
    account({ id: "b", label: "Sooner", lastUsage: usage({ windows: [win({ id: "weekly", resetsAt: new Date(soon).toISOString() })] }) }),
  ];

  it("wakes when the summary's countdown moves on and when its window resets", () => {
    const list = accounts();
    for (let at = NOW; at < later; at += 17 * 60_000 + 3_000) {
      const change = nextResetSummaryChange(list, at);
      expect(nextResetSummary(list, change - 1)).toEqual(nextResetSummary(list, at));
      expect(nextResetSummary(list, change)).not.toEqual(nextResetSummary(list, at));
    }
    expect(nextResetSummaryChange(list, later)).toBe(Infinity);
  });

  it("gives the next reset of any window", () => {
    expect(nextWindowExpiry(accounts(), NOW)).toBe(soon);
    expect(nextWindowExpiry(accounts(), soon)).toBe(later);
    expect(nextWindowExpiry(accounts(), later)).toBe(Infinity);
  });
});

describe("usageTone", () => {
  it("maps remaining percent to a tone at the boundaries", () => {
    expect(usageTone(null)).toBe("neutral");
    expect(usageTone(0)).toBe("critical");
    expect(usageTone(15)).toBe("critical");
    expect(usageTone(15.1)).toBe("warning");
    expect(usageTone(30)).toBe("warning");
    expect(usageTone(30.1)).toBe("healthy");
    expect(usageTone(100)).toBe("healthy");
  });
});

describe("lowLimitSummary", () => {
  it("reports zero when all active windows are above 30%", () => {
    const accounts = [account({ lastUsage: usage({ windows: [win({ remainingPercent: 31 })] }) })];
    expect(lowLimitSummary(accounts, NOW)).toEqual({ count: 0, level: null });
  });

  it("flags warning at <= 30% and critical at <= 15%, counting each account once", () => {
    const warning = account({
      id: "w",
      lastUsage: usage({ windows: [win({ remainingPercent: 25 }), win({ id: "weekly", remainingPercent: 20 })] }),
    });
    expect(lowLimitSummary([warning], NOW)).toEqual({ count: 1, level: "warning" });

    const critical = account({
      id: "c",
      lastUsage: usage({ windows: [win({ remainingPercent: 10 }), win({ id: "weekly", remainingPercent: 25 })] }),
    });
    expect(lowLimitSummary([warning, critical], NOW)).toEqual({ count: 2, level: "critical" });
  });

  it("ignores expired low windows", () => {
    const expired = account({
      lastUsage: usage({
        windows: [win({ remainingPercent: 5, resetsAt: new Date(NOW - MINUTE).toISOString() })],
      }),
    });
    expect(lowLimitSummary([expired], NOW)).toEqual({ count: 0, level: null });
  });
});

describe("lowLimitEntries", () => {
  it("picks each affected account's lowest active low window and orders lowest remaining first", () => {
    const healthy = account({
      id: "h",
      label: "Healthy",
      lastUsage: usage({ windows: [win({ remainingPercent: 50 })] }),
    });
    const warning = account({
      id: "w",
      label: "Codex",
      provider: "openai",
      lastUsage: usage({
        windows: [
          win({ id: "five_hour", remainingPercent: 25 }),
          win({ id: "weekly", remainingPercent: 20 }),
        ],
      }),
    });
    const critical = account({
      id: "c",
      label: "Claude",
      provider: "anthropic",
      lastUsage: usage({
        windows: [
          win({ id: "five_hour", remainingPercent: 10 }),
          win({ id: "weekly", remainingPercent: 25 }),
        ],
      }),
    });

    expect(lowLimitEntries([healthy, warning, critical], NOW)).toEqual([
      {
        accountId: "c",
        account: "Claude",
        provider: "anthropic",
        window: critical.lastUsage!.windows[0],
        limit: "5-hour",
        level: "critical",
        remainingPercent: 10,
      },
      {
        accountId: "w",
        account: "Codex",
        provider: "openai",
        window: warning.lastUsage!.windows[1],
        limit: "7-day",
        level: "warning",
        remainingPercent: 20,
      },
    ]);
  });

  it("ignores expired low windows", () => {
    const expired = account({
      lastUsage: usage({
        windows: [win({ remainingPercent: 5, resetsAt: new Date(NOW - MINUTE).toISOString() })],
      }),
    });
    expect(lowLimitEntries([expired], NOW)).toEqual([]);
  });
});

describe("window classification", () => {
  // The backend works the kind out from the provider's wording (`WindowKind::classify`, tested in
  // `model.rs`); the frontend only reads it.
  it("reads the kind, whatever the id and label say", () => {
    const fiveHour = win({ id: "x", label: "misc", kind: "five_hour" });
    expect(canonicalWindow(fiveHour, "five_hour")).toBe(true);
    expect(canonicalWindow(fiveHour, "weekly")).toBe(false);

    const weekly = win({ id: "x", label: "x", kind: "weekly" });
    expect(canonicalWindow(weekly, "weekly")).toBe(true);
    expect(canonicalWindow(weekly, "five_hour")).toBe(false);
  });

  it("does not guess a kind from the name when there is none", () => {
    const unknown = win({ id: "weekly", label: "Weekly", windowSeconds: 604_800, kind: null });
    expect(canonicalWindow(unknown, "weekly")).toBe(false);
    expect(canonicalWindow(unknown, "five_hour")).toBe(false);
  });
});

// Which windows each meter reads is the backend's (`headline.test.ts` and its shared fixture); these
// accounts carry the candidates it would send.
describe("accountWindowRemaining / groupAverage", () => {
  const hourlyAndWeekly = account({
    lastUsage: usage({
      windows: [
        win({ id: "five_hour", remainingPercent: 40 }),
        win({ id: "weekly", label: "Weekly", remainingPercent: 70 }),
      ],
    }),
    headline: { fiveHour: [0], long: [1], longWindow: "weekly" },
  });
  const weeklyOnly = account({
    id: "b",
    lastUsage: usage({ windows: [win({ id: "weekly", label: "Weekly", remainingPercent: 50 })] }),
    headline: { fiveHour: [], long: [0], longWindow: "weekly" },
  });
  const monthlyOnly = account({
    id: "c",
    lastUsage: usage({ windows: [win({ id: "monthly", label: "Monthly", remainingPercent: 90 })] }),
    headline: { fiveHour: [], long: [0], longWindow: "monthly" },
  });

  it("returns the matching window's remaining percent", () => {
    expect(accountWindowRemaining(hourlyAndWeekly, "five_hour")).toBe(40);
    expect(accountWindowRemaining(hourlyAndWeekly, "weekly")).toBe(70);
  });

  it("returns null for the hourly view when the account has no hourly window", () => {
    expect(accountWindowRemaining(weeklyOnly, "five_hour")).toBeNull();
  });

  it("falls back to the monthly window for the weekly view", () => {
    expect(accountWindowRemaining(monthlyOnly, "weekly")).toBe(90);
  });

  it("returns null with no usage data", () => {
    expect(accountWindowRemaining(account({ lastUsage: null }), "weekly")).toBeNull();
    expect(accountWindowRemaining(account({ lastUsage: usage({ windows: [] }) }), "weekly")).toBeNull();
  });

  it("averages only accounts that report a value", () => {
    expect(groupAverage([hourlyAndWeekly, weeklyOnly, monthlyOnly], "weekly")).toBeCloseTo(70);
    expect(groupAverage([hourlyAndWeekly, weeklyOnly], "five_hour")).toBe(40);
    expect(groupAverage([weeklyOnly], "five_hour")).toBeNull();
  });

  it("identifies expired reset timestamps", () => {
    expect(isWindowExpired(null, NOW)).toBe(false);
    expect(isWindowExpired("not-a-date", NOW)).toBe(false);
    expect(isWindowExpired(new Date(NOW + MINUTE).toISOString(), NOW)).toBe(false);
    expect(isWindowExpired(new Date(NOW).toISOString(), NOW)).toBe(true);
    expect(isWindowExpired(new Date(NOW - MINUTE).toISOString(), NOW)).toBe(true);
  });

  it("excludes expired windows from accountWindowRemaining, groupAverage, and grokBotAverage", () => {
    const past = new Date(NOW - HOUR).toISOString();
    const future = new Date(NOW + HOUR).toISOString();
    const expiredAccount = account({
      id: "expired",
      provider: "grok",
      lastUsage: usage({
        windows: [
          win({ id: "five_hour", remainingPercent: 20, resetsAt: past }),
          win({ id: "weekly", label: "Weekly", remainingPercent: 55, resetsAt: past }),
          win({ id: "grok_bot", label: "Grok Bot", kind: "weekly", remainingPercent: 10, resetsAt: past }),
        ],
      }),
      headline: { fiveHour: [0], long: [1, 2], longWindow: "weekly" },
    });
    const liveGrok = account({
      id: "live-grok",
      provider: "grok",
      lastUsage: usage({
        windows: [
          win({ id: "weekly", label: "Weekly", remainingPercent: 90, resetsAt: future }),
          win({ id: "grok_bot", label: "Grok Bot", kind: "weekly", remainingPercent: 80, resetsAt: future }),
        ],
      }),
      headline: { fiveHour: [], long: [0, 1], longWindow: "weekly" },
    });

    expect(accountWindowRemaining(expiredAccount, "five_hour", NOW)).toBeNull();
    expect(accountWindowRemaining(expiredAccount, "weekly", NOW)).toBeNull();
    expect(groupAverage([expiredAccount, hourlyAndWeekly], "five_hour", NOW)).toBe(40);
    expect(groupAverage([expiredAccount, liveGrok], "weekly", NOW)).toBe(90);
    expect(grokBotAverage([expiredAccount, liveGrok], NOW)).toBe(80);
    expect(grokBotAverage([expiredAccount], NOW)).toBeNull();
  });
});

describe("windowLength", () => {
  it("derives the label from windowSeconds", () => {
    expect(windowLength(win({ windowSeconds: 18_000 }))).toBe("5h limit");
    expect(windowLength(win({ windowSeconds: 604_800 }))).toBe("7d limit");
  });

  it("falls back to monthly detection, else null", () => {
    expect(windowLength(win({ id: "monthly", label: "x", windowSeconds: null }))).toBe("30d limit");
    expect(windowLength(win({ id: "x", label: "x", windowSeconds: null }))).toBeNull();
  });
});

describe("cardWindows", () => {
  const grok = win({ id: "weekly", label: "SuperGrok weekly", windowSeconds: 604_800 });
  const bot = win({ id: "grok_bot", label: "Grok Bot weekly", windowSeconds: 604_800 });

  it("shows Grok Bot before the Grok window on a Grok card", () => {
    expect(cardWindows([grok, bot], "grok").map((w) => w.id)).toEqual(["grok_bot", "weekly"]);
  });

  it("leaves a Grok card without a bot window as it was", () => {
    expect(cardWindows([grok], "grok").map((w) => w.id)).toEqual(["weekly"]);
  });

  it("does not reorder other providers", () => {
    expect(cardWindows([grok, bot], "openai").map((w) => w.id)).toEqual(["weekly", "grok_bot"]);
  });
});

describe("orderedWindows", () => {
  it("orders five-hour, weekly, monthly, then everything else", () => {
    const other = win({ id: "other", label: "Other" });
    const monthly = win({ id: "monthly", label: "Monthly" });
    const weekly = win({ id: "weekly", label: "Weekly" });
    const hourly = win({ id: "five_hour" });
    expect(orderedWindows([other, monthly, weekly, hourly]).map((w) => w.id)).toEqual([
      "five_hour",
      "weekly",
      "monthly",
      "other",
    ]);
  });

  it("keeps model groups together in first-seen order", () => {
    const gemini5 = win({ id: "g5", label: "Gemini · 5h limit", kind: "five_hour" });
    const claudeWeekly = win({ id: "cw", label: "Claude · Weekly", windowSeconds: 604_800, kind: "weekly" });
    const geminiWeekly = win({ id: "gw", label: "Gemini · Weekly", windowSeconds: 604_800, kind: "weekly" });
    const claude5 = win({ id: "c5", label: "Claude · 5h limit", kind: "five_hour" });
    expect(orderedWindows([gemini5, claudeWeekly, geminiWeekly, claude5]).map((w) => w.id)).toEqual([
      "g5",
      "gw",
      "c5",
      "cw",
    ]);
  });

  it("does not mutate its input", () => {
    const input = [win({ id: "weekly", label: "Weekly" }), win({ id: "five_hour" })];
    orderedWindows(input);
    expect(input.map((w) => w.id)).toEqual(["weekly", "five_hour"]);
  });
});

describe("groupAlert", () => {
  const live = account({ id: "live", lastUsage: usage({ freshness: "live" }) });
  const stale = account({ id: "stale", lastUsage: usage({ freshness: "stale" }), health: "out_of_date" });
  const errored = account({ id: "err", lastError: "Couldn't refresh", lastUsage: usage({ freshness: "live" }), health: "refresh_failed" });
  const signedOut = account({ id: "out", authRequired: true, lastUsage: null, health: "signed_out" });
  const authFreshness = account({ id: "auth", lastUsage: usage({ freshness: "auth_required" }), health: "signed_out" });

  it("is null when every account is live", () => {
    expect(groupAlert([live])).toBeNull();
    expect(groupAlert([])).toBeNull();
  });

  it("counts accounts that must sign in again, and ranks that above stale data", () => {
    expect(groupAlert([live, signedOut, authFreshness, stale])).toEqual({ level: "sign-in", count: 2 });
  });

  it("counts stale and errored accounts as out of date", () => {
    expect(groupAlert([live, stale, errored])).toEqual({ level: "stale", count: 2 });
  });
});
