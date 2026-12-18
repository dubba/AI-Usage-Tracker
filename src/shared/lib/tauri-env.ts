/**
 * True inside the app's WebView, or in a test that installed Tauri's IPC mock. Plain unit tests
 * and the browser benchmark without a mock have no bridge, so best-effort window calls (title bar
 * color, window theme) are skipped there instead of failing and logging.
 */
export function hasTauriBridge(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}
