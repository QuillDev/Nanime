export interface SetupInvite {
  readonly username: string;
  readonly setupToken: string;
  readonly reset?: boolean;
}

// Keep both values out of HTTP requests and access logs until the password is submitted.
export function setupLink(invite: SetupInvite, origin = globalThis.location.origin): string {
  const url = new URL("/login", origin);
  url.hash = new URLSearchParams({ setup: invite.setupToken, user: invite.username }).toString();
  if (invite.reset) {
    url.hash += "&reset=1";
  }
  return url.href;
}

export function setupInvite(url: URL): SetupInvite | null {
  if (url.pathname !== "/login" || !url.hash.startsWith("#setup=")) {
    return null;
  }
  const params = new URLSearchParams(url.hash.slice(1));
  const username = params.get("user");
  const setupToken = params.get("setup");
  return username && setupToken ? { username, setupToken, reset: params.get("reset") === "1" } : null;
}
