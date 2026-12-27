/** What the address asks for when the page opens. */
const RETURN_TO = "nanime-login-return";

interface Arrival {
  readonly origin: string; readonly seed: string; readonly pathname: string; readonly search: string;
  readonly error: string; readonly user: string; readonly setup: string; readonly reset: boolean; readonly android: boolean;
}

/** Goes to AniList's sign-in, which comes back to the front page. */
export function leaveFor(path: string): void {
  try {
    sessionStorage.setItem(RETURN_TO, `${location.pathname}${location.search}`);
  } catch {
    // Without storage it stays on the front page.
  }
  location.assign(path);
}

/** Goes on to the page that was asked for before AniList's sign-in. */
function returned(): void {
  let saved: string | null = null;
  try {
    saved = sessionStorage.getItem(RETURN_TO);
    sessionStorage.removeItem(RETURN_TO);
  } catch {
    // Without storage it stays on the front page.
  }
  if (saved?.startsWith("/") === true && !saved.startsWith("//") && location.pathname === "/") {
    history.replaceState(null, "", saved);
  }
}

/** A setup token leaves the address bar and history before anything else runs. */
function tidyAddress(hasSetup: boolean, query: URLSearchParams): void {
  if (hasSetup) {
    history.replaceState(null, "", "/login");
    return;
  }
  if (query.has("anilist")) {
    query.delete("anilist");
    history.replaceState(null, "", query.size === 0 ? location.pathname : `${location.pathname}?${query.toString()}`);
  }
  if (location.search === "") {
    returned();
  }
}

export function arrival(): Arrival {
  const link = new URLSearchParams(location.hash.slice(1));
  const query = new URLSearchParams(location.search);
  const error = query.get("anilist") ?? "";
  tidyAddress(link.has("setup"), query);
  const seed = Array.from(crypto.getRandomValues(new Uint32Array(4)), (n) => n.toString(16)).join("");
  const { origin, pathname, search } = location;
  return {
    origin, seed, pathname, search, error,
    user: link.get("user") ?? "", setup: link.get("setup") ?? "", reset: link.get("reset") === "1",
    android: navigator.userAgent.includes("Android") && !navigator.userAgent.includes("NanimeAndroid/"),
  };
}

export function applyRoute(path: string, replace: boolean): void {
  if (!path.startsWith("/") || path.startsWith("//") || path.includes("#setup=")) {
    return;
  }
  const current = `${location.pathname}${location.search}${location.hash}`;
  if (path === current) {
    return;
  }
  if (replace) {
    history.replaceState(null, "", path);
  } else {
    history.pushState(null, "", path);
  }
}

export function watchRoute(tell: (json: string) => void): void {
  globalThis.addEventListener("popstate", () => {
    // Reload setup links so the token leaves the address before anything handles it.
    if (location.hash.startsWith("#setup=")) {
      location.reload();
      return;
    }
    const { pathname, search, hash } = location;
    tell(JSON.stringify({ routeChange: { pathname, search, hash } }));
  });
}
