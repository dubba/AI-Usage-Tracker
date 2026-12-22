import { isMobileDevice } from "../../shared/lib/platform";
import { hasTauriBridge } from "../../shared/lib/tauri-env";

/** The window's own minimum size in `tauri.conf.json` (`minWidth`, `minHeight`); keep them in step. */
export const CONFIG_MIN_WINDOW_WIDTH = 960;
export const CONFIG_MIN_WINDOW_HEIGHT = 680;

/** The window's minimum width: room for the sidebar and the account cards, never under the configured one. */
export function windowMinWidth(sidebarWidth: number, mainMin: number | null): number {
  if (mainMin === null) return CONFIG_MIN_WINDOW_WIDTH;
  return Math.max(CONFIG_MIN_WINDOW_WIDTH, Math.ceil(sidebarWidth + mainMin));
}

let applied: number | null = null;

/**
 * Changes this small are measuring noise (fractional widths rounded up), not a card that needs more
 * room; `measureMainMinWidth` already adds a 2px margin that absorbs them. Applying them did harm: on
 * macOS a minimum above the window's width widens the window from its left edge, so while the left
 * edge was dragged against the minimum, each 1px rise pushed the whole window right.
 */
const MIN_WIDTH_JITTER_PX = 2;

/**
 * Stops the desktop window from being made narrower than the sidebar plus the room the account
 * cards need on one line (`measureMainMinWidth`), so narrowing the window never wraps a card's
 * header. Phones and tablets have no window to resize.
 */
export function keepWindowWideEnough(sidebarWidth: number, mainMin: number | null) {
  // Without the bridge this is not the app window (tests, a browser preview).
  if (isMobileDevice() || !hasTauriBridge()) return;
  const width = windowMinWidth(sidebarWidth, mainMin);
  if (applied !== null && Math.abs(width - applied) <= MIN_WIDTH_JITTER_PX) return;
  applied = width;
  void setMinWidth(width).catch(() => {
    applied = null;
  });
}

/** The window API is loaded when it is first needed, as in `theme.ts`; the page itself starts without it. */
async function setMinWidth(width: number): Promise<void> {
  const { getCurrentWindow, LogicalSize } = await import("@tauri-apps/api/window");
  await getCurrentWindow().setMinSize(new LogicalSize(width, CONFIG_MIN_WINDOW_HEIGHT));
}
