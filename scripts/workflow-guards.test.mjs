// Guards on the GitHub Actions workflows: things that are easy to reintroduce
// by accident and that CI would otherwise accept silently. Text-level checks,
// so no YAML dependency is needed.
import { test } from "node:test";
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { readFileSync, readdirSync } from "node:fs";
import { resolve, dirname } from "node:path";
import { fileURLToPath } from "node:url";

const workflowsDir = resolve(dirname(fileURLToPath(import.meta.url)), "../.github/workflows");
const workflows = readdirSync(workflowsDir)
  .filter((name) => name.endsWith(".yml") || name.endsWith(".yaml"))
  .map((name) => ({ name, text: readFileSync(resolve(workflowsDir, name), "utf-8") }));
// Local composite actions (`.github/actions/<name>/action.yml`): their steps run inside the jobs
// that use them, so the checks on run scripts, installs and caches cover them too.
const actionsDir = resolve(workflowsDir, "../actions");
const actions = readdirSync(actionsDir).map((name) => ({
  name: `actions/${name}`,
  text: readFileSync(resolve(actionsDir, name, "action.yml"), "utf-8"),
}));
const prepareDesktop = actions.find((a) => a.name === "actions/prepare-desktop-release").text;

/** The text of job `name` in a workflow, up to the next job. */
function jobText(workflow, name) {
  const job = new RegExp(`^  ${name}:\n([\\s\\S]*?)(?=^  \\S+:\n|(?![\\s\\S]))`, "m").exec(workflow);
  assert.ok(job, `${name} job found`);
  return job[1];
}

/**
 * Lines of `run:` scripts (inline or block) that contain a `${{ }}` expression.
 * GitHub substitutes those into the script text before the shell sees it, so a
 * value containing a quote, backtick, or newline becomes shell syntax. Values
 * belong in `env:` and are read as "$VAR" instead.
 */
