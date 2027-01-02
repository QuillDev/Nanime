// Registered once an episode is saved on this device. It answers from what was kept with that
// episode when the server can't be reached. Without anything saved it removes itself, which also
// clears out the service worker older versions left behind.
const KEPT = "nanime-kept";
const LEGACY_CACHE_PREFIX = "nanime-app-";
// Video goes straight to the server, and saved copies are files the page reads itself.
const PASSED = /^\/(?:stream|hls|offline-media|offline-download|trickplay|android|api\/auth\/anilist)(?:\/|$)/u;
const AWAY = new Set([502, 503, 504]);

/** One key for an address, however its query was escaped. Every page address opens the same app. */
function keyOf(address, page = false) {
  const url = new URL(address, globalThis.location.origin);
  if (page) {
    return `${url.origin}/`;
  }
  // Subtitles timed from the start are the same with or without saying so.
  if (url.searchParams.get("offset") === "0") {
    url.searchParams.delete("offset");
  }
  url.search = new URLSearchParams([...url.searchParams]).toString();
  url.hash = "";
  return url.href;
}

async function refresh(key, response) {
  if (!await caches.has(KEPT)) {
    return;
  }
  const cache = await caches.open(KEPT);
  if (await cache.match(key, { ignoreVary: true }) === undefined) {
    return;
  }
  if (response.ok) {
    await cache.put(key, response);
  } else if (response.status === 401) {
    await cache.delete(key);
  }
}

async function kept(key) {
  const cache = await caches.open(KEPT);
  const found = await cache.match(key, { ignoreVary: true });
  if (found === undefined) {
    return null;
  }
  const headers = new Headers(found.headers);
  headers.set("x-nanime-kept", "1");
  return new Response(found.body, { status: 200, headers });
}

async function answer(event, key) {
  try {
    const response = await fetch(event.request);
    if (AWAY.has(response.status)) {
      return await kept(key) ?? response;
    }
    event.waitUntil(refresh(key, response.clone()));
    return response;
  } catch (error) {
    const found = await kept(key);
    if (found === null) {
      throw error;
    }
    return found;
  }
}

async function stock(paths) {
  const cache = await caches.open(KEPT);
  for (const path of paths) {
    const key = keyOf(path);
    try {
      if (await cache.match(key, { ignoreVary: true }) === undefined) {
        const response = await fetch(path, { cache: "no-store" });
        if (response.ok) {
          await cache.put(key, response);
        }
      }
    } catch {
      // The next time the app opens it is asked for again.
    }
  }
}

async function unstock(paths) {
  const cache = await caches.open(KEPT);
  await Promise.all(paths.map((path) => cache.delete(keyOf(path), { ignoreVary: true })));
}

/** Keeps the app itself, and drops what an older version of it left. */
async function shell(paths) {
  await stock(paths);
  const cache = await caches.open(KEPT);
  const wanted = new Set(paths.map((path) => keyOf(path)));
  const old = (await cache.keys()).filter(({ url }) => new URL(url).pathname.startsWith("/assets/") && !wanted.has(url));
  await Promise.all(old.map((request) => cache.delete(request)));
}

async function retire() {
  await caches.delete(KEPT);
  await globalThis.registration.unregister();
}

const orders = { stock, unstock, shell, retire };
let working = Promise.resolve();
/** One at a time, so nothing is kept again after it was dropped. */
async function work(before, { op, paths }) {
  await before;
  await orders[op](paths);
}

async function activate() {
  const names = await caches.keys();
  await Promise.all(names.filter((name) => name.startsWith(LEGACY_CACHE_PREFIX)).map((name) => caches.delete(name)));
  await globalThis.clients.claim();
  if (!names.includes(KEPT)) {
    await globalThis.registration.unregister();
  }
}

globalThis.addEventListener("install", (event) => { event.waitUntil(globalThis.skipWaiting()); });
globalThis.addEventListener("activate", (event) => { event.waitUntil(activate()); });
globalThis.addEventListener("message", (event) => {
  working = work(working, event.data);
  event.waitUntil(working);
});
globalThis.addEventListener("fetch", (event) => {
  const { request } = event;
  const url = new URL(request.url);
  if (request.method !== "GET" || url.origin !== globalThis.location.origin || request.headers.has("range") || PASSED.test(url.pathname)) {
    return;
  }
  event.respondWith(answer(event, keyOf(request.url, request.mode === "navigate")));
});
