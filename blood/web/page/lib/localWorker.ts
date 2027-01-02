/** Saves episodes one at a time. A copy that stopped part way carries on from where it was. */
import { episodeFolder, partialName } from "./localFiles.ts";

export interface LocalJob { readonly key: string; readonly path: string; readonly size: number }
export type LocalOrder = (LocalJob & { readonly op: "fetch" }) | { readonly op: "drop"; readonly key: string };
export interface LocalNews { readonly key: string; readonly got: number; readonly done: boolean; readonly error: string }

const REPORT_MS = 500;
const waiting: LocalJob[] = [];
let current: { readonly key: string; readonly off: AbortController } | null = null;

function tell(news: LocalNews): void {
  postMessage(news);
}

/** Asks for what is missing from `at` on. */
async function request({ path }: LocalJob, at: number, signal: AbortSignal): Promise<Response> {
  const response = await fetch(path, { cache: "no-store", signal, headers: { range: `bytes=${String(at)}-` } });
  if (response.status >= 500) {
    throw new TypeError("The server is away");
  }
  if (!response.ok) {
    throw new Error(`The server answered ${String(response.status)}`);
  }
  return response;
}

/** Writes what arrives after the first `start` bytes, and returns how long the file is then. */
async function receive(file: FileSystemSyncAccessHandle, response: Response, { key, start }: { readonly key: string; readonly start: number }): Promise<number> {
  let at = start;
  let told = 0;
  file.truncate(at);
  await response.body?.pipeTo(new WritableStream<Uint8Array>({
    write(part) {
      if (file.write(part, { at }) !== part.byteLength) {
        throw new DOMException("Storage is full", "QuotaExceededError");
      }
      at += part.byteLength;
      if (performance.now() - told >= REPORT_MS) {
        told = performance.now();
        tell({ key, got: at, done: false, error: "" });
      }
    },
  }));
  return at;
}

async function fill(file: FileSystemSyncAccessHandle, job: LocalJob, signal: AbortSignal): Promise<void> {
  const have = file.getSize();
  if (have === job.size) {
    return;
  }
  const from = have < job.size ? have : 0;
  const response = await request(job, from, signal);
  const got = await receive(file, response, { key: job.key, start: response.status === 206 ? from : 0 });
  if (got !== job.size) {
    throw new TypeError("The connection ended early");
  }
}

async function save(job: LocalJob, signal: AbortSignal): Promise<void> {
  const folder = await episodeFolder();
  const handle = await folder.getFileHandle(partialName(job.key), { create: true });
  const file = await handle.createSyncAccessHandle();
  try {
    await fill(file, job, signal);
    file.flush();
  } finally {
    file.close();
  }
  await handle.move(job.key);
}

async function saveOnce(job: LocalJob, signal: AbortSignal): Promise<void> {
  const folder = await episodeFolder();
  const finished = await folder.getFileHandle(job.key).catch(() => null);
  if (finished === null) {
    await save(job, signal);
  }
}

function reason(error: unknown): string {
  if (error instanceof DOMException && error.name === "QuotaExceededError") {
    return "space";
  }
  return error instanceof TypeError ? "network" : "failed";
}

async function remove(key: string): Promise<void> {
  const folder = await episodeFolder();
  await Promise.allSettled([folder.removeEntry(key), folder.removeEntry(partialName(key))]);
}

async function run(job: LocalJob, signal: AbortSignal): Promise<void> {
  try {
    // Another tab may be saving the same episode, and only one can have the file open.
    await navigator.locks.request("nanime-local", { signal }, async () => { await saveOnce(job, signal); });
    tell({ key: job.key, got: job.size, done: true, error: "" });
  } catch (error) {
    if (signal.aborted) {
      await remove(job.key);
    } else {
      tell({ key: job.key, got: 0, done: false, error: reason(error) });
    }
  }
}

async function work(): Promise<void> {
  const job = waiting.shift();
  if (job === undefined) {
    return;
  }
  const off = new AbortController();
  current = { key: job.key, off };
  await run(job, off.signal);
  current = null;
  await work();
}

async function drop(key: string): Promise<void> {
  const at = waiting.findIndex((job) => job.key === key);
  if (at !== -1) {
    waiting.splice(at, 1);
  }
  if (current?.key === key) {
    current.off.abort();
  } else {
    await remove(key);
  }
}

addEventListener("message", ({ data }: MessageEvent<LocalOrder>) => {
  if (data.op === "drop") {
    void drop(data.key);
    return;
  }
  waiting.push(data);
  if (current === null) {
    void work();
  }
});
