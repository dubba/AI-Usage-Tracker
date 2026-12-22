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
| bundle gzip | JS and CSS bytes after gzip: all of it, and the JS a launch loads before its first screen (also limited by `npm run check:bundle`) | counted |
| `1st card ms` | Navigation to the first account card in the DOM | timing |
| `start JS ms` | Script time during startup | timing |
| `heap MB` | JS heap after startup | timing |
| `idle JS ms/s` | Script time per second while nothing happens (clocks, polls) | timing |
| `timers/s` | Timer callbacks per second while idle: how often the page wakes up | timing |
| `reload JS ms` | Script time for one account's new usage (change event, snapshot reload, that card's render) | timing |

Counted metrics are the same on every machine, so `--check` fails when one grows (DOM nodes by more
than 2%, IPC calls at all, bundle gzip by more than 1%). Timings vary with the machine and its
load: each is the median of `--runs` runs (default 3) and is reported as a change from the baseline,
never failed. Compare timings only between runs on the same machine, with no build running
alongside (`pgrep -fl 'cargo|rustc'`).

## Baseline

`baseline.json` holds the numbers the comparison uses, with the commit, machine and Chrome version
they came from. Save a new one with `--save-baseline` after a change that is meant to move the
numbers, and commit it with that change.

The baseline's `reload JS ms` (0.1) is from before 2026-12-22, when the reload brought back the same
data and rendered nothing. It now brings one changed account, so 1–5 ms is normal until a new
baseline is saved on an idle machine.

## Native startup

The renderer benchmark covers the page only. For the native app, the diagnostics log has the
backend side: `Startup: saved data ready in …` (each startup step, how long after launch, files
written, sign-in store calls) and `Startup: first dashboard request … after launch`. Read them with
Copy Diagnostics or in `logs/app.log` in the app data folder.

To measure without touching your own data, build a copy with a different identifier and give it
synthetic data (macOS):

```bash
npx tauri build --no-bundle --config '{"identifier":"com.dubba.ai.usage.tracker.bench"}'
node scripts/bench/native-data.mjs 8          # 8 made-up accounts, automatic updates off
src-tauri/target/release/ai-usage-tracker &   # wait ~10 s, then quit it
grep -E "Startup:|Refresh:" ~/Library/Application\ Support/com.dubba.ai.usage.tracker.bench/logs/app.log
node scripts/bench/native-data.mjs clean      # remove the benchmark folder
```

`native-data.mjs` writes only into the `.bench` folder. The copy shares the Keychain service names
with the real app, so it is built to leave them alone: it never purges or sweeps saved sign-ins and
never deletes the old bridge token there (`owns_shared_credentials` in
`src-tauri/src/store/installation.rs`). Its synthetic accounts have no saved sign-ins, so a refresh
fails without contacting a provider. The window opens on screen while it runs. The release build
(about 2 minutes warm) replaces `src-tauri/target/release/ai-usage-tracker`, a build output only.

### Native baseline (Apple M4, macOS, release build of `c37a22be`, 2026-12-18)

Four launches each; the first launch of a fresh folder in parentheses.

| | 8 accounts | 64 accounts |
| --- | --- | --- |
| Saved data ready (backend startup work) | 2–5 ms (19 ms) | 2–4 ms (15 ms) |
| …reached this long after launch | 187–223 ms (472 ms) | 200–243 ms |
| First dashboard request after launch | 364–401 ms (892 ms) | 382–421 ms |
| Main process memory after 12 s (WebKit processes not included) | 100–123 MB | 105–123 MB |
| Launch refresh of accounts fetched a minute earlier | all 8 refreshed | all 64 refreshed |
| Files written by that refresh | 8 writes, 94 KB | 64 writes, 5,933 KB |
| Sign-in store calls by that refresh | 16 (2 per account) | 128 (2 per account) |

The backend's own startup work is about 1% of the time to the first dashboard request; the rest is
Tauri, the window and the page. The refresh rewrites the whole account file once per account
(about 93 KB each at 64 accounts), which is the quadratic write cost the roadmap's batching fixes.
