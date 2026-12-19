// @vitest-environment happy-dom
import { act } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { mount } from "../../test-utils/react";
import { useMediaQuery } from "./useMediaQuery";

function Probe({ label }: { label: string }) {
  const wide = useMediaQuery("(min-width: 900px)");
  return <span>{`${label}:${wide}`}</span>;
}

afterEach(() => vi.restoreAllMocks());

describe("useMediaQuery", () => {
  it("subscribes once and follows changes, however often the component renders", () => {
    let matches = false;
    let notify: (() => void) | undefined;
    const add = vi.fn((_type: string, listener: () => void) => {
      notify = listener;
    });
    const remove = vi.fn();
    const matchMedia = vi.spyOn(window, "matchMedia").mockImplementation((media: string) => ({
      get matches() {
        return matches;
      },
      media,
      onchange: null,
      addEventListener: add,
      removeEventListener: remove,
      addListener: () => undefined,
      removeListener: () => undefined,
      dispatchEvent: () => false,
    }) as unknown as MediaQueryList);

    const mounted = mount(<Probe label="a" />);
    mounted.rerender(<Probe label="b" />);
    mounted.rerender(<Probe label="c" />);
    expect(mounted.container.textContent).toBe("c:false");
    expect(matchMedia).toHaveBeenCalledTimes(1);
    expect(add).toHaveBeenCalledTimes(1);
    expect(remove).not.toHaveBeenCalled();

    matches = true;
    act(() => notify?.());
    expect(mounted.container.textContent).toBe("c:true");
    mounted.unmount();
    expect(remove).toHaveBeenCalledTimes(1);
  });
});
