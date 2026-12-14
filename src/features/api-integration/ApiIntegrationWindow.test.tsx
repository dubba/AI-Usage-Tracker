// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { click, mount, settle, type Mounted } from "../../test-utils/react";
import { ApiIntegrationWindow } from "./ApiIntegrationWindow";

const FULL_TOKEN = "dNhQ0123456789abcdefghijklmnopqrstuvwxyz0123456789ABCDEFVI8k";
const MASKED_TOKEN = "dNhQ••••••••••••VI8k";

const bridgeApi = vi.hoisted(() => ({
  bridgeInfo: vi.fn(),
  revealBridgeToken: vi.fn(),
  regenerateToken: vi.fn(),
  forgetCopiedBridgeToken: vi.fn(),
}));

vi.mock("../../shared/lib/api", () => ({ bridgeApi }));

function info() {
  return {
    endpoint: "http://127.0.0.1:47831/v1/paseo-usage",
    token: MASKED_TOKEN,
    tokenLast4: "VI8k",
    enabled: true,
    running: true,
    error: null,
  };
}

describe("ApiIntegrationWindow bearer token", () => {
  let app: Mounted | null = null;

  beforeEach(() => {
    bridgeApi.bridgeInfo.mockResolvedValue(info());
    bridgeApi.revealBridgeToken.mockResolvedValue(FULL_TOKEN);
  });

  afterEach(() => {
    app?.unmount();
    app = null;
    vi.clearAllMocks();
  });

  const button = (label: string) =>
    Array.from(document.querySelectorAll("button")).find((el) => el.textContent?.trim() === label)!;
  const tokenText = () => document.querySelector(".bridge-token-value code")?.textContent;

  async function open() {
    app = mount(<ApiIntegrationWindow />);
    await settle();
  }

  it("shows the masked token until Reveal is clicked", async () => {
    await open();
    expect(tokenText()).toBe(MASKED_TOKEN);
  });

  it("shows the full token after Reveal and the masked one again after Hide", async () => {
    await open();
    click(button("Reveal"));
    await settle();
    expect(bridgeApi.revealBridgeToken).toHaveBeenCalledTimes(1);
    expect(tokenText()).toBe(FULL_TOKEN);
    // The revealed token wraps instead of being cut off with an ellipsis.
    expect(document.querySelector(".bridge-token-value")?.classList.contains("is-revealed")).toBe(true);
    expect(document.querySelector("pre")?.textContent).toContain(FULL_TOKEN);

    click(button("Hide"));
    await settle();
    expect(tokenText()).toBe(MASKED_TOKEN);
    expect(document.querySelector(".bridge-token-value")?.classList.contains("is-revealed")).toBe(false);
  });

  it("explains a failed reveal in plain words", async () => {
    await open();
    bridgeApi.revealBridgeToken.mockRejectedValue(new Error("Confirmation was declined."));
    click(button("Reveal"));
    await settle();
    expect(document.querySelector("[role=alert]")?.textContent).toBe("Couldn't reveal the token: Confirmation was declined.");
  });

  it("explains a failed token change in plain words", async () => {
    await open();
    bridgeApi.regenerateToken.mockRejectedValue(new Error("TypeError: x is not iterable"));
    click(button("Regenerate"));
    await settle();
    expect(document.querySelector("[role=alert]")?.textContent).toBe(
      "Couldn't generate a new token. Something unexpected went wrong. Try again. If it keeps happening, use Copy Diagnostics in Settings.",
    );
  });
});

describe("ApiIntegrationWindow copied token", () => {
  let app: Mounted | null = null;
  const writeText = vi.fn();

  beforeEach(() => {
    bridgeApi.bridgeInfo.mockResolvedValue(info());
    bridgeApi.revealBridgeToken.mockResolvedValue(FULL_TOKEN);
    bridgeApi.forgetCopiedBridgeToken.mockResolvedValue(undefined);
    writeText.mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
  });

  afterEach(() => {
    app?.unmount();
    app = null;
    vi.clearAllMocks();
  });

  const copyButtonIn = (selector: string) =>
    Array.from(document.querySelectorAll(`${selector} button`)).find((el) => el.textContent?.trim() === "Copy")!;
  const copyAll = () =>
    Array.from(document.querySelectorAll("button")).find((el) => el.textContent?.trim() === "Copy All")!;

  it("asks the app to clear the clipboard after copying the token or the settings block", async () => {
    app = mount(<ApiIntegrationWindow />);
    await settle();

    click(copyButtonIn(".bridge-token-value"));
    await settle();
    expect(writeText).toHaveBeenLastCalledWith(FULL_TOKEN);
    expect(bridgeApi.forgetCopiedBridgeToken).toHaveBeenCalledTimes(1);

    click(copyAll());
    await settle();
    expect(writeText.mock.lastCall?.[0]).toContain(FULL_TOKEN);
    expect(bridgeApi.forgetCopiedBridgeToken).toHaveBeenCalledTimes(2);
  });

  it("leaves the clipboard alone for an endpoint copy or a copy that failed", async () => {
    app = mount(<ApiIntegrationWindow />);
    await settle();

    click(copyButtonIn(".bridge-detail-row:first-child"));
    await settle();
    expect(writeText).toHaveBeenLastCalledWith(info().endpoint);
    expect(bridgeApi.forgetCopiedBridgeToken).not.toHaveBeenCalled();

    writeText.mockRejectedValue(new Error("Clipboard is unavailable."));
    click(copyButtonIn(".bridge-token-value"));
    await settle();
    expect(bridgeApi.forgetCopiedBridgeToken).not.toHaveBeenCalled();
  });

  it("still shows the copy as done when the clean-up request fails", async () => {
    bridgeApi.forgetCopiedBridgeToken.mockRejectedValue(new Error("not allowed"));
    app = mount(<ApiIntegrationWindow />);
    await settle();

    click(copyButtonIn(".bridge-token-value"));
    await settle();
    expect(document.querySelector("[role=alert]")).toBeNull();
    expect(copyButtonIn(".bridge-token-value") ?? null).toBeNull();
  });
});

describe("ApiIntegrationWindow first load", () => {
  let app: Mounted | null = null;

  afterEach(() => {
    app?.unmount();
    app = null;
    vi.clearAllMocks();
  });

  it("shows why the details didn't load and retries on request, instead of loading forever", async () => {
    bridgeApi.bridgeInfo.mockRejectedValue(new Error("Bridge state is unavailable."));
    app = mount(<ApiIntegrationWindow />);
    await settle();
    expect(document.body.textContent).not.toContain("Loading Paseo Bridge configuration");
    expect(document.querySelector("[role=alert]")?.textContent).toBe(
      "Couldn't load the Paseo Bridge details: Bridge state is unavailable.",
    );

    bridgeApi.bridgeInfo.mockResolvedValue(info());
    const retry = Array.from(document.querySelectorAll("button")).find((el) => el.textContent?.trim() === "Retry")!;
    click(retry);
    await settle();
    expect(document.querySelector("h1")?.textContent).toBe("Paseo Bridge");
    expect(document.querySelector("[role=alert]")).toBeNull();
  });
});
