// @vitest-environment happy-dom
/// <reference types="node" />
import { act } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { setNarrowWindow } from "../../test-utils/media";
import { click, mount, settle, type Mounted } from "../../test-utils/react";
import {
  estimated,
  makeAccount,
  makeActivity,
  makeTracker,
  measured,
  noData,
} from "../../test-utils/activity-fixtures";
import type { Account, WeeklyActivity } from "../../types";
import { getActivityPeriod, refreshActivityPeriod, setActivityPeriod } from "./activity-period";
import { ActivityView } from "./ActivityView";
import { hintStorageKeys, storageGet, storageSet } from "../../shared/lib/storage";
import { MAX_HINT_SESSIONS } from "../../shared/hooks/useSessionHint";
import { RESUME_COALESCE_MS } from "../../shared/hooks/useOnAppResume";

const api = vi.hoisted(() => ({ getWeeklyActivity: vi.fn() }));
vi.mock("../../shared/lib/api", () => ({ bridgeApi: api }));

const originalZone = process.env.TZ;
let mounted: Mounted | null = null;

beforeEach(() => {
  process.env.TZ = "UTC";
  localStorage.clear();
  sessionStorage.clear();
  refreshActivityPeriod();
  api.getWeeklyActivity.mockReset().mockResolvedValue(makeActivity());
});
afterEach(() => {
  mounted?.unmount();
  mounted = null;
  vi.restoreAllMocks();
  if (originalZone === undefined) delete process.env.TZ;
  else process.env.TZ = originalZone;
});

const work = makeAccount({ id: "work", label: "Work Claude" });
const personal = makeAccount({ id: "personal", label: "Personal ChatGPT", provider: "openai" });
const studio = makeAccount({ id: "studio", label: "Studio key", provider: "google_ai_studio" });

function renderView(accounts: Account[], props: Partial<Parameters<typeof ActivityView>[0]> = {}) {
  const onAddAccount = vi.fn();
  mounted = mount(<ActivityView accounts={accounts} onAddAccount={onAddAccount} {...props} />);
  return { onAddAccount, root: mounted.container };
}

const select = (root: ParentNode, selector: string) => [...root.querySelectorAll<HTMLElement>(selector)];
const titles = (root: ParentNode) => select(root, ".activity-card-title").map((title) => title.textContent);
const button = (root: ParentNode, label: string) => root.querySelector<HTMLButtonElement>(`button[aria-label="${label}"]`)!;
/** How many reports were asked for that cover `days` days; the other periods are fetched quietly in the background. */
const callsFor = (days: number): number => api.getWeeklyActivity.mock.calls.filter(([starts]) => starts.length === days + 1).length;
const requested = (call: number): string[] => api.getWeeklyActivity.mock.calls[call][0];

function answer(trackerCount = 1, dayCount = 7): WeeklyActivity {
  return makeActivity(
    Array.from({ length: trackerCount }, (_, index) => makeTracker({ accountId: index === 0 ? "work" : "personal" }, dayCount)),
  );
}

