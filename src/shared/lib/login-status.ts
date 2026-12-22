import { bridgeApi, clearLoginAttempt, readLoginAttempt, rememberLoginAttempt } from "./api";
import { commandError } from "./errors";
import { LOGIN_STATUS_CHANGED_EVENT, UI_EVENTS } from "./events";
import { logIgnored } from "./log";
import { subscribeTauriEvent } from "./tauri-event";
import type { LoginStatus } from "../../types";

export const LOGIN_STATUS_EVENT = UI_EVENTS.loginStatus;

/** A slow check in case a "status changed" event was missed. */
const SAFETY_CHECK_MS = 15_000;
/** The check when those events cannot be listened to. */
const FALLBACK_CHECK_MS = 3_000;

/** Stops watching for changes; null while nothing is watched. */
let stopWatch: (() => void) | null = null;
let activeAttemptId: string | null = null;
let checkInFlight = false;
/** The status changed while a check was under way, so its answer may be the old one. */
let checkAgain = false;
let lastStatus: LoginStatus | null = null;

function isTerminal(status: LoginStatus): boolean {
  return status.status === "complete" || status.status === "failed";
}

function stopChecking(): void {
  stopWatch?.();
  stopWatch = null;
}

/**
 * Checks the status now and whenever the backend says it changed; also on returning to the app and
 * every so often while it is visible, in case an event was missed. The event carries no status: the
 * check is also what finishes a sign-in whose first attempt at the provider got no answer.
 */
function startChecking(): void {
  stopChecking();
  let timer: number | undefined;
  const checkEvery = (ms: number) => {
    window.clearInterval(timer);
    timer = window.setInterval(checkIfVisible, ms);
  };
  const checkIfVisible = () => {
    if (document.visibilityState !== "hidden") void check();
  };
  checkEvery(SAFETY_CHECK_MS);
  const unsubscribe = subscribeTauriEvent(LOGIN_STATUS_CHANGED_EVENT, () => void check(), {
    // Whatever changed before the first event could arrive.
    onReady: () => void check(),
    onUnavailable: () => checkEvery(FALLBACK_CHECK_MS),
  });
  document.addEventListener("visibilitychange", checkIfVisible);
  stopWatch = () => {
    window.clearInterval(timer);
    unsubscribe();
    document.removeEventListener("visibilitychange", checkIfVisible);
  };
  void check();
}

function publishLoginStatus(status: LoginStatus): void {
  lastStatus = status;
  window.dispatchEvent(new CustomEvent<LoginStatus>(LOGIN_STATUS_EVENT, { detail: status }));
}

const RETRYABLE_LOGIN_MESSAGE =
  "Lost connection while waiting for sign-in. Check your network and retry.";

function retryableFailure(attemptId: string): LoginStatus {
  const previous = lastStatus?.attemptId === attemptId ? lastStatus : null;
  return {
    attemptId,
    status: "failed",
    message: RETRYABLE_LOGIN_MESSAGE,
    account: previous?.account ?? null,
    projects: previous?.projects ?? null,
    selectedProjectId: previous?.selectedProjectId ?? null,
  };
}

async function check(): Promise<void> {
  if (checkInFlight) {
    checkAgain = true;
    return;
  }
  const attemptId = activeAttemptId;
  if (!attemptId) {
    stopChecking();
    return;
  }

  checkInFlight = true;
  checkAgain = false;
  try {
    const status = await bridgeApi.loginStatus(attemptId);
    if (activeAttemptId !== attemptId) return;
    publishLoginStatus(status);
    if (isTerminal(status)) {
      stopChecking();
      activeAttemptId = null;
      clearLoginAttempt();
    }
  } catch (cause) {
    if (activeAttemptId !== attemptId) return;
    // The backend no longer has this attempt (the app restarted, or it ended): stop watching it.
    if (commandError(cause)?.code === "login_attempt_gone") {
      stopWatchingLoginAttempt();
      clearLoginAttempt();
      return;
    }
    stopChecking();
    // Keep the attempt id so the modal can Retry without starting a new login.
    publishLoginStatus(retryableFailure(attemptId));
  } finally {
    checkInFlight = false;
    if (checkAgain && stopWatch) void check();
  }
}

export function getLastLoginStatus(): LoginStatus | null {
  return lastStatus;
}

export function subscribeLoginStatus(listener: (status: LoginStatus) => void): () => void {
  const handler = (event: Event) => {
    const status = (event as CustomEvent<LoginStatus>).detail;
    if (status) listener(status);
  };
  window.addEventListener(LOGIN_STATUS_EVENT, handler);
  return () => window.removeEventListener(LOGIN_STATUS_EVENT, handler);
}

export function watchLoginAttempt(attemptId: string): void {
  rememberLoginAttempt(attemptId);
  if (activeAttemptId === attemptId && stopWatch) return;
  activeAttemptId = attemptId;
  startChecking();
}

export function canResumeLoginAttempt(attemptId: string): boolean {
  return Boolean(attemptId) && (activeAttemptId === attemptId || readLoginAttempt() === attemptId);
}

export function retryLoginAttempt(attemptId: string): boolean {
  if (!canResumeLoginAttempt(attemptId)) return false;
  watchLoginAttempt(attemptId);
  return true;
}

export function stopWatchingLoginAttempt(): void {
  stopChecking();
  activeAttemptId = null;
}

export function abandonLoginAttempt(attemptId: string): void {
  if (activeAttemptId && activeAttemptId !== attemptId) {
    void bridgeApi.cancelLogin(attemptId);
    return;
  }
  stopWatchingLoginAttempt();
  clearLoginAttempt();
  void bridgeApi.cancelLogin(attemptId);
}

export async function recoverFromStaleLogin(): Promise<void> {
  const stored = readLoginAttempt();
  const current = await bridgeApi.currentLoginStatus().catch((cause) => {
    logIgnored("current login status", cause);
    return null;
  });
  const attemptId = current?.attemptId ?? stored;
  if (!attemptId) return;
  stopWatchingLoginAttempt();
  clearLoginAttempt();
  await bridgeApi.cancelLogin(attemptId).catch((cause) => logIgnored("cancel login", cause));
}

export async function resumeLoginAttemptWatch(): Promise<void> {
  if (activeAttemptId || stopWatch) return;

  const stored = readLoginAttempt();
  if (stored) {
    watchLoginAttempt(stored);
    return;
  }

  try {
    const current = await bridgeApi.currentLoginStatus();
    if (!current || activeAttemptId || stopWatch) return;
    if (current.status === "waiting" || current.status === "choose_project" || current.status === "monitoring_disabled") {
      watchLoginAttempt(current.attemptId);
      return;
    }
    publishLoginStatus(current);
    clearLoginAttempt();
  } catch {
    clearLoginAttempt();
  }
}
