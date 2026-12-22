// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { LoginStatus } from "../../types";

const api = vi.hoisted(() => ({
  bridgeApi: {
    loginStatus: vi.fn(),
    currentLoginStatus: vi.fn(),
    cancelLogin: vi.fn(),
  },
  stored: { attempt: null as string | null },
  rememberLoginAttempt: vi.fn(),
  clearLoginAttempt: vi.fn(),
  readLoginAttempt: vi.fn(),
}));
vi.mock("./api", () => ({
  bridgeApi: api.bridgeApi,
  rememberLoginAttempt: api.rememberLoginAttempt,
  clearLoginAttempt: api.clearLoginAttempt,
  readLoginAttempt: api.readLoginAttempt,
}));

const events = vi.hoisted(() => ({
  /** Handlers of the change event still listened to. */
  handlers: new Set<(event: { payload: unknown }) => void>(),
  unavailable: false,
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: async (_name: string, handler: (event: { payload: unknown }) => void) => {
    if (events.unavailable) throw new Error("no events");
    events.handlers.add(handler);
    return () => events.handlers.delete(handler);
  },
}));

const SAFETY_CHECK_MS = 15_000;
const FALLBACK_CHECK_MS = 3_000;

type LoginStatusModule = typeof import("./login-status");
let mod: LoginStatusModule;
let seen: LoginStatus[];
let unsubscribe: () => void;

function status(attemptId: string, state: LoginStatus["status"], extra: Partial<LoginStatus> = {}): LoginStatus {
  return { attemptId, status: state, message: null, account: null, projects: null, selectedProjectId: null, ...extra };
}

async function flush() {
  await vi.advanceTimersByTimeAsync(0);
}

/** The backend announces that the sign-in's status changed. */
async function changed() {
  for (const handler of events.handlers) handler({ payload: null });
  await flush();
}

function setVisibility(state: "hidden" | "visible") {
  Object.defineProperty(document, "visibilityState", { configurable: true, get: () => state });
  document.dispatchEvent(new Event("visibilitychange"));
}

async function advance(ms: number) {
  await vi.advanceTimersByTimeAsync(ms);
}

beforeEach(async () => {
  vi.useFakeTimers();
  vi.resetModules();
  api.stored.attempt = null;
  events.handlers.clear();
  events.unavailable = false;
  api.bridgeApi.loginStatus.mockReset();
  api.bridgeApi.currentLoginStatus.mockReset();
  api.bridgeApi.cancelLogin.mockReset().mockResolvedValue(undefined);
  api.rememberLoginAttempt.mockReset().mockImplementation((id: string) => {
    api.stored.attempt = id;
  });
  api.clearLoginAttempt.mockReset().mockImplementation(() => {
    api.stored.attempt = null;
  });
  api.readLoginAttempt.mockReset().mockImplementation(() => api.stored.attempt);
  mod = await import("./login-status");
  seen = [];
  unsubscribe = mod.subscribeLoginStatus((next) => seen.push(next));
});

afterEach(() => {
  mod.stopWatchingLoginAttempt();
  unsubscribe();
  vi.useRealTimers();
});

