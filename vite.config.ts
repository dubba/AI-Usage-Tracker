import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

const host = process.env.TAURI_DEV_HOST;

export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    // This machine only. The Android emulator and a USB phone reach it through `adb reverse`, and the
    // iOS simulator shares this machine's network; for a device that needs the network (a physical
    // iPhone, or `--host`), the Tauri CLI sets TAURI_DEV_HOST.
    host: host || "127.0.0.1",
    fs: {
      // Vite would serve the whole repository folder, gitignored files included: the signing
      // secrets in `.secrets/`, the audit reports, device captures. Only the app's own files,
      // and the page of the CSS comparison tool (docs/CSS_ARCHITECTURE.md).
      allow: ["src", "public", "index.html", "node_modules", "scripts/css-check"],
    },
    hmr: host
      ? {
          protocol: "ws",
          host,
          port: 1421,
        }
      : undefined,
    watch: {
      ignored: ["**/src-tauri/**"],
    },
  },
});
