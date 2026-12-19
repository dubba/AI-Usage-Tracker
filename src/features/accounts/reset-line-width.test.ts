// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from "vitest";
import { formatClockTime, formatMonthDay, formatRemainingDuration } from "../../shared/lib/format";
import { worstResetLineWidth } from "./reset-line-width";

afterEach(() => {
  vi.restoreAllMocks();
  document.body.innerHTML = "";
});

describe("worstResetLineWidth", () => {
  it("finds the widest line while laying out only a handful of candidates", () => {
    // happy-dom has no canvas and no layout: fall back to text length both for ranking and for the
    // "real" measure, so the answer can be checked by brute force.
    let reads = 0;
    vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
      reads += 1;
      return { width: this.textContent?.length ?? 0 } as DOMRect;
    });
    const foot = document.createElement("div");
    foot.className = "desktop-metric-foot";
    foot.style.fontFamily = "test-font-for-width";
    document.body.append(foot);

    const width = worstResetLineWidth(foot);

    const longest = (texts: string[]) => Math.max(...texts.map((text) => text.length));
    const countdowns = Array.from({ length: 31 * 24 * 60 }, (_, minute) => formatRemainingDuration((minute + 1) * 60_000) ?? "");
    const weekdays = Array.from({ length: 7 }, (_, day) => new Date(2024, 0, 1 + day).toLocaleString(undefined, { weekday: "short" }));
    const monthDays = Array.from({ length: 366 }, (_, day) => formatMonthDay(new Date(2024, 0, 1 + day)));
    const times = Array.from({ length: 24 * 60 }, (_, minute) => formatClockTime(new Date(2024, 0, 1, 0, minute)));
    const day = Math.max("Today".length, longest(weekdays) + ", ".length + longest(monthDays));
    const expected = "Resets in ".length + longest(countdowns) + " · ".length + day + " @ ".length + longest(times);

    expect(width).toBe(expected);
    expect(reads).toBeLessThanOrEqual(9);
    expect(foot.children).toHaveLength(0);
  });
});
