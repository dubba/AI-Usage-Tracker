// @vitest-environment happy-dom
import { act } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { mount, type Mounted } from "../../test-utils/react";
import { nextCountdownChange } from "../lib/clock-boundaries";
import { resetCountdown } from "../lib/format";
import { beginReordering, endReordering, resetReorderingForTests } from "../lib/reorder-activity";
import { ClockPausedContext, useClock } from "./useClock";

const START = new Date("2026-12-18T12:00:00.000Z").getTime();
const MINUTE = 60_000;
// Resets 2h 8m 20s after START, so the countdown moves on at 20 s past each minute.
const RESET = START + 2 * 60 * MINUTE + 8 * MINUTE + 20_000;
const RESET_ISO = new Date(RESET).toISOString();

const selects = vi.fn();

function Countdown({ resetsAt = RESET_ISO }: { resetsAt?: string }) {
  const resetAt = new Date(resetsAt).getTime();
  const label = useClock(
    (now) => {
      selects();
      return resetCountdown(resetsAt, now);
    },
    (now) => nextCountdownChange(resetAt, now),
  );
  return <span>{label}</span>;
}

function setVisibility(state: "hidden" | "visible") {
  Object.defineProperty(document, "visibilityState", { configurable: true, get: () => state });
  act(() => {
    document.dispatchEvent(new Event("visibilitychange"));
  });
}

function advance(ms: number) {
  act(() => {
    vi.advanceTimersByTime(ms);
  });
}

let mounted: Mounted | null = null;

beforeEach(() => {
  vi.useFakeTimers();
  vi.setSystemTime(START);
  selects.mockClear();
});

afterEach(() => {
  mounted?.unmount();
  mounted = null;
  setVisibility("visible");
  resetReorderingForTests();
  vi.useRealTimers();
});

describe("useClock", () => {
  it("updates a countdown exactly when it changes, not every second", () => {
    mounted = mount(<Countdown />);
    expect(mounted.container.textContent).toBe("2h 8m");
    selects.mockClear();

    advance(20_000);
    expect(mounted.container.textContent).toBe("2h 8m");
    advance(1);
    expect(mounted.container.textContent).toBe("2h 7m");

    // Ten minutes: about one wake-up per minute (plus the 30 s cap), never one per second.
    selects.mockClear();
    advance(10 * MINUTE);
    expect(mounted.container.textContent).toBe("1h 57m");
    expect(selects.mock.calls.length).toBeLessThanOrEqual(10 * 4);
    expect(vi.getTimerCount()).toBe(1);
  });

  it("stops while the window is hidden and catches up when it returns", () => {
    mounted = mount(<Countdown />);
    setVisibility("hidden");
    expect(vi.getTimerCount()).toBe(0);
    selects.mockClear();
    vi.setSystemTime(START + 30 * MINUTE);
    advance(MINUTE);
    expect(selects).not.toHaveBeenCalled();
    expect(mounted.container.textContent).toBe("2h 8m");

    setVisibility("visible");
    expect(mounted.container.textContent).toBe("1h 37m");
    expect(vi.getTimerCount()).toBe(1);
  });

  it("holds still during a drag and moves on once it ends", () => {
    mounted = mount(<Countdown />);
    act(() => beginReordering());
    advance(21_000);
    expect(mounted.container.textContent).toBe("2h 8m");
    act(() => endReordering());
    advance(2000);
    expect(mounted.container.textContent).toBe("2h 7m");
  });

  it("follows new inputs at once, even after a long sleep", () => {
    const other = new Date(START + 7 * 24 * 60 * MINUTE + 30 * MINUTE).toISOString();
    mounted = mount(<Countdown resetsAt={other} />);
    expect(mounted.container.textContent).toBe("7d");
    advance(25_000);
    mounted.rerender(<Countdown resetsAt={RESET_ISO} />);
    advance(0);
    expect(mounted.container.textContent).toBe("2h 7m");
  });

  it("does not update a page kept hidden, and catches up when it is shown", () => {
    const page = (paused: boolean) => (
      <ClockPausedContext.Provider value={paused}>
        <Countdown />
      </ClockPausedContext.Provider>
    );
    mounted = mount(page(true));
    selects.mockClear();
    advance(10 * MINUTE);
    expect(mounted.container.textContent).toBe("2h 8m");
    // Only the 30 s safety wake-ups, which call no selector.
    expect(selects).not.toHaveBeenCalled();

    mounted.rerender(page(false));
    advance(0);
    expect(mounted.container.textContent).toBe("1h 58m");
  });

  it("leaves no timer behind once nothing reads it", () => {
    mounted = mount(<Countdown />);
    mounted.unmount();
    mounted = null;
    expect(vi.getTimerCount()).toBe(0);
  });
});
