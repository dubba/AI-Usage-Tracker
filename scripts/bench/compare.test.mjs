import { test } from "node:test";
import assert from "node:assert/strict";
import { compareToBaseline, median } from "./compare.mjs";
import { mockIpcSource } from "./mock-ipc.mjs";

const scenario = (overrides = {}) => ({
  label: "desktop-8",
  domNodes: 1000,
  ipcCalls: 10,
  calls: { get_dashboard_snapshot: 1, check_for_app_update: 2 },
  firstCardMs: 40,
  idleScriptMsPerSec: 5,
  ...overrides,
});
const result = (scenarios, bundle = { jsGzipBytes: 1000, cssGzipBytes: 500 }) => ({ bundle, scenarios });

test("median picks the middle value and averages an even count", () => {
  assert.equal(median([3, 1, 2]), 2);
  assert.equal(median([4, 1, 2, 3]), 2.5);
  assert.equal(median([]), null);
});

test("an unchanged result has no regressions", () => {
  const { regressions, lines } = compareToBaseline(result([scenario()]), result([scenario()]));
  assert.deepEqual(regressions, []);
  assert.ok(lines.some((line) => line.startsWith("desktop-8: DOM 1000->1000, IPC 10->10")));
});

test("slower timings are reported but never fail the check", () => {
  const { regressions, lines } = compareToBaseline(
    result([scenario()]),
    result([scenario({ firstCardMs: 80, idleScriptMsPerSec: 50 })]),
  );
  assert.deepEqual(regressions, []);
  assert.ok(lines.some((line) => line.includes("first card +100%") && line.includes("idle JS/s +900%")));
});

test("an extra IPC call is a regression that names the command", () => {
  const { regressions } = compareToBaseline(
    result([scenario()]),
    result([scenario({ ipcCalls: 11, calls: { get_dashboard_snapshot: 2, check_for_app_update: 2 } })]),
  );
  assert.deepEqual(regressions, ["desktop-8: IPC calls 10 -> 11 (get_dashboard_snapshot 1->2)"]);
});

test("DOM growth within tolerance passes, beyond it fails", () => {
  assert.deepEqual(compareToBaseline(result([scenario()]), result([scenario({ domNodes: 1020 })])).regressions, []);
  assert.equal(compareToBaseline(result([scenario()]), result([scenario({ domNodes: 1021 })])).regressions.length, 1);
});

test("fewer nodes and calls are improvements, not regressions", () => {
  const { regressions } = compareToBaseline(
    result([scenario()]),
    result([scenario({ domNodes: 300, ipcCalls: 7, calls: { get_dashboard_snapshot: 1, check_for_app_update: 1 } })]),
  );
  assert.deepEqual(regressions, []);
});

test("bundle growth past one percent is a regression", () => {
  const before = result([scenario()]);
  assert.deepEqual(compareToBaseline(before, result([scenario()], { jsGzipBytes: 1010, cssGzipBytes: 500 })).regressions, []);
  assert.deepEqual(compareToBaseline(before, result([scenario()], { jsGzipBytes: 1011, cssGzipBytes: 500 })).regressions, [
    "bundle JS gzip 1000 -> 1011 B",
  ]);
});

test("a scenario missing from the baseline is reported, not failed", () => {
  const { regressions, lines } = compareToBaseline(result([]), result([scenario({ label: "desktop-200-history" })]));
  assert.deepEqual(regressions, []);
  assert.deepEqual(lines.slice(-1), ["desktop-200-history: no baseline"]);
});

test("the injected mock is a self-running script with no real data", () => {
  const source = mockIpcSource();
  assert.match(source, /^\(function installMock\(\) \{/);
  assert.match(source, /\}\)\(\);$/);
  assert.doesNotMatch(source, /Bearer|refresh_token|access_token/i);
  // Parses as a script.
  assert.doesNotThrow(() => new Function(source));
});
