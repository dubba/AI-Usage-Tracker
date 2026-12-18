/**
 * Marks the page while it is being used from a keyboard, so touch screens can show the focus ring
 * only then. A phone never presses Tab, and focus the app moves by script must not draw a ring
 * there; an iPad or a touchscreen laptop with a keyboard does press Tab, and its user needs to see
 * where focus is. The mark (`data-keyboard-nav` on the root element) is set by Tab and the arrow
 * keys and cleared by the next tap, click or pen press.
 */
const NAVIGATION_KEYS = new Set(["Tab", "ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight", "Home", "End"]);

export function watchKeyboardModality(root: HTMLElement = document.documentElement): () => void {
  const onKeyDown = (event: KeyboardEvent) => {
    if (NAVIGATION_KEYS.has(event.key)) root.dataset.keyboardNav = "";
  };
  const onPointerDown = () => {
    delete root.dataset.keyboardNav;
  };
  window.addEventListener("keydown", onKeyDown, true);
  window.addEventListener("pointerdown", onPointerDown, true);
  return () => {
    window.removeEventListener("keydown", onKeyDown, true);
    window.removeEventListener("pointerdown", onPointerDown, true);
    delete root.dataset.keyboardNav;
  };
}
