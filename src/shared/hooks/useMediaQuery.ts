import { useCallback, useMemo, useSyncExternalStore } from "react";

/**
 * Live `matchMedia` result; re-renders when the query starts or stops matching. The list and the
 * subscribe function are kept per query: a new inline subscribe on each render made React
 * unsubscribe and subscribe again every time, and each read built a new list.
 */
export function useMediaQuery(query: string): boolean {
  const list = useMemo(() => window.matchMedia(query), [query]);
  const subscribe = useCallback(
    (onChange: () => void) => {
      list.addEventListener("change", onChange);
      return () => list.removeEventListener("change", onChange);
    },
    [list],
  );
  return useSyncExternalStore(subscribe, () => list.matches, () => false);
}