export function interpolationsInRunScripts(text) {
  const hits = [];
  const lines = text.split("\n");
  let keyColumn = -1; // column of the `run:` key while inside its block scalar
  lines.forEach((line, index) => {
    if (keyColumn >= 0) {
      const indent = line.length - line.trimStart().length;
      if (line.trim() === "" || indent > keyColumn) {
        if (line.includes("${{")) hits.push({ line: index + 1, text: line.trim() });
        return;
      }
      keyColumn = -1;
    }
    const match = line.match(/^(\s*(?:-\s+)?)run:\s*(.*)$/);
    if (!match) return;
    const rest = match[2];
    if (/^[|>][+-]?\s*(#.*)?$/.test(rest)) {
      keyColumn = match[1].length;
    } else if (rest.includes("${{")) {
      hits.push({ line: index + 1, text: line.trim() });
    }
  });
  return hits;
}

test("the scanner finds expressions in inline and block run scripts only", () => {
  const fixture = [
    "jobs:",
    "  build:",
    "    steps:",
    "      - name: Inline",
    '        run: echo "${{ inputs.version }}"',
    "      - name: Block",
    "        if: ${{ inputs.flag }}",
    "        env:",
    "          VERSION: ${{ inputs.version }}",
    "        run: |",
    '          echo "$VERSION"',
    '          node apply.mjs --version "${{ inputs.version }}"',
    "      - run: echo safe",
  ].join("\n");
  assert.deepEqual(
    interpolationsInRunScripts(fixture).map((hit) => hit.line),
    [5, 12],
  );
});

test("no workflow pastes a ${{ }} expression into a run script", () => {
  for (const { name, text } of [...workflows, ...actions]) {
    assert.deepEqual(interpolationsInRunScripts(text), [], `${name}: use env: and "$VAR" instead`);
  }
});

test("installs use the committed lockfiles", () => {
  for (const { name, text } of [...workflows, ...actions]) {
    assert.doesNotMatch(text, /\bnpm install\b/, `${name}: use npm ci so package-lock.json is the source of truth`);
    for (const line of text.split("\n")) {
      if (/\bcargo (test|check|clippy|build)\b/.test(line)) {
        assert.match(line, /--locked/, `${name}: ${line.trim()}`);
      }
    }
  }
});

test("release builds pass --locked through to cargo", () => {
  const android = workflows.find((w) => w.name === "build-android.yml").text;
  assert.match(android, /npx tauri android build [^\n]*-- --locked/);
  const installers = workflows.find((w) => w.name === "build-installers.yml").text;
  const args = installers.split("\n").filter((line) => /^\s*args:/.test(line));
  assert.equal(args.length, 2, "one tauri-action per desktop platform");
  for (const line of args) assert.match(line, /-- --locked/, line.trim());
});

/** The block-scalar `run:` script of every step with this name, dedented. */
export function runScriptsOfStep(text, stepName) {
  const lines = text.split("\n");
  const scripts = [];
  for (let i = 0; i < lines.length; i++) {
    if (lines[i].trim() !== `- name: ${stepName}`) continue;
    const stepIndent = lines[i].indexOf("-");
    for (let j = i + 1; j < lines.length; j++) {
      const indent = lines[j].length - lines[j].trimStart().length;
      if (lines[j].trim() !== "" && indent <= stepIndent) break;
      const match = lines[j].match(/^(\s*)run:\s*\|\s*$/);
      if (!match) continue;
      const body = [];
      for (let k = j + 1; k < lines.length; k++) {
        const bodyIndent = lines[k].length - lines[k].trimStart().length;
        if (lines[k].trim() !== "" && bodyIndent <= match[1].length) break;
        body.push(lines[k]);
      }
      const width = Math.min(
        ...body.filter((line) => line.trim()).map((line) => line.length - line.trimStart().length),
      );
      scripts.push(body.map((line) => line.slice(width)).join("\n"));
      break;
    }
  }
  return scripts;
}

test("a release without a valid updater signing key fails instead of publishing", async () => {
  const { spawnSync } = await import("node:child_process");
  const { mkdtempSync, writeFileSync: write, readFileSync: read } = await import("node:fs");
  const { tmpdir } = await import("node:os");
  const installers = workflows.find((w) => w.name === "build-installers.yml").text;
  // Both desktop jobs check the key through the shared action, before they build.
  for (const job of ["publish-windows", "publish-macos"]) {
    const text = jobText(installers, job);
    assert.match(text, /uses: \.\/\.github\/actions\/prepare-desktop-release\n/, `${job} runs the shared key check`);
    assert.match(text, /signing-key: \$\{\{ secrets\.TAURI_SIGNING_PRIVATE_KEY \}\}/, `${job} passes the key`);
    assert.ok(text.indexOf("prepare-desktop-release") < text.indexOf("tauri-action"), `${job} checks the key before building`);
  }
  assert.equal(runScriptsOfStep(installers, "Normalize and verify updater signing key").length, 0, "no inline copy left");
  const scripts = runScriptsOfStep(prepareDesktop, "Normalize and verify updater signing key");
  assert.equal(scripts.length, 1, "one key check, in the shared action");

  const dir = mkdtempSync(resolve(tmpdir(), "signing-key-"));
  const run = (script, key) => {
    const envFile = resolve(dir, "github_env");
    write(envFile, "");
    const result = spawnSync("python3", ["-c", script], {
      env: { ...process.env, RAW_TAURI_SIGNING_PRIVATE_KEY: key, GITHUB_ENV: envFile },
      encoding: "utf-8",
    });
    return { status: result.status, env: read(envFile, "utf-8"), out: result.stdout };
  };
  // A key-shaped value: base64 of a minisign secret-key header. Not a real key.
  const keyShaped = Buffer.from("untrusted comment: rsign encrypted secret key\nRWRTY0Iy\n").toString("base64");

  for (const script of scripts) {
    for (const bad of ["", "   ", "not base64 !!!", Buffer.from("just some text").toString("base64")]) {
      const result = run(script, bad);
      assert.equal(result.status, 1, `key ${JSON.stringify(bad)} should fail the job`);
      assert.equal(result.env, "", "nothing may be exported on failure");
      assert.match(result.out, /::error::/);
    }
    const ok = run(script, keyShaped);
    assert.equal(ok.status, 0, ok.out);
    assert.equal(ok.env, `TAURI_SIGNING_PRIVATE_KEY=${keyShaped}\n`);
  }
});

test("macOS builds sign and notarize with a full Apple secret set, ad-hoc with none, and fail on a partial set", async () => {
  const { spawnSync } = await import("node:child_process");
  const { mkdtempSync, writeFileSync: write, readFileSync: read } = await import("node:fs");
  const { tmpdir } = await import("node:os");
  const installers = workflows.find((w) => w.name === "build-installers.yml").text;
  const [script, ...extra] = runScriptsOfStep(installers, "Configure macOS code signing");
  assert.ok(script, "signing step found");
  assert.equal(extra.length, 0, "one signing step");

  // A step-level env value would override what the signing step exports.
  const tauriAction = installers.slice(installers.indexOf("- name: Configure macOS code signing"));
  const actionEnv = tauriAction.slice(tauriAction.indexOf("tauri-apps/tauri-action"), tauriAction.indexOf("with:"));
  assert.doesNotMatch(actionEnv, /APPLE_/, "tauri-action must take Apple settings from GITHUB_ENV");

  const names = ["APPLE_CERTIFICATE", "APPLE_CERTIFICATE_PASSWORD", "APPLE_SIGNING_IDENTITY",
    "APPLE_ID", "APPLE_PASSWORD", "APPLE_TEAM_ID"];
  const dir = mkdtempSync(resolve(tmpdir(), "apple-signing-"));
  const run = (secrets) => {
    const envFile = resolve(dir, "github_env");
    write(envFile, "");
    const env = { ...process.env, GITHUB_ENV: envFile };
    for (const name of names) delete env[name];
    const result = spawnSync("python3", ["-c", script], { env: { ...env, ...secrets }, encoding: "utf-8" });
    return { status: result.status, env: read(envFile, "utf-8"), out: result.stdout };
  };
  // Placeholder values, not real credentials.
  const full = {
    APPLE_CERTIFICATE: "TUlJQ2Zh\nZWtlUDEy\n",
    APPLE_CERTIFICATE_PASSWORD: "p12-pass",
    APPLE_SIGNING_IDENTITY: "Developer ID Application: Example (TEAM123456)",
    APPLE_ID: "dev@example.com",
    APPLE_PASSWORD: "abcd-efgh-ijkl-mnop",
    APPLE_TEAM_ID: "TEAM123456",
  };

  const none = run({ APPLE_ID: "  " });
  assert.equal(none.status, 0, none.out);
  assert.equal(none.env, "APPLE_SIGNING_IDENTITY=-\n");
  assert.match(none.out, /::warning::/);

  for (const name of names) {
    const partial = run({ ...full, [name]: "" });
    assert.equal(partial.status, 1, `missing ${name} should fail the job`);
    assert.equal(partial.env, "", "nothing may be exported on failure");
    assert.match(partial.out, new RegExp(`::error::.*${name}`));
  }

  const signed = run(full);
  assert.equal(signed.status, 0, signed.out);
  const exported = Object.fromEntries(signed.env.trim().split("\n").map((line) => line.split(/=(.*)/s).slice(0, 2)));
  assert.deepEqual(exported, { ...full, APPLE_CERTIFICATE: "TUlJQ2ZhZWtlUDEy" });
});

test("the iOS release IPA is named with the version, like the other installers", () => {
  const ios = workflows.find((w) => w.name === "build-ios.yml").text;
  assert.match(ios, /IPA_NAME="AI Usage Tracker_\$\{VERSION\}\.ipa"/);
  assert.doesNotMatch(ios, /AI-Usage-Tracker\.ipa/);
});

test("the Android signing step signs release APKs only and refuses debug ones", async () => {
  const { spawnSync } = await import("node:child_process");
  const fs = await import("node:fs");
  const { tmpdir } = await import("node:os");
  const android = workflows.find((w) => w.name === "build-android.yml").text;
  const [script] = runScriptsOfStep(android, "Sign and align Android APK");
  assert.ok(script, "signing step found");

  const sandbox = (apks) => {
    const root = fs.mkdtempSync(resolve(tmpdir(), "apk-sign-"));
    const tools = resolve(root, "sdk/build-tools/34.0.0");
    fs.mkdirSync(tools, { recursive: true });
    // Stand-ins that copy files and log what was signed, so no Android SDK is needed.
    fs.writeFileSync(resolve(tools, "zipalign"), '#!/bin/sh\ncp "$4" "$5"\n', { mode: 0o755 });
    fs.writeFileSync(
      resolve(tools, "apksigner"),
      '#!/bin/sh\n[ "$1" = sign ] || exit 0\nout=""; prev=""; for a in "$@"; do [ "$prev" = "--out" ] && out="$a"; prev="$a"; last="$a"; done\ncp "$last" "$out"\necho "$out" >> "$SIGNED_LOG"\n',
      { mode: 0o755 },
    );
    fs.writeFileSync(resolve(root, "package.json"), '{"version":"9.9.9"}');
    for (const apk of apks) {
      const path = resolve(root, "src-tauri/gen/android/app/build/outputs/apk", apk);
      fs.mkdirSync(dirname(path), { recursive: true });
      fs.writeFileSync(path, "apk bytes");
    }
    // Files someone committed next to the local test builds; they must not be published.
    fs.mkdirSync(resolve(root, "release-apks"));
    fs.writeFileSync(resolve(root, "release-apks/old-unrel.ipa.sha256"), "old");
    const temp = resolve(root, "runner-temp");
    fs.mkdirSync(temp);
    const signedLog = resolve(root, "signed.log");
    fs.writeFileSync(signedLog, "");
    const result = spawnSync("bash", ["-c", script], {
      cwd: root,
      encoding: "utf-8",
      env: {
        ...process.env,
        ANDROID_HOME: resolve(root, "sdk"),
        RUNNER_TEMP: temp,
        SIGNED_LOG: signedLog,
        ANDROID_KEYSTORE_BASE64: Buffer.from("not a real keystore").toString("base64"),
        ANDROID_KEYSTORE_PASSWORD: "test",
        ANDROID_KEY_ALIAS: "test",
        ANDROID_KEY_PASSWORD: "test",
      },
    });
    return {
      status: result.status,
      output: result.stdout + result.stderr,
      signed: fs.readFileSync(signedLog, "utf-8").trim().split("\n").filter(Boolean),
      keystoreLeft: fs.existsSync(resolve(temp, "android-sideload.p12")),
      published: fs.existsSync(resolve(root, "release-android")) ? fs.readdirSync(resolve(root, "release-android")).sort() : [],
    };
  };

  const releaseOnly = sandbox(["universal/release/app-universal-release-unsigned.apk"]);
  assert.equal(releaseOnly.status, 0, releaseOnly.output);
  assert.deepEqual(releaseOnly.signed, ["release-android/AI Usage Tracker_9.9.9.apk"]);
  assert.deepEqual(releaseOnly.published, ["AI Usage Tracker_9.9.9.apk", "AI Usage Tracker_9.9.9.apk.sha256"]);
  assert.equal(releaseOnly.keystoreLeft, false);

  const withDebug = sandbox([
    "universal/release/app-universal-release-unsigned.apk",
    "universal/debug/app-universal-debug.apk",
  ]);
  assert.equal(withDebug.status, 1, "a debug APK in the output must stop the job");
  assert.ok(withDebug.signed.every((path) => !/debug/i.test(path)), withDebug.signed.join(", "));
  assert.equal(withDebug.keystoreLeft, false, "keystore removed on the error exit too");

  const noRelease = sandbox(["universal/app-universal-unsigned.apk"]);
  assert.equal(noRelease.status, 1, "no release APK means nothing to publish");
  assert.deepEqual(noRelease.signed, []);
});

test("the Android release uploads only what its own run signed", () => {
  const android = workflows.find((w) => w.name === "build-android.yml").text;
  const uploads = android.slice(android.indexOf("- name: Upload APK artifacts"));
  assert.match(uploads, /release-android\/\*\.apk/);
  assert.doesNotMatch(uploads, /release-apks/, "release-apks/ is for local builds");
  const tracked = execFileSync("git", ["ls-files", "release-android"], { cwd: resolve(workflowsDir, "../.."), encoding: "utf-8" });
  assert.equal(tracked, "", "nothing may be committed to release-android/");
});

test("the release notes tell users what to do about the first-launch security warnings", () => {
  // Desktop builds are not signed with a paid developer certificate (accepted in the
  // audit ledger as L-21), so users have to be told how to get past the warnings.
  const guide = readFileSync(resolve(workflowsDir, "../release-notes/download-guide.md"), "utf-8");
  assert.match(guide, /Run anyway/, "Windows SmartScreen step");
  assert.match(guide, /Open Anyway/, "macOS Gatekeeper step");

  // The guide reaches the release page through the notes job, not a per-platform body.
  const installers = workflows.find((w) => w.name === "build-installers.yml").text;
  assert.doesNotMatch(installers, /releaseBody:/, "no platform job sets its own body");
  assert.match(installers, /scripts\/release-notes\.mjs/, "the notes job runs the generator");
  assert.match(installers, /gh release edit "v\$VERSION" --notes-file/, "the notes job sets the body");
});

test("the Windows release job runs its version step under bash", () => {
  // On windows-latest a step with no `shell:` runs PowerShell, which leaves
  // "$RELEASE_VERSION" empty; the script then numbers the build from package.json
  // and the installers land on the previous release (v0.4.1 shipped that way).
  const installers = workflows.find((w) => w.name === "build-installers.yml").text;
  const job = jobText(installers, "publish-windows");
  assert.match(job, /runs-on: windows-/);
  assert.match(job, /uses: \.\/\.github\/actions\/prepare-desktop-release\n/, "the version step runs in the shared action");
  const step = /- name: Apply release version\n([\s\S]*?)(?=\n    - )/.exec(prepareDesktop);
  assert.ok(step, "version step found");
  assert.match(step[1], /shell: bash/, "version step must not use the Windows default shell");
});


test("no release job can run unless the Validate gate passed or was skipped on purpose", () => {
  const validate = workflows.find((w) => w.name === "validate.yml").text;
  assert.match(validate, /^  workflow_call:/m, "validate.yml must be callable by the release");

  const installers = workflows.find((w) => w.name === "build-installers.yml").text;
  assert.match(installers, /^      skip_validate:/m, "manual override input");

  const gate = /^  validate:\n([\s\S]*?)(?=^  \S+:\n)/m.exec(installers);
  assert.ok(gate, "validate gate job found");
  assert.match(gate[1], /uses: \.\/\.github\/workflows\/validate\.yml/);
  assert.match(gate[1], /inputs\.skip_validate != true/, "only the override may skip the gate");

  // create-release is the root of every build job (they all need it), so gating
  // it gates the Windows, macOS, iOS, Android and version-bump jobs too.
  const root = /^  create-release:\n([\s\S]*?)(?=^  \S+:\n)/m.exec(installers);
  assert.ok(root, "create-release found");
  assert.match(root[1], /needs: \[check-changes, validate\]/);
  assert.match(root[1], /needs\.validate\.result == 'success' \|\| needs\.validate\.result == 'skipped'/);
  for (const job of ["commit-version-bump", "build-android", "publish-macos", "build-ios", "publish-windows", "updater-manifest"]) {
    const m = new RegExp(`^  ${job}:\\n([\\s\\S]*?)(?=^  \\S+:\\n)`, "m").exec(installers);
    assert.ok(m, `${job} found`);
    assert.match(m[1], /needs: \[[^\]]*create-release[^\]]*\]/, `${job} must wait for the gated root job`);
    assert.doesNotMatch(m[1], /always\(\)/, `${job} must not bypass the gate with always()`);
  }
  // updater-manifest runs after a failed desktop job (!cancelled()), so it must
  // check the gated root itself.
  const manifest = /^  updater-manifest:\n([\s\S]*?)(?=^  \S+:\n)/m.exec(installers);
  assert.match(manifest[1], /needs\.create-release\.result == 'success'/);

  // release-notes runs after failures on purpose, so it needs its own check.
  const notes = /^  release-notes:\n([\s\S]*?)(?=^  \S+:\n|$(?![\s\S]))/m.exec(installers);
  assert.ok(notes, "release-notes found");
  assert.match(notes[1], /needs\.validate\.result == 'success' \|\| needs\.validate\.result == 'skipped'/);
  assert.match(notes[1], /needs\.create-release\.result == 'success'/);
});

