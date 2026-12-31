// @vitest-environment happy-dom
import { act } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { PairingStatus } from "../../types";

const api = vi.hoisted(() => ({
  startHost: vi.fn(),
  startClientByCode: vi.fn(),
  selectRole: vi.fn(),
  confirmTransfer: vi.fn(),
  cancel: vi.fn(),
  status: vi.fn(),
  setIncludeSettings: vi.fn(),
  setPendingUiState: vi.fn(),
  wifiEnabled: vi.fn(),
  logRetry: vi.fn(),
  sendFile: vi.fn(),
  shareFile: vi.fn(),
  shareFileSystem: vi.fn(),
  dragFile: vi.fn(),
  revealFile: vi.fn(),
  saveFile: vi.fn(),
  openFile: vi.fn(),
  importFile: vi.fn(),
  tappedFilePending: vi.fn(),
  openTappedFile: vi.fn(),
  watchForFile: vi.fn(),
  stopWatchingForFile: vi.fn(),
  pollForFile: vi.fn(),
  requestFileAccess: vi.fn(),
  openReceiveSettings: vi.fn(),
  quickShareInstalled: vi.fn(),
  openNetworkSettings: vi.fn(),
}));
const cancelPairing = vi.hoisted(() => vi.fn());
vi.mock("../../shared/lib/api", () => ({ pairingApi: api, cancelPairing }));

const events = vi.hoisted(() => ({ handler: null as null | ((event: { payload: unknown }) => void) }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: async (_name: string, handler: (event: { payload: unknown }) => void) => {
    events.handler = handler;
    return () => {
      events.handler = null;
    };
  },
}));

const openSafeUrl = vi.hoisted(() => vi.fn(async () => {}));
vi.mock("../../shared/lib/safeUrl", () => ({ openSafeUrl }));
vi.mock("../layout/ui-state", () => ({ collectUiState: () => ({ marker: true }) }));

import { click, mount, settle, typeInto, type Mounted } from "../../test-utils/react";
import { PairingModal } from "./PairingModal";
import { TRANSFER_FILE_TAPPED_EVENT } from "./hooks/useTappedTransferFile";
import { rect } from "../../test-utils/dom";
import { pretendToBe } from "../../test-utils/touch";

const onClose = vi.fn();
const onCompleted = vi.fn();
let mounted: Mounted;

function render(props: { open?: boolean } = {}) {
  mounted = mount(<PairingModal open={props.open ?? true} onClose={onClose} onCompleted={onCompleted} />);
}

const text = () => document.body.textContent ?? "";
const title = () => document.getElementById("pairing-modal-title")?.textContent;
const buttons = () => Array.from(document.querySelectorAll<HTMLButtonElement>("button"));
function button(label: string): HTMLButtonElement {
  const found = buttons().find((b) => b.textContent?.includes(label));
  if (!found) throw new Error(`no button "${label}" in: ${buttons().map((b) => b.textContent).join(" | ")}`);
  return found;
}
const press = async (label: string) => {
  click(button(label));
  await settle();
};
/** The popup over the dialog (a ConfirmDialog), if one is open. */
const popup = () => document.querySelector<HTMLElement>(".confirm-dialog-backdrop [role=alertdialog]");
const popupTitle = () => popup()?.querySelector("h2")?.textContent;
/** Presses a button in the popup. */
const pressIn = async (label: string) => {
  const found = Array.from(popup()?.querySelectorAll("button") ?? []).find((b) => b.textContent === label);
  if (!found) throw new Error(`no popup button "${label}"`);
  click(found);
  await settle();
};
async function emit(status: PairingStatus) {
  await act(async () => {
    events.handler?.({ payload: status });
  });
}

const CODE = "KTQMPRXDHWAB";
const HOST_INIT = { sessionId: "s1", joinCode: CODE, expiresAt: Math.floor(Date.now() / 1000) + 125 };
const PREVIEW = { accountCount: 2, ticket: "ticket-1" };
/** The Wi-Fi search for the code ended without finding the other device. */
const SEARCH_FOUND_NO_ONE = { code: "not_found", message: "No device is showing a link code on this Wi-Fi network." };
const CONFIRM = (role: "sender" | "receiver", extra: object = {}) =>
  ({ status: "confirmTransfer", data: { sessionId: "s1", role, accountCount: 3, ...extra } }) as PairingStatus;

beforeEach(() => {
  vi.clearAllMocks();
  events.handler = null;
  api.status.mockResolvedValue({ status: "idle" });
  api.startHost.mockResolvedValue(HOST_INIT);
  api.startClientByCode.mockResolvedValue(undefined);
  api.selectRole.mockResolvedValue(undefined);
  api.confirmTransfer.mockResolvedValue(undefined);
  api.cancel.mockResolvedValue(undefined);
  api.setIncludeSettings.mockResolvedValue(undefined);
  api.setPendingUiState.mockResolvedValue(undefined);
  api.wifiEnabled.mockResolvedValue(false);
  api.logRetry.mockResolvedValue(undefined);
  // Downloads is watched, and nothing has arrived yet.
  api.watchForFile.mockResolvedValue({ watching: true, needsAccess: false });
  api.stopWatchingForFile.mockResolvedValue(undefined);
  api.pollForFile.mockResolvedValue(null);
  api.requestFileAccess.mockResolvedValue(undefined);
  api.openReceiveSettings.mockResolvedValue(undefined);
  api.quickShareInstalled.mockResolvedValue(true);
  api.openNetworkSettings.mockResolvedValue(undefined);
  // A Mac: the file goes out through the share menu.
  api.sendFile.mockResolvedValue(true);
  api.shareFile.mockResolvedValue(undefined);
  api.shareFileSystem.mockResolvedValue(undefined);
  api.dragFile.mockResolvedValue(false);
  api.revealFile.mockResolvedValue(undefined);
  api.saveFile.mockResolvedValue(true);
  api.openFile.mockResolvedValue(null);
  api.importFile.mockResolvedValue({ added: 2, updated: 0, skipped: 0, warnings: [] });
  api.tappedFilePending.mockResolvedValue(false);
  api.openTappedFile.mockResolvedValue(null);
  pretendToBe("mac");
  window.matchMedia = (() => ({ matches: false })) as unknown as typeof window.matchMedia;
});

afterEach(() => {
  mounted?.unmount();
  document.body.innerHTML = "";
});

describe("choosing a role and a way to connect", () => {
  it("starts on step 1 with the send and receive choices", async () => {
    render();
    await settle();
    expect(title()).toBe("Send or Receive Accounts");
    expect(document.querySelector(".modal-kicker")?.textContent).toBe("Sync devices");
    expect(document.querySelector('[aria-label="Step 1 of 3"]')).not.toBeNull();
    expect(text()).toContain("Send from this device");
    expect(text()).toContain("Receive on this device");
    // Asked only on the receiving device, where it adds the accounts.
    expect(document.querySelector(".pairing-settings-toggle")).toBeNull();
    expect(text()).toContain("Choose a role for this device.");
    // Focus rests on the dialog itself (no ring), so the first Tab reaches Send.
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 80));
    });
    expect(document.activeElement).toBe(document.querySelector("[role=dialog]"));
    expect(text()).not.toContain("Step 1:");
    // The encryption note sits in the footer, beside Cancel.
    expect(document.querySelector(".modal-actions .pairing-security-note")?.textContent).toBe(
      "End-to-end encrypted device sync",
    );
  });

  it("shows a link code at once when receiving", async () => {
    render();
    await press("Receive on this device");
    expect(title()).toBe("Show Link Code");
    expect(api.startHost).toHaveBeenCalledWith("receive");
    expect(text()).toContain("To enter this code, go to Settings → Sync Devices → Send Accounts on the other device.");
    expect(button("Back").classList.contains("button-tertiary")).toBe(true);
  });

  it("asks for the link code at once when sending", async () => {
    render();
    await press("Send from this device");
    expect(title()).toBe("Enter Link Code");
    expect(api.startHost).not.toHaveBeenCalled();
    expect(text()).toContain("Enter the link code from the other device.");
    expect(document.querySelector(".pairing-code-help-footer .pairing-code-help-icon")).not.toBeNull();
    expect(button("Back").classList.contains("button-tertiary")).toBe(true);
    expect(button("Connect").classList.contains("primary")).toBe(true);
  });

  it("offers no other ways to connect: no six digits, no QR codes", async () => {
    render();
    await press("Send from this device");
    expect(text()).not.toMatch(/Other ways to connect|QR|6-digit/i);
    await press("Back");
    await press("Receive on this device");
    expect(title()).toBe("Show Link Code");
    expect(text()).not.toMatch(/Other ways to connect|QR|6-digit/i);
    expect(api.startHost).toHaveBeenCalledWith("receive");
  });
});

describe("no Wi-Fi check before a link code", () => {
  beforeEach(() => {
    pretendToBe("android");
  });

  it("shows the code at once when receiving, whatever the Wi-Fi", async () => {
    render();
    await press("Receive on this device");
    expect(api.startHost).toHaveBeenCalledTimes(1);
    expect(title()).toBe("Show Link Code");
    expect(popup()).toBeNull();
  });

  it("asks for the code at once when sending, whatever the Wi-Fi", async () => {
    render();
    await press("Send from this device");
    expect(title()).toBe("Enter Link Code");
    expect(document.querySelector(".confirm-dialog-backdrop")).toBeNull();
    // Asked only so the diagnostics log can say whether the phone was on Wi-Fi.
    expect(api.wifiEnabled).toHaveBeenCalledTimes(1);
  });
});

