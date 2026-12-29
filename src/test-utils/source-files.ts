/// <reference types="node" />
import { readdirSync } from "node:fs";
import { join } from "node:path";

/** Every file under `dir` whose name ends in `extension`. */
export function filesUnder(dir: string, extension: string): string[] {
  const names = readdirSync(dir, { recursive: true }) as string[];
  return names.filter((name) => name.endsWith(extension)).sort().map((name) => join(dir, name));
}
