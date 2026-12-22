import { useEffect } from "react";
import { logIgnored } from "../../shared/lib/log";

/**
 * Turns on drag-to-reorder for account cards and sidebar groups while the app is mounted. Its code
 * is loaded after the first render, which does not need it.
 */
export function useDragReorder(): void {
  useEffect(() => {
    let uninstall: (() => void) | null = null;
    let unmounted = false;
    import("./gesture").then(
      ({ installDashboardReorder }) => {
        if (!unmounted) uninstall = installDashboardReorder();
      },
      (cause: unknown) => logIgnored("load drag to reorder", cause),
    );
    return () => {
      unmounted = true;
      uninstall?.();
    };
  }, []);
}