test("latest.json is written once, after both desktop jobs", () => {
  // Each tauri-action run that uploads latest.json downloads it, adds its own
  // platform, and uploads it again. Run side by side, the later upload can drop
  // the other platform, and that platform's users would get no update. So the
  // desktop jobs leave it to updater-manifest, which runs after both.
  const installers = workflows.find((w) => w.name === "build-installers.yml").text;
  assert.doesNotMatch(installers, /uploadUpdaterJson: true/, "tauri-action must not write latest.json");
  assert.equal((installers.match(/uploadUpdaterJson: false/g) ?? []).length, 2);
  const job = /^  updater-manifest:\n([\s\S]*?)(?=^  \S+:\n)/m.exec(installers);
  assert.ok(job, "updater-manifest found");
  assert.match(job[1], /needs: \[[^\]]*publish-windows[^\]]*\]/);
  assert.match(job[1], /needs: \[[^\]]*publish-macos[^\]]*\]/);
  assert.match(job[1], /node scripts\/updater-manifest\.mjs/);
  // The app shows latest.json's notes in its What changed window and says "No detailed release
  // notes were provided" when they are empty, so the manifest must be built with the notes.
  assert.match(job[1], /node scripts\/release-notes\.mjs/, "the manifest job generates the notes");
  assert.match(job[1], /updater-manifest\.mjs[^\n]*\\\n[^\n]*--notes /, "the manifest is built with --notes");
});