describe("watching a login attempt", () => {
  // Watching checks at once, and again when the events have started arriving.
  const CHECKS_ON_START = 2;

  it("remembers the attempt, checks at once, then checks when the backend says it changed", async () => {
    api.bridgeApi.loginStatus.mockResolvedValue(status("a1", "waiting"));
    mod.watchLoginAttempt("a1");
    expect(api.rememberLoginAttempt).toHaveBeenCalledWith("a1");
    expect(api.bridgeApi.loginStatus).toHaveBeenCalledTimes(1);
    expect(api.bridgeApi.loginStatus).toHaveBeenCalledWith("a1");
    await flush();
    expect(api.bridgeApi.loginStatus).toHaveBeenCalledTimes(CHECKS_ON_START);

    // Nothing changes: nothing is asked.
    await advance(SAFETY_CHECK_MS - 1);
    expect(api.bridgeApi.loginStatus).toHaveBeenCalledTimes(CHECKS_ON_START);
    await changed();
    expect(api.bridgeApi.loginStatus).toHaveBeenCalledTimes(CHECKS_ON_START + 1);
    expect(mod.getLastLoginStatus()?.status).toBe("waiting");
  });

  it("checks every 15 seconds in case an event was missed, but not while hidden", async () => {
    api.bridgeApi.loginStatus.mockResolvedValue(status("a1", "waiting"));
    mod.watchLoginAttempt("a1");
    await advance(SAFETY_CHECK_MS);
    expect(api.bridgeApi.loginStatus).toHaveBeenCalledTimes(CHECKS_ON_START + 1);
    setVisibility("hidden");
    await advance(SAFETY_CHECK_MS * 3);
    expect(api.bridgeApi.loginStatus).toHaveBeenCalledTimes(CHECKS_ON_START + 1);
    // The sign-in window can cover the app: a change is still followed up then.
    await changed();
    expect(api.bridgeApi.loginStatus).toHaveBeenCalledTimes(CHECKS_ON_START + 2);
    setVisibility("visible");
    await flush();
    expect(api.bridgeApi.loginStatus).toHaveBeenCalledTimes(CHECKS_ON_START + 3);
  });

  it("checks every 3 seconds when events cannot be listened to", async () => {
    events.unavailable = true;
    api.bridgeApi.loginStatus.mockResolvedValue(status("a1", "waiting"));
    mod.watchLoginAttempt("a1");
    await flush();
    expect(api.bridgeApi.loginStatus).toHaveBeenCalledTimes(1);
    await advance(FALLBACK_CHECK_MS * 2);
    expect(api.bridgeApi.loginStatus).toHaveBeenCalledTimes(3);
  });

  it("watching the same attempt again does not start a second watch", async () => {
    api.bridgeApi.loginStatus.mockResolvedValue(status("a1", "waiting"));
    mod.watchLoginAttempt("a1");
    await flush();
    mod.watchLoginAttempt("a1");
    await flush();
    expect(api.bridgeApi.loginStatus).toHaveBeenCalledTimes(CHECKS_ON_START);
    expect(events.handlers.size).toBe(1);
  });

  it("leaves no listener behind when watching stops before listening has started", async () => {
    api.bridgeApi.loginStatus.mockResolvedValue(status("a1", "waiting"));
    mod.watchLoginAttempt("a1");
    mod.stopWatchingLoginAttempt();
    await flush();
    expect(events.handlers.size).toBe(0);
  });

  it.each(["complete", "failed"] as const)("stops watching and forgets the attempt once it is %s", async (final) => {
    api.bridgeApi.loginStatus.mockResolvedValue(status("a1", "waiting"));
    mod.watchLoginAttempt("a1");
    await flush();
    api.bridgeApi.loginStatus.mockResolvedValue(status("a1", final));
    await changed();
    expect(seen.at(-1)?.status).toBe(final);
    expect(api.clearLoginAttempt).toHaveBeenCalled();
    expect(events.handlers.size).toBe(0);
    const calls = api.bridgeApi.loginStatus.mock.calls.length;
    await advance(SAFETY_CHECK_MS * 2);
    expect(api.bridgeApi.loginStatus).toHaveBeenCalledTimes(calls);
    expect(mod.canResumeLoginAttempt("a1")).toBe(false);
  });

  it("keeps watching while a project must be chosen", async () => {
    api.bridgeApi.loginStatus.mockResolvedValue(status("a1", "choose_project"));
    mod.watchLoginAttempt("a1");
    await flush();
    await changed();
    expect(api.bridgeApi.loginStatus).toHaveBeenCalledTimes(CHECKS_ON_START + 1);
    expect(api.clearLoginAttempt).not.toHaveBeenCalled();
  });

  it("checks once more when the status changed while a check was in flight", async () => {
    let finish!: (value: LoginStatus) => void;
    api.bridgeApi.loginStatus.mockReturnValueOnce(new Promise<LoginStatus>((resolve) => (finish = resolve)));
    mod.watchLoginAttempt("a1");
    await flush();
    await changed();
    await changed();
    expect(api.bridgeApi.loginStatus).toHaveBeenCalledTimes(1);
    api.bridgeApi.loginStatus.mockResolvedValue(status("a1", "complete"));
    finish(status("a1", "waiting"));
    await flush();
    expect(api.bridgeApi.loginStatus).toHaveBeenCalledTimes(2);
    expect(seen.map((s) => s.status)).toEqual(["waiting", "complete"]);
  });

  it("ignores an answer for an attempt that is no longer watched", async () => {
    let finishOld!: (value: LoginStatus) => void;
    api.bridgeApi.loginStatus.mockReturnValueOnce(new Promise<LoginStatus>((resolve) => (finishOld = resolve)));
    mod.watchLoginAttempt("old");
    mod.stopWatchingLoginAttempt();
    finishOld(status("old", "complete"));
    await flush();
    expect(seen).toEqual([]);
    expect(api.clearLoginAttempt).not.toHaveBeenCalled();
  });
});

