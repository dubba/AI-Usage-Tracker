import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

// `npm ci` checks each download against the lockfile's `integrity` hash, but an entry without one
// is installed unchecked: a tampered registry or mirror could then swap the package (S-10, N-12).
// Runs whenever the lockfile changes, since `npm test` runs for any `package-lock.json` push.
type LockEntry = { version?: string; resolved?: string; integrity?: string; link?: boolean };

const lock = JSON.parse(readFileSync("package-lock.json", "utf8")) as {
  packages: Record<string, LockEntry>;
};

describe("package-lock.json", () => {
  const installed = Object.entries(lock.packages).filter(([path, entry]) => path !== "" && !entry.link);

  it("has a sha512 integrity hash for every installed package", () => {
    expect(installed.length).toBeGreaterThan(0);
    const unchecked = installed
      .filter(([, entry]) => !/^sha512-[A-Za-z0-9+/]{86}==$/.test(entry.integrity ?? ""))
      .map(([path]) => path);
    expect(unchecked).toEqual([]);
  });

  it("downloads every package from the public npm registry over https", () => {
    const elsewhere = installed
      .filter(([, entry]) => !entry.resolved?.startsWith("https://registry.npmjs.org/"))
      .map(([path, entry]) => `${path} ${entry.resolved ?? "(no address)"}`);
    expect(elsewhere).toEqual([]);
  });
});