test("only runs on main save Rust caches", () => {
  // The repo has 10 GB of Actions cache. PR runs saving their own Rust caches
  // pushed out main's, and the v0.4.3 release rebuilt from cold (37 minutes).
  for (const { name, text } of [...workflows, ...actions]) {
    const steps = text.split(/\n(?=\s*- )/).filter((step) => /uses: Swatinem\/rust-cache@/.test(step));
    for (const step of steps) {
      assert.match(step, /save-if: \$\{\{ github\.ref == 'refs\/heads\/main' \}\}/, `${name}: rust-cache must only save on main`);
    }
  }
});

test("the release is scheduled for Thursday and Sunday at 5:15 PM Eastern, with a fallback that cannot double-publish", () => {
  // No scheduled run was created for the Thursday 2026-10-15 slot (or the UTC
  // slots before it), so each night has a second, fallback entry. The pair is
  // only safe because a scheduled run skips itself after a recent release and
  // runs wait for each other instead of building side by side.
  const installers = workflows.find((w) => w.name === "build-installers.yml").text;
  const block = /^  schedule:\n((?: {4}.*\n)+)/m.exec(installers);
  assert.ok(block, "schedule block found");
  const entries = block[1]
    .split(/\n(?= {4}- )/)
    .map((entry) => ({
      cron: /cron: '([^']+)'/.exec(entry)?.[1],
      timezone: /timezone: (\S+)/.exec(entry)?.[1] ?? null,
    }));
  assert.deepEqual(entries, [
    { cron: "15 17 * * 4", timezone: "America/New_York" },
    { cron: "15 17 * * 0", timezone: "America/New_York" },
    { cron: "30 18 * * 4", timezone: "America/New_York" },
    { cron: "30 18 * * 0", timezone: "America/New_York" },
  ]);

  assert.match(installers, /^concurrency:\n {2}group: publish-release\n {2}cancel-in-progress: false\n/m);
  const check = /- name: Inspect commits and schedule day\n([\s\S]*?)(?=\n      - )/.exec(installers);
  assert.ok(check, "check step found");
  assert.match(check[1], /RECENT_RELEASE_MINUTES: "\d+"/);
  assert.match(check[1], /if \[ "\$GITHUB_EVENT_NAME" = "schedule" \]; then\n\s+LAST_CREATED=\$\(gh release list/);
  assert.ok(
    check[1].indexOf("RECENT_RELEASE_MINUTES\" ]") < check[1].indexOf("LATEST_TAG=$(gh release view"),
    "the recent-release check must run before the new-commits check",
  );
});

