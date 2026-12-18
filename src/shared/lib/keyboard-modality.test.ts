// @vitest-environment happy-dom
import { afterEach, describe, expect, it } from "vitest";
import { watchKeyboardModality } from "./keyboard-modality";

let stop: (() => void) | null = null;
afterEach(() => {
  stop?.();
  stop = null;
});

const key = (name: string) => window.dispatchEvent(new KeyboardEvent("keydown", { key: name }));
const tap = () => window.dispatchEvent(new Event("pointerdown"));
const marked = () => document.documentElement.hasAttribute("data-keyboard-nav");

describe("watchKeyboardModality", () => {
  it("marks the page on Tab or an arrow key and clears it on the next tap", () => {
    stop = watchKeyboardModality();
    expect(marked()).toBe(false);
    key("Tab");
    expect(marked()).toBe(true);
    tap();
    expect(marked()).toBe(false);
    key("ArrowDown");
    expect(marked()).toBe(true);
  });

  it("ignores typing, so a field's keyboard does not bring the ring back", () => {
    stop = watchKeyboardModality();
    key("a");
    key("Enter");
    expect(marked()).toBe(false);
  });

  it("removes the mark and stops listening when stopped", () => {
    stop = watchKeyboardModality();
    key("Tab");
    stop();
    stop = null;
    expect(marked()).toBe(false);
    key("Tab");
    expect(marked()).toBe(false);
  });
});
