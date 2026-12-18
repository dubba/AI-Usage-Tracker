// @vitest-environment happy-dom
import { act, useRef, useState } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { mount, type Mounted } from "../../test-utils/react";
import { useModalA11y } from "./useModalA11y";

function Opener() {
  const [open, setOpen] = useState(false);
  return (
    <>
      <button type="button" onClick={() => setOpen(true)}>
        Edit Group
      </button>
      {open ? <InlineDialog onClose={() => setOpen(false)} /> : null}
    </>
  );
}

function InlineDialog({ onClose }: { onClose: () => void }) {
  const ref = useRef<HTMLElement>(null);
  useModalA11y(ref, true, onClose);
  return (
    <div className="modal-backdrop">
      <section ref={ref} role="dialog" aria-modal="true">
        <button type="button">First action</button>
        <button type="button" onClick={onClose}>
          Close
        </button>
      </section>
    </div>
  );
}

const pressKey = (key: string) =>
  act(() => {
    document.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true }));
  });

let mounted: Mounted | null = null;
afterEach(() => {
  mounted?.unmount();
  mounted = null;
  document.body.innerHTML = "";
});

describe("useModalA11y", () => {
  it("moves focus into the dialog on open and back to the opener on close", () => {
    mounted = mount(<Opener />);
    const opener = Array.from(document.querySelectorAll("button")).find((el) => el.textContent === "Edit Group")!;
    opener.focus();
    act(() => opener.click());
    const dialog = document.querySelector("[role=dialog]")!;
    expect(dialog.contains(document.activeElement)).toBe(true);
    act(() => {
      Array.from(document.querySelectorAll("button")).find((el) => el.textContent === "Close")!.click();
    });
    expect(document.activeElement).toBe(opener);
  });

  it("starts on the dialog itself, without a ring, so Tab reaches its first control", () => {
    const focus = vi.spyOn(HTMLElement.prototype, "focus");
    function Dialog() {
      const ref = useRef<HTMLElement>(null);
      useModalA11y(ref, true, () => {});
      return (
        <section ref={ref} role="dialog" aria-modal="true" tabIndex={-1}>
          <button type="button">First action</button>
          <button type="button">Second action</button>
          <button type="button" className="ui-modal-close">
            ×
          </button>
        </section>
      );
    }
    mounted = mount(<Dialog />);
    const dialog = document.querySelector<HTMLElement>("[role=dialog]")!;
    expect(document.activeElement).toBe(dialog);
    const call = focus.mock.calls.find((_, index) => focus.mock.contexts[index] === dialog);
    expect(call?.[0]).toMatchObject({ focusVisible: false });
    focus.mockRestore();
    // Tab from the dialog: its first control. Shift+Tab: its last, the ×.
    pressKey("Tab");
    expect(document.activeElement?.textContent).toBe("First action");
    act(() => dialog.focus());
    act(() => {
      document.dispatchEvent(new KeyboardEvent("keydown", { key: "Tab", shiftKey: true, bubbles: true, cancelable: true }));
    });
    expect(document.activeElement?.classList.contains("ui-modal-close")).toBe(true);
  });

  describe("stacked dialogs", () => {
    /** A form dialog whose confirmation is a sibling in the page, as ConfirmDialog's portal is. */
    function Stacked({ onParentClose }: { onParentClose: () => void }) {
      const [confirming, setConfirming] = useState(false);
      const parentRef = useRef<HTMLElement>(null);
      const childRef = useRef<HTMLElement>(null);
      useModalA11y(parentRef, true, onParentClose);
      useModalA11y(childRef, confirming, () => setConfirming(false));
      return (
        <>
          <section ref={parentRef} role="dialog" aria-modal="true" aria-label="Parent">
            <button type="button" onClick={() => setConfirming(true)}>Delete</button>
            <button type="button">Parent last</button>
          </section>
          {confirming ? (
            <section ref={childRef} role="alertdialog" aria-modal="true" aria-label="Confirm">
              <button type="button">Cancel</button>
              <button type="button">Confirm</button>
            </section>
          ) : null}
        </>
      );
    }
    const button = (label: string) => Array.from(document.querySelectorAll("button")).find((el) => el.textContent === label)!;
    const tab = (shiftKey = false) =>
      act(() => {
        document.dispatchEvent(new KeyboardEvent("keydown", { key: "Tab", shiftKey, bubbles: true, cancelable: true }));
      });

    it("lets Escape close only the confirmation on top", () => {
      const onParentClose = vi.fn();
      mounted = mount(<Stacked onParentClose={onParentClose} />);
      act(() => button("Delete").click());
      expect(document.querySelector("[aria-label=Confirm]")!.contains(document.activeElement)).toBe(true);

      pressKey("Escape");
      expect(document.querySelector("[aria-label=Confirm]")).toBeNull();
      expect(onParentClose).not.toHaveBeenCalled();

      pressKey("Escape");
      expect(onParentClose).toHaveBeenCalledTimes(1);
    });

    it("keeps Tab inside the confirmation on top", () => {
      mounted = mount(<Stacked onParentClose={vi.fn()} />);
      act(() => button("Delete").click());
      button("Confirm").focus();
      tab();
      expect(document.activeElement).toBe(button("Cancel"));
      tab(true);
      expect(document.activeElement).toBe(button("Confirm"));
    });
  });

  it("closes on Escape", () => {
    mounted = mount(<Opener />);
    act(() => document.querySelector("button")!.click());
    expect(document.querySelector("[role=dialog]")).not.toBeNull();
    pressKey("Escape");
    expect(document.querySelector("[role=dialog]")).toBeNull();
  });
});
