# Renderer benchmark

`npm run bench` measures what the page costs: startup, idle CPU, reload cost, DOM size and IPC
calls. It builds the page into a temporary folder, serves it on `127.0.0.1`, and opens it in
headless Chrome with a fake IPC bridge (`mock-ipc.mjs`) that serves made-up accounts. No Rust, no
real account, no network beyond localhost. It needs Google Chrome or Chromium; set `CHROME_PATH`
if it is not in the usual place. There are no extra npm dependencies: it uses Chrome's DevTools
protocol through Node's built-in `WebSocket`.

```bash
npm run bench                      # default scenarios, compared with baseline.json
npm run bench -- --heavy           # also 200 accounts with Usage history (stress test)
npm run bench -- --check           # exit 1 if a counted metric grew past the baseline
npm run bench -- --save-baseline   # record the current numbers as baseline.json
npm run bench -- --runs 5 --idle 20 --json /tmp/bench.json
```

## Scenarios

| Label | Accounts | Width | CPU |
| --- | --- | --- | --- |
| `desktop-1`, `desktop-8`, `desktop-30`, `desktop-64` | 1, 8, 30, 64 | 1280 px | 1x |
| `phone-8` | 8 | 390 px (phone user agent) | 4x slower |
| `desktop-200-history` (`--heavy`) | 200, with history on the Usage page | 1280 px | 1x |

64 is the account limit, so it is the largest everyday case; 200 is a stress test only.

## Metrics

| Column | Meaning | Kind |
| --- | --- | --- |
| `DOM` | Elements on the page after startup, hidden pages included | counted |
| `IPC` | Backend calls made during startup (`calls` in the JSON lists them per command) | counted |
| bundle gzip | JS and CSS bytes after gzip | counted |
| `1st card ms` | Navigation to the first account card in the DOM | timing |
| `start JS ms` | Script time during startup | timing |
| `heap MB` | JS heap after startup | timing |
| `idle JS ms/s` | Script time per second while nothing happens (clocks, polls) | timing |
| `timers/s` | Timer callbacks per second while idle: how often the page wakes up | timing |
| `reload JS ms` | Script time for one finished-refresh event (snapshot reload and re-render) | timing |

Counted metrics are the same on every machine, so `--check` fails when one grows (DOM nodes by more
than 2%, IPC calls at all, bundle gzip by more than 1%). Timings vary with the machine and its
load: each is the median of `--runs` runs (default 3) and is reported as a change from the baseline,
never failed. Compare timings only between runs on the same machine, with no build running
alongside (`pgrep -fl 'cargo|rustc'`).

## Baseline

`baseline.json` holds the numbers the comparison uses, with the commit, machine and Chrome version
they came from. Save a new one with `--save-baseline` after a change that is meant to move the
numbers, and commit it with that change.

## Native startup

The renderer benchmark covers the page only. For the native app, the diagnostics log has the
backend side: `Startup: saved data ready in …` (each startup step, how long after launch, files
written, sign-in store calls) and `Startup: first dashboard request … after launch`. Read them with
Copy Diagnostics or in `logs/app.log` in the app data folder.

To measure without touching your own data, run a build with a different identifier, for example
`npx tauri build --debug --config '{"identifier":"com.dubba.ai.usage.tracker.bench"}'`, and copy
synthetic data into its data folder (`~/Library/Application Support/com.dubba.ai.usage.tracker.bench`
on a Mac). A copy with another identifier never purges or sweeps the real app's saved sign-ins
(`owns_shared_credentials` in `src-tauri/src/store/installation.rs`).