describe("a failing status check", () => {
  it("publishes a retryable failure that keeps the last known account and project choice", async () => {
    const account = { id: "acc" } as LoginStatus["account"];
    const projects = [{ projectId: "p", projectNumber: "1", displayName: "P" }] as unknown as LoginStatus["projects"];
    api.bridgeApi.loginStatus.mockResolvedValue(
      status("a1", "choose_project", { account, projects, selectedProjectId: "p" }),
    );
    mod.watchLoginAttempt("a1");
    await flush();
    api.bridgeApi.loginStatus.mockRejectedValue(new Error("network down"));
    await changed();

    const failure = seen.at(-1)!;
    expect(failure.status).toBe("failed");
    expect(failure.message).toMatch(/Lost connection/);
    expect(failure.account).toBe(account);
    expect(failure.projects).toBe(projects);
    expect(failure.selectedProjectId).toBe("p");

    // Watching stopped, but the attempt is kept so Retry can resume it.
    const calls = api.bridgeApi.loginStatus.mock.calls.length;
    await changed();
    await advance(SAFETY_CHECK_MS * 2);
    expect(api.bridgeApi.loginStatus).toHaveBeenCalledTimes(calls);
    expect(mod.canResumeLoginAttempt("a1")).toBe(true);

    api.bridgeApi.loginStatus.mockResolvedValue(status("a1", "waiting"));
    expect(mod.retryLoginAttempt("a1")).toBe(true);
    await flush();
    expect(seen.at(-1)?.status).toBe("waiting");
  });

  it("drops the attempt silently when the backend no longer knows it", async () => {
    api.bridgeApi.loginStatus.mockRejectedValue({ code: "login_attempt_gone", message: "No login attempt is available." });
    mod.watchLoginAttempt("a1");
    await flush();
    expect(seen).toEqual([]);
    expect(api.clearLoginAttempt).toHaveBeenCalled();
    expect(mod.canResumeLoginAttempt("a1")).toBe(false);
    const calls = api.bridgeApi.loginStatus.mock.calls.length;
    await advance(SAFETY_CHECK_MS * 3);
    expect(api.bridgeApi.loginStatus).toHaveBeenCalledTimes(calls);
  });

  it("refuses to retry an attempt it does not know", () => {
    expect(mod.retryLoginAttempt("unknown")).toBe(false);
    expect(mod.retryLoginAttempt("")).toBe(false);
    expect(api.bridgeApi.loginStatus).not.toHaveBeenCalled();
  });
});

describe("subscribeLoginStatus", () => {
  it("stops delivering after unsubscribe", async () => {
    api.bridgeApi.loginStatus.mockResolvedValue(status("a1", "waiting"));
    const extra: LoginStatus[] = [];
    const off = mod.subscribeLoginStatus((next) => extra.push(next));
    mod.watchLoginAttempt("a1");
    await flush();
    off();
    const before = seen.length;
    await changed();
    expect(extra).toHaveLength(before);
    expect(seen.length).toBeGreaterThan(before);
  });
});

