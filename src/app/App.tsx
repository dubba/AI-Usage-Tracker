import { Suspense, useCallback, useEffect, useLayoutEffect, useMemo, useReducer, useRef, useState } from "react";
import { modalReducer } from "./modal-state";
import { openSafeUrl } from "../shared/lib/safeUrl";
import { useBusyKeys } from "../shared/lib/busy";
import { useAppErrors } from "../shared/lib/errors";
import { resumeLoginAttemptWatch, subscribeLoginStatus } from "../shared/lib/login-status";
import { AccountsView } from "../features/accounts/AccountsView";
import "../features/activity/activity.css";
import { ErrorBanner } from "../shared/ui/ErrorBanner";
import "../features/settings/settings-layout.css";
import { useLayout } from "../features/layout/layout-store";
import { AppSettingsContext, AppUpdateContext } from "../features/settings/settings-context";
import { GROUP_REORDER_HINT_ID } from "../features/sidebar/SidebarGroupRow";
import "../features/pairing/pairing.css";
import { persistGroupOrder } from "../features/reorder";
import { storeSidebarGroupOrder } from "../features/sidebar/sidebar-order";
import { orderAccounts } from "../features/layout/dashboard-page-state";
import { DEFAULT_ACCOUNT_REFRESH_MINUTES } from "../shared/lib/constants";
import { useAccountActions } from "../features/accounts/useAccountActions";
import { useAppSettings } from "../features/settings/useAppSettings";
import { useAppUpdate } from "../features/settings/useAppUpdate";
import { useKeyboardShortcuts } from "../features/shortcuts/useKeyboardShortcuts";
import { isAndroid, isIOS, isMobileDevice } from "../shared/lib/platform";
import { useDashboardData } from "../features/dashboard/useDashboardData";
import { useDragReorder } from "../features/reorder/useDragReorder";
import { usePairingEvents } from "../features/pairing/hooks/usePairingEvents";
import { useSidebarOverlay } from "../features/sidebar/useSidebarOverlay";
import "../shared/ui/tooltip-layer.css";
import { useUsageAlerts } from "../features/alerts/useUsageAlerts";
import type { UsageAlertToast } from "../features/alerts/usage-alerts";
import {
  ALL_ACCOUNTS_GROUP_ID,
  allPageAccountsForSidebar,
  bucketGroupId,
  buildAllAccountsGroup,
  buildSidebarGroups,
  groupFilterLabel,
  listAccountsUnderProviders,
  moveGroupWithinSection,
  type SidebarGroup,
} from "../features/sidebar/sidebar-groups";
import { moveAnnouncement } from "../features/reorder/reorder-utils";
import { announceReorder, requestDashboardResync } from "../shared/lib/events";
import { bridgeApi } from "../shared/lib/api";
import { clearAppStorage } from "../shared/lib/storage";
import type { Account, AccountBucket, Provider } from "../types";
import { AppModals } from "./AppModals";
import { ActivityView, SettingsView, TooltipLayer, UsageAlertToasts, preloadScreensWhenIdle, preloadSection } from "./lazy-screens";
import { BottomNav } from "./BottomNav";
import { Sidebar } from "../features/sidebar/Sidebar";
import { TopBar } from "./TopBar";
import { useAfterAccountAdded } from "./useAfterAccountAdded";
import { useAppMigrations } from "./useAppMigrations";
import { useBottomNavVisible } from "./useBottomNavVisible";
import { useGroupOrderReconcile } from "./useGroupOrderReconcile";
import { watchPageScrollRestore } from "./page-scroll";
import { useSidebarNavigation, type Section } from "./useSidebarNavigation";
import { useSwipePageNavigation } from "./useSwipePageNavigation";
import { useUnprotectedSignIns } from "./useUnprotectedSignIns";
import { ClockPausedContext } from "../shared/hooks/useClock";
import type { SettingsSectionId } from "../features/settings/settings-sections";

