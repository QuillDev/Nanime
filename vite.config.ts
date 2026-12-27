import { defineConfig } from "vite";
import { fileURLToPath, URL } from "node:url";

const here = (path: string): string => fileURLToPath(new URL(path, import.meta.url));
const modules = { "nako-window": "/native.js", "nako-stream": "/stream.js" };

export default defineConfig(({ command }) => ({
  root: here("blood/web/page"),
  base: "/",
  publicDir: here("blood/web/generated"),
  resolve: {
    alias: [
      { find: /^hls\.js$/u, replacement: "hls.js/light" },
      ...(command === "serve" ? Object.entries(modules).map(([find, path]) => ({ find, replacement: here(`blood/web/generated${path}`) })) : []),
    ],
  },
  worker: { format: "es" },
  server: {
    proxy: {
      "^/(?:api|stream|offline-media|thumbnail|trickplay|subtitle|hls)(?:/|\\?|$)": "http://127.0.0.1:18096",
    },
  },
  build: {
    outDir: here("dist"),
    emptyOutDir: true,
    rolldownOptions: { external: Object.keys(modules), output: { paths: modules } },
  },
}));
