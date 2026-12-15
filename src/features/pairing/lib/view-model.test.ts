import { describe, expect, it } from "vitest";
import type { PairingStatus } from "../../../types";
import {
  buildCodeSlots,
  cleanCode,
  confirmFields,
  diffSingleInputEdit,
  formatCodeSlots,
  formatCountdown,
  formatJoinCode,
  formattedOffsetForSlot,
  isLinkCode,
  hasOwnActionButtons,
  hostWaitingFields,
  isWaitingStatus,
  lastFilledSlotIndex,
  normalizeSlotChar,
  pairingHeader,
  pairingStep,
  slotsHaveHoles,
  waitingExpiresAt,
  type ViewMode,
} from "./view-model";

const header = (over: Partial<Parameters<typeof pairingHeader>[0]> = {}) =>
  pairingHeader({
    status: "idle",
    viewMode: "select-role",
    intendedRole: null,
    ...over,
  });

describe("pairingStep", () => {
  it("is step 1 only while choosing a role", () => {
    expect(pairingStep("idle", "select-role")).toBe(1);
    expect(pairingStep("hostWaiting", "select-role")).toBe(1);
    expect(pairingStep("idle", "code")).toBe(2);
    expect(pairingStep("idle", "host")).toBe(2);
    expect(pairingStep("roleSelection", "select-role")).toBe(2);
  });

  it("is step 3 once the transfer is being confirmed or later", () => {
    for (const status of ["confirmTransfer", "transferring", "completed"] as const) {
      expect(pairingStep(status, "select-role")).toBe(3);
    }
  });
});

describe("pairingHeader titles", () => {
  const cases: Array<[string, Partial<Parameters<typeof pairingHeader>[0]>, string]> = [
    ["role choice", {}, "Send or Receive Accounts"],
    ["showing a link code", { viewMode: "host" }, "Show Link Code"],
    ["entering a code", { viewMode: "code" }, "Enter Link Code"],
    ["connecting as client", { status: "clientConnecting" }, "Connecting"],
    ["peer connected", { status: "peerConnected" }, "Connected"],
    ["asking for a role", { status: "roleSelection" }, "Send or Receive Accounts"],
    ["applying a chosen role", { status: "roleSelection", intendedRole: "send" }, "Connecting"],
    ["sending once connected", { status: "confirmTransfer", isSender: true }, "Sending"],
    ["receiving once connected", { status: "confirmTransfer", isSender: false }, "Add the accounts"],
    ["transferring", { status: "transferring" }, "Transferring"],
    ["done", { status: "completed" }, "Devices Linked"],
    ["failed", { status: "failed" }, "Pairing Failed"],
  ];
  it.each(cases)("%s", (_name, over, title) => {
    expect(header(over).title).toBe(title);
  });
});

describe("pairingHeader subtitles and steps", () => {
  it("never mentions QR codes, the camera or other ways to connect", () => {
    const views: ViewMode[] = ["select-role", "host", "code", "file-send", "file-receive"];
    for (const viewMode of views) {
      const { title, subtitle } = header({ viewMode });
      expect(`${title} ${subtitle}`).not.toMatch(/QR|camera|Other Ways/i);
    }
  });

  it("says the sender is waiting for confirmation and asks the receiver to confirm, with no code to compare", () => {
    const sender = header({ status: "confirmTransfer", isSender: true }).subtitle;
    const receiver = header({ status: "confirmTransfer", isSender: false }).subtitle;
    expect(sender).toContain("Waiting for the other device to confirm");
    expect(receiver).toContain("Confirm adding the accounts");
    // No flow compares a code any more.
    for (const subtitle of [sender, receiver]) expect(subtitle).not.toContain("same code");
  });

  it("is on step 1 for the role choice and step 2 while showing a code", () => {
    expect(header().step).toBe(1);
    expect(header({ viewMode: "host" }).step).toBe(2);
  });

  it("is on step 3 once the file has arrived", () => {
    expect(header({ viewMode: "file-receive" }).step).toBe(3);
    expect(header({ viewMode: "file-send" }).step).toBe(2);
  });

  it("moves the file sender to step 3 once the share menu has taken the file", () => {
    expect(header({ viewMode: "file-send", fileHandedOff: true }).step).toBe(3);
    expect(header({ viewMode: "code", fileHandedOff: true }).step).toBe(2);
  });

  it("badges only the two code screens with the way this device is going", () => {
    expect(header({ viewMode: "host" }).role).toBe("receive");
    expect(header({ viewMode: "code" }).role).toBe("send");
    expect(header({ viewMode: "select-role" }).role).toBeNull();
    expect(header({ viewMode: "code", status: "failed" }).role).toBeNull();
  });

  it("hides the step dots only when failed", () => {
    expect(header({ status: "failed" }).showStepDots).toBe(false);
    expect(header({ status: "transferring" }).showStepDots).toBe(true);
  });
});

