import { createWindow } from "nako-window";
import { startup } from "./startup.ts";
import { openApp, type App, type Exports, type Reply } from "./app.ts";
import { arrival } from "./arrival.ts";
import { crop } from "./art.ts";
import { commands, type Artwork, type Request } from "./commands.ts";
import { nanimeStreams } from "./stream.ts";

const FONTS = [
  ["Geist-Regular", "geist", "400"], ["Geist-Medium", "geist", "500"], ["Geist-SemiBold", "geist", "650"],
  ["Geist-Bold", "geist", "700"], ["Bricolage", "bricolage-grotesque", "760"], ["NotoNanime", "noto-nanime", "900"],
] as const;

// The window asks for a face by name alone, so each weight of a variable font gets a name.
async function loadFonts(): Promise<void> {
  await Promise.all(FONTS.map(async ([name, file, weight]) => {
    const face = await new FontFace(name, `url(/${file}.ttf)`, { weight }).load();
    document.fonts.add(face);
  }));
}

/** Without saved episodes, the service worker served now clears what older versions kept and removes itself. */
async function updateWorker(): Promise<void> {
  if (!("serviceWorker" in navigator)) {
    return;
  }
  try {
    const registrations = await navigator.serviceWorker.getRegistrations();
    await Promise.allSettled(registrations.map((registration) => registration.update()));
  } catch {
    // Some browsers block service workers here.
  }
}

interface Answer extends Reply { readonly kept: boolean }

async function fetchReply({ id, method, path, body }: Request): Promise<Answer> {
  const init: RequestInit = { method, mode: "same-origin", cache: "no-store", redirect: "error" };
  if (body !== null) {
    init.body = body;
    init.headers = { "content-type": "application/json" };
  }
  try {
    const response = await fetch(path, init);
    return { id, status: response.status, body: new Uint8Array(await response.arrayBuffer()), kept: response.headers.has("x-nanime-kept") };
  } catch {
    // Status 0 tells the app the server could not be reached.
    return { id, status: 0, body: new Uint8Array(), kept: false };
  }
}

function watchPage(app: App, tell: (json: string) => void, wake: () => void): void {
  function online(): void {
    tell('{"online":true}');
  }
  function sight(): void {
    tell(JSON.stringify({ hidden: document.hidden }));
  }
  addEventListener("online", online);
  document.addEventListener("visibilitychange", () => { sight(); online(); });
  sight();
  addEventListener("pointermove", (event) => {
    if (event.pointerType !== "touch" && app.pointer(event.clientX, event.clientY)) {
      wake();
    }
  });
}

type Window = Awaited<ReturnType<typeof createWindow<Exports>>>;
interface Host { readonly run: (json: string) => void; readonly order: (json: string) => void }

/** Joins the app to the page. Returns what its commands and its player orders go to. */
function connect(page: Window, app: App): Host {
  let offline = false;
  function tell(json: string): void {
    app.event(json);
    page.wake();
  }
  async function ask(request: Request): Promise<void> {
    const reply = await fetchReply(request);
    // A failed request says nothing new, since what was kept may just not cover it.
    if (reply.status !== 0 && reply.kept !== offline) {
      offline = reply.kept;
      tell(JSON.stringify({ offline }));
    }
    app.reply(reply);
    page.wake();
  }
  async function paint(wanted: Artwork): Promise<void> {
    try {
      app.art(wanted.key, await crop(wanted));
      page.wake();
    } catch {
      // Its place stays grey.
    }
  }
  watchPage(app, tell, page.wake);
  return { run: commands({ tell, ask(request) { void ask(request); }, paint(picture) { void paint(picture); } }), order: nanimeStreams(tell) };
}

async function start(onError: (error: Error) => void): Promise<void> {
  const from = JSON.stringify(arrival());
  const waiting: { kind: keyof Host; json: string }[] = [];
  let host: Host | null = null;
  // The app is mid-turn when it sends these, so they wait until that turn is over.
  function deliver(): void {
    if (host === null) {
      return;
    }
    for (const { kind, json } of waiting.splice(0)) {
      if (page.signal.aborted) {
        return;
      }
      host[kind](json);
    }
  }
  function listen(kind: keyof Host): (at: number, length: number) => void {
    return (at, length) => {
      waiting.push({ kind, json: new TextDecoder().decode(new Uint8Array(page.wasm.memory.buffer, at >>> 0, length >>> 0)) });
      queueMicrotask(deliver);
    };
  }
  const page = await createWindow<Exports>({
    file: "nanime.wasm", transparent: true, ready: loadFonts(), onError,
    imports: { nanime_send: listen("run"), nako_stream_send: listen("order") },
  });
  launch(page, from, (app) => {
    host = connect(page, app);
    deliver();
  });
}

function launch(page: Window, from: string, ready: (app: App) => void): void {
  const app = openApp(page, from);
  if (app) {
    ready(app);
    page.run(app.turn);
  }
}

const fail = startup();
function failed(error: Error): void {
  console.error(error);
  fail();
}
try {
  await start(failed);
  const status = document.querySelector<HTMLElement>("#status");
  if (status !== null) {
    status.dataset["ready"] = "";
  }
  await updateWorker();
} catch (error) {
  failed(error instanceof Error ? error : new Error(String(error)));
}
