/** What a keyboard shortcut does. */
export type ShortcutAction =
  | "refreshAll"
  | "openSettings"
  | "cyclePages"
  | "addAccount"
  | "addGroup"
  | "goAccounts"
  | "goActivity";

export interface ShortcutKeyEvent {
  key: string;
  code?: string;
  ctrlKey: boolean;
  metaKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
  repeat?: boolean;
  isComposing?: boolean;
}

export interface ShortcutItem {
  action: ShortcutAction;
  key: string;
  keys: readonly string[];
  label: string;
}

/** The shortcuts, in the order they are listed in Settings. `key` is the lower-case `event.key`. */
export const SHORTCUTS: ReadonlyArray<ShortcutItem> = [
  { action: "addAccount", key: "n", keys: ["n", "a"], label: "Add an account" },
  { action: "addGroup", key: "g", keys: ["g"], label: "Add a group" },
  { action: "refreshAll", key: "r", keys: ["r"], label: "Refresh all accounts" },
  { action: "cyclePages", key: "s", keys: ["s"], label: "Cycle through the Dashboard, Usage and Settings pages" },
  { action: "goAccounts", key: "1", keys: ["1"], label: "Go to the Dashboard page" },
  { action: "goActivity", key: "2", keys: ["2"], label: "Go to the Usage page" },
  { action: "openSettings", key: ",", keys: [",", "3"], label: "Go to the Settings page" },
];

export function isMacPlatform(): boolean {
  return typeof navigator !== "undefined" && /Mac|iPhone|iPad/i.test(navigator.platform || navigator.userAgent);
}

/** "⌘R" on macOS, "Ctrl+R" elsewhere (for the refresh-all shortcut). */
export function shortcutLabel(key: string | readonly string[], mac: boolean): string {
  if (typeof key !== "string") {
    return key.map((k) => shortcutLabel(k, mac)).join(", ");
  }
  const shown = key.length === 1 ? key.toUpperCase() : key;
  return mac ? `⌘${shown}` : `Ctrl+${shown}`;
}

/**
 * The action for a key press, or null. The shortcut modifier is Cmd on macOS and Ctrl elsewhere, and
 * it must be the only modifier held, so combinations such as Ctrl+Shift+R or Alt+R are left alone.
 */
export function matchShortcut(event: ShortcutKeyEvent, mac: boolean): ShortcutAction | null {
  if (event.repeat || event.isComposing) return null;
  if (event.altKey || event.shiftKey) return null;
  const modifier = mac ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey;
  if (!modifier) return null;
  const key = event.key.toLowerCase();
  // A letter's physical key stands in only when the layout types something non-Latin there
  // (Cyrillic, Greek...). On a Latin layout the letter typed wins: on AZERTY the key in QWERTY's
  // A position types Q, and Cmd+Q must not open Add Account. Digits and the comma always fall
  // back, because AZERTY types & é " on the digits without Shift.
  const latinLetter = /^[a-z]$/.test(key);
  const codeKey = event.code?.startsWith("Key")
    ? latinLetter
      ? null
      : event.code.slice(3).toLowerCase()
    : event.code === "Comma"
      ? ","
      : event.code?.startsWith("Digit")
        ? event.code.slice(5)
        : null;
  return (
    SHORTCUTS.find(
      (shortcut) =>
        shortcut.keys.includes(key) || (codeKey !== null && shortcut.keys.includes(codeKey)),
    )?.action ?? null
  );
}
