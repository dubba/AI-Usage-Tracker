// The page-side half of the renderer benchmark: a stand-in for Tauri's IPC bridge with synthetic
// accounts, plus counters the runner reads back. Injected before the app's own scripts.
//
// Query parameters: `n` (accounts, default 8) and `activity=1` (fill the Usage page's history).
// Only made-up data: no real account, token or provider response is ever involved.

/** The script injected into every benchmark page, as source text. */
export function mockIpcSource() {
  return `(${installMock.toString()})();`;
}

function installMock() {
  const params = new URLSearchParams(location.search);
  const count = Number(params.get("n") || 8);
  const withActivity = params.get("activity") === "1";
  const providers = ["anthropic", "openai", "grok", "antigravity", "opencode_go", "google_ai_studio"];
  const now = Date.now();
  const iso = (ms) => new Date(ms).toISOString();
  const DAY = 86_400_000;

  const window_ = (id, label, kind, seconds, used, resetIn) => ({
    id,
    label,
    usedPercent: used,
    remainingPercent: 100 - used,
    resetsAt: iso(now + resetIn),
    windowSeconds: seconds,
    kind,
  });

  const account = (i) => {
    const windows = [
      window_("five_hour", "5-hour", "five_hour", 18_000, (i * 13) % 100, 3_600_000 + i * 60_000),
      window_("seven_day", "Weekly", "weekly", 604_800, (i * 29) % 100, 3 * DAY + i * 3_600_000),
      window_("seven_day_opus", "Weekly (Fable)", "weekly", 604_800, (i * 7) % 100, 2 * DAY),
    ];
    return {
      id: `acct-${i}`,
      label: `Account ${i}`,
      provider: providers[i % 4],
      email: `user${i}@example.com`,
      providerAccountId: null,
      chatgptAccountId: null,
      plan: "max",
      createdAt: "2026-01-01T00:00:00Z",
      updatedAt: iso(now),
      lastUsage: {
        plan: "max",
        email: `user${i}@example.com`,
        windows,
        creditsUsd: null,
        unlimitedCredits: false,
        fetchedAt: iso(now - 120_000),
        freshness: "live",
        source: "bench",
        limitResets: [],
      },
      lastError: null,
      authRequired: false,
      health: "live",
      googleSetup: null,
      autoRefresh: true,
      headline: { fiveHour: [0], long: [1, 2], longWindow: "weekly" },
      planDisplay: "Max",
    };
  };

  // Rises with each `bench.changeOneAccount`, as the backend's does with each change.
  let version = 1;
  const snapshot = () => ({
    version,
    accounts: Array.from({ length: count }, (_, i) => {
      const item = account(i);
      if (i === 0) item.lastUsage.windows[0].usedPercent = version % 100;
      return item;
    }),
    buckets: [],
    unprotectedCredentials: 0,
    unprotectedAccountIds: [],
  });

  const activity = (dayStarts) => ({
    trackers: withActivity
      ? Array.from({ length: count }, (_, i) => ({
          accountId: `acct-${i}`,
          windowId: "seven_day",
          windowLabel: "Weekly",
          windowKind: "weekly",
          currentUsedPercent: (i * 29) % 100,
          resetsAt: iso(now + 3 * DAY),
          days: dayStarts.map((_, d) => ({ usedPercent: (i * 7 + d * 3) % 25, quality: "measured" })),
          resets: [iso(now - 4 * DAY)],
          resetUsedPercent: [80],
        }))
      : [],
    untracked: [],
  });

  // Counters the runner reads: IPC calls per command and timer callbacks (wake-ups).
  const bench = { calls: {}, timerCallbacks: 0, listeners: new Map() };
  window.__BENCH = bench;
  for (const name of ["setTimeout", "setInterval"]) {
    const original = window[name].bind(window);
    window[name] = (callback, ...rest) =>
      original(
        typeof callback === "function"
          ? (...args) => {
              bench.timerCallbacks += 1;
              return callback(...args);
            }
          : callback,
        ...rest,
      );
  }

  const settings = {
    accountRefreshMinutes: 15,
    automaticUpdatesEnabled: true,
    includeBetaUpdates: false,
    autostartEnabled: false,
  };
  const callbacks = new Map();
  let nextId = 1;

  bench.emit = (event, payload) => {
    for (const [eventId, entry] of bench.listeners) {
      if (entry.event === event) callbacks.get(entry.handler)?.({ event, id: eventId, payload });
    }
  };

  /** One account got new usage: the page is told, loads the snapshot and renders that card. */
  bench.changeOneAccount = () => {
    version += 1;
    bench.emit("snapshot-changed", { version });
  };

  const handle = (command, args) => {
    bench.calls[command] = (bench.calls[command] || 0) + 1;
    switch (command) {
      case "get_dashboard_snapshot":
        return snapshot();
      case "get_startup_issue":
      case "get_pending_update_notice":
      case "current_login_status":
        return null;
      case "get_app_settings":
        return settings;
      case "get_autostart":
        return false;
      case "check_for_app_update":
        return { available: false, currentVersion: "0.0.0", latestVersion: null, notes: null, kind: "none" };
      case "get_weekly_activity":
        return activity(args.dayStarts || []);
      case "plugin:app|version":
        return "0.0.0";
      case "plugin:event|listen": {
        const id = nextId++;
        bench.listeners.set(id, { event: args.event, handler: args.handler });
        return id;
      }
      case "plugin:event|unlisten":
        bench.listeners.delete(args.eventId);
        return null;
      default:
        return null;
    }
  };

  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: "main" }, currentWebview: { windowLabel: "main", label: "main" } },
    transformCallback(callback, once) {
      const id = nextId++;
      callbacks.set(id, (data) => {
        if (once) callbacks.delete(id);
        return callback(data);
      });
      return id;
    },
    unregisterCallback(id) {
      callbacks.delete(id);
    },
    invoke: async (command, args) => handle(command, args || {}),
    convertFileSrc: (src) => src,
  };
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = {
    unregisterListener(_event, id) {
      bench.listeners.delete(id);
    },
  };

  // When the first account card appears, for the startup timing.
  document.addEventListener("DOMContentLoaded", () => {
    const observer = new MutationObserver(() => {
      if (!window.__firstCard && document.querySelector("[data-account-id]")) {
        window.__firstCard = performance.now();
        observer.disconnect();
      }
    });
    observer.observe(document.body, { subtree: true, childList: true });
  });
}
