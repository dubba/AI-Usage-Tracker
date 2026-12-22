// @vitest-environment happy-dom
import { act } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { LoginStatus, Provider } from "../../types";

const api = vi.hoisted(() => ({
  startLogin: vi.fn(),
  cancelLogin: vi.fn(async () => {}),
  addOpenCodeGoAccount: vi.fn(),
  addGrokAccount: vi.fn(),
  testGoogleAiStudioKey: vi.fn(),
  addGoogleAiStudioAccount: vi.fn(),
}));
vi.mock("../../shared/lib/api", () => ({ bridgeApi: api }));

const login = vi.hoisted(() => ({
  listeners: new Set<(status: LoginStatus) => void>(),
  watchLoginAttempt: vi.fn(),
  retryLoginAttempt: vi.fn(() => false),
  abandonLoginAttempt: vi.fn(),
  recoverFromStaleLogin: vi.fn(async () => {}),
}));
vi.mock("../../shared/lib/login-status", () => ({
  subscribeLoginStatus: (listener: (status: LoginStatus) => void) => {
    login.listeners.add(listener);
    return () => login.listeners.delete(listener);
  },
  watchLoginAttempt: login.watchLoginAttempt,
  retryLoginAttempt: login.retryLoginAttempt,
  abandonLoginAttempt: login.abandonLoginAttempt,
  recoverFromStaleLogin: login.recoverFromStaleLogin,
}));

const openSafeUrl = vi.hoisted(() => vi.fn(async () => {}));
vi.mock("../../shared/lib/safeUrl", () => ({ openSafeUrl }));

import { click, mount, settle, typeInto, type Mounted } from "../../test-utils/react";
import { AddAccountModal } from "./AddAccountModal";

const ACCOUNT = { id: "acc-1", label: "Work", provider: "openai" } as never;

let mounted: Mounted;
const onAdded = vi.fn();
const onClose = vi.fn();

function render(props: { initialProvider?: Provider; initialLabel?: string } = {}) {
  mounted = mount(<AddAccountModal open onClose={onClose} onAdded={onAdded} {...props} />);
  return mounted.container;
}

const $ = <T extends HTMLElement>(selector: string) => document.querySelector<T>(selector)!;
const primary = () => $<HTMLButtonElement>(".modal-actions .button.primary");
const heading = () => $("#add-account-title").textContent;

function emit(status: Partial<LoginStatus> & { attemptId: string; status: LoginStatus["status"] }) {
  const full = { message: null, account: null, projects: null, selectedProjectId: null, ...status } as LoginStatus;
  // A status event updates the modal's state, so it runs inside act like a real event would.
  act(() => {
    for (const listener of [...login.listeners]) listener(full);
  });
}

function chooseProvider(label: string) {
  click($("#account-provider"));
  const option = Array.from(document.querySelectorAll<HTMLElement>(".custom-dropdown-item")).find((item) =>
    item.textContent?.includes(label),
  );
  if (!option) throw new Error(`no provider option "${label}"`);
  click(option);
}

beforeEach(() => {
  vi.clearAllMocks();
  login.listeners.clear();
  login.retryLoginAttempt.mockReturnValue(false);
  api.startLogin.mockResolvedValue({ attemptId: "att-1", authorizationUrl: "https://auth.example/start" });
  Object.defineProperty(navigator, "userAgent", { value: "Mozilla/5.0 (Macintosh)", configurable: true });
  window.matchMedia = (() => ({ matches: false })) as unknown as typeof window.matchMedia;
});

afterEach(() => {
  mounted?.unmount();
  document.body.innerHTML = "";
});