describe("showing a link code", () => {
  async function openHost() {
    render();
    await press("Receive on this device");
  }

  it("starts a host session and shows the code and a countdown", async () => {
    await openHost();
    expect(api.startHost).toHaveBeenCalledTimes(1);
    expect(title()).toBe("Show Link Code");
    expect(document.querySelector(".pairing-code-hero")?.getAttribute("aria-label")).toBe("Link code KTQ MPR XDH WAB");
    expect(Array.from(document.querySelectorAll(".pairing-code-digit"), (d) => d.textContent).join("")).toBe(CODE);
    expect(document.querySelector(".pairing-code-digits")?.className).toContain("is-long");
    expect(
      Array.from(document.querySelectorAll(".pairing-code-digit"), (d, i) => (d.classList.contains("group-start") ? i : -1)).filter(
        (i) => i >= 0,
      ),
    ).toEqual([3, 9]);
    expect(text()).toMatch(/Expires in\s*2:0\d/);
    expect(text()).toContain("Waiting for the other device to connect…");
    const badge = document.querySelector(".pairing-role-badge");
    expect(badge?.textContent).toBe("Receiving");
    expect(badge?.classList.contains("is-receive")).toBe(true);
    expect(badge?.querySelector("svg")).not.toBeNull();
  });

  it("shows a progress message until the code arrives", async () => {
    api.startHost.mockReturnValue(new Promise(() => {}));
    render();
    await press("Receive on this device");
    expect(text()).toContain("Starting pairing session…");
  });

  it("shows why the session could not start", async () => {
    api.startHost.mockRejectedValue(new Error("no network"));
    await openHost();
    expect(text()).toContain("no network");
  });

  it("cancels the session and returns to the role choice on Back", async () => {
    await openHost();
    await press("Back");
    expect(cancelPairing).toHaveBeenCalled();
    expect(title()).toBe("Send or Receive Accounts");
  });

  it("offers a new code when the countdown expires", async () => {
    await openHost();
    await emit({
      status: "hostWaiting",
      data: { ...HOST_INIT, networkBlocked: false, expiresAt: Math.floor(Date.now() / 1000) - 5 },
    });
    await settle();
    expect(text()).toContain("This link code expired");
    await press("Generate New Code");
    expect(api.startHost).toHaveBeenCalledTimes(2);
    expect(text()).not.toContain("This link code expired");
  });
});

describe("entering a link code", () => {
  async function openCodeEntry() {
    render();
    await press("Send from this device");
  }
  const input = () => document.getElementById("pairing-join-code-input") as HTMLInputElement;

  it("keeps a code's letters, capitalized, in groups of three, and connects by itself at twelve", async () => {
    await openCodeEntry();
    expect(title()).toBe("Enter Link Code");
    const heroTag = document.querySelector(".pairing-code-entry-hero > .pairing-code-hero-tag");
    expect(heroTag?.textContent?.trim()).toBe("Type code here");
    expect(heroTag?.querySelector("svg")).toBeNull();
    expect(button("Connect").disabled).toBe(true);
    expect(document.querySelectorAll(".pairing-code-tile")).toHaveLength(12);
    typeInto(input(), "kt1");
    expect(input().value).toBe("KT");
    // I, L and O are never in a code: they read as 1 and 0.
    typeInto(input(), "ktq-mp rxILO");
    expect(input().value).toBe("KTQ MPR X");
    expect(button("Connect").disabled).toBe(true);
    expect(api.startClientByCode).not.toHaveBeenCalled();
    typeInto(input(), "ktqmprxdhwabcd");
    expect(input().value).toBe("KTQ MPR XDH WAB");
    await settle();
    expect(api.startClientByCode).toHaveBeenCalledWith(CODE);
    expect(Array.from(document.querySelectorAll(".pairing-code-tile"), (t) => t.textContent).join("")).toBe(CODE);
    // Two rows of three, a gap, and three: the gap goes before the fourth tile of each row.
    const gapBefore = Array.from(document.querySelectorAll(".pairing-code-tile"), (t, i) =>
      t.classList.contains("group-start") ? i : -1,
    ).filter((i) => i >= 0);
    expect(gapBefore).toEqual([3, 9]);
  });

  it("ignores digits, so an older version's six-digit code never connects, and says why", async () => {
    const hint = () => document.querySelector(".pairing-code-digit-hint")?.textContent ?? "";
    await openCodeEntry();
    expect(hint()).toBe("");
    typeInto(input(), "3");
    expect(input().value).toBe("");
    expect(document.querySelectorAll(".pairing-code-tile")).toHaveLength(12);
    expect(hint()).toBe("Codes are 12 letters, with no numbers. If the other device shows 6 digits, update the app on it first.");
    expect(text()).not.toContain("Connects over Wi-Fi");
    // The next letter typed clears it.
    typeInto(input(), "k");
    expect(hint()).toBe("");
    expect(text()).toContain("Connects over Wi-Fi");
    typeInto(input(), "3kt9q");
    expect(input().value).toBe("KTQ");
    expect(hint()).not.toBe("");
    typeInto(input(), "123456");
    await settle();
    expect(input().value).toBe("");
    expect(api.startClientByCode).not.toHaveBeenCalled();
    expect(hint()).toContain("6 digits");
  });

  it("sends a code pasted with its space as its letters only", async () => {
    await openCodeEntry();
    typeInto(input(), "KTQ MPR XDH WAB");
    expect(input().value).toBe("KTQ MPR XDH WAB");
    await settle();
    expect(api.startClientByCode).toHaveBeenCalledWith(CODE);
  });

  it("provides an accessible name for the code input", async () => {
    await openCodeEntry();
    expect(input().getAttribute("aria-label")).toBe("Link code");
  });

  it("connects with the code", async () => {
    await openCodeEntry();
    typeInto(input(), CODE);
    await press("Connect");
    expect(api.startClientByCode).toHaveBeenCalledWith(CODE);
  });

  it("connects when Enter is pressed on a full code only", async () => {
    await openCodeEntry();
    typeInto(input(), "KTQ");
    act(() => input().dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })));
    expect(api.startClientByCode).not.toHaveBeenCalled();
    typeInto(input(), CODE);
    act(() => input().dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })));
    expect(api.startClientByCode).toHaveBeenCalledWith(CODE);
  });

  it("shows a connection error and lets the user retry", async () => {
    api.startClientByCode.mockRejectedValue(new Error("code not found"));
    await openCodeEntry();
    typeInto(input(), CODE);
    await press("Connect");
    expect(text()).toContain("code not found");
    expect(button("Connect").disabled).toBe(false);
  });

  it("clears connection error when going back to the role choice", async () => {
    api.startClientByCode.mockRejectedValue(new Error("code not found"));
    await openCodeEntry();
    typeInto(input(), CODE);
    await press("Connect");
    expect(text()).toContain("code not found");
    expect(document.querySelector(".modal-error")).not.toBeNull();
    await press("Back");
    expect(title()).toBe("Send or Receive Accounts");
    expect(document.querySelector(".modal-error")).toBeNull();
    expect(text()).not.toContain("code not found");
  });

  it("does not leak error to previous view if connect fails after user clicks Back", async () => {
    let rejectConnect!: (err: Error) => void;
    api.startClientByCode.mockImplementation(
      () => new Promise((_, reject) => { rejectConnect = reject; })
    );
    await openCodeEntry();
    typeInto(input(), CODE);
    await press("Connect");
    // Connect is still in-flight. User hits Back now.
    await press("Back");
    expect(title()).toBe("Send or Receive Accounts");
    expect(document.querySelector(".modal-error")).toBeNull();

    // Now the in-flight connect fails with mDNS resolution error
    await act(async () => {
      rejectConnect(new Error("No matching service found for link code 016142"));
    });

    // The error MUST NOT appear on the role choice!
    expect(document.querySelector(".modal-error")).toBeNull();
    expect(text()).not.toContain("No matching service found");
  });

  it("dismisses active error message when Escape is pressed", async () => {
    api.startClientByCode.mockRejectedValue(new Error("code not found"));
    await openCodeEntry();
    typeInto(input(), CODE);
    await press("Connect");
    expect(document.querySelector(".modal-error")).not.toBeNull();

    // Hit Escape / back key
    await act(async () => {
      document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
    });
    await settle();

    // The error disappears while staying on the screen
    expect(document.querySelector(".modal-error")).toBeNull();
    expect(title()).toBe("Enter Link Code");
  });

  it("hides the connection error from its X", async () => {
    api.startClientByCode.mockRejectedValue(new Error("code not found"));
    await openCodeEntry();
    typeInto(input(), CODE);
    await press("Connect");
    expect(document.querySelector(".modal-error")?.textContent).toContain("code not found");
    click(document.querySelector<HTMLButtonElement>('.modal-error [aria-label="Dismiss error"]')!);
    await settle();
    expect(document.querySelector(".modal-error")).toBeNull();
    expect(title()).toBe("Enter Link Code");
  });

  it("keeps the connection error visible over time until its X dismisses it", async () => {
    vi.useFakeTimers();
    try {
      api.startClientByCode.mockRejectedValue(new Error("code not found"));
      await openCodeEntry();
      typeInto(input(), CODE);
      await press("Connect");
      expect(text()).toContain("code not found");
      expect(document.querySelector(".modal-error")).not.toBeNull();
      await act(async () => {
        vi.advanceTimersByTime(60_000);
      });
      expect(document.querySelector(".modal-error")).not.toBeNull();
      expect(text()).toContain("code not found");
      click(document.querySelector<HTMLButtonElement>('.modal-error [aria-label="Dismiss error"]')!);
      await settle();
      expect(document.querySelector(".modal-error")).toBeNull();
    } finally {
      vi.useRealTimers();
    }
  });

  it("goes back to the role choice", async () => {
    await openCodeEntry();
    await press("Back");
    expect(title()).toBe("Send or Receive Accounts");
  });

  it("keeps the typed code when Try Again follows a failed connection", async () => {
    await openCodeEntry();
    typeInto(input(), CODE);
    await press("Connect");
    await emit({ status: "failed", data: { error: { code: "pairing" as const, message: "The link to the other device broke." } } });
    await press("Try Again");
    expect(api.logRetry).toHaveBeenCalledWith("send", "code", "wifi");
    expect(title()).toBe("Enter Link Code");
    expect(input().value).toBe("KTQ MPR XDH WAB");
  });

  it("starts with an empty code when Try Again follows the other device declining", async () => {
    await openCodeEntry();
    typeInto(input(), CODE);
    await settle();
    await emit({ status: "failed", data: { error: { code: "cancelled" as const, message: "The other device declined the transfer." } } });
    await press("Try Again");
    expect(title()).toBe("Enter Link Code");
    expect(input().value).toBe("");
  });

  it("badges the sending code screen and enables Connect only when all twelve letters are entered", async () => {
    await openCodeEntry();
    const connect = () =>
      Array.from(document.querySelectorAll("button")).find((button) => button.textContent === "Connect") as HTMLButtonElement;
    const badge = () => document.querySelector(".pairing-role-badge");
    expect(badge()?.textContent).toBe("Sending");
    expect(badge()?.classList.contains("is-send")).toBe(true);
    expect(badge()?.querySelector("svg")).not.toBeNull();
    expect(document.querySelector(".pairing-code-count")).toBeNull();
    typeInto(input(), "KTQMP");
    expect(document.querySelector(".pairing-code-count")).toBeNull();
    expect(connect().disabled).toBe(true);
  });

  it("lets the user click any filled tile to replace that letter in place", async () => {
    await openCodeEntry();
    typeInto(input(), "KTQMPRXDH");
    expect(input().value).toBe("KTQ MPR XDH");

    const tiles = () => Array.from(document.querySelectorAll<HTMLElement>(".pairing-code-tile"));
    // Click tile 3 ('M') and type 'n' (simulating single-char insertion at the caret after 'M').
    click(tiles()[3]);
    expect(tiles()[3].classList.contains("is-active")).toBe(true);
    expect(tiles()[9].classList.contains("is-active")).toBe(false);

    typeInto(input(), "KTQ MnPR XDH");
    expect(input().value).toBe("KTQ NPR XDH");
    // Cursor advances to tile 4 ('P') so adjacent typos can be fixed right away.
    expect(tiles()[4].classList.contains("is-active")).toBe(true);

    // Invalid letters (I, L, O) or digits are ignored without erasing or shifting tile 4 ('P').
    typeInto(input(), "KTQ NPiR XDH");
    expect(input().value).toBe("KTQ NPR XDH");
    expect(tiles()[4].classList.contains("is-active")).toBe(true);

    // Replace tile 4 ('P') with 'z' too.
    typeInto(input(), "KTQ NPzR XDH");
    expect(input().value).toBe("KTQ NZR XDH");
  });

  it("lets the user edit individual letters on a full code after Try Again, including row 2", async () => {
    await openCodeEntry();
    typeInto(input(), CODE);
    await settle();
    await emit({ status: "failed", data: { error: { code: "pairing" as const, message: "The link to the other device broke." } } });
    await press("Try Again");
    expect(input().value).toBe("KTQ MPR XDH WAB");

    const tiles = () => Array.from(document.querySelectorAll<HTMLElement>(".pairing-code-tile"));
    // Click tile 8 ('H' on the second row) via coordinate hit-testing on the input overlay.
    const rect8 = rect(100, 80, 40, 50);
    tiles()[8].getBoundingClientRect = () => rect8 as DOMRect;
    act(() => {
      input().dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, clientX: 120, clientY: 100 }));
    });
    expect(tiles()[8].classList.contains("is-active")).toBe(true);

    // Replace 'H' with 'C' without auto-submitting mid-edit.
    api.startClientByCode.mockClear();
    typeInto(input(), "KTQ MPR XDHc WAB");
    expect(input().value).toBe("KTQ MPR XDC WAB");
    expect(api.startClientByCode).not.toHaveBeenCalled();

    await press("Connect");
    expect(api.startClientByCode).toHaveBeenCalledWith("KTQMPRXDCWAB");
  });

  it("clears a clicked tile on Backspace without shifting later letters, then fills it in place", async () => {
    await openCodeEntry();
    typeInto(input(), CODE);
    await settle();
    await emit({ status: "failed", data: { error: { code: "pairing" as const, message: "The link to the other device broke." } } });
    await press("Try Again");

    const tiles = () => Array.from(document.querySelectorAll<HTMLElement>(".pairing-code-tile"));
    click(tiles()[3]);
    act(() => input().dispatchEvent(new KeyboardEvent("keydown", { key: "Backspace", bubbles: true, cancelable: true })));

    // Tile 3 is now empty, while tiles 4..11 ('PRXDHWAB') stayed in place and Connect is disabled.
    expect(tiles()[3].textContent).toBe("");
    expect(tiles()[4].textContent).toBe("P");
    expect(tiles()[11].textContent).toBe("B");
    expect(tiles()[3].classList.contains("is-active")).toBe(true);
    expect(button("Connect").disabled).toBe(true);

    // Typing 'N' fills tile 3 and auto-connects the now-complete 12-letter code.
    api.startClientByCode.mockClear();
    typeInto(input(), "KTQ _nPR XDH WAB");
    await settle();
    expect(input().value).toBe("KTQ NPR XDH WAB");
    expect(api.startClientByCode).toHaveBeenCalledWith("KTQNPRXDHWAB");
  });

  it("navigates tiles with ArrowLeft and ArrowRight", async () => {
    await openCodeEntry();
    typeInto(input(), "KTQMPR");
    const tiles = () => Array.from(document.querySelectorAll<HTMLElement>(".pairing-code-tile"));
    expect(tiles()[6].classList.contains("is-active")).toBe(true);

    act(() => input().dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowLeft", bubbles: true, cancelable: true })));
    expect(tiles()[5].classList.contains("is-active")).toBe(true);

    act(() => input().dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowLeft", bubbles: true, cancelable: true })));
    expect(tiles()[4].classList.contains("is-active")).toBe(true);

    act(() => input().dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true, cancelable: true })));
    expect(tiles()[5].classList.contains("is-active")).toBe(true);

    act(() => input().dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true, cancelable: true })));
    expect(tiles()[6].classList.contains("is-active")).toBe(true);
  });
});

