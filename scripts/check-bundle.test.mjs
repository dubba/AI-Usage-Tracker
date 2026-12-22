import { test } from "node:test";
import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomBytes } from "node:crypto";
import { startupGzipBytes, startupScripts } from "./check-bundle.mjs";

const HTML = `<!doctype html><head>
  <script src="/theme-init.js"></script>
  <script type="module" crossorigin src="/assets/index-a.js"></script>
  <link rel="modulepreload" crossorigin href="/assets/shared-b.js">
  <link rel="stylesheet" crossorigin href="/assets/index-c.css">
</head>`;

test("the startup scripts are the ones the page loads itself, not styles", () => {
  assert.deepEqual(startupScripts(HTML), ["theme-init.js", "assets/index-a.js", "assets/shared-b.js"]);
});

test("a file only a lazy screen needs does not count", () => {
  const dist = mkdtempSync(join(tmpdir(), "check-bundle-"));
  mkdirSync(join(dist, "assets"));
  writeFileSync(join(dist, "index.html"), HTML);
  writeFileSync(join(dist, "theme-init.js"), "1");
  writeFileSync(join(dist, "assets/index-a.js"), "a");
  writeFileSync(join(dist, "assets/shared-b.js"), "b");
  const before = startupGzipBytes(dist);
  writeFileSync(join(dist, "assets/Lazy-d.js"), randomBytes(5000));
  assert.equal(startupGzipBytes(dist), before);
  // Random bytes do not compress, so all of them show up in the count.
  writeFileSync(join(dist, "assets/shared-b.js"), randomBytes(5000));
  assert.ok(startupGzipBytes(dist) >= before + 4900);
});
