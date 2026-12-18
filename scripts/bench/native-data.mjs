#!/usr/bin/env node
// Writes synthetic data into the data folder of a benchmark copy of the app (identifier
// com.dubba.ai.usage.tracker.bench), replacing whatever is there. macOS only. It refuses every
// other folder, so it can never touch the real app's data. See README.md, "Native startup".
//
//   node scripts/bench/native-data.mjs 8      # 8 accounts
//   node scripts/bench/native-data.mjs clean  # remove the benchmark folder again
import { existsSync, mkdirSync, rmSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";

export const BENCH_IDENTIFIER = "com.dubba.ai.usage.tracker.bench";
const dir = join(homedir(), "Library/Application Support", BENCH_IDENTIFIER);
if (!dir.endsWith(`/${BENCH_IDENTIFIER}`)) throw new Error(`refusing to write to ${dir}`);

const arg = process.argv[2] ?? "8";
if (existsSync(dir)) rmSync(dir, { recursive: true, force: true });
if (arg === "clean") {
  console.log(`removed ${dir}`);
  process.exit(0);
}

const count = Number(arg);
if (!Number.isInteger(count) || count < 0 || count > 64) throw new Error("account count must be 0 to 64");
mkdirSync(dir, { recursive: true, mode: 0o700 });
const now = Date.now();
const iso = (ms) => new Date(ms).toISOString();
const providers = ["anthropic", "openai", "grok", "antigravity"];
const usageWindow = (id, label, kind, seconds, used, resetIn) => ({
  id,
  label,
  usedPercent: used,
  remainingPercent: 100 - used,
  resetsAt: iso(now + resetIn),
  windowSeconds: seconds,
  kind,
});
const accounts = Array.from({ length: count }, (_, i) => ({
  id: `bench-${i}`,
  label: `Bench ${i}`,
  provider: providers[i % providers.length],
  email: null,
  providerAccountId: null,
  chatgptAccountId: null,
  plan: "max",
  createdAt: "2026-01-01T00:00:00Z",
  updatedAt: iso(now),
  // Fetched a minute ago. There are no saved sign-ins, so a refresh fails fast without a request.
  lastUsage: {
    plan: "max",
    email: null,
    windows: [
      usageWindow("five_hour", "5-hour", "five_hour", 18_000, (i * 13) % 100, 3_600_000),
      usageWindow("seven_day", "Weekly", "weekly", 604_800, (i * 29) % 100, 3 * 86_400_000),
    ],
    creditsUsd: null,
    unlimitedCredits: false,
    fetchedAt: iso(now - 60_000),
    freshness: "live",
    source: "bench",
    limitResets: [],
  },
  lastError: null,
  authRequired: false,
}));
const write = (name, value) => writeFileSync(join(dir, name), JSON.stringify(value, null, 2), { mode: 0o600 });
write("accounts.json", { version: 2, accounts });
// Automatic updates off, so the copy never tries to install a release over itself.
write("app-settings.json", {
  version: 3,
  accountRefreshMinutes: 15,
  automaticUpdatesEnabled: false,
  includeBetaUpdates: false,
  autostartEnabled: false,
});
console.log(`wrote ${count} synthetic accounts to ${dir}`);