describe("transfer by file", () => {
  const codeInput = () => document.getElementById("pairing-join-code-input") as HTMLInputElement;

  /** Send and type the code; the search finds no one, so the file goes by AirDrop by itself. */
  async function sendWithCode() {
    api.startClientByCode.mockRejectedValue(SEARCH_FOUND_NO_ONE);
    render();
    await press("Send from this device");
    typeInto(codeInput(), CODE);
    await settle();
  }

  /** A file the watch on Downloads picks up at its next poll. */
  async function arrives(opened: unknown) {
    api.pollForFile.mockResolvedValueOnce(opened);
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 1100));
    });
    await settle();
  }

  it("names AirDrop on a Mac and sends the accounts as one file by itself", async () => {
    api.startClientByCode.mockRejectedValue(SEARCH_FOUND_NO_ONE);
    render();
    await press("Send from this device");
    // No button: Wi-Fi first, then AirDrop by itself.
    expect(buttons().some((b) => b.textContent?.includes("Use AirDrop"))).toBe(false);
    typeInto(codeInput(), CODE);
    await settle();
    expect(api.sendFile).toHaveBeenCalledWith(CODE, true, { marker: true });
    expect(api.shareFile).toHaveBeenCalledTimes(1);
    expect(api.saveFile).not.toHaveBeenCalled();
    expect(title()).toBe("Sending by AirDrop");
    // On a phone the share sheet covers the lower half: this dialog sits at the top instead.
    expect(document.querySelector(".pairing-modal")?.className).toContain("view-file-send");
    expect(text()).toContain("Your accounts are encrypted and ready to send.");
    expect(text()).toContain("Accounts encrypted");
    expect(text()).toContain("File protected with your link code");
    expect(text()).toContain("Select the other device");
    expect(text()).toContain("Choose it in the AirDrop menu");
    expect(text()).toContain("Accept and confirm");
    expect(text()).toContain("Accept the file there, then tap Add Accounts");
    expect(text()).toContain("Why AirDrop?");
    expect(text()).toContain(
      "Sync directly between nearby devices. Ideal when they can't find each other over Wi-Fi or when a VPN gets in the way.",
    );
    // Nothing comes back: the sender waits for no file.
    expect(api.watchForFile).not.toHaveBeenCalled();
    await press("Done");
    expect(onClose).toHaveBeenCalledTimes(1);
  });


  it("moves on to the other device once the share menu says the file went", async () => {
    await sendWithCode();
    const current = () => document.querySelector(".pairing-send-steps li.is-current")?.textContent ?? "";
    const share = (outcome: string) =>
      act(() => {
        window.dispatchEvent(new CustomEvent("aiut-file-share-outcome", { detail: outcome }));
      });
    expect(current()).toContain("Select the other device");
    // AirDrop sent it (Mac, iPhone), or an app was chosen for it (Android, Windows).
    share("sent");
    expect(current()).toContain("Accept and confirm");
    expect(document.querySelectorAll(".pairing-send-steps li.is-done")).toHaveLength(2);
    // Sending again starts over at choosing the device.
    await press("Send again");
    expect(current()).toContain("Select the other device");
    share("chosen");
    expect(current()).toContain("Accept and confirm");
    // AirDrop failed or the menu was closed: back to choosing.
    share("failed");
    expect(current()).toContain("Select the other device");
    share("nonsense");
    expect(current()).toContain("Select the other device");
  });

  it("says to pick the device in Quick Share once Windows opened it with the file", async () => {
    pretendToBe("windows");
    await sendWithCode();
    act(() => {
      window.dispatchEvent(new CustomEvent("aiut-file-share-outcome", { detail: "preloaded" }));
    });
    expect(popup()).toBeNull();
    expect(text()).toContain("Quick Share opened with your encrypted file.");
    expect(document.querySelector(".pairing-drag-chip")).toBeNull();
    expect(document.querySelector(".pairing-send-steps li.is-current")?.textContent).toContain("Accept and confirm");
    // Sending again starts over, so nothing is claimed until Quick Share answers.
    await press("Send again");
    expect(text()).not.toContain("Quick Share opened with your encrypted file.");
  });

  it("keeps the file to drag when it was let go without reaching another app", async () => {
    pretendToBe("windows");
    await sendWithCode();
    act(() => {
      window.dispatchEvent(new CustomEvent("aiut-file-share-outcome", { detail: "drag-fallback" }));
    });
    const chip = document.querySelector<HTMLElement>(".pairing-drag-chip")!;
    await act(async () => {
      chip.dispatchEvent(new PointerEvent("pointerdown", { button: 0, buttons: 1, clientX: 10, clientY: 10, bubbles: true }));
      chip.dispatchEvent(new PointerEvent("pointermove", { button: 0, buttons: 1, clientX: 25, clientY: 10, bubbles: true }));
    });
    await settle();
    expect(api.dragFile).toHaveBeenCalledTimes(1);
    expect(document.querySelector(".pairing-drag-chip")).not.toBeNull();
    expect(document.querySelector(".pairing-send-steps li.is-current")?.textContent).toContain("Select the other device");
  });

  it("shows the file to drag and Show file in Explorer when Quick Share opened without it", async () => {
    pretendToBe("windows");
    api.dragFile.mockResolvedValue(true);
    await sendWithCode();
    act(() => {
      window.dispatchEvent(new CustomEvent("aiut-file-share-outcome", { detail: "drag-fallback" }));
    });
    expect(popup()).toBeNull();
    expect(text()).toContain("Drag this file into the Quick Share window");
    const chip = document.querySelector<HTMLElement>(".pairing-drag-chip");
    expect(chip).not.toBeNull();
    // Moving fewer than 4px does not trigger a drag.
    act(() => {
      chip!.dispatchEvent(new PointerEvent("pointerdown", { button: 0, buttons: 1, clientX: 10, clientY: 10, bubbles: true }));
      chip!.dispatchEvent(new PointerEvent("pointermove", { button: 0, buttons: 1, clientX: 11, clientY: 11, bubbles: true }));
      chip!.dispatchEvent(new PointerEvent("pointerup", { button: 0, buttons: 0, clientX: 11, clientY: 11, bubbles: true }));
    });
    expect(api.dragFile).not.toHaveBeenCalled();

    // Show file in Explorer triggers pairing_file_reveal.
    await press("Show file in Explorer");
    expect(api.revealFile).toHaveBeenCalledTimes(1);

    // Dragging past the 4px threshold starts native drag and ticks Step 2 once dropped.
    await act(async () => {
      chip!.dispatchEvent(new PointerEvent("pointerdown", { button: 0, buttons: 1, clientX: 10, clientY: 10, bubbles: true }));
      chip!.dispatchEvent(new PointerEvent("pointermove", { button: 0, buttons: 1, clientX: 25, clientY: 10, bubbles: true }));
    });
    await settle();
    expect(api.dragFile).toHaveBeenCalledTimes(1);
    expect(document.querySelector(".pairing-drag-chip")).toBeNull();
    expect(document.querySelector(".pairing-send-steps li.is-current")?.textContent).toContain("Accept and confirm");
  });

  it("offers Save to a File and Open Windows Share inline when Windows has no Quick Share", async () => {
    pretendToBe("windows");
    api.quickShareInstalled.mockResolvedValue(false);
    await sendWithCode();
    act(() => {
      window.dispatchEvent(new CustomEvent("aiut-file-share-outcome", { detail: "not-installed" }));
    });
    expect(popup()).toBeNull();
    expect(text()).toContain("Quick Share for Windows wasn't found");
    await press("Open Windows Share");
    expect(api.shareFileSystem).toHaveBeenCalledTimes(1);
    await press("Save to a File");
    expect(api.saveFile).toHaveBeenCalledTimes(1);
  });

  it("links the sender to the Quick Share download, and offers to send again once it is installed", async () => {
    pretendToBe("windows");
    api.quickShareInstalled.mockResolvedValue(false);
    await sendWithCode();
    act(() => {
      window.dispatchEvent(new CustomEvent("aiut-file-share-outcome", { detail: "not-installed" }));
    });
    click(document.querySelector(".pairing-fallback-card a")!);
    expect(openSafeUrl).toHaveBeenCalledWith("https://www.android.com/quick-share/with-windows-pc/");
    api.quickShareInstalled.mockResolvedValue(true);
    window.dispatchEvent(new Event("focus"));
    await settle();
    expect(document.querySelector(".pairing-fallback-card")).toBeNull();
    const sent = api.shareFile.mock.calls.length;
    await press("Send again");
    expect(api.shareFile).toHaveBeenCalledTimes(sent + 1);
  });

  it("sends the file again or saves a copy", async () => {
    await sendWithCode();
    await press("Send again");
    expect(api.shareFile).toHaveBeenCalledTimes(2);
    await press("Save to a file instead");
    expect(api.saveFile).toHaveBeenCalledTimes(1);
    expect(api.sendFile).toHaveBeenCalledTimes(1);
  });

  it("saves the file where there is no share menu", async () => {
    api.sendFile.mockResolvedValue(false);
    await sendWithCode();
    expect(api.saveFile).toHaveBeenCalledTimes(1);
    expect(api.shareFile).not.toHaveBeenCalled();
    expect(text()).not.toContain("Send again");
    expect(text()).toContain("Save to a file instead");
  });

  it("offers Try Again when the file can't be made", async () => {
    api.sendFile.mockRejectedValueOnce(new Error("disk full"));
    await sendWithCode();
    expect(text()).toContain("disk full");
    expect(title()).toBe("Sending by AirDrop");
    expect(api.shareFile).not.toHaveBeenCalled();
    await press("Try Again");
    expect(api.sendFile).toHaveBeenCalledTimes(2);
    expect(api.shareFile).toHaveBeenCalledTimes(1);
  });

  it("goes back to the code, still typed, from a file that couldn't be made", async () => {
    api.sendFile.mockRejectedValueOnce(new Error("disk full"));
    await sendWithCode();
    await press("Back");
    expect(title()).toBe("Enter Link Code");
    expect(codeInput().value).toBe("KTQ MPR XDH WAB");
  });

  it("asks before adding the accounts of a file that arrives while showing the code", async () => {
    render();
    await press("Receive on this device");
    expect(api.watchForFile).toHaveBeenCalledTimes(1);
    await arrives(PREVIEW);
    // Asked in the dialog itself, with no popup over it.
    expect(document.querySelector(".confirm-dialog-backdrop")).toBeNull();
    expect(title()).toBe("Receiving by AirDrop");
    expect(text()).toContain("Are you sure you want to add these 2 accounts from the other device?");
    expect(text()).toContain("File received via AirDrop");
    expect(api.importFile).not.toHaveBeenCalled();
    await press("Add Accounts");
    expect(api.importFile).toHaveBeenCalledWith("ticket-1", true);
    expect(onCompleted).toHaveBeenCalledTimes(1);
    expect(title()).toBe("Devices Linked");
  }, 10_000);

  /** The watch picks a file up, and the backend ends the session (the code is used up) before it answers. */
  async function opensAfterTheCodeIsUsedUp() {
    let answer: (opened: typeof PREVIEW) => void = () => {};
    const asked = new Promise<void>((resolve) => {
      api.pollForFile.mockImplementationOnce(() => {
        resolve();
        return new Promise((done) => (answer = done));
      });
    });
    await act(async () => asked);
    await emit({ status: "idle" });
    return async () => {
      await act(async () => answer(PREVIEW));
      await settle();
    };
  }

  it("adds a file whose code was reported used up before the file was handed over", async () => {
    render();
    await press("Receive on this device");
    const handOver = await opensAfterTheCodeIsUsedUp();
    await handOver();
    expect(text()).toContain("Are you sure you want to add these 2 accounts");
    await press("Add Accounts");
    expect(api.importFile).toHaveBeenCalledWith("ticket-1", true);
  }, 10_000);

  it("drops a file handed over after its user went back", async () => {
    render();
    await press("Receive on this device");
    const handOver = await opensAfterTheCodeIsUsedUp();
    await press("Back");
    await handOver();
    expect(title()).toBe("Send or Receive Accounts");
    expect(text()).not.toContain("Are you sure you want to add");
  }, 10_000);

  it("asks beside Add Accounts whether to take the file's settings too", async () => {
    render();
    await press("Receive on this device");
    await arrives(PREVIEW);
    click(document.querySelector<HTMLElement>(".pairing-settings-toggle [role=switch]")!);
    await press("Add Accounts");
    expect(api.importFile).toHaveBeenCalledWith("ticket-1", false);
  }, 10_000);

  it("adds nothing when Cancel is pressed, and closes Sync Devices", async () => {
    render();
    await press("Receive on this device");
    await arrives(PREVIEW);
    expect(text()).toContain("Are you sure you want to add these 2 accounts");
    await press("Cancel");
    expect(api.importFile).not.toHaveBeenCalled();
    expect(cancelPairing).toHaveBeenCalled();
    expect(onClose).toHaveBeenCalledTimes(1);
  }, 10_000);

  it("says one account in the singular", async () => {
    render();
    await press("Receive on this device");
    await arrives({ accountCount: 1, ticket: "ticket-1" });
    expect(text()).toContain("Are you sure you want to add this account from the other device?");
  }, 10_000);

  it("shows why a file that arrived did not open, and keeps waiting", async () => {
    render();
    await press("Receive on this device");
    api.pollForFile.mockRejectedValueOnce({
      code: "pairing",
      message: "This file doesn't match the code shown here, or it is damaged.",
    });
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 1100));
    });
    await settle();
    expect(document.querySelector(".modal-error")?.textContent).toContain("doesn't match the code shown here");
    expect(title()).toBe("Show Link Code");
    expect(api.importFile).not.toHaveBeenCalled();
  }, 10_000);

  it("says why the accounts couldn't be added, with Back to start over", async () => {
    api.importFile.mockRejectedValue(new Error("store locked"));
    render();
    await press("Receive on this device");
    await arrives(PREVIEW);
    await press("Add Accounts");
    expect(text()).toContain("store locked");
    expect(title()).toBe("Receiving by AirDrop");
    await press("Back");
    expect(title()).toBe("Send or Receive Accounts");
  }, 10_000);

  it("watches Downloads only while a link code is shown", async () => {
    render();
    await press("Receive on this device");
    expect(api.watchForFile).toHaveBeenCalledTimes(1);
    await press("Back");
    expect(api.stopWatchingForFile).toHaveBeenCalled();
  });

  it("asks an Android receiver for file access in a popup, and nothing about being discoverable", async () => {
    pretendToBe("android");
    api.watchForFile.mockResolvedValue({ watching: false, needsAccess: true });
    render();
    await press("Receive on this device");
    // No Use Quick Share button on the receiving screen: the popup comes by itself.
    expect(buttons().some((b) => b.textContent?.includes("Use Quick Share"))).toBe(false);
    expect(popupTitle()).toBe("Allow File Access");
    expect(popup()?.textContent).toContain("Automatically add accounts received through Quick Share.");
    expect(popup()?.textContent).toContain("Why access is needed");
    expect(popup()?.textContent).toContain(
      "AI Usage Tracker needs access to Quick Share files saved in Downloads to automatically sync your accounts.",
    );
    expect(popup()?.textContent).toContain("Limited access");
    expect(popup()?.textContent).toContain(
      "Only files used by Sync Devices are opened. Other files remain untouched.",
    );
    await pressIn("Allow Access");
    expect(api.requestFileAccess).toHaveBeenCalledTimes(1);
    // Asked once. No app can reach Quick Share's visibility setting on Android, so that isn't asked.
    expect(popup()).toBeNull();
    expect(title()).toBe("Show Link Code");
  });

  it("tells an Android receiver where Quick Share's Who can share with you setting is, in place of a button", async () => {
    pretendToBe("android");
    render();
    await press("Receive on this device");
    const note = document.querySelector(".pairing-discover-note");
    expect(note?.textContent).toContain(
      "To use Quick Share, set Who can share with you to Everyone for 10 minutes. Search for Quick Share in your device Settings to change this, then return here.",
    );
    expect(Array.from(note!.querySelectorAll("strong"), (b) => b.textContent)).toEqual([
      "Quick Share",
      "Who can share with you",
      "Everyone for 10 minutes",
      "Settings",
    ]);
  });

  it("shows the AirDrop version of that note on iPhone, with no popup", async () => {
    pretendToBe("iphone");
    api.watchForFile.mockResolvedValue({ watching: false, needsAccess: false });
    render();
    await press("Receive on this device");
    const note = document.querySelector(".pairing-discover-note");
    expect(note?.textContent).toBe(
      "To use AirDrop, set it to Everyone for 10 minutes. Search for AirDrop in your device Settings to change this, then return here.",
    );
    expect(document.querySelector(".pairing-open-file-btn")).toBeNull();
    expect(Array.from(note!.querySelectorAll("strong"), (b) => b.textContent)).toEqual([
      "AirDrop",
      "Everyone for 10 minutes",
      "Settings",
    ]);
    expect(popup()).toBeNull();
  });

  it("shows that note only on phones", async () => {
    render();
    await press("Receive on this device");
    expect(document.querySelector(".pairing-discover-note")).toBeNull();
  });

  it("closes the file access popup from Not Now", async () => {
    pretendToBe("android");
    api.watchForFile.mockResolvedValue({ watching: false, needsAccess: true });
    render();
    await press("Receive on this device");
    await pressIn("Not Now");
    expect(api.requestFileAccess).not.toHaveBeenCalled();
    expect(popup()).toBeNull();
  });

  it("asks nothing once file access is allowed, nor on the sending phone", async () => {
    pretendToBe("android");
    render();
    await press("Receive on this device");
    expect(popup()).toBeNull();
    await press("Back");
    await press("Send from this device");
    expect(popup()).toBeNull();
  });

  it("asks a Mac receiving by AirDrop to be discoverable, and opens AirDrop", async () => {
    render();
    await press("Receive on this device");
    expect(popup()?.classList.contains("discoverable-dialog")).toBe(true);
    expect(popup()?.textContent).toContain(
      "You must set AirDrop to Everyone to allow devices to sync.",
    );
    const note = popup()?.querySelector(".confirm-dialog-note.is-inline");
    expect(note).not.toBeNull();
    expect(note?.querySelector(".discoverable-note-icon svg")).not.toBeNull();
    expect(note?.textContent).toContain(
      "Go to Open AirDrop, set Allow me to be discovered by to Everyone, then return here for the link code.",
    );
    expect(Array.from(popup()!.querySelectorAll(".confirm-dialog-body strong, .confirm-dialog-note strong"), (b) => b.textContent)).toEqual([
      "AirDrop",
      "Everyone",
      "Allow me to be discovered by",
      "Everyone",
    ]);
    const actions = popup()?.querySelector(".modal-actions.is-split");
    expect(actions).not.toBeNull();
    const popupButtons = Array.from(actions?.querySelectorAll("button") ?? []);
    expect(popupButtons[0]?.textContent).toBe("Not Now");
    expect(popupButtons[0]?.classList.contains("button-tertiary")).toBe(true);
    expect(popupButtons[1]?.textContent).toBe("Open AirDrop");
    expect(popupButtons[1]?.classList.contains("primary")).toBe(true);
    await pressIn("Open AirDrop");
    expect(api.openReceiveSettings).toHaveBeenCalledTimes(1);
  });

  it("points Windows to Quick Share's Receiving setting, and says nothing of Nearby sharing", async () => {
    pretendToBe("windows");
    render();
    await press("Receive on this device");
    expect(popup()?.textContent).toContain("In Quick Share, set Receiving to Everyone, then come back here");
    expect(popup()?.textContent).not.toContain("Nearby");
    await pressIn("Open Quick Share");
    expect(api.openReceiveSettings).toHaveBeenCalledTimes(1);
  });

  it("points Windows without Quick Share to Nearby sharing", async () => {
    pretendToBe("windows");
    api.quickShareInstalled.mockResolvedValue(false);
    render();
    await press("Receive on this device");
    expect(popup()?.textContent).toContain("In Settings, select Everyone nearby, then come back here");
    await pressIn("Open Nearby Sharing");
    expect(api.openReceiveSettings).toHaveBeenCalledTimes(1);
  });

  it("links to the Quick Share download, and notices it was installed on coming back", async () => {
    pretendToBe("windows");
    api.quickShareInstalled.mockResolvedValue(false);
    render();
    await press("Receive on this device");
    click(popup()!.querySelector("a")!);
    await settle();
    expect(openSafeUrl).toHaveBeenCalledWith("https://www.android.com/quick-share/with-windows-pc/");
    api.quickShareInstalled.mockResolvedValue(true);
    api.status.mockResolvedValue({ status: "hostWaiting", data: HOST_INIT });
    window.dispatchEvent(new Event("focus"));
    await settle();
    expect(popup()?.textContent).toContain("In Quick Share, set Receiving to Everyone");
  });

  it("waits to know whether Windows has Quick Share before asking", async () => {
    pretendToBe("windows");
    let answer: (installed: boolean) => void = () => {};
    api.quickShareInstalled.mockReturnValue(new Promise<boolean>((resolve) => (answer = resolve)));
    render();
    await press("Receive on this device");
    expect(popup()).toBeNull();
    answer(true);
    await settle();
    expect(popup()?.textContent).toContain("Open Quick Share");
  });

  it("asks nothing about visibility where there is no AirDrop or Quick Share", async () => {
    pretendToBe("linux");
    render();
    await press("Receive on this device");
    expect(document.querySelector(".confirm-dialog-backdrop")).toBeNull();
  });

  it("offers no AirDrop or Quick Share where there is none", async () => {
    pretendToBe("linux");
    render();
    await press("Receive on this device");
    expect(text()).not.toContain("Use Quick Share");
    expect(api.watchForFile).not.toHaveBeenCalled();
    await press("Back");
    await press("Send from this device");
    expect(text()).not.toContain("Use Quick Share");
  });

  describe("a file tapped in Quick Share", () => {
    /** The app comes back to the front with a tapped file waiting. */
    const comeBackWithTappedFile = async () => {
      api.tappedFilePending.mockResolvedValue(true);
      await act(async () => {
        document.dispatchEvent(new Event("visibilitychange"));
      });
      await settle();
    };

    it("adds a tapped file on the device showing the code", async () => {
      pretendToBe("android");
      api.openTappedFile.mockResolvedValue(PREVIEW);
      render();
      await press("Receive on this device");
      expect(api.openTappedFile).not.toHaveBeenCalled();
      await comeBackWithTappedFile();
      expect(api.openTappedFile).toHaveBeenCalledTimes(1);
      await press("Add Accounts");
      expect(api.importFile).toHaveBeenCalledWith("ticket-1", true);
      expect(title()).toBe("Devices Linked");
    });

    it("ignores a tap on the file that was already picked up from Downloads", async () => {
      pretendToBe("android");
      api.openTappedFile.mockRejectedValue({ code: "pairing", message: "Couldn't read that file. Choose it again." });
      render();
      await press("Receive on this device");
      await arrives(PREVIEW);
      await comeBackWithTappedFile();
      // Taken, so it is not offered again once Sync Devices closes.
      expect(api.openTappedFile).toHaveBeenCalledTimes(1);
      expect(document.querySelector(".modal-error")).toBeNull();
      await press("Add Accounts");
      expect(api.importFile).toHaveBeenCalledWith("ticket-1", true);
    }, 10_000);

    it("says why a tapped file did not open", async () => {
      pretendToBe("android");
      api.openTappedFile.mockRejectedValue({
        code: "pairing",
        message: "This isn't a Sync Devices file. Choose the file the other device sent.",
      });
      render();
      await comeBackWithTappedFile();
      expect(document.querySelector(".modal-error")?.textContent).toContain("isn't a Sync Devices file");
    });

    describe("when the app coming back is noticed twice at once", () => {
      /** One waiting file, as the native side has it: only the first to ask gets it, a moment later. */
      const comeBackTwice = async (answer: () => Promise<typeof PREVIEW>) => {
        let waiting = true;
        api.tappedFilePending.mockImplementation(() => Promise.resolve(waiting));
        api.openTappedFile.mockImplementation(async () => {
          if (!waiting) return null;
          waiting = false;
          await new Promise((resolve) => setTimeout(resolve, 20));
          return answer();
        });
        await act(async () => {
          window.dispatchEvent(new Event(TRANSFER_FILE_TAPPED_EVENT));
          document.dispatchEvent(new Event("visibilitychange"));
          window.dispatchEvent(new Event("focus"));
          await new Promise((resolve) => setTimeout(resolve, 60));
        });
        await settle();
      };

      it.each(["android", "iphone", "mac"] as const)("still asks to add the accounts (%s)", async (device) => {
        pretendToBe(device);
        render();
        await press("Receive on this device");
        await comeBackTwice(() => Promise.resolve(PREVIEW));
        await press("Add Accounts");
        expect(api.importFile).toHaveBeenCalledWith("ticket-1", true);
      });

      it("still says why the file did not open", async () => {
        pretendToBe("android");
        render();
        await press("Receive on this device");
        await comeBackTwice(() =>
          Promise.reject({ code: "pairing", message: "This isn't a Sync Devices file. Choose the file the other device sent." }),
        );
        expect(document.querySelector(".modal-error")?.textContent).toContain("isn't a Sync Devices file");
      });
    });

    it.each([
      ["tapped on Android", "android"],
      ["AirDropped to an iPhone", "iphone"],
      ["AirDropped to a Mac", "mac"],
    ] as const)("adds a file %s while the app was running", async (_how, device) => {
      pretendToBe(device);
      api.openTappedFile.mockResolvedValue(PREVIEW);
      render();
      await press("Receive on this device");
      api.tappedFilePending.mockResolvedValue(true);
      await act(async () => {
        window.dispatchEvent(new Event(TRANSFER_FILE_TAPPED_EVENT));
      });
      await settle();
      await press("Add Accounts");
      expect(api.importFile).toHaveBeenCalledWith("ticket-1", true);
    });

    it("polls the iOS inbox while showing a code even if no native event fires", async () => {
      vi.useFakeTimers();
      try {
        pretendToBe("iphone");
        api.openTappedFile.mockResolvedValue(PREVIEW);
        render();
        await press("Receive on this device");
        api.tappedFilePending.mockResolvedValue(true);
        await act(async () => {
          vi.advanceTimersByTime(600);
        });
        await settle();
        expect(api.openTappedFile).toHaveBeenCalledTimes(1);
        await press("Add Accounts");
        expect(api.importFile).toHaveBeenCalledWith("ticket-1", true);
      } finally {
        vi.useRealTimers();
      }
    });

    it("asks an iPhone receiver for one-time Downloads folder access when not granted yet", async () => {
      pretendToBe("iphone");
      api.watchForFile.mockResolvedValue({ watching: false, needsAccess: true });
      render();
      await press("Receive on this device");
      expect(popupTitle()).toBe("Allow File Access");
      expect(popup()?.textContent).toContain("Automatically add accounts received through AirDrop.");
      expect(popup()?.textContent).toContain("On the next screen, open your Downloads folder and tap Open.");
      await pressIn("Allow Access");
      expect(api.requestFileAccess).toHaveBeenCalledTimes(1);
    });

    it("does not show the Open File from Files fallback button or Downloads copy on iPhone", async () => {
      pretendToBe("iphone");
      render();
      await press("Receive on this device");
      expect(text()).not.toContain("AirDrop files saved to Downloads are picked up automatically");
      expect(text()).not.toContain("Open File from Files");
    });

    it("is not looked for on Windows or Linux", async () => {
      pretendToBe("windows");
      render();
      await comeBackWithTappedFile();
      expect(api.tappedFilePending).not.toHaveBeenCalled();
      expect(api.openTappedFile).not.toHaveBeenCalled();
    });
  });

  it("is offered on iPhone, which shares by AirDrop and saves from the share sheet", async () => {
    pretendToBe("iphone");
    render();
    await press("Receive on this device");
    expect(text()).toContain("Waiting for the other device to connect…");
    expect(text()).toContain(
      "To use AirDrop, set it to Everyone for 10 minutes. Search for AirDrop in your device Settings to change this, then return here.",
    );
    await press("Back");
    api.startClientByCode.mockRejectedValue(SEARCH_FOUND_NO_ONE);
    await press("Send from this device");
    typeInto(codeInput(), CODE);
    await settle();
    expect(api.shareFile).toHaveBeenCalledTimes(1);
    expect(button("Send again").getAttribute("aria-label")).toBe("Send again via AirDrop");
    // Save to Files is in the share sheet.
    expect(text()).not.toContain("Save to a file");
  });
});

