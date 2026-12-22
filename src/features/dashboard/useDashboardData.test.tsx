// @vitest-environment happy-dom
import { act } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const api = vi.hoisted(() => ({
  snapshot: vi.fn(),
  refreshIfDue: vi.fn(),
}));
vi.mock("../../shared/lib/api", () => ({ bridgeApi: api }));

const events = vi.hoisted(() => ({ handlers: new Map<string, (event: { payload: unknown }) => void>() }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: async (name: string, handler: (event: { payload: unknown }) => void) => {
    events.handlers.set(name, handler);
    return () => {
      events.handlers.delete(name);
    };
  },
}));

import { mount, settle, type Mounted } from "../../test-utils/react";
import { SNAPSHOT_CHANGED_EVENT, UI_EVENTS } from "../../shared/lib/events";
import { beginReordering, DROP_COOLDOWN_MS, endReordering, resetReorderingForTests } from "../../shared/lib/reorder-activity";
import type { Account, DashboardSnapshot, UsageSnapshot } from "../../types";
import { CREDENTIAL_PROTECTION_ERROR_SOURCE } from "./credential-protection";
import { getLatestSnapshot } from "./snapshot-store";
import { useDashboardData } from "./useDashboardData";
import { makeAccount as baseAccount } from "../../test-utils/accounts";

const NOW = new Date("2026-03-01T12:00:00Z");

const makeAccount = (id: string, fetchedAt: string | null): Account =>
  baseAccount({ id, label: id, lastUsage: fetchedAt ? ({ fetchedAt, windows: [] } as unknown as UsageSnapshot) : null });

