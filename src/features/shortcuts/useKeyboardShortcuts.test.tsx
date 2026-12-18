// @vitest-environment happy-dom
import { act } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { mount, type Mounted } from "../../test-utils/react";
import type { ShortcutAction } from "./shortcuts";
import { useKeyboardShortcuts } from "./useKeyboardShortcuts";

function Probe({ enabled, handlers }: { enabled: boolean; handlers: Record<ShortcutAction, () => void> }) {
  useKeyboardShortcuts(enabled, handlers);
  return null;
}

const makeHandlers = () => ({
  refreshAll: vi.fn(),
  openSettings: vi.fn(),
  addAccount: vi.fn(),
  addGroup: vi.fn(),
  cyclePages: vi.fn(),
  goAccounts: vi.fn(),
  goActivity: vi.fn(),
});

function press(key: string, init: KeyboardEventInit = { ctrlKey: true }): KeyboardEvent {
  const event = new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true, ...init });
  act(() => {
    window.dispatchEvent(event);
  });
  return event;
}

describe("useKeyboardShortcuts", () => {
  let mounted: Mounted | null = null;
  afterEach(() => {
    mounted?.unmount();
    mounted = null;
    document.body.innerHTML = "";
  });

  it("runs the action and stops the browser default", () => {
    const handlers = makeHandlers();
    mounted = mount(<Probe enabled handlers={handlers} />);
    const event = press("r");
    expect(handlers.refreshAll).toHaveBeenCalledTimes(1);
    expect(event.defaultPrevented).toBe(true);
    press(",");
    press("n");
    press("g");
    expect(handlers.addGroup).toHaveBeenCalledTimes(1);
    expect(handlers.openSettings).toHaveBeenCalledTimes(1);
    expect(handlers.addAccount).toHaveBeenCalledTimes(1);
  });

  it("does nothing when disabled", () => {
    const handlers = makeHandlers();
    mounted = mount(<Probe enabled={false} handlers={handlers} />);
    const event = press("r");
    expect(handlers.refreshAll).not.toHaveBeenCalled();
    expect(event.defaultPrevented).toBe(false);
  });

  it("does nothing while a dialog is open", () => {
    const handlers = makeHandlers();
    mounted = mount(<Probe enabled handlers={handlers} />);
    const dialog = document.createElement("div");
    dialog.setAttribute("aria-modal", "true");
    document.body.appendChild(dialog);
    press("r");
    press("n");
    expect(handlers.refreshAll).not.toHaveBeenCalled();
    expect(handlers.addAccount).not.toHaveBeenCalled();
    dialog.remove();
    press("r");
    expect(handlers.refreshAll).toHaveBeenCalledTimes(1);
  });

  it("does nothing while a menu or a dropdown list is open", () => {
    const handlers = makeHandlers();
    mounted = mount(<Probe enabled handlers={handlers} />);
    for (const role of ["menu", "listbox"]) {
      const open = document.createElement("div");
      open.setAttribute("role", role);
      document.body.appendChild(open);
      const event = press("r");
      expect(handlers.refreshAll).not.toHaveBeenCalled();
      expect(event.defaultPrevented).toBe(false);
      open.remove();
    }
    press("r");
    expect(handlers.refreshAll).toHaveBeenCalledTimes(1);
  });

  it("always calls the latest handlers", () => {
    const first = makeHandlers();
    const second = makeHandlers();
    mounted = mount(<Probe enabled handlers={first} />);
    mounted.rerender(<Probe enabled handlers={second} />);
    press("r");
    expect(first.refreshAll).not.toHaveBeenCalled();
    expect(second.refreshAll).toHaveBeenCalledTimes(1);
  });

  it("ignores keys without the modifier", () => {
    const handlers = makeHandlers();
    mounted = mount(<Probe enabled handlers={handlers} />);
    press("r", {});
    expect(handlers.refreshAll).not.toHaveBeenCalled();
  });

  it("adds an account on 'n' and 'a'; 'd' does nothing", () => {
    const handlers = makeHandlers();
    mounted = mount(<Probe enabled handlers={handlers} />);
    press("n");
    expect(handlers.addAccount).toHaveBeenCalledTimes(1);
    const eventA = press("a");
    expect(handlers.addAccount).toHaveBeenCalledTimes(2);
    expect(eventA.defaultPrevented).toBe(true);
    const eventD = press("d");
    expect(handlers.addAccount).toHaveBeenCalledTimes(2);
    expect(eventD.defaultPrevented).toBe(false);
  });

  it("uses ',' for Settings and 's' to cycle the pages", () => {
    const handlers = makeHandlers();
    mounted = mount(<Probe enabled handlers={handlers} />);
    press(",");
    expect(handlers.openSettings).toHaveBeenCalledTimes(1);
    press("s");
    expect(handlers.cyclePages).toHaveBeenCalledTimes(1);
    expect(handlers.openSettings).toHaveBeenCalledTimes(1);
    const event = press("4");
    expect(handlers.openSettings).toHaveBeenCalledTimes(1);
    expect(event.defaultPrevented).toBe(false);
  });

  it("goes to the Dashboard, Usage and Settings on 1, 2 and 3, and leaves U alone", () => {
    const handlers = makeHandlers();
    mounted = mount(<Probe enabled handlers={handlers} />);
    expect(press("u").defaultPrevented).toBe(false);
    const one = press("1");
    press("2");
    press("3");
    expect(one.defaultPrevented).toBe(true);
    expect(handlers.goAccounts).toHaveBeenCalledTimes(1);
    expect(handlers.goActivity).toHaveBeenCalledTimes(1);
    expect(handlers.openSettings).toHaveBeenCalledTimes(1);
  });

  it("does not intercept shortcuts while typing in editable fields", () => {
    const handlers = makeHandlers();
    mounted = mount(<Probe enabled handlers={handlers} />);
    const input = document.createElement("input");
    document.body.appendChild(input);
    input.focus();

    const event = new KeyboardEvent("keydown", { key: "a", ctrlKey: true, bubbles: true, cancelable: true });
    act(() => {
      input.dispatchEvent(event);
    });

    // Select all keeps working in a field.
    expect(handlers.addAccount).not.toHaveBeenCalled();
    expect(event.defaultPrevented).toBe(false);
    input.remove();
  });

  it("does not intercept shortcuts while focused in a child of contenteditable", () => {
    const handlers = makeHandlers();
    mounted = mount(<Probe enabled handlers={handlers} />);
    const editable = document.createElement("div");
    editable.contentEditable = "true";
    const span = document.createElement("span");
    editable.appendChild(span);
    document.body.appendChild(editable);
    span.focus();

    const event = new KeyboardEvent("keydown", { key: "a", ctrlKey: true, bubbles: true, cancelable: true });
    act(() => {
      span.dispatchEvent(event);
    });

    expect(handlers.addAccount).not.toHaveBeenCalled();
    expect(event.defaultPrevented).toBe(false);
    editable.remove();
  });
});
