// @vitest-environment happy-dom
import { act, createRef } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { beginReordering, endReordering, resetReorderingForTests, DROP_COOLDOWN_MS } from "../../shared/lib/reorder-activity";
import { mount, type Mounted } from "../../test-utils/react";
import { SidebarResizeHandle } from "./SidebarResizeHandle";

const keepWide = vi.hoisted(() => vi.fn());
vi.mock("../dashboard/window-min-width", () => ({ keepWindowWideEnough: keepWide }));

let mounted: Mounted | null = null;
let shell: HTMLElement;
let card: HTMLElement;

function flushFrames() {
  act(() => {
    vi.advanceTimersByTime(50);
  });
}

beforeEach(() => {
  vi.useFakeTimers();
  keepWide.mockClear();
  shell = document.createElement("div");
  const sidebar = document.createElement("aside");
  sidebar.append(Object.assign(document.createElement("div"), { className: "provider-list" }));
  const main = Object.assign(document.createElement("main"), { className: "main-stage" });
  card = document.createElement("div");
  card.textContent = "Resets in 2h 8m";
  main.append(card);
  shell.append(sidebar, main);
  document.body.append(shell);
  const shellRef = createRef<HTMLElement>() as { current: HTMLElement | null };
  const sidebarRef = createRef<HTMLElement>() as { current: HTMLElement | null };
  shellRef.current = shell;
  sidebarRef.current = sidebar;
  mounted = mount(<SidebarResizeHandle shellRef={shellRef} sidebarRef={sidebarRef} />);
  flushFrames();
  keepWide.mockClear();
});

afterEach(() => {
  mounted?.unmount();
  mounted = null;
  shell.remove();
  resetReorderingForTests();
  vi.useRealTimers();
});

describe("SidebarResizeHandle measuring the page", () => {
  it("ignores text changing in place and measures when cards come or go", async () => {
    await act(async () => {
      card.firstChild!.nodeValue = "Resets in 2h 7m";
    });
    flushFrames();
    expect(keepWide).not.toHaveBeenCalled();

    await act(async () => {
      card.after(document.createElement("div"));
    });
    flushFrames();
    expect(keepWide).toHaveBeenCalledTimes(1);
  });

  it("waits for a drag to end before measuring a change seen during it", async () => {
    act(() => beginReordering());
    await act(async () => {
      card.after(document.createElement("div"));
    });
    flushFrames();
    expect(keepWide).not.toHaveBeenCalled();
    act(() => endReordering());
    act(() => {
      vi.advanceTimersByTime(DROP_COOLDOWN_MS + 5);
    });
    expect(keepWide).toHaveBeenCalledTimes(1);
  });
});