describe("browser sign-in providers", () => {
  it("starts an Anthropic sign-in, opens the browser, and waits for the callback", async () => {
    render();
    expect(heading()).toBe("Add AI Account");
    expect(primary().textContent).toBe("Connect");
    expect(document.querySelector("#account-provider .provider-dropdown-icon.provider-anthropic svg")).not.toBeNull();
    click(primary());
    await settle();

    expect(api.startLogin).toHaveBeenCalledWith("Claude", "anthropic", undefined, undefined);
    expect(login.watchLoginAttempt).toHaveBeenCalledWith("att-1");
    expect(openSafeUrl).toHaveBeenCalledWith("https://auth.example/start");
    expect(document.body.textContent).toContain("Waiting for sign-in…");
    expect(primary().textContent).toBe("Connecting…");
    expect(primary().disabled).toBe(true);
  });

  it("renders providers in order with OpenCode below Grok and above Google AI Studio", () => {
    render();
    click($("#account-provider"));
    const labels = Array.from(document.querySelectorAll<HTMLElement>(".custom-dropdown-item-label")).map(
      (el) => el.textContent,
    );
    expect(labels).toEqual([
      "Anthropic Claude",
      "Google Antigravity (Gemini)",
      "OpenAI ChatGPT",
      "xAI Grok",
      "OpenCode",
      "Google AI Studio (Gemini)",
    ]);
  });

  it("uses Connect and updates the default account name and provider icon for Claude and Antigravity", () => {
    render();
    chooseProvider("Anthropic Claude");
    expect(primary().textContent).toBe("Connect");
    expect((document.getElementById("account-label") as HTMLInputElement).value).toBe("Claude");
    expect(document.querySelector("#account-provider .provider-dropdown-icon.provider-anthropic")).not.toBeNull();
    chooseProvider("Google Antigravity (Gemini)");
    expect(primary().textContent).toBe("Connect");
    expect((document.getElementById("account-label") as HTMLInputElement).value).toBe("Antigravity");
    expect(document.querySelector("#account-provider .provider-dropdown-icon.provider-antigravity")).not.toBeNull();
  });

  it("keeps a name the user typed when switching provider", () => {
    render();
    typeInto(document.getElementById("account-label") as HTMLInputElement, "My work account");
    chooseProvider("OpenAI ChatGPT");
    expect((document.getElementById("account-label") as HTMLInputElement).value).toBe("My work account");
  });

  it("recovers from a stale sign-in that is still in progress and tries again", async () => {
    api.startLogin
      .mockRejectedValueOnce({ code: "login_in_progress", message: "Another provider login is already in progress." })
      .mockResolvedValueOnce({ attemptId: "att-2", authorizationUrl: "https://auth.example/2" });
    render();
    click(primary());
    await settle();
    expect(login.recoverFromStaleLogin).toHaveBeenCalledTimes(1);
    expect(api.startLogin).toHaveBeenCalledTimes(2);
    expect(login.watchLoginAttempt).toHaveBeenCalledWith("att-2");
  });

  it("ignores rapid duplicate clicks on connect and does not cancel the in-flight sign-in", async () => {
    let resolveFirstLogin!: (value: { attemptId: string; authorizationUrl: string }) => void;
    api.startLogin.mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          resolveFirstLogin = resolve;
        }),
    );

    render();
    const button = primary();
    // Simulate rapid double click before React re-renders to disable the button
    click(button);
    click(button);

    // Synchronous guard must prevent a second startLogin call
    expect(api.startLogin).toHaveBeenCalledTimes(1);

    act(() => {
      resolveFirstLogin({ attemptId: "att-1", authorizationUrl: "https://auth.example/start" });
    });
    await settle();

    expect(login.watchLoginAttempt).toHaveBeenCalledWith("att-1");
    expect(login.recoverFromStaleLogin).not.toHaveBeenCalled();
    expect(api.cancelLogin).not.toHaveBeenCalled();
  });

  it("shows the error and re-enables the button when starting fails", async () => {
    api.startLogin.mockRejectedValue(new Error("network down"));
    render();
    click(primary());
    await settle();
    const errorEl = $(".modal-error");
    const actionsEl = $(".modal-actions");
    expect(errorEl.textContent).toBe("Couldn't connect the account: network down");
    expect(Boolean(actionsEl.compareDocumentPosition(errorEl) & Node.DOCUMENT_POSITION_FOLLOWING)).toBe(true);
    expect(primary().disabled).toBe(false);

    // Escape clears the error without closing the modal
    act(() => {
      document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
    });
    expect(document.querySelector(".modal-error")).toBeNull();
    expect(document.querySelector(".modal-card")).not.toBeNull();
  });

  it("adds the account when the sign-in completes", async () => {
    render();
    click(primary());
    await settle();
    emit({ attemptId: "att-1", status: "complete", account: ACCOUNT });
    expect(onAdded).toHaveBeenCalledWith(ACCOUNT);
  });

  it("offers Retry after a failed sign-in and shows the provider's message", async () => {
    render();
    click(primary());
    await settle();
    emit({ attemptId: "att-1", status: "failed", message: "Denied by provider" });
    await settle();
    expect($(".modal-error").textContent).toBe("Denied by provider");
    expect(primary().textContent).toBe("Retry");
  });

  it("keeps the sign-in error visible over time until its X dismisses it", async () => {
    vi.useFakeTimers();
    try {
      render();
      click(primary());
      await settle();
      emit({ attemptId: "att-1", status: "failed", message: "Denied by provider" });
      await settle();
      expect($(".modal-error").textContent).toBe("Denied by provider");
      await act(async () => {
        vi.advanceTimersByTime(60_000);
      });
      expect($(".modal-error").textContent).toBe("Denied by provider");
      expect(primary().textContent).toBe("Retry");
      click($<HTMLButtonElement>('.modal-error [aria-label="Dismiss error"]'));
      expect(document.querySelector(".modal-error")).toBeNull();
      expect(primary().textContent).toBe("Connect");
    } finally {
      vi.useRealTimers();
    }
  });

  it("falls back to a generic failure message", async () => {
    render();
    click(primary());
    await settle();
    emit({ attemptId: "att-1", status: "failed" });
    await settle();
    expect($(".modal-error").textContent).toBe("Anthropic Claude authentication failed.");
  });

  it("ignores status updates for a different attempt", async () => {
    render();
    click(primary());
    await settle();
    emit({ attemptId: "someone-else", status: "complete", account: ACCOUNT });
    expect(onAdded).not.toHaveBeenCalled();
  });

  it("abandons the attempt and closes when canceled", async () => {
    render();
    click(primary());
    await settle();
    click($(".modal-actions .button.ghost"));
    expect(login.abandonLoginAttempt).toHaveBeenCalledWith("att-1");
    expect(onClose).toHaveBeenCalled();
  });

  it("sends the optional email hint so the provider selects the intended account", async () => {
    render();
    const email = document.getElementById("account-email") as HTMLInputElement;
    expect(email).toBeTruthy();
    expect(document.querySelector(".credential-note")?.textContent).toBe(
      "Enter an email to sign in with a specific account instead of reusing your active browser session."
    );
    typeInto(email, "second@example.com");
    click(primary());
    await settle();
    expect(api.startLogin).toHaveBeenCalledWith("Claude", "anthropic", "second@example.com", undefined);
  });

  it("omits the email hint when left empty", async () => {
    render();
    click(primary());
    await settle();
    expect(api.startLogin).toHaveBeenCalledWith("Claude", "anthropic", undefined, undefined);
  });

  it("cancels an attempt that finished starting after the dialog was closed", async () => {
    let resolveStart: (value: unknown) => void = () => {};
    api.startLogin.mockReturnValue(new Promise((resolve) => (resolveStart = resolve)));
    render();
    click(primary());
    click($(".modal-actions .button.ghost"));
    resolveStart({ attemptId: "late", authorizationUrl: "https://auth.example/late" });
    await settle();
    expect(api.cancelLogin).toHaveBeenCalledWith("late");
    expect(openSafeUrl).not.toHaveBeenCalled();
  });

  it("reconnects an existing account with its provider locked", async () => {
    render({ initialProvider: "anthropic", initialLabel: "Claude 2" });
    expect(heading()).toBe("Reconnect Anthropic Claude");
    expect((document.getElementById("account-provider") as HTMLButtonElement).disabled).toBe(true);
    expect((document.getElementById("account-label") as HTMLInputElement).value).toBe("Claude 2");
    click(primary());
    await settle();
    expect(api.startLogin).toHaveBeenCalledWith("Claude 2", "anthropic", undefined, undefined);
  });

  it("says what a sign-in is used for, except for an API key", () => {
    for (const provider of ["openai", "anthropic", "antigravity", "grok", "opencode_go", "google_ai_studio"] as const) {
      render({ initialProvider: provider });
      const note = document.querySelector(".sign-in-scope-note");
      if (provider === "google_ai_studio") expect(note).toBeNull();
      else expect(note?.textContent).toContain("only to read your plan and usage");
      mounted.unmount();
    }
    render();
  });

  it("describes the sign-in differently on Android", () => {
    Object.defineProperty(navigator, "userAgent", { value: "Mozilla/5.0 (Linux; Android 14)", configurable: true });
    render({ initialProvider: "openai", initialLabel: "ChatGPT" });
    expect(document.body.textContent).toContain("The OpenAI ChatGPT sign-in page opens in a browser tab over the app.");
  });
});

