// @vitest-environment happy-dom
import { expect, it, vi } from "vitest";
import { listen } from "./listen";

it("adds every listener, skips a missing target, and removes them all at once", () => {
  const onKey = vi.fn();
  const onMove = vi.fn();
  const stop = listen([window, "keydown keyup", onKey, { capture: true }], [undefined, "resize", onMove], [document, "pointermove", onMove]);
  const fire = () => {
    window.dispatchEvent(new Event("keydown"));
    window.dispatchEvent(new Event("keyup"));
    document.dispatchEvent(new Event("pointermove"));
  };
  fire();
  expect(onKey).toHaveBeenCalledTimes(2);
  expect(onMove).toHaveBeenCalledTimes(1);
  stop();
  fire();
  expect(onKey).toHaveBeenCalledTimes(2);
  expect(onMove).toHaveBeenCalledTimes(1);
});
