#!/usr/bin/env node
// Fails when the code a launch has to load before the first screen has grown past its limit.
// Run after `npm run build`; Validate and preflight do. Screens that a launch does not show
// belong in `src/app/lazy-screens.ts`.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { gzipSync } from "node:zlib";

/** 120 KB after gzip: the entry script and everything it imports up front. */
export const STARTUP_JS_LIMIT = 120 * 1024;

/** The scripts `index.html` loads itself: the entry and the files it imports up front. */
export function startupScripts(html) {
  const tags = html.match(/<(?:script|link)\b[^>]*>/g) ?? [];
  return tags
    .filter((tag) => tag.startsWith("<script") || /rel="modulepreload"/.test(tag))
    .map((tag) => /(?:src|href)="\/?([^"]+\.js)"/.exec(tag)?.[1])
    .filter((path) => path !== undefined);
}

export function startupGzipBytes(distDir) {
  const html = readFileSync(resolve(distDir, "index.html"), "utf8");
  return startupScripts(html).reduce(
    (sum, path) => sum + gzipSync(readFileSync(resolve(distDir, path)), { level: 9 }).length,
    0,
  );
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const dist = resolve(fileURLToPath(import.meta.url), "../../dist");
  const bytes = startupGzipBytes(dist);
  console.log(`Startup JS: ${bytes} B gzip (limit ${STARTUP_JS_LIMIT})`);
  if (bytes > STARTUP_JS_LIMIT) {
    console.error("Startup JS grew past its limit. Load what the first screen does not need from src/app/lazy-screens.ts.");
    process.exitCode = 1;
  }
}