describe("Grok", () => {
  it("signs in through the private window without opening the browser", async () => {
    render();
    chooseProvider("xAI Grok");
    expect(primary().textContent).toBe("Connect");
    click(primary());
    await settle();
    expect(api.startLogin).toHaveBeenCalledWith("Grok", "grok", undefined, undefined);
    expect(openSafeUrl).not.toHaveBeenCalled();
    expect(document.body.textContent).toContain("Sign in to Grok in the private window.");
    expect(primary().textContent).toBe("Waiting for Grok…");
  });

  it("connects manually with a cookie, and requires one", async () => {
    api.addGrokAccount.mockResolvedValue(ACCOUNT);
    render();
    chooseProvider("xAI Grok");
    click($(".advanced-connection-toggle"));
    expect(primary().textContent).toBe("Connect Manually");
    expect(primary().disabled).toBe(true);
    typeInto($("#grok-cookie"), "  sso=abc  ");
    expect(primary().disabled).toBe(false);
    click(primary());
    await settle();
    expect(api.addGrokAccount).toHaveBeenCalledWith("Grok", "sso=abc", undefined);
    expect(onAdded).toHaveBeenCalledWith(ACCOUNT);
    expect(api.startLogin).not.toHaveBeenCalled();
  });

  it("can switch back to automatic sign-in", () => {
    render();
    chooseProvider("xAI Grok");
    click($(".advanced-connection-toggle"));
    expect(document.getElementById("grok-cookie")).not.toBeNull();
    click($(".advanced-connection-toggle"));
    expect(document.getElementById("grok-cookie")).toBeNull();
    expect(primary().textContent).toBe("Connect");
  });
});

