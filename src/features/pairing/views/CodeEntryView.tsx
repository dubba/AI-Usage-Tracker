import { type ClipboardEvent, type KeyboardEvent, type MouseEvent, useLayoutEffect, useReducer, useRef, useState } from "react";
import {
  buildCodeSlots,
  cleanCode,
  diffSingleInputEdit,
  formatCodeSlots,
  formattedOffsetForSlot,
  isLinkCode,
  lastFilledSlotIndex,
  normalizeSlotChar,
  slotsHaveHoles,
  startsGroupInRow,
} from "../lib/view-model";

import { InfoIcon, WifiIcon } from "../../../shared/ui/icons";
import { isMobileDevice } from "../../../shared/lib/platform";
import { BackButton } from "./BackButton";
import { SearchingRow } from "./HostCodeView";

/**
 * Finds the tile index at `(clientX, clientY)`, or the nearest tile on that row if the click
 * landed in the small gap between tiles. Returns `null` for synthetic `(0, 0)` clicks or points
 * outside the tile grid.
 */
function findTileIndexAtPoint(tiles: (HTMLSpanElement | null)[], clientX: number, clientY: number): number | null {
  if (clientX === 0 && clientY === 0) return null;
  for (let i = 0; i < tiles.length; i++) {
    const rect = tiles[i]?.getBoundingClientRect();
    if (!rect || rect.width === 0 || rect.height === 0) continue;
    if (clientX >= rect.left && clientX <= rect.right && clientY >= rect.top && clientY <= rect.bottom) {
      return i;
    }
  }
  let bestIndex: number | null = null;
  let bestDist = Infinity;
  for (let i = 0; i < tiles.length; i++) {
    const rect = tiles[i]?.getBoundingClientRect();
    if (!rect || rect.width === 0 || rect.height === 0) continue;
    if (clientY >= rect.top && clientY <= rect.bottom) {
      const dist = clientX < rect.left ? rect.left - clientX : clientX > rect.right ? clientX - rect.right : 0;
      if (dist < bestDist && dist <= 16) {
        bestDist = dist;
        bestIndex = i;
      }
    }
  }
  return bestIndex;
}

/**
 * Typing in the twelve-letter link code shown on the other device. The last letter connects by
 * itself over Wi-Fi. Where there is AirDrop or Quick Share, a search that finds no one sends the
 * accounts that way by itself (`PairingModal`).
 */
