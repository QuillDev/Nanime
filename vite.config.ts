import { defineConfig } from "vite";
import { fileURLToPath, URL } from "node:url";

// Build the Rune web client into root `dist/` with root-safe asset URLs so
// nested routes (/shows/..., /admin, /profile, /link, /login) load cleanly.
export default defineConfig({
  root: fileURLToPath(new URL("clients/web", import.meta.url)),
  base: "/",
  publicDir: fileURLToPath(new URL("public", import.meta.url)),
  resolve: {
    alias: [
      { find: /^hls\.js$/u, replacement: "hls.js/light" },
    ],
  },
  server: {
    proxy: {
      "/api": "http://127.0.0.1:8096",
      "/stream": "http://127.0.0.1:8096",
      "/offline-media": "http://127.0.0.1:8096",
      "/thumbnail": "http://127.0.0.1:8096",
      "/trickplay": "http://127.0.0.1:8096",
      "/subtitle": "http://127.0.0.1:8096",
      "/hls": "http://127.0.0.1:8096",
    },
  },
  build: {
    outDir: fileURLToPath(new URL("dist", import.meta.url)),
    emptyOutDir: true,
  },
});