describe("OpenCode Go", () => {
  it("allows signing in without entering an email, and rejects a malformed one", async () => {
    render();
    chooseProvider("OpenCode");
    expect(primary().disabled).toBe(false);
    typeInto($("#opencode-email"), "not-an-email");
    expect(primary().disabled).toBe(false);
    click(primary());
    await settle();
    expect($(".modal-error").textContent).toBe("A valid email address is required for OpenCode Go accounts.");
    expect(api.startLogin).not.toHaveBeenCalled();
  });

  it("signs in without an email and shows its own waiting message", async () => {
    render();
    chooseProvider("OpenCode");
    click(primary());
    await settle();
    expect(api.startLogin).toHaveBeenCalledWith("OpenCode Go", "opencode_go", undefined, undefined);
    expect(openSafeUrl).not.toHaveBeenCalled();
    expect(document.body.textContent).toContain("Sign in to OpenCode and select Go from the sidebar.");
    expect(primary().textContent).toBe("Waiting for OpenCode…");
  });

  it("signs in with the optional email when provided", async () => {
    render();
    chooseProvider("OpenCode");
    typeInto($("#opencode-email"), " me@example.com ");
    click(primary());
    await settle();
    expect(api.startLogin).toHaveBeenCalledWith("OpenCode Go", "opencode_go", "me@example.com", undefined);
    expect(openSafeUrl).not.toHaveBeenCalled();
  });

  it("connects manually with a workspace and cookie", async () => {
    api.addOpenCodeGoAccount.mockResolvedValue(ACCOUNT);
    render();
    chooseProvider("OpenCode");
    typeInto($("#opencode-email"), "me@example.com");
    click($(".advanced-connection-toggle"));
    expect(primary().textContent).toBe("Connect Manually");
    typeInto($("#workspace-id"), " ws-1 ");
    typeInto($("#auth-cookie"), " cookie ");
    click(primary());
    await settle();
    expect(api.addOpenCodeGoAccount).toHaveBeenCalledWith("OpenCode Go", "ws-1", "cookie", "me@example.com", undefined);
    expect(onAdded).toHaveBeenCalledWith(ACCOUNT);
  });

  it("forgets the email when the provider changes", () => {
    render();
    chooseProvider("OpenCode");
    typeInto($("#opencode-email"), "me@example.com");
    chooseProvider("OpenAI ChatGPT");
    chooseProvider("OpenCode");
    expect(($("#opencode-email") as HTMLInputElement).value).toBe("");
  });
});