// One shared empty list, so the "not loaded yet" value is the same object on every render.
const NO_ACCOUNTS: Account[] = [];
const NO_BUCKETS: AccountBucket[] = [];

export type { SidebarGroup };

/** The app shell: the sidebar, the page beside it, and the dialogs; the work is in the hooks and components it composes. */
export default function App() {
  const [modal, dispatchModal] = useReducer(modalReducer, null);
  const googleUsageAccount = modal?.kind === "googleUsage" ? modal.account : null;
  const setGoogleUsageAccount = useCallback(
    (account: Account | null) =>
      dispatchModal(account ? { type: "open", modal: { kind: "googleUsage", account } } : { type: "close", kind: "googleUsage" }),
    [],
  );
  const nav = useSidebarNavigation();
  const { selectedGroupId, section, sidebarOpen } = nav;
  const { providerOrder, groupOrder: sidebarGroupOrder, pageOrders, sidebarOrderLeadsAllPage } = useLayout();
  const [groupAnnouncement, setGroupAnnouncement] = useState("");
  const [activeSettingsSection, setActiveSettingsSection] = useState<SettingsSectionId>("general");
  const [settingsJumpTarget, setSettingsJumpTarget] = useState<{ section: SettingsSectionId; seq: number } | null>(null);
  const jumpToSettingsSection = useCallback((target: SettingsSectionId) => {
    setActiveSettingsSection(target);
    setSettingsJumpTarget((prev) => ({ section: target, seq: (prev?.seq ?? 0) + 1 }));
  }, []);
  useDragReorder();
  const shellRef = useRef<HTMLDivElement>(null);
  const sidebarRef = useRef<HTMLElement>(null);
  const mainStageRef = useRef<HTMLElement>(null);
  const { overlay: sidebarIsOverlay } = useSidebarOverlay(sidebarRef, sidebarOpen, nav.closeSidebar);
  // As an off-canvas overlay the sidebar is a modal dialog while open and unreachable while closed.
  const sidebarModal = sidebarIsOverlay && sidebarOpen;
  const sidebarHidden = sidebarIsOverlay && !sidebarOpen;
  // The same overlay layout gets a bottom bar instead of the sidebar's Usage, Accounts and Settings links.
  const bottomNavVisible = useBottomNavVisible(sidebarIsOverlay);

  const busyKeys = useBusyKeys();
  const { busy } = busyKeys;
  const { errors, report: reportError, clear: clearError } = useAppErrors();
  // The Settings page reads these two from context (settings-context.tsx); they run here because
  // the dashboard, the pairing dialog and the update-notes dialog need them on every page.
  const settings = useAppSettings({ reportError, clearError });
  const { appSettings, reloadFromBackend } = settings;
  const { snapshot, load } = useDashboardData({ reportError, clearError });
  const update = useAppUpdate({ automaticUpdatesEnabled: appSettings?.automaticUpdatesEnabled });
  const inAppAlertsEnabled = !isAndroid() && !isIOS();
  const {
    alerts: inAppAlerts,
    dismiss: dismissAlert,
    dismissAll: dismissAllAlerts,
    setPaused: setAlertsPaused,
  } = useUsageAlerts(inAppAlertsEnabled);
  const [highlightedAccount, setHighlightedAccount] = useState<{ accountId: string; seq: number } | null>(null);
  useEffect(() => {
    if (!highlightedAccount) return;
    const timer = window.setTimeout(() => setHighlightedAccount(null), 1800);
    return () => window.clearTimeout(timer);
  }, [highlightedAccount]);
  const { pairingOpen, setPairingOpen, closePairing } = usePairingEvents();
  const swipeNavigationEnabled =
    (sidebarIsOverlay || isMobileDevice())
    && !sidebarModal
    && modal == null
    && !pairingOpen
    && !update.updateNotesOpen;
  useSwipePageNavigation(mainStageRef, swipeNavigationEnabled, nav.stepPage);
  const {
    refreshOne,
    refreshAll,
    rename,
    remove,
    redeemLimitReset,
  } = useAccountActions({ load, busy: busyKeys, reportError, clearError });
  const unprotectedSignIns = useUnprotectedSignIns({ snapshot, load, modal, dispatchModal, reportError, clearError });
  useAppMigrations(snapshot);
  const [launchSection] = useState(section);
  useEffect(() => preloadSection(launchSection), [launchSection]);
  const accountsLoaded = snapshot !== null;
  useEffect(() => (accountsLoaded ? preloadScreensWhenIdle() : undefined), [accountsLoaded]);

  const openAdd = useCallback((account?: Account, provider?: Provider) => {
    dispatchModal({ type: "open", modal: { kind: "add", label: account?.label ?? "", provider: account?.provider ?? provider, reconnectAccountId: account?.id } });
  }, []);

  const openNewBucket = useCallback((provider?: Provider | null) => {
    dispatchModal({ type: "open", modal: { kind: "bucket", bucket: null, provider: provider ?? null, confirmDelete: false } });
  }, []);

  const openEditBucket = useCallback((bucket: AccountBucket) => {
    dispatchModal({ type: "open", modal: { kind: "bucket", bucket, provider: bucket.provider, confirmDelete: false } });
  }, []);

  const openDeleteBucket = useCallback((bucket: AccountBucket) => {
    dispatchModal({ type: "open", modal: { kind: "bucket", bucket, provider: bucket.provider, confirmDelete: true } });
  }, []);

  /** Signing in again: Google AI Studio reconnects through its usage dialog, the rest through Add Account. */
  const reconnect = useCallback(
    (account: Account) => (account.provider === "google_ai_studio" ? setGoogleUsageAccount(account) : openAdd(account)),
    [setGoogleUsageAccount, openAdd],
  );

  const openLink = useCallback((url: string) => {
    void openSafeUrl(url)
      .then(() => clearError("open-link"))
      .catch((cause) => reportError("open-link", cause, "Couldn't open the link"));
  }, [clearError, reportError]);

  // A phone that was offline (Wi-Fi off to send by AirDrop or Quick Share, no cellular service)
  // shows every account as out of date with "the connection could not be made". Check again as
  // soon as it is back online instead of waiting for the next scheduled refresh.
  useEffect(() => {
    const onOnline = () => void refreshAll();
    window.addEventListener("online", onOnline);
    return () => window.removeEventListener("online", onOnline);
  }, [refreshAll]);

  const handlePairingCompleted = useCallback(async () => {
    await load();
    await reloadFromBackend();
    // Have the dashboard re-apply any transferred UI state
    requestDashboardResync();
    // Synced accounts arrive with the other device's last usage check, errors included (it may
    // have been offline then). Check them from this device now rather than at the next refresh.
    void refreshAll();
  }, [load, reloadFromBackend, refreshAll]);

  // A sign-in failure is reported here only when no dialog that shows it inline is open,
  // so the subscription is renewed whenever one of those dialogs opens or closes.
  const addOpen = modal?.kind === "add";
  const googleUsageOpen = googleUsageAccount != null;
  useEffect(() => {
    return subscribeLoginStatus((status) => {
      if (status.status === "complete") {
        clearError("login");
        void load();
        return;
      }
      if (status.status === "failed") {
        if (status.message && !addOpen && !googleUsageOpen) {
          reportError("login", status.message, "Sign-in failed");
        }
        return;
      }
      if ((status.status === "choose_project" || status.status === "monitoring_disabled") && status.account) {
        setGoogleUsageAccount(status.account);
      }
    });
  }, [load, clearError, reportError, addOpen, googleUsageOpen, setGoogleUsageAccount]);

  useEffect(() => {
    void resumeLoginAttemptWatch();
  }, []);

  const accounts = snapshot?.accounts ?? NO_ACCOUNTS;
  const buckets = snapshot?.buckets ?? NO_BUCKETS;

  const sidebarGroups = useMemo<SidebarGroup[]>(
    () => listAccountsUnderProviders(buildSidebarGroups(accounts, buckets, providerOrder, sidebarGroupOrder), accounts, sidebarGroupOrder),
    [accounts, buckets, providerOrder, sidebarGroupOrder],
  );

  const allAccountsGroup = useMemo<SidebarGroup>(() => buildAllAccountsGroup(accounts), [accounts]);

  useEffect(() => {
    if (selectedGroupId === ALL_ACCOUNTS_GROUP_ID) return;
    if (!sidebarGroups.some((group) => group.id === selectedGroupId)) {
      nav.resetGroup();
    }
  }, [selectedGroupId, sidebarGroups, nav]);

  const selectedGroup = useMemo<SidebarGroup>(() => {
    if (selectedGroupId === ALL_ACCOUNTS_GROUP_ID) return allAccountsGroup;
    return sidebarGroups.find((group) => group.id === selectedGroupId) ?? allAccountsGroup;
  }, [selectedGroupId, sidebarGroups, allAccountsGroup]);

  useGroupOrderReconcile({ snapshot, accounts, buckets });

  // A card drag on the All page leaves a pending order in `pageOrders`. A sidebar row drag
  // updates the group order in the same turn; follow that here so the Accounts and Usage pages
  // move with the sidebar instead of waiting for the saved snapshot to reload.
  const allPageOrder = pageOrders[ALL_ACCOUNTS_GROUP_ID];
  const allPageAccounts = useMemo(() => {
    const base = orderAccounts(accounts, allPageOrder);
    if (!sidebarOrderLeadsAllPage) return base;
    return allPageAccountsForSidebar(base, sidebarGroups, buckets);
  }, [accounts, buckets, sidebarGroups, allPageOrder, sidebarOrderLeadsAllPage]);
  const selectedPageOrder = pageOrders[selectedGroup.id];
  const visibleAccounts = useMemo(
    () =>
      selectedGroup.id === ALL_ACCOUNTS_GROUP_ID
        ? allPageAccounts
        : orderAccounts(selectedGroup.accounts, selectedPageOrder),
    [selectedGroup, selectedPageOrder, allPageAccounts],
  );
  const activityAccounts = sidebarIsOverlay ? visibleAccounts : allPageAccounts;

  const handleSelectAlert = useCallback((alert: UsageAlertToast) => {
    nav.showAccounts();
    if (
      selectedGroup.id !== ALL_ACCOUNTS_GROUP_ID
      && !visibleAccounts.some((account) => account.id === alert.accountId)
    ) {
      nav.resetGroup();
    }
    setHighlightedAccount((prev) => ({ accountId: alert.accountId, seq: (prev?.seq ?? 0) + 1 }));
  }, [nav, selectedGroup.id, visibleAccounts]);

  const loadError = errors.find((entry) => entry.source === "load");
  const refreshMinutes = appSettings?.accountRefreshMinutes ?? DEFAULT_ACCOUNT_REFRESH_MINUTES;

  // The add buttons and shortcuts start from the provider of the page that is open.
  const addAccountHere = () => openAdd(undefined, selectedGroup.provider ?? undefined);
  const addGroupHere = () => openNewBucket(selectedGroup.provider);

  useKeyboardShortcuts(!isMobileDevice(), {
    refreshAll: () => void refreshAll(),
    openSettings: nav.showSettings,
    cyclePages: nav.cyclePages,
    goAccounts: nav.showAccounts,
    goActivity: nav.showActivity,
    addAccount: addAccountHere,
    addGroup: addGroupHere,
  });

  const isInitialMount = useRef(true);
  const activeViewKey = `${section}:${selectedGroupId}`;
  useEffect(() => {
    if (isInitialMount.current) {
      isInitialMount.current = false;
      return;
    }
    // After view changes, move focus to the new view's primary heading so screen readers announce it.
    // preventScroll keeps that move from jumping the page back to the top.
    window.setTimeout(() => {
      const heading = document.querySelector<HTMLElement>(".main-stage .kept-page:not([hidden]) h1.eyebrow");
      heading?.focus({ preventScroll: true });
    }, 0);
  }, [activeViewKey]);

  // Usage, Accounts, and Settings stay mounted. Putting the saved position back covers a browser
  // that clears scrollTop while a page is hidden.
  useLayoutEffect(() => watchPageScrollRestore(section), [section]);

  const moveGroup = (group: SidebarGroup, delta: -1 | 1) => {
    const move = moveGroupWithinSection(sidebarGroups, group.id, delta);
    if (!move) return;
    storeSidebarGroupOrder(move.ids);
    void persistGroupOrder(move.ids);
    announceReorder("sidebar");
    setGroupAnnouncement(moveAnnouncement(group.title, move.to, move.total));
    // React moves the row's DOM node, which drops focus; put it back once the move has rendered.
    window.setTimeout(() => {
      const row = document.querySelector<HTMLElement>(`.provider-summary-row[data-group-id="${CSS.escape(group.id)}"]`);
      (row?.querySelector<HTMLElement>(".sidebar-group-select-hit") ?? row)?.focus();
    }, 0);
  };

  // What the dialogs do when they are done.
  const handleAccountAdded = useAfterAccountAdded({
    closeAddDialog: useCallback(() => dispatchModal({ type: "close", kind: "add" }), []),
    selectGroup: nav.selectGroup,
    load,
    reportError,
    openGoogleUsage: setGoogleUsageAccount,
    reconnect: modal?.kind === "add" && modal.reconnectAccountId != null,
  });
  const handleBucketSaved = useCallback(
    async (saved: AccountBucket) => {
      dispatchModal({ type: "close", kind: "bucket" });
      nav.selectGroup(bucketGroupId(saved.id));
      await load();
    },
    [nav, load],
  );
  const handleBucketDeleted = useCallback(
    async (deletedId: string) => {
      dispatchModal({ type: "close", kind: "bucket" });
      if (selectedGroupId === bucketGroupId(deletedId)) nav.resetGroup();
      await load();
    },
    [nav, load, selectedGroupId],
  );
  const handleGoogleUsageConnected = useCallback(async () => {
    setGoogleUsageAccount(null);
    await load();
  }, [setGoogleUsageAccount, load]);
  const handleUsageCleared = useCallback(async () => {
    // Show the accounts without usage first, then fill them in again.
    await load();
    await refreshAll();
  }, [load, refreshAll]);
  const handleRefreshUsage = useCallback(async () => {
    try {
      await bridgeApi.clearCachedUsage();
      await handleUsageCleared();
      clearError("refresh-usage");
    } catch (cause) {
      reportError("refresh-usage", cause, "Couldn't refresh usage");
    }
  }, [handleUsageCleared, clearError, reportError]);
  // Everything the backend kept is gone; the saved layout goes too, and the reload makes every
  // screen and in-memory store start over instead of showing removed accounts.
  const handleAllDataDeleted = useCallback(() => {
    clearAppStorage();
    window.location.reload();
  }, []);
  // The Usage page stays mounted behind Settings with its charts cached. Clearing the history
  // starts it over, so it cannot keep showing the bars that were just removed.
  const [historyGeneration, setHistoryGeneration] = useState(0);
  const handleHistoryCleared = useCallback(() => setHistoryGeneration((generation) => generation + 1), []);
  const handleAlertSaved = useCallback(async () => {
    dispatchModal({ type: "close", kind: "alert" });
    await load();
  }, [load]);

  // A page is built the first time it is opened and then kept, so switching back is instant but
  // a launch on Accounts never builds the Usage charts or loads their history.
  const [visitedSections, setVisitedSections] = useState<ReadonlySet<Section>>(() => new Set([section]));
  if (!visitedSections.has(section)) setVisitedSections(new Set(visitedSections).add(section));

  const renderContent = () => (
    <>
      <div className="kept-page" data-page="activity" hidden={section !== "activity"} inert={section !== "activity"}>
        <ClockPausedContext.Provider value={section !== "activity"}>
        {visitedSections.has("activity") ? <Suspense fallback={null}><ActivityView
          key={historyGeneration}
          active={section === "activity"}
          accounts={activityAccounts}
          filterLabel={groupFilterLabel(selectedGroup)}
          isFiltered={sidebarIsOverlay && selectedGroup.type !== "all"}
          groupId={sidebarIsOverlay ? selectedGroup.id : ALL_ACCOUNTS_GROUP_ID}
          hasAnyAccounts={accounts.length > 0}
          onToggleSidebar={nav.toggleSidebar}
          sidebarOpen={sidebarOpen}
          onAddAccount={(provider) => openAdd(undefined, provider ?? selectedGroup.provider ?? undefined)}
          onOpenPairing={() => setPairingOpen(true)}
          onReconnect={reconnect}
          onRefresh={activityAccounts.length === 0 ? undefined : handleRefreshUsage}
        /></Suspense> : null}
        </ClockPausedContext.Provider>
      </div>
      <div className="kept-page" data-page="accounts" hidden={section !== "accounts"} inert={section !== "accounts"}>
        <ClockPausedContext.Provider value={section !== "accounts"}>
        {visitedSections.has("accounts") ? <AccountsView
          allAccounts={accounts}
          accounts={visibleAccounts}
          selectedGroup={selectedGroup}
          refreshMinutes={refreshMinutes}
          onToggleSidebar={nav.toggleSidebar}
          sidebarOpen={sidebarOpen}
          onAdd={(provider) => openAdd(undefined, provider ?? selectedGroup.provider ?? undefined)}
          onAddGroup={addGroupHere}
          onOpenPairing={() => setPairingOpen(true)}
          onRefreshAll={refreshAll}
          onEditBucket={openEditBucket}
          onDeleteBucket={openDeleteBucket}
          onRefresh={(account) => void refreshOne(account.id)}
          onReconnect={reconnect}
          onConnectGoogleUsage={setGoogleUsageAccount}
          onRename={(account, label) => rename(account, label)}
          onRemove={(account) => dispatchModal({ type: "open", modal: { kind: "remove", account } })}
          onNotifications={(account) => dispatchModal({ type: "open", modal: { kind: "alert", account } })}
          onUseLimitReset={(account, grantId) => void redeemLimitReset(account.id, grantId)}
          busy={busy}
          unprotectedAccountIds={snapshot?.unprotectedAccountIds}
          highlightedAccount={highlightedAccount}
        /> : null}
        </ClockPausedContext.Provider>
      </div>
      <div className="kept-page" data-page="settings" hidden={section !== "settings"} inert={section !== "settings"}>
        {visitedSections.has("settings") ? <AppSettingsContext.Provider value={settings}>
          <AppUpdateContext.Provider value={update}>
            <Suspense fallback={null}><SettingsView
              onOpenPairing={() => setPairingOpen(true)}
              onOpenLink={openLink}
              onOpenUpdateNotes={() => update.setUpdateNotesOpen(true)}
              onAllDataDeleted={handleAllDataDeleted}
              onHistoryCleared={handleHistoryCleared}
              jumpTarget={settingsJumpTarget}
              onActiveSectionChange={setActiveSettingsSection}
            /></Suspense>
          </AppUpdateContext.Provider>
        </AppSettingsContext.Provider> : null}
      </div>
    </>
  );

  return (
    <div ref={shellRef} className={`app-shell obsidian-shell${bottomNavVisible ? " has-bottom-nav" : ""}${sidebarIsOverlay ? "" : " has-top-bar"}`}>
      {sidebarIsOverlay ? null : (
        <TopBar
          section={section}
          onSelect={nav.showSection}
          onAddAccount={addAccountHere}
          onAddGroup={addGroupHere}
        />
      )}
      <div
        className={`sidebar-backdrop ${sidebarOpen ? "active" : ""}`}
        onClick={nav.closeSidebar}
        role="presentation"
        aria-hidden="true"
      />
      <Sidebar
        sidebarRef={sidebarRef}
        shellRef={shellRef}
        open={sidebarOpen}
        hidden={sidebarHidden}
        modal={sidebarModal}
        section={section}
        selectedGroupId={selectedGroup.id}
        allAccountsGroup={allAccountsGroup}
        groups={sidebarGroups}
        accounts={accounts}
        refreshMinutes={refreshMinutes}
        busy={busy}
        topBar={!sidebarIsOverlay}
        activeSettingsSection={activeSettingsSection}
        onJumpToSettingsSection={jumpToSettingsSection}
        onClose={nav.closeSidebar}
        onSelectGroup={(groupId) =>
          nav.selectGroup(groupId, { closeSidebar: true, keepSection: sidebarIsOverlay && section === "activity" })
        }
        onMoveGroup={moveGroup}
        onEditBucket={(bucket) => {
          nav.closeSidebar();
          openEditBucket(bucket);
        }}
        onRefreshAll={() => void refreshAll()}
      />

      <main ref={mainStageRef} className="main-stage" inert={sidebarModal}>
        {snapshot ? renderContent() : (
          <div className="loading-screen" aria-busy="true" aria-live="polite">
            {loadError ? (
              <div className="loading-error" role="alert">
                <div className="error-panel" role="alert">{loadError.message}</div>
                <button className="button" type="button" autoFocus onClick={() => { clearError("load"); void load(); }}>
                  Retry
                </button>
              </div>
            ) : (
              <div className="skeleton-grid" aria-label="Loading accounts">
                <div className="skeleton-card" aria-hidden="true"><span className="skeleton-line" /><span className="skeleton-line short" /></div>
                <div className="skeleton-card" aria-hidden="true"><span className="skeleton-line" /><span className="skeleton-line short" /></div>
                <div className="skeleton-card" aria-hidden="true"><span className="skeleton-line" /><span className="skeleton-line short" /></div>
                <span className="sr-only">Loading accounts…</span>
              </div>
            )}
          </div>
        )}
      </main>

      {bottomNavVisible ? (
        <BottomNav
          section={section}
          inert={sidebarModal}
          onSelect={nav.showSection}
        />
      ) : null}

      <AppModals
        modal={modal}
        dispatchModal={dispatchModal}
        accounts={accounts}
        busy={busy}
        openLink={openLink}
        onAccountAdded={handleAccountAdded}
        onBucketSaved={handleBucketSaved}
        onBucketDeleted={handleBucketDeleted}
        googleUsageAccount={googleUsageAccount}
        onGoogleUsageClose={() => setGoogleUsageAccount(null)}
        onGoogleUsageConnected={handleGoogleUsageConnected}
        onAlertSaved={handleAlertSaved}
        onRemoveAccount={(account, onStarted) => void remove(account, onStarted)}
        unprotectedSignIns={unprotectedSignIns}
        pairing={{ open: pairingOpen, onClose: closePairing, onCompleted: handlePairingCompleted }}
        update={update}
        onCloseUpdateNotes={() => update.setUpdateNotesOpen(false)}
      />
      <ErrorBanner
        errors={snapshot ? errors : errors.filter((entry) => entry.source !== "load")}
        onDismiss={clearError}
      />
      {inAppAlertsEnabled ? (
        <Suspense fallback={null}><UsageAlertToasts
          alerts={inAppAlerts}
          onDismiss={dismissAlert}
          onDismissAll={dismissAllAlerts}
          onSelectAlert={handleSelectAlert}
          onPauseChange={setAlertsPaused}
        /></Suspense>
      ) : null}
      <p id={GROUP_REORDER_HINT_ID} className="sr-only">Press Alt with the up or down arrow key to move this group.</p>
      <div className="sr-only" role="status" aria-live="polite">{groupAnnouncement}</div>
      <Suspense fallback={null}><TooltipLayer /></Suspense>
    </div>
  );
}
