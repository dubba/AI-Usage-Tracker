#!/usr/bin/env node
// Renderer benchmark: builds the page, serves it locally, loads it in headless Chrome with a fake
// IPC bridge (mock-ipc.mjs) and synthetic accounts, and measures startup, idle and reload costs.
// See scripts/bench/README.md.
//
//   npm run bench                       # default scenarios, compared with baseline.json
//   npm run bench -- --heavy            # also 200 accounts with Usage history
//   npm run bench -- --check            # fail if a counted metric grew past the baseline
//   npm run bench -- --save-baseline    # record the current numbers as the new baseline
//
// Uses Chrome's DevTools protocol over Node's built-in WebSocket: no extra dependencies.
import { spawn, execFileSync } from "node:child_process";
import { createServer } from "node:http";
import { existsSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { cpus, tmpdir } from "node:os";
import { dirname, extname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { gzipSync } from "node:zlib";
import { startupGzipBytes } from "../check-bundle.mjs";
import { mockIpcSource } from "./mock-ipc.mjs";
import { compareToBaseline, median } from "./compare.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const repo = resolve(here, "../..");
const baselinePath = join(here, "baseline.json");

const args = process.argv.slice(2);
const flag = (name) => args.includes(name);
const option = (name, fallback) => {
  const index = args.indexOf(name);
  return index >= 0 && args[index + 1] ? args[index + 1] : fallback;
};
const runs = Number(option("--runs", "3"));
const idleSeconds = Number(option("--idle", "10"));

const SCENARIOS = [
  { label: "desktop-1", n: 1, width: 1280, cpu: 1 },
  { label: "desktop-8", n: 8, width: 1280, cpu: 1 },
  { label: "desktop-30", n: 30, width: 1280, cpu: 1 },
  { label: "desktop-64", n: 64, width: 1280, cpu: 1 },
  { label: "phone-8", n: 8, width: 390, cpu: 4 },
];
if (flag("--heavy")) SCENARIOS.push({ label: "desktop-200-history", n: 200, width: 1280, cpu: 1, activity: true });

const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

function findChrome() {
  const candidates = [
    process.env.CHROME_PATH,
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    "/Applications/Chromium.app/Contents/MacOS/Chromium",
    "/usr/bin/google-chrome",
    "/usr/bin/chromium",
    "/usr/bin/chromium-browser",
    "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe",
  ].filter(Boolean);
  const found = candidates.find((path) => existsSync(path));
  if (!found) throw new Error("Chrome not found. Set CHROME_PATH to a Chrome or Chromium executable.");
  return found;
}

/** Builds the page into a temporary folder, so the repo's dist/ is left alone. */
function buildPage(outDir) {
  execFileSync("npx", ["vite", "build", "--outDir", outDir, "--emptyOutDir", "--logLevel", "error"], {
    cwd: repo,
    stdio: "inherit",
  });
}

function bundleSizes(outDir) {
  const assets = join(outDir, "assets");
  const totals = { startupJsGzipBytes: startupGzipBytes(outDir), jsBytes: 0, jsGzipBytes: 0, cssBytes: 0, cssGzipBytes: 0 };
  for (const name of readdirSync(assets)) {
    const kind = extname(name) === ".js" ? "js" : extname(name) === ".css" ? "css" : null;
    if (!kind) continue;
    const bytes = readFileSync(join(assets, name));
    totals[`${kind}Bytes`] += bytes.length;
    totals[`${kind}GzipBytes`] += gzipSync(bytes, { level: 9 }).length;
  }
  return totals;
}

const MIME = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".png": "image/png", ".svg": "image/svg+xml" };

function serve(root) {
  const server = createServer((request, response) => {
    const path = decodeURIComponent(new URL(request.url, "http://localhost").pathname);
    let file = join(root, path === "/" ? "index.html" : path);
    if (!file.startsWith(root) || !existsSync(file)) file = join(root, "index.html");
    response.writeHead(200, { "content-type": MIME[extname(file)] ?? "application/octet-stream" });
    response.end(readFileSync(file));
  });
  return new Promise((done) => server.listen(0, "127.0.0.1", () => done(server)));
}

async function launchChrome(profileDir) {
  const chrome = spawn(
    findChrome(),
    [
      "--headless=new",
      "--remote-debugging-port=0",
      `--user-data-dir=${profileDir}`,
      "--no-first-run",
      "--no-default-browser-check",
      "--disable-extensions",
      "--disable-background-networking",
      "about:blank",
    ],
    { stdio: "ignore" },
  );
  const portFile = join(profileDir, "DevToolsActivePort");
  for (let i = 0; i < 100 && !existsSync(portFile); i++) await sleep(100);
  if (!existsSync(portFile)) throw new Error("Chrome did not open its debugging port.");
  const port = Number(readFileSync(portFile, "utf8").split("\n")[0]);
  return { chrome, port };
}

/** One DevTools session on a new tab. */
async function openTab(port) {
  const target = await (await fetch(`http://127.0.0.1:${port}/json/new?about:blank`, { method: "PUT" })).json();
  const socket = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((done, fail) => {
    socket.onopen = done;
    socket.onerror = fail;
  });
  let id = 0;
  const pending = new Map();
  socket.onmessage = (message) => {
    const data = JSON.parse(message.data);
    if (data.id && pending.has(data.id)) {
      pending.get(data.id)(data);
      pending.delete(data.id);
    }
  };
  const send = (method, params = {}) =>
    new Promise((done, fail) => {
      const callId = ++id;
      pending.set(callId, (data) => (data.error ? fail(new Error(`${method}: ${data.error.message}`)) : done(data.result)));
      socket.send(JSON.stringify({ id: callId, method, params }));
    });
  const evaluate = async (expression) =>
    (await send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true })).result.value;
  const metrics = async () =>
    Object.fromEntries((await send("Performance.getMetrics")).metrics.map((m) => [m.name, m.value]));
  const close = async () => {
    socket.close();
    await fetch(`http://127.0.0.1:${port}/json/close/${target.id}`);
  };
  return { send, evaluate, metrics, close };
}