describe("Google AI Studio", () => {
  const probe = {
    lastUsage: { windows: [{ id: "models/gemini-a", label: "Gemini A" }, { id: "models/gemini-b", label: "Gemini B" }] },
  };

  it("loads the models, lets the user pick some, and adds the account", async () => {
    api.testGoogleAiStudioKey.mockResolvedValue(probe);
    api.addGoogleAiStudioAccount.mockResolvedValue(ACCOUNT);
    render();
    chooseProvider("Google AI Studio (Gemini)");
    expect(primary().textContent).toBe("Add Selected Models");
    expect(primary().disabled).toBe(true);

    typeInto($("#google-ai-studio-key"), " key-123 ");
    click($(".google-load-models"));
    await settle();
    expect(api.testGoogleAiStudioKey).toHaveBeenCalledWith("key-123");
    expect(document.querySelectorAll(".google-model-option")).toHaveLength(2);
    expect(primary().disabled).toBe(true);

    click(document.querySelectorAll<HTMLInputElement>(".google-model-option input")[1]);
    expect(primary().disabled).toBe(false);
    click(primary());
    await settle();
    expect(api.addGoogleAiStudioAccount).toHaveBeenCalledWith("AI Studio", "key-123", ["models/gemini-b"]);
    expect(onAdded).toHaveBeenCalledWith(ACCOUNT);
  });

  it("selects and clears every model", async () => {
    api.testGoogleAiStudioKey.mockResolvedValue(probe);
    render();
    chooseProvider("Google AI Studio (Gemini)");
    typeInto($("#google-ai-studio-key"), "k");
    click($(".google-load-models"));
    await settle();
    const [selectAll, clear] = Array.from(document.querySelectorAll<HTMLButtonElement>(".google-model-picker-actions button"));
    click(selectAll);
    expect(document.body.textContent).toContain("2 of 2 selected");
    click(clear);
    expect(document.body.textContent).toContain("0 of 2 selected");
  });

  it("reports a key that exposes no trackable models", async () => {
    api.testGoogleAiStudioKey.mockResolvedValue({ lastUsage: { windows: [] } });
    render();
    chooseProvider("Google AI Studio (Gemini)");
    typeInto($("#google-ai-studio-key"), "k");
    click($(".google-load-models"));
    await settle();
    expect($(".modal-error").textContent).toBe("Google returned no models that can be tracked with this key.");
  });

  it("shows a rejected key's error and drops any earlier model list", async () => {
    api.testGoogleAiStudioKey.mockResolvedValueOnce(probe).mockRejectedValueOnce(new Error("bad key"));
    render();
    chooseProvider("Google AI Studio (Gemini)");
    typeInto($("#google-ai-studio-key"), "k");
    click($(".google-load-models"));
    await settle();
    expect(document.querySelectorAll(".google-model-option")).toHaveLength(2);
    click($(".google-load-models"));
    await settle();
    expect($(".modal-error").textContent).toBe("Couldn't load models for this key: bad key");
    expect(document.querySelectorAll(".google-model-option")).toHaveLength(0);
  });

  it("clears the loaded models when the key is edited", async () => {
    api.testGoogleAiStudioKey.mockResolvedValue(probe);
    render();
    chooseProvider("Google AI Studio (Gemini)");
    typeInto($("#google-ai-studio-key"), "k");
    click($(".google-load-models"));
    await settle();
    typeInto($("#google-ai-studio-key"), "k2");
    expect(document.querySelectorAll(".google-model-option")).toHaveLength(0);
  });

  it("shows why adding failed and lets the user try again", async () => {
    api.testGoogleAiStudioKey.mockResolvedValue(probe);
    api.addGoogleAiStudioAccount.mockRejectedValue(new Error("duplicate key"));
    render();
    chooseProvider("Google AI Studio (Gemini)");
    typeInto($("#google-ai-studio-key"), "k");
    click($(".google-load-models"));
    await settle();
    click(document.querySelectorAll<HTMLInputElement>(".google-model-option input")[0]);
    click(primary());
    await settle();
    expect($(".modal-error").textContent).toContain("duplicate key");
    expect(primary().disabled).toBe(false);
    expect(primary().textContent).toBe("Add Selected Models");
  });
});

