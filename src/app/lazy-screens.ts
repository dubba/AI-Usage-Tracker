import { lazyComponent } from "../shared/lib/lazy-component";
import { logIgnored } from "../shared/lib/log";
import type { Section } from "./useSidebarNavigation";

/*
 * The screens a launch does not show, each in a file of its own so the app has less code to read
 * before the first account card (`npm run check:bundle` holds the limit). Their stylesheets are
 * imported by `App.tsx`, not here: a stylesheet that loads later would change the cascade.
 */

export const ActivityView = lazyComponent(async () => (await import("../features/activity/ActivityView")).ActivityView);
export const SettingsView = lazyComponent(async () => (await import("../features/settings/SettingsView")).SettingsView);
export const AddAccountModal = lazyComponent(
  async () => (await import("../features/add-account/AddAccountModal")).AddAccountModal,
);
export const PairingModal = lazyComponent(async () => (await import("../features/pairing/PairingModal")).PairingModal);
export const BucketModal = lazyComponent(async () => (await import("../features/buckets/BucketModal")).BucketModal);
export const AccountAlertModal = lazyComponent(
  async () => (await import("../features/accounts/AccountAlertModal")).AccountAlertModal,
);
export const GoogleAiStudioUsageModal = lazyComponent(
  async () => (await import("../features/accounts/GoogleAiStudioUsageModal")).GoogleAiStudioUsageModal,
);
export const UnprotectedSignInsModal = lazyComponent(
  async () => (await import("../features/accounts/UnprotectedSignInsModal")).UnprotectedSignInsModal,
);
export const RemoveAccountModal = lazyComponent(
  async () => (await import("../features/accounts/RemoveAccountModal")).RemoveAccountModal,
);
export const UpdateNotesModal = lazyComponent(
  async () => (await import("../features/settings/UpdateNotesModal")).UpdateNotesModal,
);

// Not screens, but nothing in the first render needs them: loaded as soon as the app is up. The alert
// region is then on the page long before an alert arrives, as a live region has to be.
export const UsageAlertToasts = lazyComponent(
  async () => (await import("../features/alerts/UsageAlertToasts")).UsageAlertToasts,
);
export const TooltipLayer = lazyComponent(async () => (await import("../shared/ui/TooltipLayer")).TooltipLayer);

/** In the order they are most likely to be opened. */
const SCREENS = [
  ActivityView,
  SettingsView,
  AddAccountModal,
  BucketModal,
  AccountAlertModal,
  RemoveAccountModal,
  PairingModal,
  GoogleAiStudioUsageModal,
  UpdateNotesModal,
  UnprotectedSignInsModal,
];

const ignoreFailure = (cause: unknown) => logIgnored("preload screen", cause);

/** Fetches the page the app opens on, while the accounts are still loading. */
export function preloadSection(section: Section): void {
  if (section === "activity") ActivityView.preload().catch(ignoreFailure);
  if (section === "settings") SettingsView.preload().catch(ignoreFailure);
}

/** How long after the first cards the other screens are fetched where the browser cannot say it is idle. */
const IDLE_FALLBACK_MS = 300;

/**
 * Fetches the other screens one at a time once the page has nothing else to do, so opening one
 * later is instant. Returns a function that stops it.
 */
export function preloadScreensWhenIdle(): () => void {
  let stopped = false;
  const idle = (): Promise<void> =>
    new Promise((done) => {
      // Older WebKit has no requestIdleCallback.
      if (typeof window.requestIdleCallback === "function") window.requestIdleCallback(() => done(), { timeout: 2000 });
      else window.setTimeout(done, IDLE_FALLBACK_MS);
    });
  void (async () => {
    for (const screen of SCREENS) {
      await idle();
      if (stopped) return;
      await screen.preload().catch(ignoreFailure);
    }
  })();
  return () => {
    stopped = true;
  };
}
