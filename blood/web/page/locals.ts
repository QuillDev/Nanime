/** Episodes saved in this browser, and what it needs to open without the server. */
import { z } from "zod";
import { episodeFolder, localFiles, type LocalFile } from "./lib/localFiles.ts";
import type { LocalNews, LocalOrder } from "./lib/localWorker.ts";

export const recallLocals = z.object({ op: z.literal("recallLocals"), user: z.number() });
export const keepLocals = z.object({ op: z.literal("keepLocals"), user: z.number(), items: z.string().nullable() });
export const fetchLocal = z.object({ op: z.literal("fetchLocal"), key: z.uuid(), path: z.string().startsWith("/offline-media/"), size: z.number(), title: z.string() });
export const dropLocal = z.object({ op: z.literal("dropLocal"), key: z.uuid() });
export const stock = z.object({ op: z.enum(["stock", "unstock"]), paths: z.array(z.string().startsWith("/")) });

// The same as public/sw.js.
const KEPT = "nanime-kept";
const itemsKey = (user: number): string => `nanime-locals-v1:${String(user)}`;

// Private files and service workers both need HTTPS, which a server at home may not have.
const able = isSecureContext && "serviceWorker" in navigator && "locks" in navigator && "storage" in navigator && "getDirectory" in navigator.storage;

/** Everything the page is made of, so it opens without the server. */
async function shell(): Promise<string[]> {
  const response = await fetch("/assets.json");
  const built = z.array(z.string()).parse(await response.json());
  const loaded = performance.getEntriesByType("resource").map(({ name }) => new URL(name))
    .filter(({ origin, pathname }) => origin === location.origin && /^\/[\w-]+\.(?:js|svg|ttf|wasm|wgsl|woff2)$/u.test(pathname)).map(({ pathname }) => pathname);
  return ["/", ...new Set([...built, ...loaded])];
}

let helper: Promise<ServiceWorkerRegistration> | null = null;
async function register(): Promise<ServiceWorkerRegistration> {
  // The worker removes itself unless this is here first.
  await caches.open(KEPT);
  await navigator.serviceWorker.register("/sw.js");
  const ready = await navigator.serviceWorker.ready;
  void attempt(keepShell(ready));
  return ready;
}

async function keepShell(ready: ServiceWorkerRegistration): Promise<void> {
  ready.active?.postMessage({ op: "shell", paths: await shell() });
}

async function retire(): Promise<void> {
  const registration = await (helper ?? navigator.serviceWorker.getRegistration());
  helper = null;
  registration?.active?.postMessage({ op: "retire", paths: [] });
}

/** Nothing more is kept than the app can do without, so a failure is only logged. */
async function attempt(job: Promise<unknown>): Promise<void> {
  try {
    await job;
  } catch (error) {
    console.warn("Could not keep this for offline use", error);
  }
}

async function send(command: z.infer<typeof stock>): Promise<void> {
  if (command.op === "stock") {
    helper ??= register();
  }
  const registration = await helper;
  registration?.active?.postMessage(command);
}

function readItems(user: number): string | null {
  try {
    return localStorage.getItem(itemsKey(user));
  } catch {
    return null;
  }
}

async function readFiles(): Promise<LocalFile[]> {
  try {
    return able ? await localFiles() : [];
  } catch {
    return [];
  }
}

export function locals(tell: (json: string) => void) {
  let worker: Worker | null = null;
  function order(what: LocalOrder): void {
    if (worker === null) {
      worker = new Worker(new URL("lib/localWorker.ts", import.meta.url), { type: "module" });
      worker.addEventListener("message", ({ data }: MessageEvent<LocalNews>) => { tell(JSON.stringify({ local: data })); });
    }
    worker.postMessage(what, []);
  }
  return {
    async recall({ user }: z.infer<typeof recallLocals>): Promise<void> {
      const items = readItems(user);
      const files = await readFiles();
      tell(JSON.stringify({ locals: { user, able, items, files } }));
    },
    keep({ user, items }: z.infer<typeof keepLocals>): void {
      if (items !== null) {
        localStorage.setItem(itemsKey(user), items);
        return;
      }
      localStorage.removeItem(itemsKey(user));
      if (able) {
        void attempt(retire());
      }
    },
    fetch({ key, path, size }: z.infer<typeof fetchLocal>): void {
      // Otherwise the browser may clear saved episodes when space runs low.
      void attempt(navigator.storage.persist());
      order({ op: "fetch", key, path, size });
    },
    drop({ key }: z.infer<typeof dropLocal>): void { order({ op: "drop", key }); },
    stock(command: z.infer<typeof stock>): void {
      if (able) {
        void attempt(send(command));
      }
    },
  };
}

/** The saved copy as an address the player can open. */
export async function localUrl(key: string): Promise<string> {
  const folder = await episodeFolder();
  const handle = await folder.getFileHandle(key);
  return URL.createObjectURL(await handle.getFile());
}
