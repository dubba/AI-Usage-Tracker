import type { PairingStatus } from "../../../types";
import { isAndroid, isIOS, isMac, isWindows } from "../../../shared/lib/platform";

/** What this device calls sending a file to a nearby device: AirDrop on Apple devices. */
export function nearbyShareName(): "AirDrop" | "Quick Share" {
  return isIOS() || isMac() ? "AirDrop" : "Quick Share";
}

/**
 * Whether this device sends transfer files through AirDrop or Quick Share by itself when the other
 * device isn't on the network. Elsewhere (Linux) a file is saved by hand, so the code screens keep
 * to Wi-Fi unless asked.
 */
export function hasNearbyShare(): boolean {
  return isAndroid() || isIOS() || isMac() || isWindows();
}

/**
 * What the receiving device's user is asked to change so a device on another account can send it
 * the file: who may share with it by AirDrop or Quick Share, which apps cannot change themselves.
 * `openLabel` is the button that opens the setting (`pairingApi.openReceiveSettings`). Null where no
 * popup is shown: Linux has no such setting, and on Android and iPhone no app can open it, so the
 * code screen says where it is instead (`HostCodeView`). Windows depends on whether Quick Share is
 * installed: null until `quickShareInstalled` is known.
 */
export type TextRun = string | { strong: string } | { link: string; url: string };

/** Google's page with the Quick Share for Windows download. */
export const QUICK_SHARE_DOWNLOAD_URL = "https://www.android.com/quick-share/with-windows-pc/";

export type ReceiveVisibilityHelp = {
  paragraphs: TextRun[][];
  /** Lines shown together in the instruction row under the paragraphs. */
  note: TextRun[][];
  noteTone?: "info" | "inline";
  openLabel?: string;
};

export function receiveVisibilityHelp(quickShareInstalled: boolean | null): ReceiveVisibilityHelp | null {
  if (isMac()) {
    return {
      paragraphs: [
        [
          "You must set ",
          { strong: "AirDrop" },
          " to ",
          { strong: "Everyone" },
          " to allow devices to sync.",
        ],
      ],
      note: [
        [
          "Go to Open AirDrop, set ",
          { strong: "Allow me to be discovered by" },
          " to ",
          { strong: "Everyone" },
          ", then return here for the link code.",
        ],
      ],
      noteTone: "inline",
      openLabel: "Open AirDrop",
    };
  }
  if (isWindows()) {
    if (quickShareInstalled === null) return null;
    if (!quickShareInstalled) {
      return {
        paragraphs: [
          [
            "Use Nearby sharing to sync with another Windows PC. To sync with Android, install ",
            { link: "Quick Share for Windows", url: QUICK_SHARE_DOWNLOAD_URL },
            " instead.",
          ],
        ],
        note: [
          [
            "In Settings, select ",
            { strong: "Everyone nearby" },
            ", then come back here for your link code.",
          ],
        ],
        noteTone: "inline",
        openLabel: "Open Nearby Sharing",
      };
    }
    return {
      paragraphs: [
        ["Allow nearby devices to find this PC in Quick Share. (Skip this if both devices use the same Google account.)"],
      ],
      note: [
        [
          "In Quick Share, set ",
          { strong: "Receiving" },
          " to ",
          { strong: "Everyone" },
          ", then come back here for your link code.",
        ],
      ],
      noteTone: "inline",
      openLabel: "Open Quick Share",
    };
  }
  return null;
}

/**
 * How to let the app use the local network, on a Mac or iPhone that keeps it off. The system asks by
 * itself only once, so afterwards only Settings can turn it on.
 */
export function networkAccessHelp(sending: boolean): TextRun[][] {
  const steps: TextRun[] = [
    "Select ",
    { strong: "Allow" },
    " if prompted, or turn on ",
    { strong: "Local Network" },
    " in Settings",
  ];
  return [
    ["AI Usage Tracker needs permission to find nearby devices over Wi-Fi."],
    sending
      ? [...steps, ", then return and select ", { strong: "Connect" }, "."]
      : [...steps, " and return here."],
  ];
}