test("every job that writes the release date uses the one taken when the run started", () => {
  // Each job used to read the clock itself, so the release page (written at the
  // start and again at the end) and the CHANGELOG heading could disagree.
  const installers = workflows.find((w) => w.name === "build-installers.yml").text;
  assert.match(installers, /^      release_date: \$\{\{ steps\.version\.outputs\.release_date \}\}$/m);
  const calls = installers
    .split("\n")
    .filter((line) => /node scripts\/release-notes\.mjs|--stamp-changelog/.test(line));
  assert.equal(calls.length, 4, "create-release, commit-version-bump, updater-manifest and release-notes");
  for (const line of calls) assert.match(line, /--date "\$RELEASE_DATE"/, line.trim());
  assert.equal(
    (installers.match(/RELEASE_DATE: \$\{\{ needs\.check-changes\.outputs\.release_date \}\}/g) ?? []).length,
    4,
  );
});

/** Each job of a workflow, as `{ name, text }`, by its two-space-indented key under `jobs:`. */
function jobsOf(text) {
  const body = text.slice(text.indexOf("\njobs:\n"));
  return [...body.matchAll(/^  ([\w-]+):\n([\s\S]*?)(?=^  [\w-]+:\n|(?![\s\S]))/gm)].map((m) => ({
    name: m[1],
    text: m[2],
  }));
}