describe("AirDrop or Quick Share when the code finds no one on the network", () => {
  const codeInput = () => document.getElementById("pairing-join-code-input") as HTMLInputElement;
  const NOT_FOUND = "No device is showing a link code on this Wi-Fi network.";
  const searchSeconds = async (seconds: number) => {
    await act(async () => {
      vi.advanceTimersByTime(seconds * 1000);
    });
    await settle();
  };
  /** Ends the network search: it found no one. */
  let notFound: () => Promise<void>;

  beforeEach(() => {
    vi.useFakeTimers();
    pretendToBe("android");
    // The network search runs until the test ends it.
    api.startClientByCode.mockImplementation(
      () =>
        new Promise((_resolve, reject) => {
          notFound = async () => {
            await act(async () => reject({ code: "not_found", message: NOT_FOUND }));
            await settle();
          };
        }),
    );
  });
  afterEach(() => {
    vi.useRealTimers();
  });

  /** Send and type the code, which starts the search by itself. */
  async function searchForCode(code = CODE) {
    render();
    await press("Send from this device");
    typeInto(codeInput(), code);
    await settle();
  }

  it("counts down the search, then sends by Quick Share by itself once it finds no one", async () => {
    await searchForCode();
    expect(api.startClientByCode).toHaveBeenCalledWith(CODE);
    expect(text()).toContain("Looking for the other device on Wi-Fi…");
    expect(text()).toContain("If not found within 10 seconds, Quick Share will be used instead.");
    expect(Array.from(document.querySelectorAll("#pairing-code-help strong"), (b) => b.textContent)).toEqual([
      "10 seconds",
      "Quick Share",
    ]);
    // No button: Wi-Fi first, and the switch is automatic.
    expect(buttons().some((b) => b.textContent?.includes("Use Quick Share"))).toBe(false);
    await searchSeconds(3);
    expect(document.querySelector("#pairing-code-help strong")?.textContent).toBe("7 seconds");
    await searchSeconds(7);
    expect(text()).toContain("Finishing the search on Wi-Fi…");
    // The countdown is only shown: the search's own end decides.
    expect(api.sendFile).not.toHaveBeenCalled();
    await notFound();
    expect(api.sendFile).toHaveBeenCalledWith(CODE, true, { marker: true });
    expect(api.shareFile).toHaveBeenCalledTimes(1);
    expect(document.querySelector(".modal-error")).toBeNull();
    expect(title()).toBe("Sending by Quick Share");
    expect(text()).toContain("Why Quick Share?");
    expect(text()).toContain(
      "Sync directly between nearby devices. Ideal when they can't find each other over Wi-Fi or when a VPN gets in the way.",
    );
    expect(button("Send again").getAttribute("aria-label")).toBe("Send again via Quick Share");
  });

  it("still connects over Wi-Fi to a device found late in the search", async () => {
    await searchForCode();
    await searchSeconds(8);
    await emit({ status: "clientConnecting", data: { sessionId: "s1" } } as PairingStatus);
    await searchSeconds(10);
    expect(api.sendFile).not.toHaveBeenCalled();
    expect(text()).not.toContain("Sending by");
  });

  it("sends no file after going back from the search", async () => {
    await searchForCode();
    await searchSeconds(4);
    await press("Back");
    await notFound();
    expect(api.sendFile).not.toHaveBeenCalled();
    // A new search counts from the start again.
    await press("Send from this device");
    typeInto(codeInput(), CODE);
    await settle();
    expect(text()).toContain("within 10 seconds,");
  });

  it("shows any other failure of the search as it is, without sending the file in its place", async () => {
    api.startClientByCode.mockRejectedValue({ code: "unclassified", message: "mDNS unavailable: no network interface" });
    await searchForCode();
    expect(document.querySelector(".modal-error")?.textContent).toContain("mDNS unavailable: no network interface");
    expect(api.sendFile).not.toHaveBeenCalled();
  });

  it("names AirDrop on iPhone", async () => {
    pretendToBe("iphone");
    render();
    await press("Send from this device");
    expect(text()).toContain("Connects over Wi-Fi or hotspot, with AirDrop as a fallback.");
    expect(document.querySelector("#pairing-code-help strong")?.textContent).toBe("AirDrop");
    typeInto(codeInput(), CODE);
    await settle();
    expect(text()).toContain("AirDrop will be used instead.");
    expect(Array.from(document.querySelectorAll("#pairing-code-help strong"), (b) => b.textContent)).toEqual([
      "10 seconds",
      "AirDrop",
    ]);
    await notFound();
    expect(api.sendFile).toHaveBeenCalledWith(CODE, true, { marker: true });
    expect(text()).toContain("Choose it in the AirDrop menu");
  });

  it("names Quick Share in bold before typing on Android", async () => {
    render();
    await press("Send from this device");
    expect(text()).toContain(
      "Connects over Wi-Fi or hotspot, with Quick Share as a fallback.",
    );
    expect(document.querySelector("#pairing-code-help strong")?.textContent).toBe("Quick Share");
  });

  it("sends by itself on a Mac and on Windows too", async () => {
    for (const device of ["mac", "windows"] as const) {
      pretendToBe(device);
      api.sendFile.mockClear();
      await searchForCode();
      await notFound();
      expect(api.sendFile).toHaveBeenCalledWith(CODE, true, { marker: true });
      mounted.unmount();
    }
  });

  it("keeps to Wi-Fi where there is neither", async () => {
    pretendToBe("linux");
    await searchForCode();
    await notFound();
    expect(api.sendFile).not.toHaveBeenCalled();
    expect(text()).toContain(NOT_FOUND);
  });
});