export type ViewMode =
  | "select-role"
  | "host"
  | "code"
  /** The sender making and sending the file of accounts. */
  | "file-send"
  /** The receiver adding the accounts of the file that arrived. */
  | "file-receive";
export type IntendedRole = "send" | "receive";
export type ActiveFlow = "wifi" | null;

/** True before the devices are connected: the user is still choosing, showing a code, or typing one. */
export function isWaitingStatus(status: PairingStatus["status"]): boolean {
  return status === "idle" || status === "hostWaiting";
}

export function pairingStep(status: PairingStatus["status"], viewMode: ViewMode): 1 | 2 | 3 {
  if (status === "confirmTransfer" || status === "transferring" || status === "completed") {
    return 3;
  }
  // The file has arrived, so the devices are connected: what is left is adding its accounts.
  if (viewMode === "file-receive") {
    return 3;
  }
  if (viewMode === "select-role" && isWaitingStatus(status)) {
    return 1;
  }
  return 2;
}

export type PairingHeader = {
  title: string;
  subtitle: string;
  step: 1 | 2 | 3;
  showStepDots: boolean;
  /** On the two link code screens, which way this device is going; drawn as a badge. */
  role: IntendedRole | null;
};

/** The dialog's title, subtitle and step indicator for the current state of the flow. */
export function pairingHeader(input: {
  status: PairingStatus["status"];
  viewMode: ViewMode;
  intendedRole: IntendedRole | null;
  /** In the confirm step, whether this device is the one that sends. */
  isSender?: boolean;
  /** On the file-send view, whether the share menu has taken the file (`FileSendState.handedOff`). */
  fileHandedOff?: boolean;
}): PairingHeader {
  const { status, viewMode, intendedRole } = input;
  const waiting = isWaitingStatus(status);

  let title = "Link Devices";
  let subtitle = "Sync accounts & credentials between devices.";
  if (status === "clientConnecting") {
    title = "Connecting";
    subtitle = "Finding the other device on your Wi-Fi.";
  } else if (waiting && viewMode === "host") {
    title = "Show Link Code";
    subtitle = "To enter this code, go to Settings → Sync Devices → Send Accounts on the other device.";
  } else if (waiting && viewMode === "file-send") {
    title = `Sending by ${nearbyShareName()}`;
    subtitle = "Your accounts are encrypted and ready to send.";
  } else if (waiting && viewMode === "file-receive") {
    title = `Receiving by ${nearbyShareName()}`;
    subtitle = "The accounts arrived as a small file, encrypted with the link code.";
  } else if (waiting && viewMode === "code") {
    title = "Enter Link Code";
    subtitle = "Enter the link code from the other device.";
  } else if (status === "roleSelection") {
    title = intendedRole ? "Connecting" : "Send or Receive Accounts";
    subtitle = intendedRole ? "Applying send or receive on this device." : "Choose what this device should do.";
  } else if (status === "peerConnected") {
    title = "Connected";
    subtitle = "Waiting for the other device to finish connecting.";
  } else if (status === "confirmTransfer") {
    title = input.isSender ? "Sending" : "Add the accounts";
    subtitle = input.isSender
      ? "Connected. Waiting for the other device to confirm."
      : "Connected. Confirm adding the accounts from the other device.";
  } else if (status === "transferring") {
    title = "Transferring";
    subtitle = "Encrypted accounts and groups are moving between devices.";
  } else if (status === "failed") {
    title = "Pairing Failed";
    subtitle = "The devices didn't finish linking. The reason is below.";
  } else if (status === "completed") {
    title = "Devices Linked";
    subtitle = "Accounts and credentials are synchronized.";
  } else if (waiting && viewMode === "select-role") {
    title = "Send or Receive Accounts";
    subtitle = "Choose a role for this device.";
  }

  return {
    title,
    subtitle,
    step: viewMode === "file-send" && input.fileHandedOff ? 3 : pairingStep(status, viewMode),
    showStepDots: status !== "failed",
    // The receiver shows the code and the sender types it.
    role:
      waiting && (viewMode === "host" || viewMode === "code")
        ? (intendedRole ?? (viewMode === "host" ? "receive" : "send"))
        : null,
  };
}

