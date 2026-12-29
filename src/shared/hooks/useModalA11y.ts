import { useEffect, useRef, type RefObject } from "react";
import { watchVirtualKeyboard } from "../lib/virtual-keyboard";
import { listen } from "../lib/listen";

const FOCUSABLE_SELECTOR = [
  "a[href]",
  "button:not([disabled])",
  "input:not([disabled])",
  "select:not([disabled])",
  "textarea:not([disabled])",
  "[tabindex]:not([tabindex='-1'])",
].join(", ");

/**
 * Every open dialog's container, oldest first. A dialog opened from another one (a confirmation
 * over its form) is a sibling in the page, and both listen for keys on the document, so without
 * this the one underneath also took Escape and Tab.
 */
const openDialogs: HTMLElement[] = [];

/** The open dialog that holds focus (the innermost, if one sits inside another), else the newest. */
function topDialog(): HTMLElement | undefined {
  const active = document.activeElement;
  const holding = openDialogs.filter((dialog) => active instanceof Node && dialog.contains(active));
  return holding.find((dialog) => !holding.some((other) => other !== dialog && dialog.contains(other)))
    ?? openDialogs[openDialogs.length - 1];
}

export function focusableElements(container: HTMLElement): HTMLElement[] {
  return Array.from(container.querySelectorAll<HTMLElement>(FOCUSABLE_SELECTOR)).filter(
    (element) => element.offsetParent !== null,
  );
}

/**
 * Keeps a Tab or Shift+Tab press inside `container`: past the last control it goes to the first, and
 * the other way round. From anything that is not one of its controls (the dialog itself, where
 * focus starts), Tab goes to the first and Shift+Tab to the last.
 */
export function trapTab(event: KeyboardEvent, container: HTMLElement): void {
  const items = focusableElements(container);
  const index = items.indexOf(document.activeElement as HTMLElement);
  if (items.length && index !== -1 && index !== (event.shiftKey ? 0 : items.length - 1)) return;
  event.preventDefault();
  items[event.shiftKey ? items.length - 1 : 0]?.focus({ preventScroll: true });
}

/**
 * Accessibility behavior shared by every modal dialog in the app:
 * - traps Tab / Shift+Tab within the dialog while it is open; with dialogs stacked, only the top one
 *   handles Tab and Escape
 * - closes on Escape (unless an inner dropdown menu is open; the dropdown
 *   consumes Escape to close itself first)
 * - moves focus into the dialog on open (to an element marked `data-autofocus`, else the dialog
 *   itself, so the first Tab reaches its first control) and restores it on close
 * - locks background scrolling by disabling body overflow
 *
 * `onRequestClose` should perform the modal's own close logic (including any
 * busy-state guards), since it is invoked for both Escape and programmatic use.
 */
export function useModalA11y(
  ref: RefObject<HTMLElement | null>,
  open: boolean,
  onRequestClose: () => void,
): void {
  // Keep the latest close callback so busy-state guards inside it are never
  // evaluated against a stale closure.
  const closeRef = useRef(onRequestClose);
  useEffect(() => {
    closeRef.current = onRequestClose;
  });

  useEffect(() => {
    if (!open) return;
    const container = ref.current;
    if (!container) return;

    const previousActiveElement = document.activeElement as HTMLElement | null;
    const previousOverflow = document.body.style.overflow;
    document.body.style.overflow = "hidden";
    openDialogs.push(container);

    if (!container.contains(document.activeElement)) {
      const candidates = focusableElements(container);
      // Focus starts on the dialog itself, as a screen reader announces it by its title, so the
      // first Tab reaches its first control and Enter or Space does nothing. A control marked
      // `data-autofocus` (a field to type in) comes first. A container that cannot take focus
      // (no tabindex) hands it to its first control.
      const autofocus = container.querySelector<HTMLElement>("[data-autofocus]:not([disabled])");
      const initial =
        autofocus ?? (container.hasAttribute("tabindex") ? container : (candidates[0] ?? container));
      // No ring on opening: the dialog draws none, and a touch screen has no keyboard to need one
      // (the browser draws one for focus moved by script; it showed as a box round the first
      // button on the phones). A field to type in shows its own focus.
      const touch = window.matchMedia?.("(pointer: coarse)").matches ?? false;
      initial.focus(touch || initial === container ? { preventScroll: true, focusVisible: false } : { preventScroll: true });
    }

    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape" && event.key !== "Tab") return;
      if (topDialog() !== container) return;
      if (event.key === "Escape") {
        // An open dropdown inside the dialog closes itself on Escape; the
        // modal must not close in the same key press.
        if (container.querySelector(".custom-dropdown-container.open")) return;
        event.preventDefault();
        event.stopPropagation();
        closeRef.current();
        return;
      }

      if (!container.contains(document.activeElement)) {
        event.preventDefault();
        focusableElements(container)[0]?.focus({ preventScroll: true });
        return;
      }
      trapTab(event, container);
    };

    const backdrop = container.closest<HTMLElement>(".modal-backdrop");

    const keyboard = watchVirtualKeyboard((keyboardOpen) => {
      container.classList.toggle("keyboard-open", keyboardOpen);
      backdrop?.classList.toggle("keyboard-open", keyboardOpen);
    });

    const handleFocusIn = (event: FocusEvent) => {
      const target = event.target as HTMLElement | null;
      if (!target || !container.contains(target)) return;
      if (target.matches("input:not([type='checkbox']):not([type='radio']):not([type='button']):not([type='submit']):not([type='reset']), textarea, [contenteditable='true']")) {
        keyboard.check();
        window.setTimeout(() => {
          target.scrollIntoView({ block: "nearest", behavior: "smooth" });
        }, 120);
      }
    };

    const stop = listen([container, "focusin", handleFocusIn], [document, "keydown", handleKeyDown, { capture: true }]);
    return () => {
      keyboard.dispose();
      container.classList.remove("keyboard-open");
      backdrop?.classList.remove("keyboard-open");
      stop();
      const index = openDialogs.indexOf(container);
      if (index !== -1) openDialogs.splice(index, 1);
      document.body.style.overflow = previousOverflow;
      if (previousActiveElement?.isConnected) {
        previousActiveElement.focus({ preventScroll: true });
      }
    };
  }, [open, ref]);
}
