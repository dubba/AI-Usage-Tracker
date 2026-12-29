import { bridgeApi } from "./api";
import { logIgnored } from "./log";
import { createPreferenceStore } from "./preference-store";
import { STORAGE_KEYS } from "./storage";
import { hasTauriBridge } from "./tauri-env";
import type { ResolvedTheme } from "./theme";

/** The app's default accent color (`--purple-fill` in `src/styles/tokens.css`). */
export const DEFAULT_ACCENT_COLOR = "#6d3bd7";

const HEX_COLOR_RE = /^#[0-9a-f]{6}$/;

/** Lowercase `#rrggbb` validation; rejects short hex, alpha, or arbitrary CSS values. */
export function normalizeAccentColor(value: unknown): string | null {
  if (typeof value !== "string") return null;
  const trimmed = value.trim().toLowerCase();
  return HEX_COLOR_RE.test(trimmed) ? trimmed : null;
}

export function isAccentColor(value: unknown): value is string {
  return typeof value === "string" && HEX_COLOR_RE.test(value);
}

export type Rgb = [number, number, number];
type Hsl = [number, number, number];

export function hexToRgb(hex: string): Rgb {
  return [
    Number.parseInt(hex.slice(1, 3), 16),
    Number.parseInt(hex.slice(3, 5), 16),
    Number.parseInt(hex.slice(5, 7), 16),
  ];
}

function clampByte(n: number): number {
  return Math.max(0, Math.min(255, Math.round(n)));
}

export function rgbToHex([r, g, b]: Rgb): string {
  return `#${[r, g, b].map((v) => clampByte(v).toString(16).padStart(2, "0")).join("")}`;
}

function rgbTriplet([r, g, b]: Rgb): string {
  return `${clampByte(r)} ${clampByte(g)} ${clampByte(b)}`;
}

/** Hue in degrees of an RGB color in `[0, 1]`, given its largest channel and its chroma `d` (above 0). */
export function hueOf([r, g, b]: Rgb, max: number, d: number): number {
  let sector = (r - g) / d + 4;
  if (max === r) sector = (g - b) / d + (g < b ? 6 : 0);
  else if (max === g) sector = (b - r) / d + 2;
  return sector * 60;
}

/** The RGB color with hue `h`, chroma `c` and darkest channel `m` (`c` and `m` in `[0, 1]`), unrounded. */
export function rgbFromHue(h: number, c: number, m: number): Rgb {
  const hn = ((h % 360) + 360) % 360;
  const x = c * (1 - Math.abs(((hn / 60) % 2) - 1));
  const sectors: Rgb[] = [[c, x, 0], [x, c, 0], [0, c, x], [0, x, c], [x, 0, c], [c, 0, x]];
  return sectors[Math.floor(hn / 60)].map((v) => (v + m) * 255) as Rgb;
}

function rgbToHsl([r, g, b]: Rgb): Hsl {
  const rn = r / 255;
  const gn = g / 255;
  const bn = b / 255;
  const max = Math.max(rn, gn, bn);
  const min = Math.min(rn, gn, bn);
  const l = (max + min) / 2;
  if (max === min) return [0, 0, l];
  const d = max - min;
  const s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
  return [hueOf([rn, gn, bn], max, d), s, l];
}

function hslToRgb([h, s, l]: Hsl): Rgb {
  const sc = Math.max(0, Math.min(1, s));
  const lc = Math.max(0, Math.min(1, l));
  const c = (1 - Math.abs(2 * lc - 1)) * sc;
  return rgbFromHue(h, c, lc - c / 2).map(clampByte) as Rgb;
}

