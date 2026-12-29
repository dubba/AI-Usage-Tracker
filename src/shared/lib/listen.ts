type Listener = readonly [
  target: EventTarget | null | undefined,
  types: string,
  // Each handler takes its own event type; the names in `types` are what says which.
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  handler: (event: any) => void,
  options?: AddEventListenerOptions,
];

/**
 * Adds every listener (`types` can be several, separated by spaces) and returns one function that
 * removes them all, so what is added and what is removed can never drift apart. A missing target
 * (`window.visualViewport` on an old browser) is skipped.
 */
export function listen(...listeners: readonly Listener[]): () => void {
  const controller = new AbortController();
  for (const [target, types, handler, options] of listeners) {
    for (const type of types.split(" ")) target?.addEventListener(type, handler, { ...options, signal: controller.signal });
  }
  return () => controller.abort();
}
