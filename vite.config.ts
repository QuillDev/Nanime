import { defineConfig, type Plugin } from "vite";
import { fileURLToPath, URL } from "node:url";

const here = (path: string): string => fileURLToPath(new URL(path, import.meta.url));
const modules = { "nako-window": "/native.js", "nako-stream": "/stream.js" };

/** Lists everything built, for a browser that keeps the app to open it offline. */
const assetList: Plugin = {
  name: "asset-list",
  enforce: "post",
  generateBundle(_options, bundle) {
    const files = Object.keys(bundle).filter((name) => name.startsWith("assets/"));
    this.emitFile({ type: "asset", fileName: "assets.json", source: JSON.stringify(files.map((name) => `/${name}`)) });
  },
};

export default defineConfig(({ command }) => ({
  root: here("blood/web/page"),
  base: "/",
  plugins: [assetList],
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