describe("resetting", () => {
  it("clears the form when reopened", () => {
    render();
    chooseProvider("OpenCode");
    typeInto($("#opencode-email"), "me@example.com");
    mounted.rerender(<AddAccountModal open={false} onClose={onClose} onAdded={onAdded} />);
    expect(document.querySelector(".modal-card")).toBeNull();
    mounted.rerender(<AddAccountModal open onClose={onClose} onAdded={onAdded} />);
    expect((document.getElementById("account-label") as HTMLInputElement).value).toBe("Claude");
    expect(document.getElementById("opencode-email")).toBeNull();
  });
});

describe("unsaved sign-in details", () => {
  it("closes without asking when nothing was entered", () => {
    render();
    click($(".ui-modal-close"));
    expect(document.querySelector(".confirm-dialog-backdrop")).toBeNull();
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("asks before discarding typed details, and keeps them when cancelled", async () => {
    render({ initialProvider: "google_ai_studio" });
    typeInto($<HTMLInputElement>("#account-label"), "Studio Work");
    click($(".ui-modal-close"));
    expect(onClose).not.toHaveBeenCalled();
    const dialog = document.querySelector(".confirm-dialog-backdrop")!;
    expect(dialog.textContent).toContain("Discard what you entered?");
    click(Array.from(dialog.querySelectorAll("button")).find((b) => b.textContent === "Cancel")!);
    await settle();
    expect(document.querySelector(".confirm-dialog-backdrop")).toBeNull();
    expect($<HTMLInputElement>("#account-label").value).toBe("Studio Work");
    expect(onClose).not.toHaveBeenCalled();
  });

  it("closes and abandons the entry after the confirmation", async () => {
    render({ initialProvider: "google_ai_studio" });
    typeInto($<HTMLInputElement>("#account-label"), "Studio Work");
    click($(".ui-modal-close"));
    const dialog = document.querySelector(".confirm-dialog-backdrop")!;
    click(Array.from(dialog.querySelectorAll("button")).find((b) => b.textContent === "Discard Changes")!);
    await settle();
    expect(onClose).toHaveBeenCalledTimes(1);
  });
});
