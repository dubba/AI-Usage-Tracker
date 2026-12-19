/** Locale-aware formatting helpers. `locale` defaults to the user's locale; tests pass one explicitly. */

// Building an `Intl` formatter costs far more than using one, and the dashboard formats on every
// clock change, so each locale and option set is built once. The cache is cleared when the system
// language changes, since "no locale" then means a different one.
const dateFormatters = new Map<string, Intl.DateTimeFormat>();
const pluralRules = new Map<string, Intl.PluralRules>();
const clockStyles = new Map<string, ClockStyle>();

type ClockStyle = { compactEnglish: boolean; is24Hour: boolean };

if (typeof window !== "undefined") {
  window.addEventListener("languagechange", clearFormatterCache);
}

/** Forgets every cached formatter. Runs when the system language changes; tests call it too. */
export function clearFormatterCache(): void {
  dateFormatters.clear();
  pluralRules.clear();
  clockStyles.clear();
}

function localeKey(locale: string | string[] | undefined): string {
  return Array.isArray(locale) ? locale.join(",") : (locale ?? "");
}

/** A cached `Intl.DateTimeFormat`; the same as `date.toLocaleString(locale, options)`. */
export function dateFormatter(
  locale: string | string[] | undefined,
  options: Intl.DateTimeFormatOptions,
): Intl.DateTimeFormat {
  const key = `${localeKey(locale)}|${JSON.stringify(options)}`;
  let formatter = dateFormatters.get(key);
  if (!formatter) {
    formatter = new Intl.DateTimeFormat(locale, options);
    dateFormatters.set(key, formatter);
  }
  return formatter;
}

function clockStyle(locale: string | undefined): ClockStyle {
  const key = localeKey(locale);
  let style = clockStyles.get(key);
  if (!style) {
    const resolved = dateFormatter(locale, { hour: "numeric" }).resolvedOptions();
    const hourCycle = resolved.hourCycle;
    const twelveHour = hourCycle === "h12" || hourCycle === "h11";
    style = {
      compactEnglish: twelveHour && new Intl.Locale(resolved.locale).language === "en",
      is24Hour: hourCycle === "h23" || hourCycle === "h24",
    };
    clockStyles.set(key, style);
  }
  return style;
}

/** Plural forms for `formatCount` when counting accounts. */
export const ACCOUNT_FORMS = { one: "account", other: "accounts" };

/** "1 account" / "2 accounts", choosing the form with the locale's plural rules. */
export function formatCount(
  count: number,
  forms: { one: string; other: string },
  locale?: string,
): string {
  const key = localeKey(locale);
  let rules = pluralRules.get(key);
  if (!rules) {
    rules = new Intl.PluralRules(locale);
    pluralRules.set(key, rules);
  }
  const category = rules.select(count);
  return `${count} ${category === "one" ? forms.one : forms.other}`;
}

export function formatMonthDay(date: Date, locale?: string): string {
  return dateFormatter(locale, { month: "short", day: "numeric" }).format(date);
}

/**
 * Clock time in the user's own convention. English 12-hour locales keep the
 * app's compact style ("2:34a", "12:07p"); everything else uses the locale's
 * standard time format, which also honors 24-hour locales ("14:34").
 */
export function formatClockTime(date: Date, locale?: string): string {
  const style = clockStyle(locale);
  if (style.compactEnglish) {
    const hour12 = date.getHours() % 12 || 12;
    const minutes = String(date.getMinutes()).padStart(2, "0");
    return `${hour12}:${minutes}${date.getHours() < 12 ? "a" : "p"}`;
  }
  return dateFormatter(locale, { hour: style.is24Hour ? "2-digit" : "numeric", minute: "2-digit" }).format(date);
}

/**
 * The reset date as an account card shows it after the countdown: "Today @ 2:29p" on the day of
 * `now`, otherwise the short weekday and date, "Wed, Nov 18 @ 4:00a". `now` is a parameter so a
 * card re-renders past midnight with the right word.
 */
export function formatResetAtDay(
  value: string | null | undefined,
  now: number = Date.now(),
  locale?: string,
): string | null {
  if (!value) return null;
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return null;
  const day = date.toDateString() === new Date(now).toDateString()
    ? "Today"
    : `${dateFormatter(locale, { weekday: "short" }).format(date)}, ${formatMonthDay(date, locale)}`;
  return `${day} @ ${formatClockTime(date, locale)}`;
}

export function formatRemainingDuration(remainingMs: number): string | null {
  if (!Number.isFinite(remainingMs) || remainingMs <= 0) return null;
  const totalMinutes = Math.floor(remainingMs / 60_000);
  if (totalMinutes === 0) {
    const totalSeconds = Math.max(1, Math.floor(remainingMs / 1000));
    if (totalSeconds >= 45) return "45s";
    if (totalSeconds >= 30) return "30s";
    if (totalSeconds >= 15) return "15s";
    return "5s";
  }
  const days = Math.floor(totalMinutes / (24 * 60));
  const hours = Math.floor((totalMinutes % (24 * 60)) / 60);
  const minutes = totalMinutes % 60;

  if (days > 0) {
    return hours === 0 ? `${days}d` : `${days}d ${hours}h`;
  }
  if (hours > 0) {
    return `${hours}h ${minutes}m`;
  }
  return `${minutes}m`;
}

/** "just now", "5m ago", "3h ago", "2d ago" for a duration that has passed. */
export function formatElapsed(elapsedMs: number): string {
  const minutes = Math.floor(Math.max(0, elapsedMs) / 60_000);
  if (minutes < 1) return "just now";
  if (minutes < 60) return `${minutes}m ago`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return `${hours}h ago`;
  return `${Math.floor(hours / 24)}d ago`;
}

export function formatUpdatedAt(value: string | null | undefined, now = Date.now()): string | null {
  if (!value) return null;
  const then = new Date(value).getTime();
  if (!Number.isFinite(then)) return null;
  return `Updated ${formatElapsed(now - then)}`;
}

/** Time left until a reset ("2h 8m"), capped just under the window length; null once it has passed. */
export function resetCountdown(
  value: string | null | undefined,
  now: number = Date.now(),
  windowSeconds?: number | null,
): string | null {
  if (!value) return null;
  const resetAt = new Date(value).getTime();
  if (!Number.isFinite(resetAt)) return null;
  let remainingMs = resetAt - now;
  if (windowSeconds && remainingMs >= windowSeconds * 1000) {
    remainingMs = windowSeconds * 1000 - 1;
  }
  return formatRemainingDuration(remainingMs);
}

export function formatAlertTime(timestamp: number): string {
  const date = new Date(timestamp);
  return dateFormatter([], { hour: "numeric", minute: "2-digit" }).format(date);
}