describe("abandonLoginAttempt", () => {
  it("stops watching, forgets the attempt and cancels it in the backend", async () => {
    api.bridgeApi.loginStatus.mockResolvedValue(status("a1", "waiting"));
    mod.watchLoginAttempt("a1");
    await flush();
    mod.abandonLoginAttempt("a1");
    expect(api.bridgeApi.cancelLogin).toHaveBeenCalledWith("a1");
    expect(api.clearLoginAttempt).toHaveBeenCalled();
    const calls = api.bridgeApi.loginStatus.mock.calls.length;
    await advance(SAFETY_CHECK_MS * 3);
    expect(api.bridgeApi.loginStatus).toHaveBeenCalledTimes(calls);
  });

  it("only cancels an old attempt while a different one is being watched", async () => {
    api.bridgeApi.loginStatus.mockResolvedValue(status("new", "waiting"));
    mod.watchLoginAttempt("new");
    await flush();
    api.clearLoginAttempt.mockClear();
    mod.abandonLoginAttempt("old");
    expect(api.bridgeApi.cancelLogin).toHaveBeenCalledWith("old");
    expect(api.clearLoginAttempt).not.toHaveBeenCalled();
    expect(mod.canResumeLoginAttempt("new")).toBe(true);
  });
});

describe("recoverFromStaleLogin", () => {
  it("cancels the backend's current attempt in preference to the stored one", async () => {
    api.stored.attempt = "stored";
    api.bridgeApi.currentLoginStatus.mockResolvedValue(status("current", "waiting"));
    await mod.recoverFromStaleLogin();
    expect(api.bridgeApi.cancelLogin).toHaveBeenCalledWith("current");
    expect(api.clearLoginAttempt).toHaveBeenCalled();
  });

  it("falls back to the stored attempt when the backend cannot say", async () => {
    api.stored.attempt = "stored";
    api.bridgeApi.currentLoginStatus.mockRejectedValue(new Error("nope"));
    await mod.recoverFromStaleLogin();
    expect(api.bridgeApi.cancelLogin).toHaveBeenCalledWith("stored");
  });

  it("does nothing when no attempt exists anywhere", async () => {
    api.bridgeApi.currentLoginStatus.mockResolvedValue(null);
    await mod.recoverFromStaleLogin();
    expect(api.bridgeApi.cancelLogin).not.toHaveBeenCalled();
  });

  it("survives a failing cancel", async () => {
    api.stored.attempt = "stored";
    api.bridgeApi.currentLoginStatus.mockResolvedValue(null);
    api.bridgeApi.cancelLogin.mockRejectedValue(new Error("gone"));
    await expect(mod.recoverFromStaleLogin()).resolves.toBeUndefined();
  });
});

describe("resumeLoginAttemptWatch", () => {
  it("resumes the attempt remembered in this session", async () => {
    api.stored.attempt = "stored";
    api.bridgeApi.loginStatus.mockResolvedValue(status("stored", "waiting"));
    await mod.resumeLoginAttemptWatch();
    await flush();
    expect(api.bridgeApi.loginStatus).toHaveBeenCalledWith("stored");
  });

  it.each(["waiting", "choose_project", "monitoring_disabled"] as const)(
    "watches a backend attempt that is still %s",
    async (state) => {
      api.bridgeApi.currentLoginStatus.mockResolvedValue(status("live", state));
      api.bridgeApi.loginStatus.mockResolvedValue(status("live", state));
      await mod.resumeLoginAttemptWatch();
      await flush();
      expect(api.bridgeApi.loginStatus).toHaveBeenCalledWith("live");
    },
  );

  it("publishes a finished attempt once instead of watching it", async () => {
    api.bridgeApi.currentLoginStatus.mockResolvedValue(status("done", "complete"));
    await mod.resumeLoginAttemptWatch();
    await flush();
    expect(seen.map((s) => s.attemptId)).toEqual(["done"]);
    expect(api.bridgeApi.loginStatus).not.toHaveBeenCalled();
    expect(api.clearLoginAttempt).toHaveBeenCalled();
  });

  it("clears the stored attempt when the backend cannot be asked", async () => {
    api.bridgeApi.currentLoginStatus.mockRejectedValue(new Error("no"));
    await mod.resumeLoginAttemptWatch();
    expect(api.clearLoginAttempt).toHaveBeenCalled();
    expect(api.bridgeApi.loginStatus).not.toHaveBeenCalled();
  });

  it("does nothing while an attempt is already being watched", async () => {
    api.bridgeApi.loginStatus.mockResolvedValue(status("a1", "waiting"));
    mod.watchLoginAttempt("a1");
    await flush();
    await mod.resumeLoginAttemptWatch();
    expect(api.bridgeApi.currentLoginStatus).not.toHaveBeenCalled();
  });
});
