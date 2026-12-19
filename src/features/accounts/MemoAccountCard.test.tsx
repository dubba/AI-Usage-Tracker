// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from "vitest";
import { busyKey, REFRESH_ALL_KEY } from "../../shared/lib/busy";
import { makeAccount } from "../../test-utils/accounts";
import { mount, type Mounted } from "../../test-utils/react";
import type { Account } from "../../types";
import { ALL_ACCOUNTS_GROUP_ID, type SidebarGroup } from "../sidebar/sidebar-groups";
import { AccountsView } from "./AccountsView";
import { cardBusyKeys } from "./MemoAccountCard";

const renders = vi.hoisted(() => ({ byId: new Map<string, number>(), last: new Map<string, { onRefresh: () => void }>() }));

vi.mock("./AccountDashboardCard", () => ({
  REORDER_HINT_ID: "account-reorder-hint",
  AccountDashboardCard: (props: { account: Account; onRefresh: () => void }) => {
    renders.byId.set(props.account.id, (renders.byId.get(props.account.id) ?? 0) + 1);
    renders.last.set(props.account.id, props);
    return <div data-account-id={props.account.id} />;
  },
}));

const allGroup: SidebarGroup = { id: ALL_ACCOUNTS_GROUP_ID, type: "all", title: "All Accounts", provider: null, accounts: [] };
const first = makeAccount({ id: "a", label: "First" });
const second = makeAccount({ id: "b", label: "Second" });

let mounted: Mounted | null = null;
afterEach(() => {
  mounted?.unmount();
  mounted = null;
  renders.byId.clear();
  renders.last.clear();
});

function view(accounts: Account[], busy: ReadonlySet<string>, onRefresh: (account: Account) => void) {
  return (
    <AccountsView
      allAccounts={accounts}
      accounts={accounts}
      selectedGroup={allGroup}
      refreshMinutes={15}
      onAdd={() => undefined}
      // New functions on every render, as App passes them.
      onRefresh={(account) => onRefresh(account)}
      onReconnect={() => undefined}
      onConnectGoogleUsage={() => undefined}
      onRename={async () => undefined}
      onRemove={() => undefined}
      onNotifications={() => undefined}
      busy={busy}
    />
  );
}

describe("memoized account cards", () => {
  it("re-render only the card whose account or busy state changed", () => {
    const onRefresh = vi.fn();
    mounted = mount(view([first, second], new Set(), onRefresh));
    expect(renders.byId.get("a")).toBe(1);
    expect(renders.byId.get("b")).toBe(1);

    // A poll with nothing new (same objects, new callbacks and a new empty busy set): no card renders.
    mounted.rerender(view([first, second], new Set(), onRefresh));
    expect(renders.byId.get("a")).toBe(1);
    expect(renders.byId.get("b")).toBe(1);

    // One account refreshing, then its new data: only that card renders.
    mounted.rerender(view([first, second], new Set([busyKey("refresh", "b")]), onRefresh));
    const updated = { ...second, label: "Second (new)" };
    mounted.rerender(view([first, updated], new Set(), onRefresh));
    expect(renders.byId.get("a")).toBe(1);
    expect(renders.byId.get("b")).toBe(3);

    // The card's callback still reaches the newest handler with its account.
    const newest = vi.fn();
    mounted.rerender(view([first, updated], new Set(), newest));
    renders.last.get("b")!.onRefresh();
    expect(newest).toHaveBeenCalledWith(updated);
    expect(onRefresh).not.toHaveBeenCalled();
  });
});

describe("cardBusyKeys", () => {
  it("keeps only the keys a card reads", () => {
    const busy = new Set([busyKey("refresh", "a"), busyKey("rename", "b"), busyKey("refresh", "xa"), REFRESH_ALL_KEY]);
    expect(cardBusyKeys(busy, "a")).toBe(`${busyKey("refresh", "a")}\n${REFRESH_ALL_KEY}`);
    expect(cardBusyKeys(new Set(), "a")).toBe("");
  });
});