describe("hasOwnActionButtons", () => {
  it("leaves the footer to the choice and host views", () => {
    for (const mode of ["host", "select-role"] as ViewMode[]) {
      expect(hasOwnActionButtons("idle", mode)).toBe(false);
    }
  });

  it("lets the code entry and file views draw their own buttons", () => {
    for (const mode of ["code", "file-send", "file-receive"] as ViewMode[]) {
      expect(hasOwnActionButtons("idle", mode)).toBe(true);
    }
  });

  it("lets confirmation and completion draw their own, but not other states", () => {
    expect(hasOwnActionButtons("confirmTransfer", "select-role")).toBe(true);
    expect(hasOwnActionButtons("completed", "select-role")).toBe(true);
    expect(hasOwnActionButtons("failed", "select-role")).toBe(false);
    expect(hasOwnActionButtons("transferring", "select-role")).toBe(false);
  });
});

describe("waiting-state fields", () => {
  const waiting = (data: object) => ({ status: "hostWaiting", data }) as unknown as PairingStatus;

  it("reads the host's code from camelCase or snake_case keys", () => {
    expect(hostWaitingFields(waiting({ joinCode: "KTQMPRXDHWAB" }))).toEqual({ joinCode: "KTQMPRXDHWAB" });
    expect(hostWaitingFields(waiting({ join_code: "BAWHDXRPMQTK" }))).toEqual({ joinCode: "BAWHDXRPMQTK" });
  });

  it("treats missing or non-string values as empty, and other states as not hosting", () => {
    expect(hostWaitingFields(waiting({ joinCode: 5 }))?.joinCode).toBe("");
    expect(hostWaitingFields({ status: "idle" })).toBeNull();
  });

  it("reads the expiry in either key style", () => {
    expect(waitingExpiresAt(waiting({ expiresAt: 100 }))).toBe(100);
    expect(waitingExpiresAt(waiting({ expires_at: 200 }))).toBe(200);
    expect(waitingExpiresAt(waiting({}))).toBeNull();
    expect(waitingExpiresAt({ status: "idle" })).toBeNull();
  });

  it("recognizes the states that count as waiting", () => {
    expect(["idle", "hostWaiting"].every((s) => isWaitingStatus(s as PairingStatus["status"]))).toBe(true);
    expect(isWaitingStatus("completed")).toBe(false);
  });
});

describe("confirmFields", () => {
  const confirming = (data: object) => ({ status: "confirmTransfer", data }) as unknown as PairingStatus;

  it("reads camelCase fields", () => {
    expect(confirmFields(confirming({ sessionId: "s", role: "sender", accountCount: 4 }))).toEqual({
      sessionId: "s",
      role: "sender",
      accountCount: 4,
      isSender: true,
    });
  });

  it("falls back to snake_case fields", () => {
    expect(confirmFields(confirming({ session_id: "t", role: "receiver", account_count: 0 }))).toEqual({
      sessionId: "t",
      role: "receiver",
      accountCount: 0,
      isSender: false,
    });
  });

  it("is null for other states", () => {
    expect(confirmFields({ status: "idle" })).toBeNull();
  });
});

