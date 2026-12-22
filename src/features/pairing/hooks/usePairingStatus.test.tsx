// @vitest-environment happy-dom
import { act, StrictMode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { PairingStatus } from "../../../types";

const api = vi.hoisted(() => ({ status: vi.fn() }));
vi.mock("../../../shared/lib/api", () => ({ pairingApi: api }));

const events = vi.hoisted(() => ({
  handlers: new Set<(event: { payload: unknown }) => void>(),
  unavailable: false,
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: async (_name: string, handler: (event: { payload: unknown }) => void) => {
    if (events.unavailable) throw new Error("no events");
    events.handlers.add(handler);
    return () => events.handlers.delete(handler);
  },
}));

import { mount, settle, type Mounted } from "../../../test-utils/react";
import { usePairingStatus } from "./usePairingStatus";

const connecting: PairingStatus = { status: "clientConnecting", data: { sessionId: "s1" } };
const waiting: PairingStatus = {
  status: "hostWaiting",
  data: { sessionId: "s1", joinCode: "KTQMPRXDHWAB", expiresAt: Math.floor(Date.now() / 1000) + 600 },
};

let latest: ReturnType<typeof usePairingStatus>;
let mounted: Mounted | null = null;

function capture(value: ReturnType<typeof usePairingStatus>) {
  latest = value;
}

function Harness({ open }: { open: boolean }) {
  capture(usePairingStatus(open));
  return null;
}

async function emit(status: PairingStatus) {
  await act(async () => {
    for (const handler of events.handlers) handler({ payload: status });
  });
}

async function advance(ms: number) {
  await act(async () => {
    await vi.advanceTimersByTimeAsync(ms);
  });
}

beforeEach(() => {
  vi.useFakeTimers();
  events.handlers.clear();
  events.unavailable = false;
  api.status.mockReset().mockResolvedValue({ status: "idle" });
});

afterEach(() => {
  mounted?.unmount();
  mounted = null;
  vi.useRealTimers();
});

describe("usePairingStatus", () => {
  it("asks once on opening, then shows what the backend sends", async () => {
    api.status.mockResolvedValue(connecting);
    mounted = mount(<Harness open />);
    await settle();
    expect(api.status).toHaveBeenCalledTimes(1);
    expect(latest.status).toEqual(connecting);
    await emit({ status: "transferring", data: { sessionId: "s1" } });
    expect(latest.status.status).toBe("transferring");
    // A minute without events: four checks, where the 800 ms poll made 75.
    await advance(60_000);
    expect(api.status).toHaveBeenCalledTimes(5);
  });

  it("checks every 3 seconds when the events cannot be listened to", async () => {
    events.unavailable = true;
    mounted = mount(<Harness open />);
    await settle();
    expect(api.status).not.toHaveBeenCalled();
    api.status.mockResolvedValue(connecting);
    await advance(3_000);
    expect(latest.status).toEqual(connecting);
  });

  it("does nothing while closed", async () => {
    mounted = mount(<Harness open={false} />);
    await advance(60_000);
    expect(api.status).not.toHaveBeenCalled();
    expect(events.handlers.size).toBe(0);
  });

  it("leaves no listener behind when closed before listening has started", async () => {
    mounted = mount(
      <StrictMode>
        <Harness open />
      </StrictMode>,
    );
    // StrictMode mounted it twice; only the second listener stays.
    await settle();
    expect(events.handlers.size).toBe(1);
    mounted.unmount();

    mounted = mount(<Harness open />);
    mounted.unmount();
    mounted = null;
    await settle();
    expect(events.handlers.size).toBe(0);
  });

  it("does not show an answer asked for before a newer status", async () => {
    let answer!: (status: PairingStatus) => void;
    api.status.mockReturnValueOnce(new Promise<PairingStatus>((resolve) => (answer = resolve)));
    mounted = mount(<Harness open />);
    await settle();
    await emit(connecting);
    await act(async () => answer({ status: "idle" }));
    expect(latest.status).toEqual(connecting);
  });

  it("keeps a finished transfer on screen", async () => {
    const completed = {
      status: "completed",
      data: { summary: { added: 1, updated: 0, skipped: 0, warnings: [] } },
    } as unknown as PairingStatus;
    mounted = mount(<Harness open />);
    await settle();
    await emit(completed);
    latest.hasCompletedRef.current = true;
    await emit({ status: "idle" });
    expect(latest.status).toEqual(completed);
  });

  it("does not restart the countdown when the same code is reported again", async () => {
    mounted = mount(<Harness open />);
    await settle();
    await emit(waiting);
    const before = latest.remainingSecs!;
    await advance(600);
    await emit(structuredClone(waiting));
    await advance(400);
    expect(latest.remainingSecs).toBe(before - 1);
  });
});