describe("a Mac or iPhone that keeps the app off the local network", () => {
  const TITLE = "Allow Local Network";
  const waiting = (networkBlocked: boolean) =>
    ({ status: "hostWaiting", data: { ...HOST_INIT, networkBlocked } }) as PairingStatus;

  it("asks the receiver before anything else, opens Settings, and closes once access is on", async () => {
    render();
    await press("Receive on this device");
    await emit(waiting(true));
    expect(popupTitle()).toBe(TITLE);
    expect(popup()?.textContent).toContain("AI Usage Tracker needs permission to find nearby devices over Wi-Fi.");
    expect(popup()?.textContent).toContain(
      "Select Allow if prompted, or turn on Local Network in Settings and return here.",
    );
    await pressIn("Open Settings");
    expect(api.openNetworkSettings).toHaveBeenCalledTimes(1);
    expect(popupTitle()).toBe(TITLE);
    await emit(waiting(false));
    // Then the AirDrop question that was waiting behind it.
    expect(popupTitle()).toBe("Make Device Discoverable");
  });

  it("keeps what the backend said first when the code arrives after it", async () => {
    let answer: (init: typeof HOST_INIT) => void = () => {};
    api.startHost.mockReturnValue(new Promise((resolve) => (answer = resolve)));
    render();
    await press("Receive on this device");
    await emit(waiting(true));
    await act(async () => answer(HOST_INIT));
    await settle();
    expect(popupTitle()).toBe(TITLE);
  });

  it("asks the receiver once, and still shows the code after Not Now", async () => {
    pretendToBe("iphone");
    render();
    await press("Receive on this device");
    await emit(waiting(true));
    await pressIn("Not Now");
    expect(popup()).toBeNull();
    await emit(waiting(false));
    await emit(waiting(true));
    expect(popup()).toBeNull();
    expect(title()).toBe("Show Link Code");
  });

  async function sendRefused() {
    api.startClientByCode.mockRejectedValue({ code: "network_access_off", message: "Not allowed." });
    render();
    await press("Send from this device");
    typeInto(document.getElementById("pairing-join-code-input") as HTMLInputElement, CODE);
    await settle();
    expect(popupTitle()).toBe(TITLE);
    expect(popup()?.textContent).toContain("in Settings, then return and select Connect.");
    expect(api.sendFile).not.toHaveBeenCalled();
  }

  it("asks the sender instead of using AirDrop, and connects again with the code still typed", async () => {
    await sendRefused();
    await pressIn("Open Settings");
    expect(api.openNetworkSettings).toHaveBeenCalledTimes(1);
    expect(popup()).toBeNull();
    api.startClientByCode.mockResolvedValue(undefined);
    await press("Connect");
    expect(api.startClientByCode).toHaveBeenCalledTimes(2);
    expect(api.startClientByCode).toHaveBeenLastCalledWith(CODE);
  });

  it("sends nothing when the sender only closes the popup", async () => {
    await sendRefused();
    click(popup()!.querySelector<HTMLButtonElement>("[aria-label^=Close], .modal-close")!);
    await settle();
    expect(popup()).toBeNull();
    expect(api.sendFile).not.toHaveBeenCalled();
    expect(title()).toBe("Enter Link Code");
  });

  it("sends by AirDrop when the sender prefers that", async () => {
    await sendRefused();
    await pressIn("Use AirDrop");
    expect(api.sendFile).toHaveBeenCalledTimes(1);
    expect(api.sendFile.mock.calls[0][0]).toBe(CODE);
  });
});