/** Whether the active view draws its own action buttons, so the dialog footer is left out. */
export function hasOwnActionButtons(status: PairingStatus["status"], viewMode: ViewMode): boolean {
  return (
    status === "completed" ||
    status === "confirmTransfer" ||
    (isWaitingStatus(status) && viewMode !== "host" && viewMode !== "select-role")
  );
}

type WaitingStatus = Extract<PairingStatus, { status: "hostWaiting" }>;

function readField(data: Record<string, unknown>, camel: string, snake: string): string {
  const value = data[camel] ?? data[snake];
  return typeof value === "string" ? value : "";
}

/** The link code a host shows, tolerating the backend's camelCase or snake_case keys. */
export function hostWaitingFields(status: PairingStatus): { joinCode: string } | null {
  if (status.status !== "hostWaiting") return null;
  const data = (status as WaitingStatus).data as unknown as Record<string, unknown>;
  return { joinCode: readField(data, "joinCode", "join_code") };
}

/** Mac and iPhone: the system keeps the code being shown off the local network. */
export function isNetworkBlocked(status: PairingStatus): boolean {
  return status.status === "hostWaiting" && status.data.networkBlocked;
}

/** When the code being shown expires, in Unix seconds, or null when it is not a waiting state or has none. */
export function waitingExpiresAt(status: PairingStatus): number | null {
  if (status.status !== "hostWaiting") return null;
  const raw = status.data as unknown as Record<string, unknown>;
  if (typeof status.data.expiresAt === "number") return status.data.expiresAt;
  return typeof raw?.expires_at === "number" ? raw.expires_at : null;
}

/** What the transfer-confirmation screen shows, tolerating camelCase or snake_case keys. */
export function confirmFields(status: PairingStatus): {
  sessionId: string;
  role: string;
  accountCount: number | undefined;
  isSender: boolean;
} | null {
  if (status.status !== "confirmTransfer") return null;
  const raw = status.data as unknown as Record<string, unknown>;
  const role = status.data.role || (raw.role as string) || "";
  return {
    sessionId: status.data.sessionId || (raw.session_id as string) || "",
    role,
    accountCount: status.data.accountCount ?? (raw.account_count as number | undefined),
    isSender: role === "sender",
  };
}

/**
 * A link code: twelve capital letters without I, L and O, which read as 1 and 0
 * (`discovery::LINK_CODE_ALPHABET` on the backend). It also keys the file sent by AirDrop or
 * Quick Share, so it is long.
 */
export const LINK_CODE_LENGTH = 12;
export const LINK_CODE_ALPHABET = "ABCDEFGHJKMNPQRSTUVWXYZ";

/**
 * What was typed, as a link code: its letters, capitalized, with anything else (digits included)
 * dropped. Never longer than a link code.
 */
export function cleanCode(typed: string): string {
  return Array.from(typed.toUpperCase())
    .filter((char) => LINK_CODE_ALPHABET.includes(char))
    .join("")
    .slice(0, LINK_CODE_LENGTH);
}

/** Characters per group as a code is shown: "KTQ MPR XDH WAB". */
export const CODE_GROUP_SIZE = 3;
/** Groups per row of tiles: a link code fills two rows. */
const GROUPS_PER_ROW = 2;

/** Whether the tile at `index` starts a group partway along its row, so a small gap goes before it. */
export function startsGroupInRow(index: number): boolean {
  return index % CODE_GROUP_SIZE === 0 && index % (CODE_GROUP_SIZE * GROUPS_PER_ROW) !== 0;
}

/** A complete link code: twelve letters from `LINK_CODE_ALPHABET`. */
export function isLinkCode(code: string): boolean {
  return code.length === LINK_CODE_LENGTH && cleanCode(code) === code;
}