describe("ActivityView", () => {
  it("describes what the page is for in the header subheader", async () => {
    const { root } = renderView([work]);
    await settle();
    expect(root.querySelector(".dashboard-description")?.textContent).toBe(
      "Track daily usage as a percentage of each account's weekly limit."
    );
  });

  it("shows placeholders while loading and the charts when the answer arrives", async () => {
    let resolve!: (value: WeeklyActivity) => void;
    api.getWeeklyActivity.mockReturnValue(new Promise<WeeklyActivity>((done) => (resolve = done)));
    const { root } = renderView([work]);

    expect(root.querySelector('[aria-busy="true"]')).not.toBeNull();
    expect(root.textContent).toContain("Loading usage…");
    expect(select(root, ".activity-skeleton")).toHaveLength(3);
    expect(select(root, ".activity-bar")).toHaveLength(0);

    resolve(answer());
    await settle();
    expect(root.querySelector('[aria-busy="true"]')).toBeNull();
    expect(titles(root)).toEqual(["Work Claude"]);
    expect(select(root, ".activity-bar")).toHaveLength(7);
  });

  it("invites the user to add an account when there are none, and asks the backend for nothing", async () => {
    const { root, onAddAccount } = renderView([]);
    await settle();
    expect(root.textContent).toContain("No accounts yet");
    expect(root.textContent).toContain("Add an account to see how much of its weekly limit you use each day.");
    expect(select(root, ".empty-provider-card")).toHaveLength(4);
    click(root.querySelector('button[aria-label="Add Anthropic Claude"]')!);
    expect(onAddAccount).toHaveBeenCalledWith("anthropic");
    expect(api.getWeeklyActivity).not.toHaveBeenCalled();
  });

  it("shows why loading failed, and tries again on Retry", async () => {
    api.getWeeklyActivity.mockRejectedValueOnce(new Error("The history could not be read."));
    const { root } = renderView([work]);
    await settle();
    const alert = root.querySelector('[role="alert"]')!;
    expect(alert.textContent).toContain("The history could not be read.");
    expect(select(root, ".activity-skeleton")).toHaveLength(0);

    api.getWeeklyActivity.mockResolvedValueOnce(answer());
    click([...alert.querySelectorAll("button")].find((candidate) => candidate.textContent === "Retry")!);
    await settle();
    expect(root.querySelector('[role="alert"]')).toBeNull();
    expect(titles(root)).toEqual(["Work Claude"]);
    expect(callsFor(7)).toBe(2);
  });

  it("keeps the charts on screen when a later refresh fails, and says so", async () => {
    api.getWeeklyActivity.mockResolvedValueOnce(answer());
    const { root } = renderView([work]);
    await settle();

    api.getWeeklyActivity.mockRejectedValueOnce("offline");
    act(() => void window.dispatchEvent(new Event("focus")));
    await settle();
    expect(titles(root)).toEqual(["Work Claude"]);
    expect(root.querySelector('[role="alert"]')!.textContent).toContain("Couldn’t refresh usage: offline");
  });

  it("says tracking starts at the next refresh when nothing has been recorded yet", async () => {
    api.getWeeklyActivity.mockResolvedValue(
      makeActivity([makeTracker({ accountId: "work" }, 7, noData)], [{ accountId: "studio", otherLimits: ["daily"] }]),
    );
    const { root } = renderView([work, studio]);
    await settle();
    expect(root.querySelector('[role="status"]')!.textContent).toBe("Tracking starts at the next refresh.");
    // No empty charts; accounts without a weekly limit still say so.
    expect(select(root, ".activity-bar")).toHaveLength(0);
    expect(titles(root)).toEqual(["Studio key"]);
  });

  it("says the same when the backend knows no limits yet at all", async () => {
    const { root } = renderView([work]);
    await settle();
    expect(root.querySelector('[role="status"]')!.textContent).toBe("Tracking starts at the next refresh.");
  });

  it("lists the trackers in the order of the accounts, then the accounts without a weekly limit", async () => {
    api.getWeeklyActivity.mockResolvedValue(
      makeActivity(
        [
          makeTracker({ accountId: "work" }),
          makeTracker({ accountId: "personal" }),
          makeTracker({ accountId: "work", windowId: "second", windowLabel: "Second · Weekly" }),
        ],
        [
          { accountId: "studio", otherLimits: ["daily"] },
        ],
      ),
    );
    // The page's account order puts Personal first, whatever order the backend answered in.
    const { root } = renderView([personal, studio, work]);
    await settle();
    expect(titles(root)).toEqual(["Personal ChatGPT", "Work Claude", "Work Claude", "Studio key"]);
  });

  it("leaves out trackers of accounts that are no longer there", async () => {
    api.getWeeklyActivity.mockResolvedValue(
      makeActivity([makeTracker({ accountId: "gone" }), makeTracker({ accountId: "work" })], [{ accountId: "gone-too", otherLimits: [] }]),
    );
    const { root } = renderView([work]);
    await settle();
    expect(titles(root)).toEqual(["Work Claude"]);
  });

  it("starts on 7 days, asks for 8 boundaries, and has 7D selected", async () => {
    api.getWeeklyActivity.mockResolvedValue(answer());
    const { root } = renderView([work]);
    await settle();
    expect(requested(0)).toHaveLength(8);
    expect(button(root, "Last 7 days").getAttribute("aria-pressed")).toBe("true");
    expect(button(root, "Last 30 days").getAttribute("aria-pressed")).toBe("false");
    expect(button(root, "Last 7 days").dataset.tooltip).toBe("Show the last 7 days");
    expect(button(root, "Last 30 days").dataset.tooltip).toBe("Show the last 30 days");
    // The switch is named by a visible label beside it.
    const group = root.querySelector('[role="group"]')!;
    expect(root.querySelector(`#${CSS.escape(group.getAttribute("aria-labelledby")!)}`)!.textContent).toBe("Period");
  });

  it("keeps the 7-day charts on screen while 30 days loads, and brings 7 days back at once", async () => {
    let resolve30!: (value: WeeklyActivity) => void;
    api.getWeeklyActivity.mockImplementation(async (starts: string[]) => {
      if (starts.length === 8) return answer(1, 7);
      return new Promise<WeeklyActivity>((done) => {
        resolve30 = done;
      });
    });
    const { root } = renderView([work]);
    await settle();
    expect(select(root, ".activity-bar")).toHaveLength(7);

    click(button(root, "Last 30 days"));
    await settle();
    expect(button(root, "Last 30 days").getAttribute("aria-pressed")).toBe("true");
    expect(select(root, ".activity-skeleton")).toHaveLength(0);
    expect(select(root, ".activity-bar")).toHaveLength(7);

    resolve30(answer(1, 30));
    await settle();
    expect(select(root, ".activity-bar")).toHaveLength(30);

    let resolve7!: (value: WeeklyActivity) => void;
    api.getWeeklyActivity.mockImplementation(async (starts: string[]) => {
      if (starts.length === 8) {
        return new Promise<WeeklyActivity>((done) => {
          resolve7 = done;
        });
      }
      return answer(1, 30);
    });
    click(button(root, "Last 7 days"));
    await settle();
    expect(select(root, ".activity-skeleton")).toHaveLength(0);
    expect(select(root, ".activity-bar")).toHaveLength(7);
    resolve7(answer(1, 7));
    await settle();
    expect(select(root, ".activity-bar")).toHaveLength(7);
  });

  it("switches to 30 days, loads again with 31 boundaries, and remembers the choice", async () => {
    api.getWeeklyActivity.mockImplementation(async (starts: string[]) => answer(1, starts.length - 1));
    const { root } = renderView([work]);
    await settle();
    expect(select(root, ".activity-bar")).toHaveLength(7);

    click(button(root, "Last 30 days"));
    await settle();
    expect(callsFor(30)).toBeGreaterThanOrEqual(1);
    expect(select(root, ".activity-bar")).toHaveLength(30);
    expect(select(root, ".activity-bar")).toHaveLength(30);
    expect(button(root, "Last 30 days").getAttribute("aria-pressed")).toBe("true");
    expect(getActivityPeriod()).toBe("30d");
    expect(localStorage.getItem("ai-usage-tracker:activity-period")).toBe("30d");

    // A new visit starts on 30 days.
    mounted!.unmount();
    api.getWeeklyActivity.mockClear();
    const again = renderView([work]);
    await settle();
    expect(requested(0)).toHaveLength(31);
    expect(select(again.root, ".activity-bar")).toHaveLength(30);

    click(button(again.root, "Last 7 days"));
    await settle();
    expect(requested(1)).toHaveLength(8);
    expect(getActivityPeriod()).toBe("7d");
  });

  it("shows the weekly reset markers on both 7 days and 30 days", async () => {
    api.getWeeklyActivity.mockImplementation(async (starts: string[]) => {
      // The reset is inside whichever range the page asked for.
      const first = Date.parse(starts[0]);
      const at = new Date(first + 3.5 * 86_400_000).toISOString();
      return makeActivity([makeTracker({ accountId: "work", resets: [at] }, starts.length - 1)]);
    });
    const { root } = renderView([work]);
    await settle();
    expect(select(root, ".activity-reset")).toHaveLength(1);
    expect(select(root, ".activity-reset [data-tooltip]")[0].dataset.tooltip).toMatch(/^Weekly reset · /);
    click(button(root, "Last 30 days"));
    await settle();
    expect(select(root, ".activity-reset")).toHaveLength(1);
    expect(select(root, ".activity-reset [data-tooltip]")[0].dataset.tooltip).toMatch(/^Weekly reset · /);
    click(button(root, "Last 7 days"));
    await settle();
    expect(select(root, ".activity-reset")).toHaveLength(1);
  });

  describe("an account with only a monthly limit", () => {
    const free = makeAccount({ id: "free", label: "ChatGPT", provider: "openai" });
    const monthlyAnswer = (dayCount: number, days = measured(2)) =>
      makeActivity(
        [makeTracker({ accountId: "free", windowId: "monthly", windowLabel: "Monthly", windowKind: "monthly", currentUsedPercent: 40 }, dayCount, days)],
        [{ accountId: "free", otherLimits: ["monthly"] }],
      );

    it("keeps its No weekly limit card on 7 days, with a hint to choose 30D", async () => {
      api.getWeeklyActivity.mockImplementation(async (starts: string[]) => monthlyAnswer(starts.length - 1));
      const { root } = renderView([free]);
      await settle();
      expect(titles(root)).toEqual(["ChatGPT"]);
      expect(select(root, ".activity-bar")).toHaveLength(0);
      expect(select(root, ".activity-card.is-no-weekly")).toHaveLength(1);
      expect(root.querySelector(".activity-card-details")!.textContent).toContain("Choose 30D to see its monthly usage.");
      // Monthly usage is not what "Tracking starts" is about here.
      expect(root.querySelector('[role="status"]')).toBeNull();
    });

    it("charts its monthly usage on 30 days instead of the No weekly limit card", async () => {
      api.getWeeklyActivity.mockImplementation(async (starts: string[]) => monthlyAnswer(starts.length - 1));
      const { root } = renderView([free]);
      await settle();
      click(button(root, "Last 30 days"));
      await settle();
      expect(select(root, ".activity-card.is-no-weekly")).toHaveLength(0);
      expect(select(root, ".activity-bar")).toHaveLength(30);
      expect(root.querySelector(".activity-card-total-period")!.textContent).toBe("used this month");
      expect(root.querySelector(".activity-bars")!.getAttribute("aria-label")).toContain("ChatGPT, last 30 days");

      click(button(root, "Last 7 days"));
      await settle();
      expect(select(root, ".activity-bar")).toHaveLength(0);
      expect(select(root, ".activity-card.is-no-weekly")).toHaveLength(1);
    });

    it("lists the monthly chart after the weekly ones, in account order", async () => {
      api.getWeeklyActivity.mockImplementation(async (starts: string[]) => {
        const days = starts.length - 1;
        return makeActivity(
          [
            makeTracker({ accountId: "free", windowId: "monthly", windowKind: "monthly" }, days),
            makeTracker({ accountId: "work" }, days),
          ],
          [{ accountId: "free", otherLimits: ["monthly"] }],
        );
      });
      const { root } = renderView([work, free]);
      await settle();
      expect(titles(root)).toEqual(["Work Claude", "ChatGPT"]);
      click(button(root, "Last 30 days"));
      await settle();
      expect(titles(root)).toEqual(["Work Claude", "ChatGPT"]);
      expect(select(root, ".activity-card.is-no-weekly")).toHaveLength(0);
    });

    it("says tracking starts at the next refresh on 30 days until something is recorded, without the No weekly limit card", async () => {
      api.getWeeklyActivity.mockImplementation(async (starts: string[]) => monthlyAnswer(starts.length - 1, noData));
      const { root } = renderView([free]);
      await settle();
      click(button(root, "Last 30 days"));
      await settle();
      expect(root.querySelector('[role="status"]')!.textContent).toBe("Tracking starts at the next refresh.");
      expect(select(root, ".activity-bar")).toHaveLength(0);
      expect(select(root, ".activity-card.is-no-weekly")).toHaveLength(0);
      expect(titles(root)).toEqual([]);
    });
  });

  it("shows a day with nothing observed as striped, and an estimated day as estimated", async () => {
    api.getWeeklyActivity.mockResolvedValue(
      makeActivity([makeTracker({ accountId: "work", days: [measured(5), noData, estimated(2), measured(0), measured(1), measured(1), measured(1)] })]),
    );
    const { root } = renderView([work]);
    await settle();
    expect(select(root, ".activity-day-value")).toHaveLength(0);
    expect(select(root, ".activity-bar-slot").slice(0, 4).map((slot) => slot.dataset.tooltip?.split("\n")[0].split(": ")[1])).toEqual(["5% used", "no data", "2% used", "0% used"]);
    expect(select(root, ".activity-bar.is-empty")).toHaveLength(1);
    expect(select(root, ".activity-bar.is-approximate")).toHaveLength(1);
  });

  it("loads again when a refresh brings new usage, not when nothing changed", async () => {
    api.getWeeklyActivity.mockResolvedValue(answer());
    const { root } = renderView([work]);
    await settle();
    expect(callsFor(7)).toBe(1);

    // The same data in new objects (a poll with nothing new): no request.
    mounted!.rerender(<ActivityView accounts={[{ ...work }]} onAddAccount={vi.fn()} />);
    await settle();
    expect(callsFor(7)).toBe(1);

    // A refresh finished: new fetch time.
    const refreshed = { ...work, lastUsage: { ...work.lastUsage!, fetchedAt: "2026-10-24T12:15:00Z" } };
    mounted!.rerender(<ActivityView accounts={[refreshed]} onAddAccount={vi.fn()} />);
    await settle();
    expect(callsFor(7)).toBe(2);

    // An account was added.
    mounted!.rerender(<ActivityView accounts={[refreshed, personal]} onAddAccount={vi.fn()} />);
    await settle();
    expect(callsFor(7)).toBe(3);
    expect(root.isConnected).toBe(true);
  });

  it("loads nothing while hidden behind another page, and only what changed once shown again", async () => {
    api.getWeeklyActivity.mockResolvedValue(answer());
    renderView([work]);
    await settle();
    const total = () => api.getWeeklyActivity.mock.calls.length;
    const afterOpen = total();
    expect(callsFor(7)).toBe(1);

    // Hidden, then shown again with nothing new: no requests.
    mounted!.rerender(<ActivityView accounts={[work]} onAddAccount={vi.fn()} active={false} />);
    await settle();
    mounted!.rerender(<ActivityView accounts={[work]} onAddAccount={vi.fn()} active />);
    await settle();
    expect(total()).toBe(afterOpen);

    // New usage and a return to the app while hidden: still nothing until the page is shown.
    const refreshed = { ...work, lastUsage: { ...work.lastUsage!, fetchedAt: "2026-10-24T12:15:00Z" } };
    mounted!.rerender(<ActivityView accounts={[refreshed]} onAddAccount={vi.fn()} active={false} />);
    act(() => void window.dispatchEvent(new Event("focus")));
    await settle();
    expect(total()).toBe(afterOpen);

    // Shown: the period on screen loads once, then the others in the background.
    mounted!.rerender(<ActivityView accounts={[refreshed]} onAddAccount={vi.fn()} active />);
    await settle();
    expect(callsFor(7)).toBe(2);
    expect(total()).toBe(afterOpen * 2);
  });

  it("loads again when the app comes back to the front", async () => {
    api.getWeeklyActivity.mockResolvedValue(answer());
    renderView([work]);
    await settle();
    act(() => void window.dispatchEvent(new Event("focus")));
    await settle();
    expect(callsFor(7)).toBe(2);
    // A second return to the app, not the visibility event of the same one (`useOnAppResume`).
    const later = Date.now() + RESUME_COALESCE_MS;
    const clock = vi.spyOn(Date, "now").mockReturnValue(later);
    Object.defineProperty(document, "visibilityState", { value: "visible", configurable: true });
    act(() => void document.dispatchEvent(new Event("visibilitychange")));
    await settle();
    clock.mockRestore();
    expect(callsFor(7)).toBe(3);
  });

  it("ignores a slow answer for a period the user has already left", async () => {
    setActivityPeriod("7d");
    const pending: Array<(value: WeeklyActivity) => void> = [];
    api.getWeeklyActivity.mockImplementation(() => new Promise<WeeklyActivity>((done) => pending.push(done)));
    const { root } = renderView([work]);
    click(button(root, "Last 30 days"));
    await settle();
    expect(pending).toHaveLength(2);

    // The 30 day answer arrives first, then the old 7 day one.
    pending[1](answer(1, 30));
    await settle();
    expect(select(root, ".activity-bar")).toHaveLength(30);
    pending[0](answer(1, 7));
    await settle();
    expect(select(root, ".activity-bar")).toHaveLength(30);
    expect(select(root, ".activity-axis")).toHaveLength(1);
  });

  it("hides the old period's error while the new one loads, and keeps its charts", async () => {
    let failSevenDays = false;
    api.getWeeklyActivity.mockImplementation(async (starts: string[]) => {
      if (starts.length === 31) return new Promise<WeeklyActivity>(() => {});
      if (starts.length === 8 && failSevenDays) throw "offline";
      return answer(1, starts.length - 1);
    });
    const { root } = renderView([work]);
    await settle();

    failSevenDays = true;
    act(() => void window.dispatchEvent(new Event("focus")));
    await settle();
    expect(root.querySelector('[role="alert"]')!.textContent).toContain("Couldn’t refresh usage: offline");

    failSevenDays = false;
    click(button(root, "Last 30 days"));
    await settle();
    expect(root.querySelector('[role="alert"]')).toBeNull();
    expect(select(root, ".activity-skeleton")).toHaveLength(0);
    expect(select(root, ".activity-bar")).toHaveLength(7);
  });

  it("keeps a period's load error when the other period answers later", async () => {
    const pending: Array<(value: WeeklyActivity) => void> = [];
    const rejectors: Array<(reason: unknown) => void> = [];
    api.getWeeklyActivity.mockImplementation(
      () =>
        new Promise<WeeklyActivity>((done, reject) => {
          pending.push(done);
          rejectors.push(reject);
        }),
    );
    const { root } = renderView([work]);
    click(button(root, "Last 30 days"));
    await settle();
    expect(pending).toHaveLength(2);

    rejectors[1](new Error("The history could not be read."));
    await settle();
    expect(root.querySelector('[role="alert"]')!.textContent).toContain("Couldn’t load usage: The history could not be read.");
    expect(select(root, ".activity-bar")).toHaveLength(0);

    pending[0](answer(1, 7));
    await settle();
    expect(root.querySelector('[role="alert"]')!.textContent).toContain("Couldn’t load usage: The history could not be read.");
    expect(select(root, ".activity-skeleton")).toHaveLength(0);
    expect(select(root, ".activity-bar")).toHaveLength(7);
    expect(button(root, "Last 30 days").getAttribute("aria-pressed")).toBe("true");
  });

  it("keeps the 7D / 30D switch in the title row, after the title, so a phone shows them on one line", async () => {
    setNarrowWindow(true);
    const { root } = renderView([work], { onToggleSidebar: vi.fn() });
    await settle();
    const row = root.querySelector(".dashboard-title-row")!;
    const children = [...row.children];
    expect(children.map((child) => child.tagName + (child.classList.contains("activity-period") ? ".period" : ""))).toEqual([
      "H1",
      "DIV.period",
    ]);
    // The label stays in the DOM for aria-labelledby while mobile CSS hides it visually beside 7D | 30D.
    expect([...row.querySelector(".activity-period")!.children].map((child) => child.className)).toEqual([
      "activity-period-label",
      "activity-period-switch segmented",
    ]);
    expect(root.querySelectorAll(".activity-period-switch")).toHaveLength(1);
  });

  it("renders the mobile filter pill inside h1 on a phone and keeps plain Usage heading on desktop", async () => {
    setNarrowWindow(false);
    const onToggleSidebar = vi.fn();
    const { root } = renderView([work], { onToggleSidebar, sidebarOpen: false });
    await settle();
    expect(root.querySelector("h1")!.textContent).toBe("Usage");
    expect(root.querySelector(".mobile-sidebar-toggle-btn")).toBeNull();

    mounted!.unmount();
    setNarrowWindow(true);
    const mobile = renderView([work], { onToggleSidebar, sidebarOpen: false, filterLabel: "Work", isFiltered: true, groupId: "bucket:work" });
    await settle();
    const heading = mobile.root.querySelector("h1")!;
    expect(heading.getAttribute("tabindex")).toBe("-1");
    const filterBtn = heading.querySelector<HTMLButtonElement>('button[aria-label="Work, filter by account or group"]')!;
    expect(filterBtn.querySelector("svg.mobile-sidebar-toggle-filter")).not.toBeNull();
    expect(filterBtn.querySelector(".mobile-sidebar-toggle-label")?.textContent).toBe("Work");
    expect(filterBtn.querySelector("svg.mobile-sidebar-toggle-chevron")).not.toBeNull();
    expect(filterBtn.classList.contains("is-filtered")).toBe(true);
    expect(mobile.root.querySelector(".activity-grid")?.getAttribute("data-group-id")).toBe("bucket:work");
    click(filterBtn);
    expect(onToggleSidebar).toHaveBeenCalledTimes(1);
  });

  it("shows a filtered empty message when accounts exist overall but the chosen filter has none", async () => {
    const { root } = renderView([], { hasAnyAccounts: true, isFiltered: true, filterLabel: "Work" });
    await settle();
    expect(root.querySelector(".activity-message h2")?.textContent).toBe("No accounts in Work");
    expect(root.querySelector(".empty-provider-card")).toBeNull();
  });

  it("passes Reconnect for an account that needs it", async () => {
    const stale = makeAccount({ id: "work", label: "Work Claude", authRequired: true, lastError: "Sign in again.", health: "signed_out" });
    api.getWeeklyActivity.mockResolvedValue(makeActivity([makeTracker({ accountId: "work" })]));
    const onReconnect = vi.fn();
    const { root } = renderView([stale], { onReconnect });
    await settle();
    click(select(root, ".activity-card-notice button")[0]);
    expect(onReconnect).toHaveBeenCalledWith(stale);
  });

  describe("pull to refresh", () => {
    const originalInnerWidth = window.innerWidth;
    const hadOntouchstart = "ontouchstart" in window;

    afterEach(() => {
      Object.defineProperty(window, "innerWidth", { value: originalInnerWidth, writable: true, configurable: true });
      if (!hadOntouchstart && "ontouchstart" in window) {
        delete (window as unknown as { ontouchstart?: unknown }).ontouchstart;
      }
    });

    function createTouchEvent(type: string, target: Element, clientX: number, clientY: number) {
      const touch = { clientX, clientY, identifier: 0, target };
      return new TouchEvent(type, {
        bubbles: true,
        cancelable: true,
        touches: type === "touchend" || type === "touchcancel" ? [] : [touch as unknown as Touch],
        targetTouches: type === "touchend" || type === "touchcancel" ? [] : [touch as unknown as Touch],
        changedTouches: [touch as unknown as Touch],
      });
    }

    it("triggers onRefresh when pulled down on mobile and reloads activity", async () => {
      Object.defineProperty(window, "innerWidth", { value: 400, writable: true, configurable: true });
      Object.defineProperty(window, "ontouchstart", { value: {}, writable: true, configurable: true });

      const onRefresh = vi.fn().mockResolvedValue(undefined);
      const { root } = renderView([work], { onRefresh });
      await settle();

      const container = root.querySelector(".content-scroll")!;
      act(() => {
        container.dispatchEvent(createTouchEvent("touchstart", container, 100, 100));
        window.dispatchEvent(createTouchEvent("touchmove", container, 100, 260));
      });

      const indicator = root.querySelector(".pull-to-refresh-indicator");
      expect(indicator).not.toBeNull();
      expect(indicator?.classList.contains("is-primed")).toBe(true);

      await act(async () => {
        window.dispatchEvent(createTouchEvent("touchend", container, 100, 260));
      });

      expect(onRefresh).toHaveBeenCalledTimes(1);
    });

    it("does not enable pull-to-refresh when there are no accounts", async () => {
      Object.defineProperty(window, "innerWidth", { value: 400, writable: true, configurable: true });
      Object.defineProperty(window, "ontouchstart", { value: {}, writable: true, configurable: true });

      const onRefresh = vi.fn().mockResolvedValue(undefined);
      const { root } = renderView([], { onRefresh });
      await settle();

      const container = root.querySelector(".content-scroll")!;
      act(() => {
        container.dispatchEvent(createTouchEvent("touchstart", container, 100, 100));
        window.dispatchEvent(createTouchEvent("touchmove", container, 100, 260));
      });

      expect(root.querySelector(".pull-to-refresh-indicator")).toBeNull();
      expect(onRefresh).not.toHaveBeenCalled();
    });
  });

  describe("reordering support", () => {
    it("renders reorder data attributes and grips on activity cards", async () => {
      api.getWeeklyActivity.mockResolvedValue(answer(2));
      const { root } = renderView([work, personal]);
      await settle();

      const grid = root.querySelector(".activity-grid");
      expect(grid?.getAttribute("data-group-id")).toBe("all");

      const cards = select(root, ".activity-card");
      expect(cards).toHaveLength(2);
      expect(cards[0].getAttribute("data-account-id")).toBe("work");
      expect(cards[0].getAttribute("data-reorder-provider")).toBe("anthropic");
      expect(cards[0].getAttribute("data-reorder-enabled")).toBe("true");
      expect(cards[0].getAttribute("draggable")).toBe("false");

      const grips = select(root, ".reorder-grip");
      expect(grips).toHaveLength(2);
      expect(grips[0].getAttribute("data-tooltip")).toBe("Drag to reorder");
      expect(grips[0].getAttribute("aria-hidden")).toBe("true");
    });

    it("renders reorder attributes on no-weekly-limit cards", async () => {
      api.getWeeklyActivity.mockResolvedValue(makeActivity([], [{ accountId: "studio", otherLimits: [] }]));
      const { root } = renderView([studio]);
      await settle();

      const card = root.querySelector(".activity-card.is-no-weekly");
      expect(card?.getAttribute("data-account-id")).toBe("studio");
      expect(card?.getAttribute("data-reorder-provider")).toBe("google_ai_studio");
      expect(card?.getAttribute("data-reorder-enabled")).toBe("true");
      expect(card?.querySelector(".reorder-grip")).not.toBeNull();
    });

    it("shows the reorder hint banner for the first two sessions and dismisses it", async () => {
      api.getWeeklyActivity.mockResolvedValue(answer(2));
      const { root } = renderView([work, personal]);
      await settle();

      const banner = root.querySelector(".reorder-hint-banner");
      expect(banner).not.toBeNull();
      expect(banner?.textContent).toContain("Press & drag a card below or in the sidebar to reorder");
      expect(storageGet(hintStorageKeys("reorder", "activity").openCount)).toBe("1");

      const dismissBtn = banner?.querySelector(".reorder-hint-dismiss") as HTMLButtonElement;
      expect(dismissBtn).not.toBeNull();
      click(dismissBtn);

      expect(root.querySelector(".reorder-hint-banner")).toBeNull();
      expect(storageGet(hintStorageKeys("reorder", "activity").sessionDismissed, "session")).toBe("1");
    });

    it("does not show the reorder hint banner when there is only one account", async () => {
      api.getWeeklyActivity.mockResolvedValue(answer(1));
      const { root } = renderView([work]);
      await settle();

      expect(root.querySelector(".reorder-hint-banner")).toBeNull();
      expect(storageGet(hintStorageKeys("reorder", "activity").openCount)).toBeNull();
    });

    it("hides the banner after MAX_HINT_SESSIONS sessions", async () => {
      storageSet(hintStorageKeys("reorder", "activity").openCount, String(MAX_HINT_SESSIONS));
      api.getWeeklyActivity.mockResolvedValue(answer(2));
      const { root } = renderView([work, personal]);
      await settle();

      expect(root.querySelector(".reorder-hint-banner")).toBeNull();
    });
  });

  describe("consolidated Antigravity card", () => {
    const anti1 = makeAccount({
      id: "anti-1",
      label: "Antigravity",
      provider: "antigravity",
      plan: "pro",
      planDisplay: "Pro/$20",
      email: "m.bahabib@yahoo.com",
    });
    const anti2 = makeAccount({
      id: "anti-2",
      label: "Antigravity 2",
      provider: "antigravity",
      plan: "ultra",
      planDisplay: "Ultra/$100",
      email: "second@example.com",
    });

    it("combines all three Antigravity model groups into a single consolidated card in account order", async () => {
      api.getWeeklyActivity.mockResolvedValue(
        makeActivity([
          makeTracker({ accountId: "anti-1", windowId: "argon_weekly", windowLabel: "Gemini 4 Argon · Weekly Limit", currentUsedPercent: 46 }),
          makeTracker({ accountId: "work", windowId: "weekly" }),
          makeTracker({ accountId: "anti-1", windowId: "claude_weekly", windowLabel: "Claude and GPT models · Weekly Limit Remaining", currentUsedPercent: 23 }),
          makeTracker({ accountId: "anti-1", windowId: "gemini_weekly", windowLabel: "Gemini Models · Weekly Limit Remaining", currentUsedPercent: 36 }),
        ]),
      );

      const { root } = renderView([work, anti1]);
      await settle();

      const cards = select(root, ".activity-card");
      expect(cards).toHaveLength(2);
      expect(cards[0].getAttribute("data-account-id")).toBe("work");
      expect(cards[1].getAttribute("data-account-id")).toBe("anti-1");
      expect(cards[1].classList.contains("activity-card-consolidated")).toBe(true);

      expect(cards[1].querySelector(".activity-card-title")!.textContent).toBe("Antigravity");
      expect(cards[1].querySelector(".activity-plan-pill")!.textContent).toBe("Pro/$20");
      expect(cards[1].querySelector(".activity-consolidated-email")!.textContent).toBe("m.bahabib@yahoo.com");
      expect(select(cards[1], ".activity-model-name").map((el) => el.textContent)).toEqual([
        "Gemini Models",
        "Other Models",
        "Argon Models",
      ]);
      expect(select(cards[1], ".activity-model-total strong").map((el) => el.textContent)).toEqual([
        "36%",
        "23%",
        "46%",
      ]);
    });

    it("keeps multiple Antigravity accounts as separate consolidated cards", async () => {
      api.getWeeklyActivity.mockResolvedValue(
        makeActivity([
          makeTracker({ accountId: "anti-1", windowId: "gemini_weekly", windowLabel: "Gemini Models · Weekly" }),
          makeTracker({ accountId: "anti-1", windowId: "claude_weekly", windowLabel: "Claude and GPT models · Weekly" }),
          makeTracker({ accountId: "anti-2", windowId: "gemini_weekly", windowLabel: "Gemini Models · Weekly" }),
          makeTracker({ accountId: "anti-2", windowId: "argon_weekly", windowLabel: "Gemini 4 Argon · Weekly" }),
        ]),
      );

      const { root } = renderView([anti1, anti2]);
      await settle();

      const cards = select(root, ".activity-card.activity-card-consolidated");
      expect(cards).toHaveLength(2);
      expect(cards[0].getAttribute("data-account-id")).toBe("anti-1");
      expect(select(cards[0], ".activity-model-name").map((el) => el.textContent)).toEqual(["Gemini Models", "Other Models"]);
      expect(cards[1].getAttribute("data-account-id")).toBe("anti-2");
      expect(select(cards[1], ".activity-model-name").map((el) => el.textContent)).toEqual(["Gemini Models", "Argon Models"]);
    });
  });

  it("shows a visible chart legend when chart readings are displayed and hides it when empty (T4 / R10)", async () => {
    api.getWeeklyActivity.mockResolvedValue(answer());
    const { root } = renderView([work]);
    await settle();

    const legend = root.querySelector(".activity-legend");
    expect(legend).not.toBeNull();
    expect(root.querySelector(".activity-legend-label")?.textContent?.trim()).toBe("KEY");
    const items = select(root, ".activity-legend-item").map((el) => el.textContent?.trim());
    expect(items).toEqual(["Measured", "Estimated", "No data", "Reset"]);

    mounted!.unmount();
    api.getWeeklyActivity.mockResolvedValue(
      makeActivity([makeTracker({ accountId: "work", days: Array(7).fill(noData) })]),
    );
    const empty = renderView([work]);
    await settle();
    expect(empty.root.querySelector(".activity-legend")).toBeNull();
  });

  describe("pull-to-refresh hint banner", () => {
    const originalInnerWidth = window.innerWidth;
    const hadOntouchstart = "ontouchstart" in window;

    afterEach(() => {
      Object.defineProperty(window, "innerWidth", { value: originalInnerWidth, writable: true, configurable: true });
      if (!hadOntouchstart && "ontouchstart" in window) {
        delete (window as unknown as { ontouchstart?: unknown }).ontouchstart;
      }
    });

    function createTouchEvent(type: string, target: Element, clientX: number, clientY: number) {
      const touch = { clientX, clientY, identifier: 0, target };
      return new TouchEvent(type, {
        bubbles: true,
        cancelable: true,
        touches: type === "touchend" || type === "touchcancel" ? [] : [touch as unknown as Touch],
        targetTouches: type === "touchend" || type === "touchcancel" ? [] : [touch as unknown as Touch],
        changedTouches: [touch as unknown as Touch],
      });
    }

    it("stays hidden on desktop non-touch viewports and when there are no accounts", async () => {
      api.getWeeklyActivity.mockResolvedValue(answer(1));
      const { root } = renderView([work], { onRefresh: vi.fn() });
      await settle();
      expect(root.querySelector(".pull-refresh-hint-banner")).toBeNull();

      mounted!.unmount();
      setNarrowWindow(true);
      const empty = renderView([], { onRefresh: vi.fn() });
      await settle();
      expect(empty.root.querySelector(".pull-refresh-hint-banner")).toBeNull();
    });

    it("shows on mobile for up to 2 sessions, dismisses for the session, and hides on the 3rd", async () => {
      setNarrowWindow(true);
      api.getWeeklyActivity.mockResolvedValue(answer(1));

      const first = renderView([work], { onRefresh: vi.fn() });
      await settle();
      const banner = first.root.querySelector(".pull-refresh-hint-banner");
      expect(banner).not.toBeNull();
      expect(banner?.textContent).toContain("Pull down on the screen to refresh data");
      expect(storageGet(hintStorageKeys("pull-refresh", "activity").openCount)).toBe("1");

      click(banner!.querySelector<HTMLButtonElement>(".pull-refresh-hint-dismiss")!);
      expect(first.root.querySelector(".pull-refresh-hint-banner")).toBeNull();
      expect(storageGet(hintStorageKeys("pull-refresh", "activity").sessionDismissed, "session")).toBe("1");
      mounted!.unmount();

      sessionStorage.clear();
      const second = renderView([work], { onRefresh: vi.fn() });
      await settle();
      expect(second.root.querySelector(".pull-refresh-hint-banner")).not.toBeNull();
      expect(storageGet(hintStorageKeys("pull-refresh", "activity").openCount)).toBe("2");
      mounted!.unmount();

      sessionStorage.clear();
      const third = renderView([work], { onRefresh: vi.fn() });
      await settle();
      expect(third.root.querySelector(".pull-refresh-hint-banner")).toBeNull();
    });

    it("permanently dismisses when the user performs a pull-to-refresh gesture", async () => {
      Object.defineProperty(window, "innerWidth", { value: 400, writable: true, configurable: true });
      Object.defineProperty(window, "ontouchstart", { value: {}, writable: true, configurable: true });
      setNarrowWindow(true);
      api.getWeeklyActivity.mockResolvedValue(answer(1));

      const onRefresh = vi.fn().mockResolvedValue(undefined);
      const { root } = renderView([work], { onRefresh });
      await settle();
      expect(root.querySelector(".pull-refresh-hint-banner")).not.toBeNull();

      const container = root.querySelector(".content-scroll")!;
      await act(async () => {
        container.dispatchEvent(createTouchEvent("touchstart", container, 100, 100));
        window.dispatchEvent(createTouchEvent("touchmove", container, 100, 260));
        window.dispatchEvent(createTouchEvent("touchend", container, 100, 260));
      });

      expect(onRefresh).toHaveBeenCalledTimes(1);
      expect(root.querySelector(".pull-refresh-hint-banner")).toBeNull();
      expect(storageGet(hintStorageKeys("pull-refresh", "activity").seen)).toBe("1");
      mounted!.unmount();

      sessionStorage.clear();
      const next = renderView([work], { onRefresh });
      await settle();
      expect(next.root.querySelector(".pull-refresh-hint-banner")).toBeNull();
    });
  });
});

