import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createServer, type ViteDevServer } from "vite";
import { afterAll, beforeAll, describe, expect, it } from "vitest";

// The real dev server config, started on a free port. Only harmless repository files are asked for.
let server: ViteDevServer;
let origin = "";
// Its own cache, so a dev server running in this checkout keeps its own.
const cacheDir = mkdtempSync(join(tmpdir(), "dev-server-test-"));

beforeAll(async () => {
  server = await createServer({
    configFile: "vite.config.ts",
    cacheDir,
    logLevel: "silent",
    server: { port: 0, strictPort: false, hmr: false, watch: null },
    optimizeDeps: { noDiscovery: true, include: [] },
  });
  await server.listen();
  const address = server.httpServer?.address();
  if (address === null || typeof address !== "object") throw new Error("no address");
  origin = `http://${address?.address}:${address?.port}`;
}, 30_000);

afterAll(async () => {
  await server.close();
  rmSync(cacheDir, { recursive: true, force: true });
});

const status = async (path: string, dest = "empty") =>
  (await fetch(origin + path, { headers: { "Sec-Fetch-Dest": dest } })).status;

describe("the dev server", () => {
  it("listens on this machine only", () => {
    expect(server.httpServer?.address()).toMatchObject({ address: "127.0.0.1" });
  });

  it("serves the app", async () => {
    expect(await status("/", "document")).toBe(200);
    expect(await status("/src/app/main.tsx", "script")).toBe(200);
    expect(await status("/theme-init.js", "script")).toBe(200);
    expect(await status("/src/styles/tokens.css", "style")).toBe(200);
    expect(await status("/node_modules/react/package.json")).toBe(200);
  });

  it("serves the CSS comparison page", async () => {
    const page = "/scripts/css-check/css-check.html";
    const response = await fetch(origin + page, { headers: { "Sec-Fetch-Dest": "document" } });
    expect(await response.text()).toContain("<title>css check</title>");
    // The script that loads the app into it.
    expect(await status(`${page}?html-proxy&index=0.js`, "script")).toBe(200);
  });

  // (`package.json` is served: the app imports its version.)
  // Stand-ins for what is beside them in the repository folder: `.secrets/`, `.audits/`, captures.
  it.each(["/LICENSE", "/AGENTS.md", "/.gitignore", "/docs/THREAT_MODEL.md", "/src-tauri/tauri.conf.json", "/.github/workflows/validate.yml", "/scripts/preflight.sh"])(
    "does not serve %s",
    async (path) => {
      const root = server.config.root;
      for (const url of [path, `${path}?raw`, `${path}?import&raw`, `${path}?url&inline`, `/@fs${root}${path}`, `/@fs${root}${path}?raw`]) {
        for (const dest of ["empty", "script"]) {
          const response = await fetch(origin + url, { headers: { "Sec-Fetch-Dest": dest } });
          const body = await response.text();
          // Refused, or answered with the app's own page as for any unknown address.
          const isAppPage = body.includes('<div id="root">');
          expect(response.status === 200 && !isAppPage, `${url} (${dest}): ${response.status}`).toBe(false);
        }
      }
    },
  );
});
