// Compares a benchmark result with the saved baseline.
//
// Counted metrics (DOM nodes, IPC calls, bundle bytes) are the same on every machine, so they can
// fail a check. Timings depend on the machine and its load, so they are only reported.

/** The middle value; the mean of the two middle ones for an even count. */
export function median(values) {
  if (values.length === 0) return null;
  const sorted = [...values].sort((a, b) => a - b);
  const middle = Math.floor(sorted.length / 2);
  const value = sorted.length % 2 ? sorted[middle] : (sorted[middle - 1] + sorted[middle]) / 2;
  return +value.toFixed(2);
}

/** Allowed growth before a counted metric counts as a regression. */
export const TOLERANCE = {
  domNodes: 0.02,
  ipcCalls: 0,
  bundleGzipBytes: 0.01,
};

const TIMINGS = [
  ["firstCardMs", "first card"],
  ["startupScriptMs", "startup JS"],
  ["idleScriptMsPerSec", "idle JS/s"],
  ["idleTimerCallbacksPerSec", "timers/s"],
  ["reloadScriptMs", "reload JS"],
  ["heapMB", "heap"],
];

function percent(before, after) {
  if (!before) return after ? "new" : "0%";
  const change = ((after - before) / before) * 100;
  return `${change > 0 ? "+" : ""}${change.toFixed(0)}%`;
}

/**
 * `lines`: one summary line per scenario (timings and counts, with changes).
 * `regressions`: counted metrics that grew past their tolerance.
 */
export function compareToBaseline(baseline, current) {
  const lines = [];
  const regressions = [];

  for (const [key, name] of [
    ["startupJsGzipBytes", "startup JS"],
    ["jsGzipBytes", "JS"],
    ["cssGzipBytes", "CSS"],
  ]) {
    const before = baseline.bundle?.[key];
    const after = current.bundle?.[key];
    if (before === undefined || after === undefined) continue;
    lines.push(`bundle ${name} gzip ${before} -> ${after} B (${percent(before, after)})`);
    if (after > before * (1 + TOLERANCE.bundleGzipBytes)) {
      regressions.push(`bundle ${name} gzip ${before} -> ${after} B`);
    }
  }

  for (const scenario of current.scenarios) {
    const old = baseline.scenarios?.find((entry) => entry.label === scenario.label);
    if (!old) {
      lines.push(`${scenario.label}: no baseline`);
      continue;
    }
    const parts = [`DOM ${old.domNodes}->${scenario.domNodes}`, `IPC ${old.ipcCalls}->${scenario.ipcCalls}`];
    for (const [key, name] of TIMINGS) {
      if (old[key] == null || scenario[key] == null) continue;
      parts.push(`${name} ${percent(old[key], scenario[key])}`);
    }
    lines.push(`${scenario.label}: ${parts.join(", ")}`);

    if (scenario.domNodes > old.domNodes * (1 + TOLERANCE.domNodes)) {
      regressions.push(`${scenario.label}: DOM nodes ${old.domNodes} -> ${scenario.domNodes}`);
    }
    if (scenario.ipcCalls > old.ipcCalls * (1 + TOLERANCE.ipcCalls)) {
      const grown = Object.entries(scenario.calls ?? {})
        .filter(([command, count]) => count > (old.calls?.[command] ?? 0))
        .map(([command, count]) => `${command} ${old.calls?.[command] ?? 0}->${count}`);
      regressions.push(`${scenario.label}: IPC calls ${old.ipcCalls} -> ${scenario.ipcCalls} (${grown.join(", ")})`);
    }
  }
  return { lines, regressions };
}
