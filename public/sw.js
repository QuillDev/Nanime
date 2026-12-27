// Migrating service worker: retires the legacy React app-shell cache without
// touching IndexedDB offline data, then unregisters so installed PWAs load the current client.
const LEGACY_CACHE_PREFIX = "nanime-app-";

globalThis.addEventListener("install", (event) => {
  event.waitUntil(globalThis.skipWaiting());
});

globalThis.addEventListener("activate", (event) => {
  event.waitUntil((async () => {
    const names = await caches.keys();
    await Promise.all(
      names
        .filter((name) => name.startsWith(LEGACY_CACHE_PREFIX))
        .map((name) => caches.delete(name)),
    );
    await globalThis.clients.claim();
    await globalThis.registration.unregister();
  })());
});
