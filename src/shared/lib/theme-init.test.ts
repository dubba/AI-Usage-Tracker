// @vitest-environment happy-dom
/// <reference types="node" />
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { afterEach, describe, expect, it } from "vitest";
import { STORAGE_KEYS } from "./storage";
import { resolveTheme, type ThemePreference } from "./theme";

const root = join(__dirname, "../../..");
const script = readFileSync(join(root, "public/theme-init.js"), "utf8");

afterEach(() => window.localStorage.clear());

describe("theme-init.js", () => {
  it.each<ThemePreference>(["dark", "oled", "light"])("sets the %s theme the app will resolve", (preference) => {
    window.localStorage.setItem(STORAGE_KEYS.theme, preference);
    new Function(script)();
    expect(document.documentElement.getAttribute("data-theme")).toBe(resolveTheme(preference, false));
  });

  it("falls back to dark for anything else", () => {
    window.localStorage.setItem(STORAGE_KEYS.theme, "sepia");
    new Function(script)();
    expect(document.documentElement.getAttribute("data-theme")).toBe("dark");
  });

  // Why the script can leave the accent color out: nothing is painted with it before React renders.
  it("runs on an empty page whose accent is set before the first render", () => {
    expect(readFileSync(join(root, "index.html"), "utf8")).toContain('<div id="root"></div>');
    const main = readFileSync(join(root, "src/app/main.tsx"), "utf8");
    expect(main.indexOf("initTheme();")).toBeGreaterThan(0);
    expect(main.indexOf("initTheme();")).toBeLessThan(main.indexOf("createRoot("));
  });
});
