import { lazy, useState, type ComponentType } from "react";

/** A component whose code is in its own file, fetched when it is first shown or preloaded. */
export type LazyComponent<Props extends object> = ComponentType<Props> & {
  /** Fetches the code ahead of time. Safe to call more than once. */
  preload: () => Promise<void>;
};

/**
 * Like React's `lazy`, but a component that was preloaded renders at once. React's own suspends on
 * its first render even when the code is already there, which would show the empty fallback for a
 * moment (React then keeps a fallback up for up to 300 ms).
 *
 * The files ship inside the app, so fetching one does not depend on the network.
 */
export function lazyComponent<Props extends object>(load: () => Promise<ComponentType<Props>>): LazyComponent<Props> {
  let loaded: ComponentType<Props> | null = null;
  let loading: Promise<ComponentType<Props>> | null = null;
  const fetchOnce = () => {
    loading ??= load().then(
      (component) => (loaded = component),
      (cause: unknown) => {
        loading = null;
        throw cause;
      },
    );
    return loading;
  };
  const Suspending = lazy(async () => ({ default: await fetchOnce() })) as unknown as ComponentType<Props>;

  function Lazy(props: Props) {
    // Chosen once per mount: swapping the component type later would remount it and lose its state.
    const [Component] = useState<ComponentType<Props>>(() => loaded ?? Suspending);
    return <Component {...props} />;
  }
  return Object.assign(Lazy, {
    preload: async () => {
      await fetchOnce();
    },
  });
}
