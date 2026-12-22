// Release builds only: makes Cargo link the one kind of library the platform uses.
//
// src-tauri/Cargo.toml lists three (`staticlib` for iOS, `cdylib` for Android, `rlib` for the
// desktop app), because Cargo cannot choose by target, and every build links all of them. In a
// release build each of the unused ones is a full link-time-optimization pass that is thrown away.
//
//   node scripts/limit-crate-types.mjs desktop|android|ios
//
// Changes src-tauri/Cargo.toml in place, so run it on a CI checkout, not on a working copy.
import { readFileSync, writeFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const KIND = { desktop: "rlib", android: "cdylib", ios: "staticlib" };
const LINE = /^crate-type = \[[^\]\n]*\]$/gm;

export function limitCrateTypes(manifest, platform) {
  const kind = Object.hasOwn(KIND, platform) ? KIND[platform] : undefined;
  if (!kind) throw new Error(`Unknown platform "${platform}"; use desktop, android or ios.`);
  const lines = manifest.match(LINE) ?? [];
  if (lines.length !== 1 || !lines[0].includes(`"${kind}"`)) {
    throw new Error(`Expected one crate-type line with "${kind}" in Cargo.toml.`);
  }
  return manifest.replace(LINE, `crate-type = ["${kind}"]`);
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const manifest = resolve(dirname(fileURLToPath(import.meta.url)), "../src-tauri/Cargo.toml");
  writeFileSync(manifest, limitCrateTypes(readFileSync(manifest, "utf-8"), process.argv[2]));
  console.log(`src-tauri/Cargo.toml: ${process.argv[2]} library only.`);
}
