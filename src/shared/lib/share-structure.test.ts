import { describe, expect, it } from "vitest";
import { shareStructure } from "./share-structure";

describe("shareStructure", () => {
  it("returns the previous value when nothing changed", () => {
    const prev = { accounts: [{ id: "a", windows: [{ id: "5h", percent: 40 }] }], buckets: [] };
    expect(shareStructure(prev, structuredClone(prev))).toBe(prev);
  });

  it("keeps unchanged parts and gives changed ones new objects", () => {
    const prev = { accounts: [{ id: "a", n: 1 }, { id: "b", n: 2, deep: { x: 1 } }], other: { y: 1 } };
    const next = structuredClone(prev);
    next.accounts[1].n = 3;
    const shared = shareStructure(prev, next);
    expect(shared).toEqual(next);
    expect(shared).not.toBe(prev);
    expect(shared.accounts[0]).toBe(prev.accounts[0]);
    expect(shared.accounts[1]).not.toBe(prev.accounts[1]);
    expect(shared.accounts[1].deep).toBe(prev.accounts[1].deep);
    expect(shared.other).toBe(prev.other);
  });

  it("matches items by id when the order changes", () => {
    const prev = [{ id: "a", n: 1 }, { id: "b", n: 2 }];
    const shared = shareStructure(prev, [{ id: "b", n: 2 }, { id: "a", n: 1 }]);
    expect(shared).not.toBe(prev);
    expect(shared[0]).toBe(prev[1]);
    expect(shared[1]).toBe(prev[0]);
  });

  it("notices added, removed and emptied fields", () => {
    const prev: Record<string, unknown> = { a: 1, b: undefined };
    expect(shareStructure(prev, { a: 1 })).not.toBe(prev);
    expect(shareStructure(prev, { a: 1, b: undefined, c: 2 })).not.toBe(prev);
    expect(shareStructure({ list: [1, 2] }, { list: [1] })).toEqual({ list: [1] });
    expect(shareStructure(null, { a: 1 })).toEqual({ a: 1 });
  });
});
