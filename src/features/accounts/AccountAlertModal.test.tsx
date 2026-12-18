// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Account, UsageAlertSetting } from "../../types";

const api = vi.hoisted(() => ({
  getAccountAlerts: vi.fn(async (_id: string): Promise<UsageAlertSetting[]> => [
    { windowId: "five_hour", enabled: true, thresholdPercent: 20 },
    { windowId: "weekly", enabled: true, thresholdPercent: 20 },
  ]),
  saveAccountAlerts: vi.fn(async (_id: string, _settings: UsageAlertSetting[]): Promise<void> => {}),
}));
vi.mock("../../shared/lib/api", () => ({ bridgeApi: api }));

import { click, mount, settle, type Mounted } from "../../test-utils/react";
import { AccountAlertModal } from "./AccountAlertModal";

const ACCOUNT: Account = {
  id: "acc-1",
  label: "Claude123",
  provider: "anthropic",
  lastUsage: {
    windows: [
      { id: "5h", kind: "five_hour", label: "5-Hour", usedPercent: 10, resetsAt: null, windowSeconds: 18000 },
      { id: "7d", kind: "weekly", label: "7-Day", usedPercent: 20, resetsAt: null, windowSeconds: 604800 },
    ],
  },
} as unknown as Account;

let mounted: Mounted | null = null;

describe("AccountAlertModal", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  afterEach(() => {
    mounted?.unmount();
    mounted = null;
  });

  it("renders structured name and limit suffix labels for each window", async () => {
    mounted = mount(<AccountAlertModal account={ACCOUNT} onClose={vi.fn()} onSaved={vi.fn()} />);
    await settle();

    const rows = mounted.container.querySelectorAll(".alert-window-row");
    expect(rows).toHaveLength(2);

    const labels = Array.from(rows).map((row) => {
      const name = row.querySelector(".alert-window-name")?.textContent;
      const suffix = row.querySelector(".alert-window-suffix")?.textContent;
      const full = row.querySelector(".alert-window-label")?.textContent;
      return { name, suffix, full };
    });

    expect(labels).toEqual([
      { name: "5-Hour", suffix: "Limit", full: "5-HourLimit" },
      { name: "7-Day", suffix: "Limit", full: "7-DayLimit" },
    ]);
  });

  const saveButton = () =>
    Array.from(document.querySelectorAll<HTMLButtonElement>("button")).find((b) => b.textContent === "Save Notifications")!;

  it("blocks editing and saving after a failed load, and loads again on Try Again", async () => {
    api.getAccountAlerts.mockRejectedValueOnce(new Error("disk unreadable"));
    mounted = mount(<AccountAlertModal account={ACCOUNT} onClose={vi.fn()} onSaved={vi.fn()} />);
    await settle();

    expect(mounted.container.querySelectorAll(".alert-window-row")).toHaveLength(0);
    expect(mounted.container.textContent).toContain("Couldn't load your notification settings");
    expect(saveButton().disabled).toBe(true);
    click(saveButton());
    expect(api.saveAccountAlerts).not.toHaveBeenCalled();

    click(Array.from(document.querySelectorAll<HTMLButtonElement>("button")).find((b) => b.textContent === "Try Again")!);
    await settle();
    expect(api.getAccountAlerts).toHaveBeenCalledTimes(2);
    expect(mounted.container.querySelectorAll(".alert-window-row")).toHaveLength(2);
    expect(mounted.container.textContent).not.toContain("Couldn't load your notification settings");
    expect(saveButton().disabled).toBe(false);
    click(saveButton());
    await settle();
    expect(api.saveAccountAlerts).toHaveBeenCalledWith("acc-1", [
      { windowId: "five_hour", enabled: true, thresholdPercent: 20 },
      { windowId: "weekly", enabled: true, thresholdPercent: 20 },
    ]);
  });

  it("keeps Save off while the saved settings are still loading", async () => {
    let finish!: (value: UsageAlertSetting[]) => void;
    api.getAccountAlerts.mockReturnValueOnce(new Promise((resolve) => { finish = resolve; }));
    mounted = mount(<AccountAlertModal account={ACCOUNT} onClose={vi.fn()} onSaved={vi.fn()} />);
    await settle();
    expect(saveButton().disabled).toBe(true);
    expect(mounted.container.querySelectorAll(".alert-window-row")).toHaveLength(0);
    finish([]);
    await settle();
    expect(saveButton().disabled).toBe(false);
  });
});