describe("progress reported by the backend", () => {
  it("shows connecting and connected states", async () => {
    render();
    await settle();
    await emit({ status: "clientConnecting", data: { sessionId: "s1" } });
    expect(title()).toBe("Connecting");
    expect(text()).toContain("Finding the other device on your Wi-Fi and opening an encrypted link.");
    await emit({ status: "peerConnected", data: { sessionId: "s1" } });
    expect(title()).toBe("Connected");
    expect(document.querySelector('[aria-label="Step 2 of 3"]')).not.toBeNull();
  });

  it("applies a role chosen in step 1 as soon as the devices connect", async () => {
    render();
    await press("Send from this device");
    await emit({ status: "roleSelection", data: { sessionId: "s1" } });
    await settle();
    expect(api.selectRole).toHaveBeenCalledWith("send");
    expect(text()).toContain("Sending from this device…");
  });

  it("asks which role to take if the devices connect with none chosen", async () => {
    render();
    await settle();
    await emit({ status: "roleSelection", data: { sessionId: "s1" } });
    expect(title()).toBe("Send or Receive Accounts");
    expect(text()).toContain("Devices are connected. Choose what this device should do:");
    await press("Receive on this device");
    expect(api.selectRole).toHaveBeenCalledWith("receive");
  });

  it("shows the transfer in progress and blocks closing", async () => {
    render();
    await settle();
    await emit({ status: "transferring", data: { sessionId: "s1" } });
    expect(title()).toBe("Transferring");
    expect(document.querySelector<HTMLButtonElement>(".ui-modal-close")!.disabled).toBe(true);
    expect(button("Cancel").disabled).toBe(true);
  });

  it("ignores a backdrop press while transferring, and honors it once idle", async () => {
    const pressBackdrop = async () => {
      await act(async () => {
        document.querySelector(".modal-backdrop")!.dispatchEvent(new MouseEvent("mousedown", { bubbles: true }));
      });
    };
    render();
    await settle();
    await emit({ status: "transferring", data: { sessionId: "s1" } });
    await pressBackdrop();
    expect(onClose).not.toHaveBeenCalled();
    await emit({ status: "idle" });
    await pressBackdrop();
    expect(onClose).toHaveBeenCalledTimes(1);
  });
});

