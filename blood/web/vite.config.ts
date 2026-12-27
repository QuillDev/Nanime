import { defineConfig } from "vite";
import { fileURLToPath, URL } from "node:url";

// The window's own files are copied beside the page, so its shaders and the app load by name.
export default defineConfig({
  root: fileURLToPath(new URL("page", import.meta.url)),
  base: "/",
  publicDir: fileURLToPath(new URL("generated", import.meta.url)),
  resolve: { alias: [{ find: /^hls\.js$/u, replacement: "hls.js/light" }] },
  worker: { format: "es" },
  build: {
    outDir: fileURLToPath(new URL("dist", import.meta.url)),
    emptyOutDir: true,
    rolldownOptions: { external: ["nako-window", "nako-stream"], output: { paths: { "nako-window": "/native.js", "nako-stream": "/stream.js" } } },
  },
});