function makeSnapshot(tag: string, accounts: Account[] = [], unprotectedCredentials = 0): DashboardSnapshot {
  return {
    version: 1,
    accounts: accounts.length ? accounts : [makeAccount(tag, NOW.toISOString())],
    buckets: [],
    unprotectedCredentials,
    unprotectedAccountIds: [],
  };
}

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (cause: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

const reportError = vi.fn();
const clearError = vi.fn();
let latest: ReturnType<typeof useDashboardData>;

function capture(value: ReturnType<typeof useDashboardData>) {
  latest = value;
}

function Harness() {
  capture(useDashboardData({ reportError, clearError }));
  return null;
}

let mounted: Mounted | null = null;

async function advance(ms: number) {
  await act(async () => {
    await vi.advanceTimersByTimeAsync(ms);
  });
}

function setVisibility(state: "hidden" | "visible") {
  Object.defineProperty(document, "visibilityState", { configurable: true, get: () => state });
  document.dispatchEvent(new Event("visibilitychange"));
}

beforeEach(() => {
  vi.useFakeTimers();
  vi.setSystemTime(NOW);
  resetReorderingForTests();
  api.snapshot.mockReset();
  api.refreshIfDue.mockReset();
  api.refreshIfDue.mockResolvedValue(false);
  reportError.mockReset();
  clearError.mockReset();
});

afterEach(() => {
  mounted?.unmount();
  mounted = null;
  resetReorderingForTests();
  vi.useRealTimers();
});

describe("useDashboardData", () => {
  it("loads the snapshot on mount and publishes it", async () => {
    const first = makeSnapshot("first");
    api.snapshot.mockResolvedValue(first);
    mounted = mount(<Harness />);
    expect(latest.snapshot).toBeNull();
    await settle();
    expect(latest.snapshot).toBe(first);
    expect(getLatestSnapshot()).toBe(first);
    expect(clearError).toHaveBeenCalledWith("load");
  });

  it("reports a failed load and keeps the previous snapshot", async () => {
    const first = makeSnapshot("first");
    api.snapshot.mockResolvedValueOnce(first).mockRejectedValueOnce(new Error("backend down"));
    mounted = mount(<Harness />);
    await settle();
    await act(async () => {
      await latest.load();
    });
    expect(reportError).toHaveBeenCalledWith("load", expect.any(Error));
    expect(latest.snapshot).toBe(first);
  });

  it("raises the credential-protection banner once for a changed count", async () => {
    api.snapshot.mockResolvedValue(makeSnapshot("a", [], 2));
    mounted = mount(<Harness />);
    await settle();
    expect(reportError).toHaveBeenCalledWith(CREDENTIAL_PROTECTION_ERROR_SOURCE, expect.stringContaining("2 saved sign-ins"));
    await act(async () => {
      await latest.load();
    });
    const raised = reportError.mock.calls.filter(([source]) => source === CREDENTIAL_PROTECTION_ERROR_SOURCE);
    expect(raised).toHaveLength(1);
  });

  /** The backend says the snapshot has changed `version` times. */
  async function changed(version: number) {
    await act(async () => {
      events.handlers.get(SNAPSHOT_CHANGED_EVENT)!({ payload: { version } });
      await settle();
    });
  }

  it("loads only every 5 minutes while nothing changes", async () => {
    api.snapshot.mockResolvedValue(makeSnapshot("a"));
    mounted = mount(<Harness />);
    await settle();
    expect(api.snapshot).toHaveBeenCalledTimes(1);

    await advance(10 * 60_000);
    expect(api.snapshot).toHaveBeenCalledTimes(3);
    expect(api.refreshIfDue).not.toHaveBeenCalled();
  });

  it("loads when the backend says the snapshot changed, unless the change is already on screen", async () => {
    api.snapshot.mockResolvedValue(makeSnapshot("a"));
    mounted = mount(<Harness />);
    await settle();
    expect(latest.snapshot?.version).toBe(1);

    await changed(1);
    expect(api.snapshot).toHaveBeenCalledTimes(1);

    api.snapshot.mockResolvedValue({ ...makeSnapshot("b"), version: 3 });
    await changed(2);
    expect(api.snapshot).toHaveBeenCalledTimes(2);
    expect(latest.snapshot?.accounts[0].id).toBe("b");

    // The load for version 2 already brought version 3.
    await changed(3);
    expect(api.snapshot).toHaveBeenCalledTimes(2);
  });

  it("does not load a change while hidden, and loads it on return", async () => {
    try {
      api.snapshot.mockResolvedValue(makeSnapshot("a"));
      // Launched to the tray: hidden from the start.
      setVisibility("hidden");
      mounted = mount(<Harness />);
      await settle();
      await changed(2);
      expect(api.snapshot).toHaveBeenCalledTimes(1);
      setVisibility("visible");
      await settle();
      expect(api.snapshot).toHaveBeenCalledTimes(2);
    } finally {
      setVisibility("visible");
    }
  });

  it("skips loads while dragging and runs one as soon as the drag has ended", async () => {
    api.snapshot.mockResolvedValue(makeSnapshot("a"));
    mounted = mount(<Harness />);
    await settle();
    expect(api.snapshot).toHaveBeenCalledTimes(1);

    beginReordering();
    let result: DashboardSnapshot | null | undefined;
    await act(async () => {
      result = await latest.load();
    });
    expect(result).toBeNull();
    expect(api.snapshot).toHaveBeenCalledTimes(1);

    endReordering();
    await settle();
    // Still inside the cooldown after the drop.
    expect(api.snapshot).toHaveBeenCalledTimes(1);
    await advance(DROP_COOLDOWN_MS + 1);
    expect(api.snapshot).toHaveBeenCalledTimes(2);
  });

  it("does not load again after a drag when nothing was skipped", async () => {
    api.snapshot.mockResolvedValue(makeSnapshot("a"));
    mounted = mount(<Harness />);
    await settle();
    beginReordering();
    endReordering();
    await advance(DROP_COOLDOWN_MS + 1);
    expect(api.snapshot).toHaveBeenCalledTimes(1);
  });

  it("loads again when the dashboard asks for a resync", async () => {
    api.snapshot.mockResolvedValue(makeSnapshot("a"));
    mounted = mount(<Harness />);
    await settle();
    act(() => {
      window.dispatchEvent(new Event(UI_EVENTS.dashboardResync));
    });
    await settle();
    expect(api.snapshot).toHaveBeenCalledTimes(2);
  });

  describe("refresh when due on return", () => {
    afterEach(() => setVisibility("visible"));

    async function hideThenShow() {
      setVisibility("hidden");
      setVisibility("visible");
      await settle();
    }

    it("asks the backend to refresh, and reloads when it did", async () => {
      api.snapshot.mockResolvedValue(makeSnapshot("x"));
      mounted = mount(<Harness />);
      await settle();
      api.refreshIfDue.mockResolvedValueOnce(true);
      await hideThenShow();
      expect(api.refreshIfDue).toHaveBeenCalledTimes(1);
      expect(api.snapshot).toHaveBeenCalledTimes(3);
      expect(clearError).toHaveBeenCalledWith("refresh-due");
    });

    it("does not reload again when nothing was due", async () => {
      api.snapshot.mockResolvedValue(makeSnapshot("x"));
      mounted = mount(<Harness />);
      await settle();
      await hideThenShow();
      expect(api.refreshIfDue).toHaveBeenCalledTimes(1);
      expect(api.snapshot).toHaveBeenCalledTimes(2);
      expect(clearError).not.toHaveBeenCalledWith("refresh-due");
    });

    it("does nothing when the window was never hidden", async () => {
      api.snapshot.mockResolvedValue(makeSnapshot("x"));
      mounted = mount(<Harness />);
      await settle();
      setVisibility("visible");
      await settle();
      expect(api.snapshot).toHaveBeenCalledTimes(1);
      expect(api.refreshIfDue).not.toHaveBeenCalled();
    });

    it("reports a failed refresh", async () => {
      api.snapshot.mockResolvedValue(makeSnapshot("x"));
      mounted = mount(<Harness />);
      await settle();
      api.refreshIfDue.mockRejectedValueOnce(new Error("offline"));
      await hideThenShow();
      expect(reportError).toHaveBeenCalledWith("refresh-due", expect.any(Error), "Couldn't refresh accounts");
    });

    it("ignores a second return while the first refresh is still running", async () => {
      api.snapshot.mockResolvedValue(makeSnapshot("x"));
      mounted = mount(<Harness />);
      await settle();
      const pending = deferred<boolean>();
      api.refreshIfDue.mockReturnValueOnce(pending.promise);
      await hideThenShow();
      await hideThenShow();
      expect(api.refreshIfDue).toHaveBeenCalledTimes(1);
      pending.resolve(true);
      await settle();
    });
  });

  describe("overlapping loads", () => {
    async function startTwoLoads() {
      const older = deferred<DashboardSnapshot>();
      const newer = deferred<DashboardSnapshot>();
      api.snapshot.mockReturnValueOnce(older.promise).mockReturnValueOnce(newer.promise);
      mounted = mount(<Harness />);
      await settle();
      act(() => {
        window.dispatchEvent(new Event(UI_EVENTS.dashboardResync));
      });
      await settle();
      expect(api.snapshot).toHaveBeenCalledTimes(2);
      return { older, newer };
    }

    it("keeps the newest snapshot when an earlier load answers last", async () => {
      const { older, newer } = await startTwoLoads();

      const newest = makeSnapshot("newest");
      newer.resolve(newest);
      await settle();
      expect(latest.snapshot).toBe(newest);

      older.resolve(makeSnapshot("older"));
      await settle();
      expect(latest.snapshot).toBe(newest);
      expect(getLatestSnapshot()).toBe(newest);
    });

    it("shows both answers in order when they arrive in order", async () => {
      const { older, newer } = await startTwoLoads();
      const first = makeSnapshot("first");
      const second = makeSnapshot("second");

      older.resolve(first);
      await settle();
      expect(latest.snapshot).toBe(first);
      newer.resolve(second);
      await settle();
      // The parts that did not change (the empty lists) are kept from the first answer.
      expect(latest.snapshot).toEqual(second);
      expect(latest.snapshot?.accounts[0]).toBe(second.accounts[0]);
    });

    it("keeps unchanged accounts' objects from one load to the next", async () => {
      const same = makeAccount("same", NOW.toISOString());
      const changing = makeAccount("changing", NOW.toISOString());
      api.snapshot.mockResolvedValueOnce(makeSnapshot("one", [same, changing]));
      mounted = mount(<Harness />);
      await settle();
      const shown = latest.snapshot!;

      // Same data in new objects, with one account's label changed.
      const reloaded = makeSnapshot("two", [{ ...same }, { ...changing, label: "Renamed" }]);
      api.snapshot.mockResolvedValueOnce(reloaded);
      await act(async () => {
        await latest.load();
      });
      expect(latest.snapshot!.accounts[0]).toBe(shown.accounts[0]);
      expect(latest.snapshot!.accounts[1]).not.toBe(shown.accounts[1]);
      expect(latest.snapshot!.accounts[1].label).toBe("Renamed");

      // Nothing changed at all: the very same snapshot stays on screen.
      const current = latest.snapshot;
      api.snapshot.mockResolvedValueOnce(structuredClone(current!));
      await act(async () => {
        await latest.load();
      });
      expect(latest.snapshot).toBe(current);
    });

    it("drops an in-flight snapshot that started before a manual snapshot update", async () => {
      const inFlight = deferred<DashboardSnapshot>();
      api.snapshot.mockReturnValueOnce(inFlight.promise);
      mounted = mount(<Harness />);
      await settle();
      expect(api.snapshot).toHaveBeenCalledTimes(1);

      const patched = makeSnapshot("patched");
      act(() => {
        latest.setSnapshot(patched);
      });
      expect(latest.snapshot).toBe(patched);
      expect(getLatestSnapshot()).toBe(patched);

      // Now the earlier load completes with a stale snapshot
      inFlight.resolve(makeSnapshot("stale"));
      await settle();

      // The patched snapshot remains; stale load was dropped
      expect(latest.snapshot).toBe(patched);
      expect(getLatestSnapshot()).toBe(patched);
    });

    it("does not report a failure of an older load once a newer answer is shown", async () => {
      const { older, newer } = await startTwoLoads();
      newer.resolve(makeSnapshot("newest"));
      await settle();
      older.reject(new Error("timed out"));
      await settle();
      expect(reportError).not.toHaveBeenCalled();
    });

    it("reports a failure when nothing newer has been shown", async () => {
      const { older } = await startTwoLoads();
      older.reject(new Error("backend down"));
      await settle();
      expect(reportError).toHaveBeenCalledWith("load", expect.any(Error));
    });
  });
});
