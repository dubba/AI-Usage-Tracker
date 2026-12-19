import { createContext, useCallback, useContext, useLayoutEffect, useRef, useSyncExternalStore } from "react";
import { isReordering } from "../lib/reorder-activity";

/**
 * When the value a `useClock` selector returns can next change, as a time in milliseconds
 * (`Infinity` for never). Helpers for the usual labels are in `clock-boundaries.ts`.
 */
export type NextChange = (nowMs: number) => number;

/**
 * The longest the clock sleeps. It bounds how old the shared time can be when a component renders
 * for another reason (new data, another group) between wake-ups; such a render is corrected at once
 * anyway (see `track`).
 */
const MAX_SLEEP_MS = 30_000;
/** While an item is being dragged the screen holds still; the clock looks again this much later. */
const REORDER_RETRY_MS = 1000;
/** A selector whose next change is unknown or already past is looked at again after this long. */
const FALLBACK_MS = 1000;

/**
 * True inside a page that is kept but hidden (see `App`): its clocks stop waking, and catch up as
 * soon as the page is shown again.
 */
export const ClockPausedContext = createContext(false);

const NEVER: NextChange = () => Infinity;

type Subscription = { listener: () => void; next: NextChange; due: number };

let now = Date.now();
const subscriptions = new Set<Subscription>();
let timer: number | undefined;
let timerAt = Infinity;
let watchingVisibility = false;

function dueAfter(next: NextChange, at: number): number {
  const due = next(at);
  return due > at ? due : at + FALLBACK_MS;
}

function clearTimer(): void {
  window.clearTimeout(timer);
  timer = undefined;
  timerAt = Infinity;
}

function setTimer(at: number): void {
  clearTimer();
  timerAt = at;
  timer = window.setTimeout(wake, Math.max(0, at - Date.now()));
}

/** Makes sure the clock wakes by `at`, keeping an earlier wake-up that is already set. */
function wakeBy(at: number): void {
  if (subscriptions.size === 0 || document.visibilityState === "hidden") return;
  const capped = Math.min(at, Date.now() + MAX_SLEEP_MS);
  if (timer === undefined || capped < timerAt) setTimer(capped);
}

function wake(): void {
  timer = undefined;
  timerAt = Infinity;
  if (subscriptions.size === 0 || document.visibilityState === "hidden") return;
  // Keep the screen still while an item is being dragged.
  if (isReordering()) {
    setTimer(Date.now() + REORDER_RETRY_MS);
    return;
  }
  now = Date.now();
  const due: Subscription[] = [];
  let soonest = now + MAX_SLEEP_MS;
  for (const subscription of subscriptions) {
    if (subscription.due <= now) {
      subscription.due = dueAfter(subscription.next, now);
      due.push(subscription);
    }
    if (subscription.due < soonest) soonest = subscription.due;
  }
  setTimer(soonest);
  for (const subscription of due) subscription.listener();
}

/** A hidden window does nothing; on its return, labels that changed meanwhile update at once. */
function onVisibilityChange(): void {
  if (document.visibilityState === "hidden") clearTimer();
  else wake();
}

function subscribe(subscription: Subscription): () => void {
  if (subscriptions.size === 0) now = Date.now();
  if (!watchingVisibility) {
    watchingVisibility = true;
    document.addEventListener("visibilitychange", onVisibilityChange);
  }
  subscriptions.add(subscription);
  track(subscription);
  return () => {
    subscriptions.delete(subscription);
    if (subscriptions.size === 0) clearTimer();
  };
}

/**
 * Works out when `subscription` next changes. After a render with new inputs its value was
 * computed from the shared time of the last wake-up, which can be a little old; if its next change
 * has already passed by the real clock, the clock wakes straight away and corrects it.
 */
function track(subscription: Subscription): void {
  subscription.due = dueAfter(subscription.next, now);
  wakeBy(subscription.due);
}

/**
 * With no subscribers the stored time is not being refreshed, so read the real
 * one (floored to the second so two reads in one render agree).
 */
function currentTime(): number {
  return subscriptions.size > 0 ? now : Math.floor(Date.now() / 1000) * 1000;
}

/**
 * One shared clock. A component passes `select`, which turns the current time into what it
 * displays (a countdown label, a tone, …), and `next`, which says when that can next change. The
 * clock wakes only at those moments (and pauses while the window is hidden), and a component only
 * re-renders when its value actually changes, so countdowns update without re-rendering the
 * dashboard.
 *
 * `select` must return a primitive (string, number, boolean) and read the time only from its
 * argument.
 */
export function useClock<T extends string | number | boolean | null>(
  select: (nowMs: number) => T,
  next: NextChange,
): T {
  const paused = useContext(ClockPausedContext);
  const nextRef = useRef(paused ? NEVER : next);
  const subscriptionRef = useRef<Subscription | null>(null);
  const subscribeListener = useCallback((listener: () => void) => {
    const subscription: Subscription = { listener, next: (at) => nextRef.current(at), due: Infinity };
    subscriptionRef.current = subscription;
    const unsubscribe = subscribe(subscription);
    return () => {
      subscriptionRef.current = null;
      unsubscribe();
    };
  }, []);
  // Inputs can change on any render (new data), so the next change is worked out again each time.
  useLayoutEffect(() => {
    nextRef.current = paused ? NEVER : next;
    if (subscriptionRef.current) track(subscriptionRef.current);
  });
  return useSyncExternalStore(
    subscribeListener,
    () => select(currentTime()),
    () => select(Date.now()),
  );
}