describe("sending once connected", () => {
  it("sends by itself, with what is being sent and no code to compare", async () => {
    render();
    await settle();
    await press("Send from this device");
    await emit(CONFIRM("sender"));
    expect(api.confirmTransfer).toHaveBeenCalledWith("s1", true, true);
    expect(title()).toBe("Sending");
    expect(document.querySelector('[aria-label="Step 3 of 3"]')).not.toBeNull();
    expect(text()).toContain("Sending 3 accounts…");
    expect(text()).not.toContain("Codes Match");
    expect(document.querySelector(".pairing-sas-badge")).toBeNull();
  });

  it("sends nothing by itself on a device that chose Receive, even if told it is the sender", async () => {
    render();
    await press("Receive on this device");
    await emit({ status: "peerConnected", data: { sessionId: "s1" } } as PairingStatus);
    await emit(CONFIRM("sender"));
    expect(api.confirmTransfer).not.toHaveBeenCalled();
  });

  it("sends nothing by itself when no role was chosen", async () => {
    render();
    await settle();
    await emit(CONFIRM("sender"));
    expect(api.confirmTransfer).not.toHaveBeenCalled();
  });

  it("sends only once for a session, however often the status repeats", async () => {
    render();
    await settle();
    await press("Send from this device");
    await emit(CONFIRM("sender"));
    await emit(CONFIRM("sender"));
    expect(api.confirmTransfer).toHaveBeenCalledTimes(1);
  });

  it("asks the receiver to confirm before adding accounts, and sends nothing until Add Accounts is pressed", async () => {
    render();
    await settle();
    await emit(CONFIRM("receiver"));
    expect(title()).toBe("Add the accounts");
    expect(text()).toContain("Add 3 accounts?");
    expect(text()).toContain("Are you sure you want to add these 3 accounts from the other device?");
    expect(api.confirmTransfer).not.toHaveBeenCalled();
    expect(buttons().some((b) => b.textContent?.trim() === "Send")).toBe(false);

    await press("Add Accounts");
    expect(api.confirmTransfer).toHaveBeenCalledWith("s1", true, true);
    expect(api.setIncludeSettings).not.toHaveBeenCalled();
    expect(api.setPendingUiState).not.toHaveBeenCalled();
    expect(text()).toContain("Adding 3 accounts…");
  });

  it("says one account in the singular when asking the receiver to confirm", async () => {
    render();
    await settle();
    await emit(CONFIRM("receiver", { accountCount: 1 }));
    expect(text()).toContain("Add 1 account?");
    expect(text()).toContain("Are you sure you want to add this account from the other device?");
  });

  it("declines the transfer when the receiver clicks Cancel", async () => {
    render();
    await settle();
    await emit(CONFIRM("receiver"));
    await press("Cancel");
    expect(api.confirmTransfer).toHaveBeenCalledWith("s1", false, true);
    expect(api.setIncludeSettings).not.toHaveBeenCalled();
  });

  it("says one account in the singular", async () => {
    render();
    await settle();
    await press("Send from this device");
    await emit(CONFIRM("sender", { accountCount: 1 }));
    expect(text()).toContain("Sending 1 account…");
    expect(text()).not.toContain("1 accounts");
  });

  it("reads the same details from a snake_case payload", async () => {
    render();
    await settle();
    await press("Send from this device");
    await emit({
      status: "confirmTransfer",
      data: { session_id: "s9", role: "sender", account_count: 5 },
    } as unknown as PairingStatus);
    expect(text()).toContain("Sending 5 accounts…");
    expect(api.confirmTransfer).toHaveBeenCalledWith("s9", true, true);
  });

  it("always sends the settings and layout: the receiver decides", async () => {
    render();
    await settle();
    await press("Send from this device");
    await emit(CONFIRM("sender"));
    expect(api.setIncludeSettings).toHaveBeenCalledWith(true);
    expect(api.setPendingUiState).toHaveBeenCalledWith({ marker: true });
    expect(api.confirmTransfer).toHaveBeenCalledWith("s1", true, true);
  });


  it("still sends when the settings could not be prepared", async () => {
    vi.spyOn(console, "warn").mockImplementation(() => {});
    api.setIncludeSettings.mockRejectedValue(new Error("nope"));
    render();
    await settle();
    await press("Send from this device");
    await emit(CONFIRM("sender"));
    expect(api.confirmTransfer).toHaveBeenCalledWith("s1", true, true);
  });

  it("shows an error and offers Send if sending fails", async () => {
    api.confirmTransfer.mockRejectedValue(new Error("link dropped"));
    render();
    await settle();
    await press("Send from this device");
    await emit(CONFIRM("sender"));
    expect(text()).toContain("link dropped");
    expect(button("Send").disabled).toBe(false);
    await press("Send");
    expect(api.confirmTransfer).toHaveBeenCalledTimes(2);
  });
});

