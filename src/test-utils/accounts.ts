import type { Account, UsageSnapshot, UsageWindow } from "../types";

/**
 * A complete account with nothing loaded yet (no usage, no error, signed in): pass only the fields
 * a test is about. Typed against the generated `Account`, so a new backend field shows up here.
 */
export function makeAccount(overrides: Partial<Account> = {}): Account {
  return {
    id: "a",
    label: "Work",
    provider: "openai",
    email: null,
    providerAccountId: null,
    chatgptAccountId: null,
    plan: null,
    createdAt: "2026-01-01T00:00:00Z",
    updatedAt: "2026-01-01T00:00:00Z",
    lastUsage: null,
    lastError: null,
    authRequired: false,
    health: "inactive",
    googleSetup: null,
    autoRefresh: true,
    headline: { fiveHour: [], long: [], longWindow: null },
    planDisplay: null,
    ...overrides,
  };
}

/** A live reading with nothing in it: pass only the fields a test is about. */
export function makeUsage(overrides: Partial<UsageSnapshot> = {}): UsageSnapshot {
  return {
    plan: null,
    email: null,
    windows: [],
    creditsUsd: null,
    unlimitedCredits: false,
    fetchedAt: "2026-01-01T00:00:00Z",
    freshness: "live",
    source: "test",
    limitResets: [],
    ...overrides,
  };
}

const WINDOW_SECONDS = { five_hour: 18_000, weekly: 604_800, monthly: 2_592_000 };

/** A limit with `remaining` percent left. */
export function usageWindow(
  id: string,
  label: string,
  kind: keyof typeof WINDOW_SECONDS,
  remaining: number,
  resetsAt: string | null = null,
): UsageWindow {
  return { id, label, kind, remainingPercent: remaining, usedPercent: 100 - remaining, resetsAt, windowSeconds: WINDOW_SECONDS[kind] };
}
