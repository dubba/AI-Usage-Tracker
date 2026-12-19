// @vitest-environment happy-dom
import { act } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { mount, type Mounted } from "../../test-utils/react";
import { useVisibleInterval } from "./useVisibleInterval";

function Probe({ onTick, catchUp, enabled }: { onTick: () => void; catchUp?: boolean; enabled?: boolean }) {
  useVisibleInterval(onTick, 1000, { catchUp, enabled });
  return null;
}

function setVisibility(state: "hidden" | "visible") {
  Object.defineProperty(document, "visibilityState", { configurable: true, get: () => state });
  act(() => {
    document.dispatchEvent(new Event("visibilitychange"));
  });
}

let mounted: Mounted | null = null;
beforeEach(() => vi.useFakeTimers());
afterEach(() => {
  mounted?.unmount();
  mounted = null;
  setVisibility("visible");
  vi.useRealTimers();
});

describe("useVisibleInterval", () => {
  it("runs while visible and not at all while hidden", () => {
    const onTick = vi.fn();
    mounted = mount(<Probe onTick={onTick} />);
    vi.advanceTimersByTime(3000);
    expect(onTick).toHaveBeenCalledTimes(3);
    setVisibility("hidden");
    expect(vi.getTimerCount()).toBe(0);
    vi.advanceTimersByTime(10_000);
    expect(onTick).toHaveBeenCalledTimes(3);
    setVisibility("visible");
    expect(onTick).toHaveBeenCalledTimes(3);
    vi.advanceTimersByTime(1000);
    expect(onTick).toHaveBeenCalledTimes(4);
  });

  it("with catchUp, runs at once on return when an interval was missed", () => {
    const onTick = vi.fn();
    mounted = mount(<Probe onTick={onTick} catchUp />);
    setVisibility("hidden");
    vi.advanceTimersByTime(500);
    setVisibility("visible");
    expect(onTick).not.toHaveBeenCalled();
    setVisibility("hidden");
    vi.advanceTimersByTime(1500);
    setVisibility("visible");
    expect(onTick).toHaveBeenCalledTimes(1);
  });

  it("does nothing when disabled", () => {
    const onTick = vi.fn();
    mounted = mount(<Probe onTick={onTick} enabled={false} />);
    vi.advanceTimersByTime(5000);
    expect(onTick).not.toHaveBeenCalled();
    expect(vi.getTimerCount()).toBe(0);
  });
});