describe("accepting the other device's settings", () => {
  const toggle = () => document.querySelector<HTMLElement>(".pairing-settings-toggle [role=switch]");

  it("asks beside Add Accounts, on by default, and sends the choice with it", async () => {
    render();
    await settle();
    await emit(CONFIRM("receiver"));
    expect(toggle()?.getAttribute("aria-checked")).toBe("true");
    expect(document.querySelector(".pairing-settings-toggle strong")?.textContent).toBe("Also sync settings and layout");
    expect(document.querySelector(".pairing-settings-toggle small")?.textContent).toBe(
      "Includes appearance, refresh intervals, alerts, and card order."
    );
    click(toggle()!);
    await press("Add Accounts");
    expect(api.confirmTransfer).toHaveBeenCalledWith("s1", true, false);
  });

  it("is not asked on the sending device", async () => {
    api.confirmTransfer.mockReturnValue(new Promise(() => {}));
    render();
    await settle();
    await press("Send from this device");
    await emit(CONFIRM("sender"));
    expect(toggle()).toBeNull();
  });


  it("is on again each time Sync Devices opens", async () => {
    render();
    await settle();
    await emit(CONFIRM("receiver"));
    click(toggle()!);
    mounted.rerender(<PairingModal open={false} onClose={onClose} onCompleted={onCompleted} />);
    mounted.rerender(<PairingModal open onClose={onClose} onCompleted={onCompleted} />);
    await settle();
    await emit(CONFIRM("receiver"));
    expect(toggle()?.getAttribute("aria-checked")).toBe("true");
  });
});

describe("finishing", () => {
  const COMPLETED = { status: "completed", data: { summary: { added: 2, updated: 1, skipped: 4 } } } as unknown as PairingStatus;

  it("shows the summary and tells the app once", async () => {
    render();
    await settle();
    await emit(COMPLETED);
    expect(title()).toBe("Devices Linked");
    expect(document.querySelectorAll(".pairing-step-dots li.is-complete")).toHaveLength(3);
    expect(text()).toContain("+2");
    expect(text()).toContain("↻ 1");
    expect(onCompleted).toHaveBeenCalledTimes(1);
    await emit(COMPLETED);
    expect(onCompleted).toHaveBeenCalledTimes(1);
  });

  it("shows no warning when everything was saved", async () => {
    render();
    await settle();
    await emit({ status: "completed", data: { summary: { added: 1, updated: 0, skipped: 0, warnings: [] } } } as unknown as PairingStatus);
    expect(document.querySelector("[role=alert]")).toBeNull();
    await emit(COMPLETED);
    expect(document.querySelector("[role=alert]")).toBeNull();
  });

  it("lists what could not be saved on this device", async () => {
    render();
    await settle();
    await emit({
      status: "completed",
      data: { summary: { added: 1, updated: 0, skipped: 0, warnings: ["Some settings couldn't be applied.", "The account order couldn't be saved."] } },
    } as unknown as PairingStatus);
    const alert = document.querySelector("[role=alert]");
    expect(alert?.textContent).toContain("not everything could be saved");
    expect(alert?.textContent).toContain("Some settings couldn't be applied.");
    expect(alert?.textContent).toContain("The account order couldn't be saved.");
    expect(onCompleted).toHaveBeenCalledTimes(1);
  });

  it("closes from Done without telling the app twice", async () => {
    render();
    await settle();
    await emit(COMPLETED);
    await press("Done");
    expect(onCompleted).toHaveBeenCalledTimes(1);
    expect(onClose).toHaveBeenCalledTimes(1);
    expect(cancelPairing).toHaveBeenCalled();
  });

  it("shows a failure with Try Again, which returns to the role choice before a code step", async () => {
    render();
    await settle();
    await emit({ status: "failed", data: { error: { code: "pairing" as const, message: "peer vanished" } } });
    expect(text()).toContain("Pairing Failed");
    expect(text()).toContain("peer vanished");
    expect(document.querySelector(".pairing-step-dots")).toBeNull();
    await press("Try Again");
    expect(cancelPairing).toHaveBeenCalled();
    expect(title()).toBe("Send or Receive Accounts");
  });

  it("keeps the pairing-failed reason past 10 seconds, until its X closes it", async () => {
    vi.useFakeTimers();
    try {
      render();
      await press("Send from this device");
      const failed = { status: "failed" as const, data: { error: { code: "pairing" as const, message: "peer vanished" } } };
      api.status.mockResolvedValue(failed);
      await emit(failed);
      expect(document.querySelector(".modal-error")?.textContent).toContain("peer vanished");
      expect(text()).toContain("Pairing Failed");
      await act(async () => {
        vi.advanceTimersByTime(10_000);
        await Promise.resolve();
      });
      await emit(failed);
      expect(document.querySelector(".modal-error")?.textContent).toContain("peer vanished");
      await act(async () => {
        vi.advanceTimersByTime(60_000);
        await Promise.resolve();
      });
      expect(document.querySelector(".modal-error")?.textContent).toContain("peer vanished");
      click(document.querySelector<HTMLButtonElement>(".dialog-error-dismiss")!);
      await emit(failed);
      expect(document.querySelector(".modal-error")).toBeNull();
      expect(text()).toContain("Pairing Failed");
      expect(button("Try Again")).toBeDefined();
    } finally {
      vi.useRealTimers();
    }
  });

  it("restarts the host session from Try Again when showing a code", async () => {
    render();
    await press("Receive on this device");
    await emit({ status: "failed", data: { error: { code: "pairing" as const, message: "timed out" } } });
    await press("Try Again");
    expect(api.startHost).toHaveBeenCalledTimes(2);
  });

  it("offers Back and Try Again, not Close, after a failure", async () => {
    render();
    await settle();
    await emit({ status: "failed", data: { error: { code: "pairing" as const, message: "x" } } });
    expect(button("Try Again")?.className).toContain("button primary");
    expect(button("Back")).toBeDefined();
    expect(buttons().some((b) => b.textContent === "Close")).toBe(false);
  });

  it("cancels the pairing when the dialog is closed", async () => {
    render();
    await settle();
    click(document.querySelector(".ui-modal-close")!);
    expect(cancelPairing).toHaveBeenCalled();
    expect(onClose).toHaveBeenCalled();
  });

  it("starts over each time it is reopened", async () => {
    render();
    await press("Receive on this device");
    expect(title()).toBe("Show Link Code");
    mounted.rerender(<PairingModal open={false} onClose={onClose} onCompleted={onCompleted} />);
    expect(document.querySelector(".pairing-modal")).toBeNull();
    mounted.rerender(<PairingModal open onClose={onClose} onCompleted={onCompleted} />);
    await settle();
    expect(title()).toBe("Send or Receive Accounts");
  });
});

describe("accessibility", () => {
  it("announces status changes through a live region", async () => {
    render();
    await settle();
    const live = document.querySelector("[role=status]");
    expect(live?.classList.contains("sr-only")).toBe(true);
    expect(live?.getAttribute("aria-live")).toBe("polite");
    expect(live?.textContent).toContain("Send or Receive Accounts");
    await press("Send from this device");
    expect(live?.textContent).toContain("Link Code");
  });

  it("heads failures Pairing Failed, shows the reason as an alert and rests focus on the dialog", async () => {
    render();
    await settle();
    await emit({ status: "failed", data: { error: { code: "pairing" as const, message: "The other device left." } } });
    expect(title()).toBe("Pairing Failed");
    expect(document.querySelectorAll("h2, h3").length).toBe(1);
    expect(document.querySelector(".modal-error")?.getAttribute("role")).toBe("alert");
    expect(document.querySelector(".modal-error")?.textContent).toBe("The other device left.");
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 80));
    });
    expect(document.activeElement).toBe(document.querySelector("[role=dialog]"));
  });

  it("uses spans, not headings, inside the send/receive buttons", () => {
    render();
    expect(document.querySelector(".pairing-role-card h4")).toBeNull();
    expect(document.querySelector(".pairing-role-card p")).toBeNull();
    expect(document.querySelector(".pairing-role-card .pairing-role-card-title")?.textContent).toBe("Send from this device");
  });
});