const msBetween = (a, b, key) => +((b[key] - a[key]) * 1000).toFixed(1);

async function measure(port, origin, scenario) {
  const tab = await openTab(port);
  const { send, evaluate, metrics } = tab;
  const phone = scenario.width < 861;
  await send("Page.enable");
  await send("Runtime.enable");
  await send("Performance.enable");
  // DevTools rejects a whole-number rate as an integer; the tiny offset keeps it a float.
  await send("Emulation.setCPUThrottlingRate", { rate: scenario.cpu + 1e-6 });
  await send("Emulation.setDeviceMetricsOverride", {
    width: scenario.width,
    height: phone ? 860 : 900,
    deviceScaleFactor: phone ? 3 : 2,
    mobile: phone,
  });
  if (phone) {
    await send("Emulation.setUserAgentOverride", {
      userAgent: "Mozilla/5.0 (Linux; Android 15; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0 Mobile Safari/537.36",
    });
  }
  await send("Page.addScriptToEvaluateOnNewDocument", { source: mockIpcSource() });

  const before = await metrics();
  const url = `${origin}/?n=${scenario.n}${scenario.activity ? "&activity=1" : ""}`;
  await send("Page.navigate", { url });
  for (let i = 0; i < 200 && !(await evaluate("!!window.__firstCard")); i++) await sleep(50);
  await sleep(1500);
  const page = await evaluate(`(() => ({
    firstCardMs: window.__firstCard ?? null,
    domNodes: document.getElementsByTagName("*").length,
    cards: document.querySelectorAll("[data-account-id]").length,
    calls: window.__BENCH.calls,
  }))()`);
  const started = await metrics();

  const idleStart = await metrics();
  const timersBefore = await evaluate("window.__BENCH.timerCallbacks");
  await sleep(idleSeconds * 1000);
  const idleEnd = await metrics();
  const timersAfter = await evaluate("window.__BENCH.timerCallbacks");

  // One account's new usage makes the page reload the snapshot and render that card.
  const reloadStart = await metrics();
  for (let k = 0; k < 5; k++) {
    await evaluate("window.__BENCH.changeOneAccount()");
    await sleep(400);
  }
  const reloadEnd = await metrics();
  await tab.close();

  const ipcCalls = Object.values(page.calls).reduce((sum, value) => sum + value, 0);
  return {
    firstCardMs: page.firstCardMs === null ? null : +page.firstCardMs.toFixed(1),
    cards: page.cards,
    domNodes: page.domNodes,
    ipcCalls,
    calls: page.calls,
    startupScriptMs: msBetween(before, started, "ScriptDuration"),
    startupLayoutMs: msBetween(before, started, "LayoutDuration"),
    heapMB: +(started.JSHeapUsedSize / 1048576).toFixed(1),
    idleScriptMsPerSec: +(msBetween(idleStart, idleEnd, "ScriptDuration") / idleSeconds).toFixed(2),
    idleTimerCallbacksPerSec: +((timersAfter - timersBefore) / idleSeconds).toFixed(2),
    reloadScriptMs: +(msBetween(reloadStart, reloadEnd, "ScriptDuration") / 5).toFixed(1),
  };
}

