import { isMobileDevice } from "./platform";

const KEYBOARD_HEIGHT_VAR = "--visual-keyboard-height";
/** Smaller viewport shrinkage than this is browser chrome (address bar), not a keyboard. */
const MIN_KEYBOARD_HEIGHT_PX = 100;
const FOCUS_IN_RECHECK_MS = 50;
const FOCUS_OUT_RECHECK_MS = 100;

export interface VirtualKeyboardWatcher {
  /** Re-evaluate immediately (e.g. when an input gains focus). */
  check: () => void;
  dispose: () => void;
}

function setKeyboardHeight(heightPx: number | null): void {
  const style = document.documentElement.style;
  if (heightPx === null) {
    // Writes to `style` feed the MutationObserver below, so only touch it when something changes.
    if (style.getPropertyValue(KEYBOARD_HEIGHT_VAR)) style.removeProperty(KEYBOARD_HEIGHT_VAR);
    return;
  }
  const value = `${heightPx}px`;
  if (style.getPropertyValue(KEYBOARD_HEIGHT_VAR) !== value) style.setProperty(KEYBOARD_HEIGHT_VAR, value);
}

/** One evaluation: updates `--visual-keyboard-height` and reports whether a keyboard is showing. */
function detectKeyboard(): boolean {
  if (!isMobileDevice()) {
    setKeyboardHeight(null);
    return false;
  }

  // 1. visualViewport shrinkage (standard across modern mobile browsers/WebViews)
  const vv = window.visualViewport;
  if (vv && window.innerHeight > 0) {
    const heightDiff = window.innerHeight - vv.height;
    if (heightDiff > MIN_KEYBOARD_HEIGHT_PX) {
      setKeyboardHeight(heightDiff);
      return true;
    }
  }
  setKeyboardHeight(null);

  // 2. Native Android IME class set by MainActivity
  return document.documentElement.classList.contains("keyboard-active");
}

// One set of listeners for the whole page, shared by every caller: each watcher used to add its
// own, and the first to stop cleared the keyboard height while the others still relied on it.
const subscribers = new Set<(open: boolean) => void>();
let stopListening: (() => void) | null = null;

function checkAll(): void {
  const open = detectKeyboard();
  for (const subscriber of [...subscribers]) subscriber(open);
}

function startListening(): () => void {
  const vv = window.visualViewport;
  vv?.addEventListener("resize", checkAll);
  vv?.addEventListener("scroll", checkAll);
  window.addEventListener("resize", checkAll);

  const observer = new MutationObserver(checkAll);
  observer.observe(document.documentElement, { attributes: true, attributeFilter: ["class", "style"] });

  const timers = new Set<number>();
  const recheckAfter = (ms: number) => () => {
    const id = window.setTimeout(() => {
      timers.delete(id);
      checkAll();
    }, ms);
    timers.add(id);
  };
  const handleFocusIn = recheckAfter(FOCUS_IN_RECHECK_MS);
  const handleFocusOut = recheckAfter(FOCUS_OUT_RECHECK_MS);
  window.addEventListener("focusin", handleFocusIn);
  window.addEventListener("focusout", handleFocusOut);

  return () => {
    vv?.removeEventListener("resize", checkAll);
    vv?.removeEventListener("scroll", checkAll);
    window.removeEventListener("resize", checkAll);
    window.removeEventListener("focusin", handleFocusIn);
    window.removeEventListener("focusout", handleFocusOut);
    observer.disconnect();
    timers.forEach((id) => window.clearTimeout(id));
    timers.clear();
  };
}

/**
 * Tracks the on-screen keyboard on mobile and keeps `--visual-keyboard-height`
 * in sync. `onChange` receives the current state after every re-evaluation.
 * All watchers share one set of listeners; the height is cleared when the last one stops.
 */
export function watchVirtualKeyboard(onChange: (open: boolean) => void): VirtualKeyboardWatcher {
  // Its own function, so two watchers with the same callback are still two.
  const subscriber = (open: boolean) => onChange(open);
  subscribers.add(subscriber);
  stopListening ??= startListening();
  onChange(detectKeyboard());

  let disposed = false;
  return {
    check: () => {
      if (!disposed) onChange(detectKeyboard());
    },
    dispose: () => {
      if (disposed) return;
      disposed = true;
      subscribers.delete(subscriber);
      if (subscribers.size > 0) return;
      stopListening?.();
      stopListening = null;
      setKeyboardHeight(null);
    },
  };
}