function relativeLuminance([r, g, b]: Rgb): number {
  const channel = (v: number) => {
    const n = v / 255;
    return n <= 0.03928 ? n / 12.92 : ((n + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b);
}

export function contrastRatio(a: Rgb, b: Rgb): number {
  const la = relativeLuminance(a);
  const lb = relativeLuminance(b);
  const hi = Math.max(la, lb);
  const lo = Math.min(la, lb);
  return (hi + 0.05) / (lo + 0.05);
}

/** Picks a tinted light or dark foreground that maximizes contrast against `fillHex`. */
export function contrastingTextOnFill(fillHex: string): string {
  const fillRgb = hexToRgb(fillHex);
  const [h, s] = rgbToHsl(fillRgb);
  const light = hslToRgb([h, Math.min(s, 0.3), 0.99]);
  const dark = hslToRgb([h, Math.min(s, 0.35), 0.05]);
  return contrastRatio(fillRgb, light) >= contrastRatio(fillRgb, dark) ? rgbToHex(light) : rgbToHex(dark);
}

/** Adjusts lightness in `direction` (+1 lighter, -1 darker) until `minRatio` vs `bg` is met. */
function ensureContrast(
  h: number,
  s: number,
  startL: number,
  bg: Rgb,
  minRatio: number,
  direction: 1 | -1,
): Rgb {
  let l = Math.max(0.05, Math.min(0.96, startL));
  let rgb = hslToRgb([h, s, l]);
  for (let step = 0; step < 30 && contrastRatio(rgb, bg) < minRatio; step += 1) {
    l = Math.max(0.05, Math.min(0.96, l + direction * 0.03));
    rgb = hslToRgb([h, s, l]);
  }
  return rgb;
}

/** The 15 `--purple-*` tokens in `tokens.css` that control the app's accent color. */
export const ACCENT_CSS_TOKENS = [
  "--purple-fill",
  "--purple-fill-hover",
  "--purple-fill-line",
  "--purple-fill-rgb",
  "--purple-on-fill",
  "--purple-accent",
  "--purple-accent-rgb",
  "--purple-text",
  "--purple-text-rgb",
  "--purple-on-text",
  "--purple-ink",
  "--purple-chip",
  "--purple-chip-active",
  "--purple-surface",
  "--purple-surface-active",
] as const;

export type AccentCssToken = (typeof ACCENT_CSS_TOKENS)[number];

const DARK_CARD_BG: Rgb = [28, 27, 27]; // --obsidian-surface-low (#1c1b1b)
const LIGHT_CARD_BG: Rgb = [255, 255, 255]; // --obsidian-surface-low (#ffffff)

/**
 * Derives the complete accent token set for a given `#rrggbb` base fill and resolved theme,
 * keeping labels, borders, surfaces, and focus rings WCAG-legible across dark, OLED, and light themes.
 */
export function deriveAccentTokens(hex: string, theme: ResolvedTheme): Record<AccentCssToken, string> {
  const fillRgb = hexToRgb(hex);
  const [h, s, l] = rgbToHsl(fillRgb);
  const isLight = theme === "light";

  const hoverDelta = l > 0.62 ? -0.08 : 0.08;
  const lineDelta = l > 0.62 ? -0.15 : 0.16;
  const fillHoverRgb = hslToRgb([h, Math.min(1, s * 1.02), Math.max(0.12, Math.min(0.92, l + hoverDelta))]);
  const fillLineRgb = hslToRgb([h, Math.min(1, s * 0.96), Math.max(0.18, Math.min(0.95, l + lineDelta))]);

  let accentRgb: Rgb;
  let textRgb: Rgb;
  let inkRgb: Rgb;
  let chipRgb: Rgb;
  let chipActiveRgb: Rgb;
  let surfaceRgb: Rgb;
  let surfaceActiveRgb: Rgb;
  if (isLight) {
    const accentSat = s > 0.08 ? Math.max(s, 0.58) : s;
    accentRgb = ensureContrast(h, accentSat, Math.min(l, 0.48), LIGHT_CARD_BG, 4.5, -1);
    surfaceRgb = hslToRgb([h, Math.min(s, 0.52), 0.94]);
    surfaceActiveRgb = hslToRgb([h, Math.min(s, 0.56), 0.89]);
    textRgb = ensureContrast(h, accentSat, Math.min(l, 0.44), surfaceRgb, 4.5, -1);
    inkRgb = ensureContrast(h, Math.min(s, 0.65), 0.28, LIGHT_CARD_BG, 7, -1);
    chipRgb = ensureContrast(h, Math.min(s, 0.65), 0.3, LIGHT_CARD_BG, 6.5, -1);
    chipActiveRgb = ensureContrast(h, Math.min(s, 0.68), 0.26, LIGHT_CARD_BG, 7, -1);
  } else {
    const accentSat = s > 0.08 ? Math.min(1, Math.max(s, 0.65)) : s;
    accentRgb = ensureContrast(h, accentSat, Math.max(l, 0.68), DARK_CARD_BG, 4.5, 1);
    surfaceRgb = hslToRgb([h, Math.min(s, 0.28), 0.18]);
    surfaceActiveRgb = hslToRgb([h, Math.min(s, 0.36), 0.23]);
    textRgb = ensureContrast(h, Math.min(s, 0.85), 0.84, surfaceRgb, 7, 1);
    inkRgb = hslToRgb([h, Math.min(s, 0.45), 0.97]);
    chipRgb = hslToRgb([h, Math.min(s, 0.85), 0.89]);
    chipActiveRgb = hslToRgb([h, Math.min(s, 0.85), 0.81]);
  }

  return {
    "--purple-fill": hex,
    "--purple-fill-hover": rgbToHex(fillHoverRgb),
    "--purple-fill-line": rgbToHex(fillLineRgb),
    "--purple-fill-rgb": rgbTriplet(fillRgb),
    "--purple-on-fill": contrastingTextOnFill(hex),
    "--purple-accent": rgbToHex(accentRgb),
    "--purple-accent-rgb": rgbTriplet(accentRgb),
    "--purple-text": rgbToHex(textRgb),
    "--purple-text-rgb": rgbTriplet(textRgb),
    "--purple-on-text": contrastingTextOnFill(rgbToHex(textRgb)),
    "--purple-ink": rgbToHex(inkRgb),
    "--purple-chip": rgbToHex(chipRgb),
    "--purple-chip-active": rgbToHex(chipActiveRgb),
    "--purple-surface": rgbToHex(surfaceRgb),
    "--purple-surface-active": rgbToHex(surfaceActiveRgb),
  };
}

const store = createPreferenceStore<string>(STORAGE_KEYS.accentColor, DEFAULT_ACCENT_COLOR, isAccentColor);

export const readAccentColor = store.readStored;
export const getAccentColor = store.get;
export const subscribeAccentColor = store.subscribe;

function currentResolvedTheme(): ResolvedTheme {
  if (typeof document === "undefined") return "dark";
  const attr = document.documentElement.getAttribute("data-theme");
  if (attr === "light" || attr === "oled") return attr;
  return "dark";
}

/** Applies the current accent color tokens to `document.documentElement` for `resolvedTheme`. */
export function applyAccentColorToDocument(resolvedTheme: ResolvedTheme = currentResolvedTheme()): void {
  if (typeof document === "undefined") return;
  const style = document.documentElement.style;
  const hex = store.get();
  if (hex === DEFAULT_ACCENT_COLOR) {
    for (const token of ACCENT_CSS_TOKENS) style.removeProperty?.(token);
    return;
  }
  const tokens = deriveAccentTokens(hex, resolvedTheme);
  for (const token of ACCENT_CSS_TOKENS) {
    style.setProperty(token, tokens[token]);
  }
}

async function applyAccentColorToWindow(): Promise<void> {
  if (!hasTauriBridge()) return;
  try {
    await bridgeApi.setTitleBarColor(store.get());
  } catch (cause) {
    // Mobile, secondary windows without the command, and test environments have no title bar to set.
    logIgnored("window title bar color", cause);
  }
}

// Keep the document CSS tokens in sync before any component listener runs.
store.subscribe(() => applyAccentColorToDocument());

/** Saves the accent color, applies it to the page and desktop title bar, and syncs other windows. */
export function setAccentColor(next: string): void {
  const normalized = normalizeAccentColor(next);
  if (!normalized) return;
  store.set(normalized);
  void applyAccentColorToWindow();
}

/** Loads the saved accent color, applies it, and follows updates from other windows. */
export function initAccentColor(resolvedTheme?: ResolvedTheme): void {
  store.refresh();
  applyAccentColorToDocument(resolvedTheme);
  void applyAccentColorToWindow();
  store.followOtherWindows();
}