export function CodeEntryView({
  value,
  busy,
  onChange,
  onSubmit,
  onBack,
  nearbyName,
  fallback,
  setKeyboardOpen,
}: {
  value: string;
  busy: boolean;
  /** Receives the code as `cleanCode` leaves it. */
  onChange: (code: string) => void;
  /** Connect with `code`, complete. */
  onSubmit: (code: string) => void;
  onBack: () => void;
  /** "AirDrop" or "Quick Share" where the request can go that way; absent where it can't. */
  nearbyName?: string;
  /** While the Wi-Fi search runs: the seconds left in it. */
  fallback?: { secsLeft: number; totalSecs: number };
  /** Lets the field flag the on-screen keyboard before the viewport has resized. */
  setKeyboardOpen: (open: boolean) => void;
}) {
  const [slots, setSlots] = useState<string[]>(() => buildCodeSlots(value));
  const [syncedValue, setSyncedValue] = useState(value);
  const [cursorIndex, setCursorIndex] = useState<number | null>(null);
  // A digit was just typed or pasted. Codes are letters only, so it was dropped; say why, since
  // an older version's six digits would otherwise leave the field empty with no explanation.
  const [digitTyped, setDigitTyped] = useState(false);
  const [, bumpCaret] = useReducer((n: number) => n + 1, 0);
  const inputRef = useRef<HTMLInputElement>(null);
  const tileRefs = useRef<(HTMLSpanElement | null)[]>([]);

  if (value !== syncedValue) {
    setSyncedValue(value);
    if (slots.join("") !== value) {
      setSlots(buildCodeSlots(value));
      setCursorIndex(null);
    }
  }

  if (busy && cursorIndex !== null) {
    setCursorIndex(null);
  }

  const lastFilled = lastFilledSlotIndex(slots);
  const hasHoles = slotsHaveHoles(slots);
  const complete = !hasHoles && isLinkCode(value);
  const length = slots.length;
  const searching = busy && fallback != null;
  /** Where typing goes while no tile is picked: the first empty tile after the last letter. */
  const nextFree = Math.min(lastFilled + 1, length - 1);
  const defaultActiveIndex = complete ? -1 : nextFree;
  const activeTileIndex = busy ? -1 : (cursorIndex ?? defaultActiveIndex);
  const displayValue = formatCodeSlots(slots);

  useLayoutEffect(() => {
    const el = inputRef.current;
    if (!el || busy || document.activeElement !== el) return;
    const target = cursorIndex ?? nextFree;
    const pos = formattedOffsetForSlot(slots, target);
    if (el.selectionStart !== pos || el.selectionEnd !== pos) {
      el.setSelectionRange(pos, pos);
    }
  });

  function commitSlots(nextSlots: string[], nextCursor: number | null) {
    const nextCode = nextSlots.join("");
    const normalizedSlots = nextCode === "" ? buildCodeSlots("") : nextSlots;
    setSyncedValue(nextCode);
    setSlots(normalizedSlots);
    setCursorIndex(nextCursor);
    onChange(nextCode);
  }

  /** The twelfth letter connects: there is nothing else to decide. */
  function submitIfCompleted(code: string) {
    if (isLinkCode(code) && !isLinkCode(value)) onSubmit(code);
  }

  /** `cursor`, or none when it is past the last letter with no gap before it: typing goes there anyway. */
  function settledCursor(nextSlots: string[], cursor: number): number | null {
    return cursor >= length || (!slotsHaveHoles(nextSlots) && cursor > lastFilledSlotIndex(nextSlots)) ? null : cursor;
  }

  function clearSlot(index: number, cursor: number | null) {
    const nextSlots = [...slots];
    nextSlots[index] = "";
    commitSlots(nextSlots, cursor === null ? null : settledCursor(nextSlots, cursor));
  }

  function syncCaretNow(targetSlots: string[], targetCursor: number | null) {
    const el = inputRef.current;
    if (!el || document.activeElement !== el) return;
    const target = targetCursor ?? Math.min(lastFilledSlotIndex(targetSlots) + 1, targetSlots.length - 1);
    const pos = formattedOffsetForSlot(targetSlots, target);
    el.setSelectionRange(pos, pos);
  }

  function selectTile(rawIndex: number) {
    if (busy) return;
    const clamped = Math.max(0, Math.min(rawIndex, nextFree));
    const nextCursor = !hasHoles && clamped === lastFilled + 1 ? null : clamped;
    setCursorIndex(nextCursor);
    const el = inputRef.current;
    if (el) {
      if (document.activeElement !== el) el.focus();
      syncCaretNow(slots, nextCursor);
    }
  }

  function applyTypedChar(rawChar: string) {
    const target = cursorIndex ?? nextFree;
    const normalized = normalizeSlotChar(rawChar);
    if (!normalized) {
      bumpCaret();
      return;
    }

    const nextSlots = [...slots];
    nextSlots[target] = normalized;

    commitSlots(nextSlots, cursorIndex === null ? null : settledCursor(nextSlots, target + 1));
    submitIfCompleted(nextSlots.join(""));
  }

  function applyBackspace() {
    if (cursorIndex === null) {
      if (lastFilled < 0) bumpCaret();
      else clearSlot(lastFilled, null);
    } else if (slots[cursorIndex] !== "") {
      clearSlot(cursorIndex, cursorIndex);
    } else if (cursorIndex === 0) {
      bumpCaret();
    } else {
      clearSlot(cursorIndex - 1, cursorIndex - 1);
    }
  }

  function applyDelete() {
    if (cursorIndex === null) {
      bumpCaret();
    } else if (slots[cursorIndex] !== "") {
      clearSlot(cursorIndex, cursorIndex);
    } else if (cursorIndex + 1 < length && slots[cursorIndex + 1] !== "") {
      const nextSlots = [...slots];
      nextSlots[cursorIndex + 1] = "";
      commitSlots(nextSlots, cursorIndex);
    }
  }

  function handleInputChange(nextRaw: string) {
    setDigitTyped(/\d/.test(nextRaw));
    if (cursorIndex !== null || hasHoles) {
      const edit = diffSingleInputEdit(displayValue, nextRaw);
      if (edit?.kind === "insert" || edit?.kind === "replace") {
        applyTypedChar(edit.char);
        return;
      }
      if (edit?.kind === "delete") {
        applyBackspace();
        return;
      }
    }
    const code = cleanCode(nextRaw);
    commitSlots(buildCodeSlots(code), null);
    submitIfCompleted(code);
  }

  function handlePaste(event: ClipboardEvent<HTMLInputElement>) {
    const pasted = event.clipboardData?.getData("text") ?? "";
    const cleaned = cleanCode(pasted);
    if (!cleaned) return;

    if (isLinkCode(cleaned)) {
      event.preventDefault();
      commitSlots(buildCodeSlots(cleaned), null);
      submitIfCompleted(cleaned);
      return;
    }

    if (cursorIndex !== null) {
      event.preventDefault();
      setDigitTyped(/\d/.test(pasted));
      let pos = cursorIndex;
      const nextSlots = [...slots];
      for (const ch of pasted) {
        if (pos >= nextSlots.length) break;
        const normalized = normalizeSlotChar(ch);
        if (!normalized) continue;
        nextSlots[pos] = normalized;
        pos++;
      }
      commitSlots(nextSlots, settledCursor(nextSlots, pos));
      submitIfCompleted(nextSlots.join(""));
    }
  }

  function handleKeyDown(event: KeyboardEvent<HTMLInputElement>) {
    if (event.key === "Enter" && complete) {
      onSubmit(value);
      return;
    }
    if (event.key === "ArrowLeft") {
      event.preventDefault();
      const current = cursorIndex ?? nextFree;
      setCursorIndex(Math.max(0, current - 1));
      return;
    }
    if (event.key === "ArrowRight") {
      event.preventDefault();
      if (cursorIndex === null) return;
      const next = cursorIndex + 1;
      setCursorIndex(!hasHoles && next >= nextFree ? null : Math.min(next, nextFree));
      return;
    }
    if (event.key === "Home") {
      event.preventDefault();
      setCursorIndex(0);
      return;
    }
    if (event.key === "End") {
      event.preventDefault();
      setCursorIndex(hasHoles ? nextFree : null);
      return;
    }
    if (event.key === "Backspace" && (cursorIndex !== null || hasHoles)) {
      event.preventDefault();
      applyBackspace();
      return;
    }
    if (event.key === "Delete" && (cursorIndex !== null || hasHoles)) {
      event.preventDefault();
      applyDelete();
    }
  }

  function handleInputClick(event: MouseEvent<HTMLInputElement>) {
    const hit = findTileIndexAtPoint(tileRefs.current, event.clientX, event.clientY);
    if (hit !== null) {
      selectTile(hit);
    }
  }

  return (
    <div className="pairing-code-entry-view">
      {/* In the same card as the code it is copied from (HostCodeView). */}
      <div className="pairing-code-hero pairing-code-entry-hero">
        <span className="pairing-code-hero-tag" aria-hidden="true">
          Type code here
        </span>
        <label className={`pairing-code-tiles is-long${busy ? " is-busy" : ""}`}>
          <input
            ref={inputRef}
            id="pairing-join-code-input"
            aria-label="Link code"
            className="pairing-code-input"
            inputMode="text"
            autoCapitalize="characters"
            autoCorrect="off"
            autoComplete="off"
            spellCheck={false}
            value={displayValue}
            autoFocus
            disabled={busy}
            onFocus={() => {
              if (isMobileDevice()) setKeyboardOpen(true);
            }}
            onBlur={() => {
              setTimeout(() => {
                const activeEl = document.activeElement;
                if (activeEl?.id !== "pairing-join-code-input") {
                  const vv = window.visualViewport;
                  if (!vv || window.innerHeight - vv.height <= 100) {
                    setKeyboardOpen(false);
                  }
                }
              }, 120);
            }}
            onClick={handleInputClick}
            onPaste={handlePaste}
            onChange={(event) => handleInputChange(event.target.value)}
            onKeyDown={handleKeyDown}
            aria-describedby="pairing-code-help"
          />
          {slots.map((digit, index) => (
            <span
              key={index}
              ref={(el) => {
                tileRefs.current[index] = el;
              }}
              aria-hidden="true"
              onClick={() => selectTile(index)}
              className={`pairing-code-tile${digit ? " is-filled" : ""}${
                index === activeTileIndex ? " is-active" : ""
              }${startsGroupInRow(index) ? " group-start" : ""}`}
            >
              {digit}
            </span>
          ))}
        </label>

        <div id="pairing-code-help" className="pairing-code-status">
          {searching ? (
            fallback.secsLeft > 0 ? (
              <>
                <SearchingRow>Looking for the other device on Wi-Fi…</SearchingRow>
                <div className="pairing-fallback-track" aria-hidden="true">
                  <div
                    className="pairing-fallback-fill"
                    style={{ transform: `scaleX(${1 - fallback.secsLeft / fallback.totalSecs})` }}
                  />
                </div>
                <p className="pairing-code-help">
                  If not found within <strong>{fallback.secsLeft} {fallback.secsLeft === 1 ? "second" : "seconds"}</strong>,{" "}
                  <strong>{nearbyName}</strong> will be used instead.
                </p>
              </>
            ) : (
              <SearchingRow>Finishing the search on Wi-Fi…</SearchingRow>
            )
          ) : busy ? (
            <SearchingRow>Looking for the other device on Wi-Fi…</SearchingRow>
          ) : digitTyped ? (
            <p className="pairing-code-help pairing-code-help-footer pairing-code-digit-hint">
              <InfoIcon className="pairing-code-help-icon" />
              <span>
                Codes are 12 letters, with no numbers. If the other device shows 6 digits, update the app on it first.
              </span>
            </p>
          ) : (
            <p className="pairing-code-help pairing-code-help-footer">
              <WifiIcon className="pairing-code-help-icon" />
              <span>
                {nearbyName ? (
                  <>
                    Connects over Wi-Fi or hotspot, with <strong>{nearbyName}</strong> as a fallback.
                  </>
                ) : (
                  "Both devices must be connected to the same Wi-Fi network."
                )}
              </span>
            </p>
          )}
        </div>
      </div>

      <div className="pairing-scanner-controls pairing-code-actions">
        <BackButton onClick={onBack} />
        <button type="button" className="button primary" disabled={busy || !complete} onClick={() => onSubmit(value)}>
          {busy ? "Connecting…" : "Connect"}
        </button>
      </div>
    </div>
  );
}