/** "KTQMPRXDHWAB" -> "KTQ MPR XDH WAB", after `cleanCode`. */
export function formatJoinCode(code: string): string {
  return cleanCode(code).match(new RegExp(`.{1,${CODE_GROUP_SIZE}}`, "g"))?.join(" ") ?? "";
}

/** Expands a cleaned code into the twelve tile slots. */
export function buildCodeSlots(code: string): string[] {
  return Array.from({ length: LINK_CODE_LENGTH }, (_, index) => code[index] ?? "");
}

/** Index of the last non-empty tile slot, or `-1` when all slots are empty. */
export function lastFilledSlotIndex(slots: readonly string[]): number {
  for (let i = slots.length - 1; i >= 0; i--) {
    if (slots[i]) return i;
  }
  return -1;
}

/** Whether any empty slot sits before a filled slot. */
export function slotsHaveHoles(slots: readonly string[]): boolean {
  const last = lastFilledSlotIndex(slots);
  for (let i = 0; i < last; i++) {
    if (!slots[i]) return true;
  }
  return false;
}

/**
 * Formats tile slots for the underlying `<input>`. When contiguous, matches `formatJoinCode`;
 * when an empty slot sits before a filled one (mid-edit Backspace), preserves its position with `_`.
 */
export function formatCodeSlots(slots: readonly string[]): string {
  const last = lastFilledSlotIndex(slots);
  if (last < 0) return "";
  if (!slotsHaveHoles(slots)) return formatJoinCode(slots.join(""));
  let out = "";
  for (let i = 0; i <= last; i++) {
    if (i > 0 && i % CODE_GROUP_SIZE === 0) out += " ";
    out += slots[i] || "_";
  }
  return out;
}

/**
 * Caret offset in `formatCodeSlots(slots)` for `slotIndex`: right after that slot's character when
 * it sits at or before `lastFilledSlotIndex`, or at the end of the formatted text otherwise.
 */
export function formattedOffsetForSlot(slots: readonly string[], slotIndex: number): number {
  const formatted = formatCodeSlots(slots);
  const last = lastFilledSlotIndex(slots);
  if (slotIndex > last) return formatted.length;
  const groupsBefore = Math.floor(slotIndex / CODE_GROUP_SIZE);
  return Math.min(formatted.length, slotIndex + groupsBefore + 1);
}

/** Capitalizes one typed character, or null when it cannot be part of a link code. */
export function normalizeSlotChar(char: string): string | null {
  const upper = char.toUpperCase();
  return upper.length === 1 && LINK_CODE_ALPHABET.includes(upper) ? upper : null;
}

export type SingleInputEdit =
  | { kind: "insert"; char: string; index: number }
  | { kind: "delete"; index: number }
  | { kind: "replace"; char: string; index: number };

/** Detects a single-character insertion, deletion, or replacement between `prev` and `next`. */
export function diffSingleInputEdit(prev: string, next: string): SingleInputEdit | null {
  if (next.length === prev.length + 1) {
    let i = 0;
    while (i < prev.length && prev[i] === next[i]) i++;
    if (prev.slice(i) === next.slice(i + 1)) {
      return { kind: "insert", char: next[i], index: i };
    }
    return null;
  }
  if (next.length === prev.length - 1) {
    let i = 0;
    while (i < next.length && prev[i] === next[i]) i++;
    if (prev.slice(i + 1) === next.slice(i)) {
      return { kind: "delete", index: i };
    }
    return null;
  }
  if (next.length === prev.length && next !== prev) {
    let start = 0;
    while (start < prev.length && prev[start] === next[start]) start++;
    let end = prev.length - 1;
    while (end > start && prev[end] === next[end]) end--;
    if (start === end) {
      return { kind: "replace", char: next[start], index: start };
    }
  }
  return null;
}

/** 125 -> "2:05". */
export function formatCountdown(secs: number): string {
  const m = Math.floor(secs / 60);
  const s = secs % 60;
  return `${m}:${s.toString().padStart(2, "0")}`;
}