/** The `with:` block lines that follow each actions/checkout step in `text`. */
function checkoutOptions(text) {
  return [...text.matchAll(/- uses: actions\/checkout@\S+[^\n]*\n((?:        [^\n]*\n)*)/g)].map((m) => m[1]);
}

test("Validate gives pull-request code no write token and posts no statuses of its own (L-80)", () => {
  const validate = workflows.find((w) => w.name === "validate.yml").text;
  assert.doesNotMatch(validate, /statuses:\s*write/, "no statuses: write");
  assert.doesNotMatch(validate, /\/statuses\//, "no hand-made commit statuses; jobs are native checks");
  assert.match(validate, /^permissions:\n  contents: read\n\n/m, "workflow default is read-only");
  const options = checkoutOptions(validate);
  assert.ok(options.length >= 6, "every Validate job checks out");
  for (const block of options) assert.match(block, /persist-credentials: false/);

  const installers = workflows.find((w) => w.name === "build-installers.yml").text;
  const gate = /^  validate:\n([\s\S]*?)(?=^  \S+:\n)/m.exec(installers);
  assert.doesNotMatch(gate[1], /statuses/, "the release gate grants no statuses permission either");
});

test("a release only runs from main, whatever starts it (L-79)", async () => {
  const { spawnSync } = await import("node:child_process");
  const installers = workflows.find((w) => w.name === "build-installers.yml").text;
  const first = jobsOf(installers).find((job) => job.name === "check-changes");
  assert.ok(first, "check-changes found");
  // The guard is the first step of the job every other job needs, so it also
  // stops a manual run that sets skip_validate.
  assert.match(first.text, /steps:\n(?:      #[^\n]*\n)*      - name: Refuse to release from anything but main\n/, "first step");
  const [script] = runScriptsOfStep(installers, "Refuse to release from anything but main");
  const run = (ref) => spawnSync("bash", ["-c", script], { env: { ...process.env, REF: ref }, encoding: "utf-8" });
  assert.equal(run("refs/heads/main").status, 0);
  for (const ref of ["refs/heads/feature", "refs/tags/v9.9.9", "refs/heads/main-old", "refs/pull/1/merge", ""]) {
    const result = run(ref);
    assert.equal(result.status, 1, `ref ${JSON.stringify(ref)} must be refused`);
    assert.match(result.stdout, /::error::/);
  }
});

test("every job that signs, writes the release, or pushes runs in the release Environment (L-79)", () => {
  const installers = workflows.find((w) => w.name === "build-installers.yml").text;
  // The workflow default is read-only, so a job only writes when it says so.
  assert.match(installers, /^permissions:\n  contents: read\n/m);
  assert.doesNotMatch(jobsOf(installers).find((job) => job.name === "check-changes").text, /contents: write/);
  for (const job of jobsOf(installers)) {
    const callsReusable = /^    uses: \.\/\.github\/workflows\/build-(android|ios)\.yml/m.test(job.text);
    const writes = /contents: write/.test(job.text) || /secrets\.(TAURI|ANDROID|APPLE)_/.test(job.text);
    if (job.name === "validate" || callsReusable) continue; // gate; the called workflows declare it on their own job
    if (writes || /tauri-action/.test(job.text)) {
      assert.match(job.text, /^    environment: release$/m, `${job.name} must run in the release Environment`);
    }
  }
  for (const name of ["build-android.yml", "build-ios.yml"]) {
    const text = workflows.find((w) => w.name === name).text;
    for (const job of jobsOf(text)) {
      assert.match(job.text, /^    environment: release$/m, `${name} ${job.name}`);
    }
  }
});

test("release checkouts keep no token unless the job pushes, and never while it builds (L-79)", () => {
  for (const name of ["build-installers.yml", "build-android.yml", "build-ios.yml"]) {
    const text = workflows.find((w) => w.name === name).text;
    for (const job of jobsOf(text)) {
      // A job that builds and pushes signs in for the push only.
      const keeps = /git push/.test(job.text) && !/gh auth setup-git/.test(job.text);
      for (const block of checkoutOptions(job.text)) {
        assert.match(
          block,
          keeps ? /persist-credentials: true/ : /persist-credentials: false/,
          `${name} ${job.name}: ${keeps ? "pushes, so it keeps the token explicitly" : "must not keep the token"}`,
        );
      }
    }
  }
});

test("the updater key password comes from a secret, never a hard-coded empty string (L-79)", async () => {
  const { spawnSync } = await import("node:child_process");
  const { mkdtempSync, writeFileSync: write } = await import("node:fs");
  const { tmpdir } = await import("node:os");
  const installers = workflows.find((w) => w.name === "build-installers.yml").text;
  assert.doesNotMatch(installers, /TAURI_SIGNING_PRIVATE_KEY_PASSWORD: ""/);
  assert.equal(
    (installers.match(/TAURI_SIGNING_PRIVATE_KEY_PASSWORD: \$\{\{ secrets\.TAURI_SIGNING_PRIVATE_KEY_PASSWORD \}\}/g) ?? []).length,
    2,
    "both desktop builds read the secret",
  );
  const keyShaped = Buffer.from("untrusted comment: rsign encrypted secret key\nRWRTY0Iy\n").toString("base64");
  const dir = mkdtempSync(resolve(tmpdir(), "key-password-"));
  assert.equal(
    (installers.match(/key-password-set: \$\{\{ secrets\.TAURI_SIGNING_PRIVATE_KEY_PASSWORD != '' \}\}/g) ?? []).length,
    2,
    "both desktop builds tell the key check whether the password is set",
  );
  for (const script of runScriptsOfStep(prepareDesktop, "Normalize and verify updater signing key")) {
    const run = (set) => {
      const envFile = resolve(dir, "github_env");
      write(envFile, "");
      return spawnSync("python3", ["-c", script], {
        env: { ...process.env, RAW_TAURI_SIGNING_PRIVATE_KEY: keyShaped, GITHUB_ENV: envFile, KEY_PASSWORD_SET: set },
        encoding: "utf-8",
      });
    };
    const unset = run("false");
    assert.equal(unset.status, 0, "a missing password warns but does not fail the release yet");
    assert.match(unset.stdout, /::warning::TAURI_SIGNING_PRIVATE_KEY_PASSWORD is not set/);
    const set = run("true");
    assert.equal(set.status, 0);
    assert.doesNotMatch(set.stdout, /::warning::/);
  }
});

test("the signing key check runs by hand from main only, in the release Environment, and builds nothing (L-79)", async () => {
  const { spawnSync } = await import("node:child_process");
  const check = workflows.find((w) => w.name === "check-signing-key.yml").text;
  assert.match(check, /^on:\n  workflow_dispatch:\n\n/m, "manual runs only");
  assert.match(check, /^permissions:\n  contents: read\n/m);
  assert.doesNotMatch(check, /contents: write|tauri-action|tauri build|git push|gh release/);
  const [job, ...others] = jobsOf(check);
  assert.equal(others.length, 0);
  assert.match(job.text, /^    environment: release$/m);
  assert.match(job.text, /steps:\n(?:      #[^\n]*\n)*      - name: Refuse to run from anything but main\n/, "guard is the first step");
  for (const block of checkoutOptions(job.text)) assert.match(block, /persist-credentials: false/);
  assert.match(job.text, /npm ci --ignore-scripts/, "no install scripts run next to the secrets");

  const [script] = runScriptsOfStep(check, "Refuse to run from anything but main");
  const run = (ref) => spawnSync("bash", ["-c", script], { env: { ...process.env, REF: ref }, encoding: "utf-8" });
  assert.equal(run("refs/heads/main").status, 0);
  for (const ref of ["refs/heads/feature", "refs/tags/v9.9.9", "refs/pull/1/merge", ""]) {
    assert.equal(run(ref).status, 1, `ref ${JSON.stringify(ref)} must be refused`);
  }
});

test("preflight and CI ignore the same cargo audit advisories", () => {
  const auditToml = readFileSync(resolve(workflowsDir, "../../src-tauri/.cargo/audit.toml"), "utf-8");
  const local = [...auditToml.matchAll(/^\s*"(RUSTSEC-\d{4}-\d{4})"/gm)].map((m) => m[1]).sort();
  const validate = workflows.find((w) => w.name === "validate.yml").text;
  const ignore = /^\s*ignore:\s*(\S+)\s*$/m.exec(jobText(validate, "dependency-audit"));
  assert.ok(ignore, "dependency-audit passes an ignore list");
  const ci = ignore[1].split(",").sort();
  assert.ok(local.length > 0, "audit.toml lists advisories");
  assert.deepEqual(ci, local);
});

test("release builds link only their platform's kind of library", async () => {
  const { limitCrateTypes } = await import("./limit-crate-types.mjs");
  const manifest = readFileSync(resolve(workflowsDir, "../../src-tauri/Cargo.toml"), "utf-8");
  for (const [platform, kind] of [["desktop", "rlib"], ["android", "cdylib"], ["ios", "staticlib"]]) {
    const limited = limitCrateTypes(manifest, platform);
    assert.match(limited, new RegExp(`^crate-type = \\["${kind}"\\]$`, "m"));
    assert.equal(limited.split("\n").length, manifest.split("\n").length, "nothing else changes");
  }
  assert.throws(() => limitCrateTypes(manifest, "constructor"), /Unknown platform/);
  assert.throws(() => limitCrateTypes("[lib]\n", "desktop"), /crate-type/);

  const text = (name) => workflows.find((w) => w.name === name).text;
  assert.match(prepareDesktop, /limit-crate-types\.mjs desktop\n/);
  assert.match(text("build-android.yml"), /limit-crate-types\.mjs android\n/);
  assert.match(text("build-ios.yml"), /limit-crate-types\.mjs ios\n/);
});

test("jobs that build keep no write token in the checkout", () => {
  // `npm ci` and cargo build scripts run other people's code, which can read .git/config.
  for (const { name, text } of workflows) {
    for (const job of text.split(/\n(?=  [\w-]+:\n)/)) {
      if (!/npm ci|cargo |npx tauri/.test(job) || !/actions\/checkout@/.test(job)) continue;
      assert.match(job, /persist-credentials: false/, `${name}: a job that builds`);
      assert.doesNotMatch(job, /persist-credentials: true/, `${name}: a job that builds`);
    }
  }
});

test("the signing passwords never appear on a command line", () => {
  for (const { name, text } of [...workflows, ...actions]) {
    assert.doesNotMatch(text, /-pass(word)?[ =]"?(pass:)?\$/, `${name}: pass it as env:NAME`);
    assert.doesNotMatch(text, /pass:\$/, `${name}: pass it as env:NAME`);
  }
  assert.match(workflows.find((w) => w.name === "build-android.yml").text, /--ks-pass env:ANDROID_KEYSTORE_PASSWORD/);
});

test("a push back to main that loses a race is tried again, and fails the job if it never lands", async () => {
  const { spawnSync } = await import("node:child_process");
  const fs = await import("node:fs");
  const { tmpdir } = await import("node:os");
  for (const [file, step] of [["build-ios.yml", "Publish SideStore source to main"], ["init-ios-project.yml", "Commit src-tauri/gen/apple"]]) {
    const [script] = runScriptsOfStep(workflows.find((w) => w.name === file).text, step);
    assert.ok(script, `${file}: push step found`);
    const loop = script.slice(script.indexOf("gh auth setup-git"));
    // Stand-ins for git and gh: `git push` fails as often as FAILS says.
    const run = (fails) => {
      const dir = fs.mkdtempSync(resolve(tmpdir(), "push-retry-"));
      fs.writeFileSync(resolve(dir, "gh"), "#!/bin/sh\nexit 0\n", { mode: 0o755 });
      fs.writeFileSync(resolve(dir, "sleep"), "#!/bin/sh\nexit 0\n", { mode: 0o755 });
      fs.writeFileSync(
        resolve(dir, "git"),
        '#!/bin/sh\n[ "$1" = push ] || exit 0\necho x >> "$LOG"\n[ "$(grep -c x "$LOG")" -gt "$FAILS" ]\n',
        { mode: 0o755 },
      );
      const log = resolve(dir, "pushes");
      const result = spawnSync("bash", ["-euo", "pipefail", "-c", loop], {
        env: { ...process.env, PATH: `${dir}:${process.env.PATH}`, LOG: log, FAILS: String(fails), GITHUB_REF_NAME: "main" },
      });
      return [result.status, fs.readFileSync(log, "utf-8").trim().split("\n").length];
    };
    assert.deepEqual(run(0), [0, 1], file);
    assert.deepEqual(run(2), [0, 3], file);
    assert.deepEqual(run(9), [1, 3], file);
  }
});
