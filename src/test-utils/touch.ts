import { afterEach } from "vitest";

/** One finger's event at a place on the screen. */
export function touchEvent(type: string, target: Element, clientX: number, clientY: number): TouchEvent {
  const touch = { clientX, clientY, identifier: 0, target } as unknown as Touch;
  const down = type === "touchend" || type === "touchcancel" ? [] : [touch];
  return new TouchEvent(type, { bubbles: true, cancelable: true, touches: down, targetTouches: down, changedTouches: [touch] });
}

/** Lets the tests of this file or `describe` turn the window into a phone's; it is put back after each. */
export function phoneTouchScreen(): () => void {
  const set = (name: string, value: unknown) => Object.defineProperty(window, name, { value, writable: true, configurable: true });
  const width = window.innerWidth;
  const hadTouch = "ontouchstart" in window;
  afterEach(() => {
    set("innerWidth", width);
    if (!hadTouch) delete (window as { ontouchstart?: unknown }).ontouchstart;
  });
  return () => {
    set("innerWidth", 400);
    set("ontouchstart", {});
  };
}

export const USER_AGENTS = {
  android: "Mozilla/5.0 (Linux; Android 14)",
  iphone: "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X)",
  linux: "Mozilla/5.0 (X11; Linux x86_64)",
  mac: "Mozilla/5.0 (Macintosh)",
  windows: "Mozilla/5.0 (Windows NT 10.0; Win64; x64)",
};

/** What the app takes this device for, until the next call. */
export function pretendToBe(device: keyof typeof USER_AGENTS): void {
  Object.defineProperty(navigator, "userAgent", { value: USER_AGENTS[device], configurable: true });
}