/** Median of each timing over the runs; counts come from the first run (they do not vary). */
function combine(results) {
  const timings = ["firstCardMs", "startupScriptMs", "startupLayoutMs", "heapMB", "idleScriptMsPerSec", "idleTimerCallbacksPerSec", "reloadScriptMs"];
  const combined = { ...results[0] };
  for (const key of timings) combined[key] = median(results.map((r) => r[key]).filter((v) => v !== null));
  return combined;
}

function printTable(results) {
  const columns = [
    ["scenario", (r) => r.label],
    ["cards", (r) => r.cards],
    ["DOM", (r) => r.domNodes],
    ["IPC", (r) => r.ipcCalls],
    ["1st card ms", (r) => r.firstCardMs],
    ["start JS ms", (r) => r.startupScriptMs],
    ["heap MB", (r) => r.heapMB],
    ["idle JS ms/s", (r) => r.idleScriptMsPerSec],
    ["timers/s", (r) => r.idleTimerCallbacksPerSec],
    ["reload JS ms", (r) => r.reloadScriptMs],
  ];
  const rows = [columns.map(([name]) => name), ...results.map((r) => columns.map(([, get]) => String(get(r) ?? "-")))];
  const widths = columns.map((_, i) => Math.max(...rows.map((row) => row[i].length)));
  for (const row of rows) console.log(row.map((cell, i) => cell.padStart(widths[i])).join("  "));
}

async function main() {
  const work = mkdtempSync(join(tmpdir(), "ai-usage-tracker-bench-"));
  const outDir = join(work, "dist");
  let chrome;
  let server;
  try {
    buildPage(outDir);
    const bundle = bundleSizes(outDir);
    server = await serve(outDir);
    const origin = `http://127.0.0.1:${server.address().port}`;
    const launched = await launchChrome(join(work, "profile"));
    chrome = launched.chrome;
    const version = await (await fetch(`http://127.0.0.1:${launched.port}/json/version`)).json();

    const scenarios = [];
    for (const scenario of SCENARIOS) {
      const attempts = [];
      for (let run = 0; run < runs; run++) attempts.push(await measure(launched.port, origin, scenario));
      scenarios.push({ ...scenario, ...combine(attempts) });
      process.stdout.write(".");
    }
    console.log("\n");

    const result = {
      recordedAt: new Date().toISOString(),
      commit: execFileSync("git", ["rev-parse", "--short", "HEAD"], { cwd: repo }).toString().trim(),
      machine: { cpu: cpus()[0]?.model ?? "unknown", cores: cpus().length, browser: version.Browser },
      settings: { runs, idleSeconds },
      bundle,
      scenarios,
    };

    console.log(
      `Bundle: JS ${(bundle.jsBytes / 1024).toFixed(0)} KB (${(bundle.jsGzipBytes / 1024).toFixed(1)} KB gzip, ${(bundle.startupJsGzipBytes / 1024).toFixed(1)} KB of it at startup), ` +
        `CSS ${(bundle.cssBytes / 1024).toFixed(0)} KB (${(bundle.cssGzipBytes / 1024).toFixed(1)} KB gzip)`,
    );
    printTable(scenarios);

    const jsonPath = option("--json", null);
    if (jsonPath) writeFileSync(resolve(jsonPath), `${JSON.stringify(result, null, 2)}\n`);

    let failed = false;
    if (existsSync(baselinePath)) {
      const baseline = JSON.parse(readFileSync(baselinePath, "utf8"));
      const report = compareToBaseline(baseline, result);
      console.log(`\nCompared with baseline.json (${baseline.commit}, ${baseline.recordedAt.slice(0, 10)}):`);
      for (const line of report.lines) console.log(`  ${line}`);
      if (report.regressions.length) {
        console.log("\nCounted metrics above the baseline:");
        for (const line of report.regressions) console.log(`  ${line}`);
        failed = flag("--check");
      }
    }
    if (flag("--save-baseline")) {
      writeFileSync(baselinePath, `${JSON.stringify(result, null, 2)}\n`);
      console.log(`\nSaved ${baselinePath}`);
    }
    process.exitCode = failed ? 1 : 0;
  } finally {
    chrome?.kill();
    server?.close();
    // Chrome may still hold its profile for a moment after the kill.
    await sleep(300);
    rmSync(work, { recursive: true, force: true });
  }
}

await main();
