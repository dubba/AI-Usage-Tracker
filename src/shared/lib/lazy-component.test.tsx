// @vitest-environment happy-dom
import { act, Suspense, useState } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { mount, type Mounted } from "../../test-utils/react";
import { lazyComponent } from "./lazy-component";

let mounted: Mounted | null = null;
afterEach(() => {
  mounted?.unmount();
  mounted = null;
});

function Counter({ label }: { label: string }) {
  const [count, setCount] = useState(0);
  return <button onClick={() => setCount(count + 1)}>{`${label} ${count}`}</button>;
}

const shown = (Component: React.ComponentType<{ label: string }>, label = "a") => (
  <Suspense fallback={<i>waiting</i>}>
    <Component label={label} />
  </Suspense>
);

describe("lazyComponent", () => {
  it("renders at once, without the fallback, when it was preloaded", async () => {
    const load = vi.fn(async () => Counter);
    const Lazy = lazyComponent(load);
    await Lazy.preload();
    await Lazy.preload();
    mounted = mount(shown(Lazy));
    expect(document.body.textContent).toBe("a 0");
    expect(load).toHaveBeenCalledTimes(1);
  });

  it("shows the fallback until its code arrives, then keeps its state when it renders again", async () => {
    let arrive!: (component: typeof Counter) => void;
    const Lazy = lazyComponent<{ label: string }>(() => new Promise((done) => (arrive = done)));
    mounted = mount(shown(Lazy));
    expect(document.body.textContent).toBe("waiting");
    await act(async () => arrive(Counter));
    await vi.waitFor(() => expect(document.body.textContent).toBe("a 0"));
    act(() => document.querySelector("button")!.click());
    mounted.rerender(shown(Lazy, "b"));
    expect(document.body.textContent).toBe("b 1");
  });

  it("tries again after its code could not be fetched", async () => {
    const load = vi.fn(async () => Counter).mockRejectedValueOnce(new Error("no file"));
    const Lazy = lazyComponent(load);
    await expect(Lazy.preload()).rejects.toThrow("no file");
    await expect(Lazy.preload()).resolves.toBeUndefined();
  });
});
