// @vitest-environment happy-dom
import { afterEach, describe, expect, it } from "vitest";
import { measureSyncLineFitWidth } from "./sidebar-width";

describe("measureSyncLineFitWidth", () => {
  const originalRect = HTMLElement.prototype.getBoundingClientRect;

  afterEach(() => {
    HTMLElement.prototype.getBoundingClientRect = originalRect;
  });

  /**
   * The stubbed row is 100px for "Not synced yet", 320px once it reads "just now",
   * 340px for "12h ago".
   */
  function sidebarWithStatus(liveLabel: string): HTMLElement {
    const sidebar = document.createElement("aside");
    sidebar.style.cssText =
      "padding-left: 12px; padding-right: 12px; border-left-width: 0px; border-right-width: 1px; border-style: solid";
    const status = document.createElement("div");
    status.className = "sidebar-sync-status";
    const text = document.createElement("div");
    text.className = "sidebar-sync-status-text";
    const label = document.createElement("span");
    label.className = "sidebar-sync-status-label";
    const words = document.createElement("span");
    words.className = "sidebar-sync-status-words";
    const title = document.createElement("span");
    title.className = "sidebar-sync-status-title";
    const elapsedText = liveLabel.startsWith("All accounts last updated: ") ? liveLabel.slice("All accounts last updated: ".length) : null;
    title.textContent = elapsedText === null ? liveLabel : "All accounts last updated:";
    words.append(title);
    if (elapsedText !== null) {
      words.append(" ");
      const elapsed = document.createElement("span");
      elapsed.className = "sidebar-sync-status-elapsed";
      elapsed.textContent = elapsedText;
      words.append(elapsed);
    }
    label.append(words);
    text.append(label);
    status.append(text);
    sidebar.append(status);
    document.body.append(sidebar);
    HTMLElement.prototype.getBoundingClientRect = function (this: HTMLElement) {
      if (!this.classList.contains("sidebar-sync-status")) return { width: 0 } as DOMRect;
      const content = this.textContent ?? "";
      const base = content.includes("12h ago") ? 340 : content.includes("just now") ? 320 : 100;
      return { width: base } as DOMRect;
    };
    return sidebar;
  }

  it("fits the sync line plus the sidebar padding", () => {
    // 320 row + 24 padding + 1 border + 2 buffer.
    expect(measureSyncLineFitWidth(sidebarWithStatus("All accounts last updated: just now"))).toBe(347);
  });

  it("is sized for just now even while the live label is shorter", () => {
    expect(measureSyncLineFitWidth(sidebarWithStatus("Not synced yet"))).toBe(347);
  });

  it("follows a live label that is longer than just now", () => {
    expect(measureSyncLineFitWidth(sidebarWithStatus("All accounts last updated: 12h ago"))).toBe(367);
  });

  it("returns null without a sync line", () => {
    const sidebar = document.createElement("aside");
    document.body.append(sidebar);
    expect(measureSyncLineFitWidth(sidebar)).toBeNull();
  });
});