describe("formatting", () => {
  it("groups a link code in threes, capitalized, keeping only the letters a code has", () => {
    expect(formatJoinCode("KTQMPRXDHWAB")).toBe("KTQ MPR XDH WAB");
    expect(formatJoinCode("ktq-mpr xdh-wab")).toBe("KTQ MPR XDH WAB");
    expect(formatJoinCode("KTQ")).toBe("KTQ");
    expect(formatJoinCode("KTQMPRXDHWABZZ")).toBe("KTQ MPR XDH WAB");
  });

  it("drops the digits of an older version's six-digit code", () => {
    expect(formatJoinCode("123456")).toBe("");
    expect(formatJoinCode("1a2b3c")).toBe("ABC");
    expect(formatJoinCode("")).toBe("");
  });

  it("keeps only a link code's letters, and only twelve of them make a code", () => {
    expect(cleanCode(" kt-1qmILOp ")).toBe("KTQMP");
    expect(cleanCode("1a2 3")).toBe("A");
    expect(cleanCode("3kt9q")).toBe("KTQ");
    expect(isLinkCode("KTQMPRXDHWAB")).toBe(true);
    expect(isLinkCode("KTQMPRXDHWA")).toBe(false);
    expect(isLinkCode("123456")).toBe(false);
    expect(isLinkCode("KTQMPRXDHWAO")).toBe(false);
    expect(isLinkCode("ktqmprxdhwab")).toBe(false);
  });

  it("formats a countdown as minutes and zero-padded seconds", () => {
    expect(formatCountdown(125)).toBe("2:05");
    expect(formatCountdown(59)).toBe("0:59");
    expect(formatCountdown(0)).toBe("0:00");
    expect(formatCountdown(600)).toBe("10:00");
  });
});

describe("slot editing helpers", () => {
  it("always builds twelve slots, even from digits", () => {
    expect(buildCodeSlots("123456")).toHaveLength(12);
    expect(buildCodeSlots("")).toHaveLength(12);
  });

  it("builds slots, formats holes with underscores, and computes caret offsets", () => {
    const slots = buildCodeSlots("KTQMPR");
    expect(slots).toHaveLength(12);
    expect(lastFilledSlotIndex(slots)).toBe(5);
    expect(slotsHaveHoles(slots)).toBe(false);
    expect(formatCodeSlots(slots)).toBe("KTQ MPR");
    expect(formattedOffsetForSlot(slots, 3)).toBe(5);
    expect(formattedOffsetForSlot(slots, 6)).toBe(7);

    slots[3] = "";
    expect(slotsHaveHoles(slots)).toBe(true);
    expect(formatCodeSlots(slots)).toBe("KTQ _PR");
    expect(formattedOffsetForSlot(slots, 3)).toBe(5);
  });

  it("accepts only a link code's letters in a slot, capitalized", () => {
    expect(normalizeSlotChar("n")).toBe("N");
    expect(normalizeSlotChar("i")).toBeNull();
    expect(normalizeSlotChar("l")).toBeNull();
    expect(normalizeSlotChar("o")).toBeNull();
    expect(normalizeSlotChar("1")).toBeNull();
    expect(normalizeSlotChar("4")).toBeNull();
    expect(normalizeSlotChar("")).toBeNull();
  });

  it("detects single-character insertions, deletions, and replacements", () => {
    expect(diffSingleInputEdit("KTQ MPR", "KTQ MnPR")).toEqual({ kind: "insert", char: "n", index: 5 });
    expect(diffSingleInputEdit("KTQ MPR", "KTQ PR")).toEqual({ kind: "delete", index: 4 });
    expect(diffSingleInputEdit("KTQ MPR", "KTQ NPR")).toEqual({ kind: "replace", char: "N", index: 4 });
    expect(diffSingleInputEdit("KTQ MPR", "KTQ MPR XDH WAB")).toBeNull();
  });
});
