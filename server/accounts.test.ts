import { afterEach, expect, test } from "bun:test";
import { readdir, readFile } from "node:fs/promises";
import { join } from "node:path";
import {
  getJson, startLibraryTestServer, statusOf, VIEWER_PASSWORD, viewerCookie, type LibraryTestServer,
} from "./libraryFilesTestServer.ts";

const EPISODE = "Example Show/Season 1/Example Show - 01.mkv";
let server: LibraryTestServer | null = null;

afterEach(async () => {
  await server?.close();
  server = null;
});

interface Me { readonly username: string; readonly isAdmin: boolean }

function login(target: LibraryTestServer, password: string): Promise<Response> {
  return target.request("/api/auth/login", { method: "POST", json: { username: "viewer", password }, cookie: null });
}

function sessionCookie(response: Response): string {
  return response.headers.get("set-cookie")?.split(";", 1)[0] ?? "";
}

test("a provisioned user signs in with their password, and signing out ends that session", async () => {
  server = await startLibraryTestServer();
  const target = server;
  await viewerCookie(target);

  const rejected = await login(target, "not-the-password");
  expect(rejected.status).toBe(401);
  expect(sessionCookie(rejected)).toBe("");

  const signedIn = await login(target, VIEWER_PASSWORD);
  expect(signedIn.status).toBe(200);
  const cookie = sessionCookie(signedIn);
  expect(await getJson<Me>(target, "/api/auth/me", cookie)).toMatchObject({ username: "viewer", isAdmin: false });
  expect(await statusOf(target.request("/api/progress", { cookie }))).toBe(200);

  expect(await statusOf(target.request("/api/auth/logout", { method: "POST", cookie }))).toBe(204);
  expect(await getJson<Me | null>(target, "/api/auth/me", cookie)).toBeNull();
  expect(await statusOf(target.request("/api/progress", { cookie }))).toBe(401);
  expect(await statusOf(target.request("/api/list", { cookie: null }))).toBe(401);
});

interface ProvisionedUser { readonly id: number; readonly username: string; readonly isAdmin: boolean; readonly passwordSet: boolean }

function provision(target: LibraryTestServer, username: string): Promise<Response> {
  return target.request("/api/users", { method: "POST", json: { username, isAdmin: false } });
}

function setUpPassword(target: LibraryTestServer, username: string, setupToken: string): Promise<Response> {
  return target.request("/api/auth/setup", {
    method: "POST", json: { username, password: "a-long-enough-test-password", setupToken }, cookie: null,
  });
}

async function userNamed(target: LibraryTestServer, username: string): Promise<ProvisionedUser | undefined> {
  const users = await getJson<readonly ProvisionedUser[]>(target, "/api/users");
  return users.find((user) => user.username === username);
}

test("an admin can replace or cancel a pending invite; only the latest invite works, once", async () => {
  server = await startLibraryTestServer();
  const target = server;
  expect(await statusOf(provision(target, ""))).toBe(400);

  const invited = await provision(target, "guest");
  expect(invited.status).toBe(201);
  const { setupToken } = await invited.json() as { readonly setupToken: string };
  const guest = await userNamed(target, "guest");
  expect(guest).toMatchObject({ isAdmin: false, passwordSet: false });

  expect(await statusOf(setUpPassword(target, "guest", "not-the-invite-code-at-all-000000"))).toBe(401);
  const path = `/api/users/${String(guest?.id)}`;
  const replacement = await target.request(path, { method: "POST" });
  expect(replacement.status).toBe(200);
  const { setupToken: fresh } = await replacement.json() as { readonly setupToken: string };
  expect(await statusOf(setUpPassword(target, "guest", setupToken))).toBe(401);
  const joined = await setUpPassword(target, "guest", fresh);
  expect(joined.status).toBe(200);
  expect(sessionCookie(joined)).not.toBe("");
  expect(await userNamed(target, "guest")).toMatchObject({ passwordSet: true });
  expect(await statusOf(setUpPassword(target, "guest", fresh))).toBe(401);
  expect(await statusOf(target.request(path, { method: "POST" }))).toBe(409);

  const keep = target.request(path, { method: "DELETE" });
  expect(await statusOf(keep)).toBe(409);
  expect(await statusOf(provision(target, "never-joined"))).toBe(201);
  const unused = await userNamed(target, "never-joined");
  const cancel = target.request(`/api/users/${String(unused?.id)}`, { method: "DELETE" });
  expect(await statusOf(cancel)).toBe(204);
  expect(await userNamed(target, "never-joined")).toBeUndefined();
});

async function viewerPath(target: LibraryTestServer): Promise<string> {
  const viewer = await userNamed(target, "viewer");
  return `/api/users/${String(viewer?.id)}`;
}

async function resetLink(target: LibraryTestServer, path: string): Promise<string> {
  const response = await target.request(path, { method: "PUT", json: { action: "reset" } });
  expect(response.status).toBe(200);
  const result = await response.json() as { readonly setupToken: string };
  return result.setupToken;
}

test("deactivation blocks sign-in without losing history, deletion erases it and leaves other accounts alone", async () => {
  server = await startLibraryTestServer();
  const target = server;
  const cookie = await viewerCookie(target);
  const path = await viewerPath(target);
  const mark = { method: "POST", json: { rel: EPISODE, watched: true } };
  await target.request("/api/progress/watched", { ...mark, cookie });
  await target.request("/api/progress/watched", mark);
  const history = await getJson<readonly unknown[]>(target, "/api/progress/history", cookie);
  expect(history).toHaveLength(1);
  const reset = await resetLink(target, path);
  const change = (action: string) => statusOf(target.request(path, { method: "PUT", json: { action } }));
  expect(await change("deactivate")).toBe(200);
  await target.restart();
  expect(await userNamed(target, "viewer")).toMatchObject({ deactivated: true });
  expect(await statusOf(target.request("/api/progress", { cookie }))).toBe(401);
  expect(await statusOf(login(target, VIEWER_PASSWORD))).toBe(401);
  expect(await change("reactivate")).toBe(200);
  expect(await statusOf(setUpPassword(target, "viewer", reset))).toBe(401);
  expect(await statusOf(target.request("/api/progress", { cookie }))).toBe(401);
  const signedIn = await login(target, VIEWER_PASSWORD);
  const fresh = sessionCookie(signedIn);
  expect(await getJson(target, "/api/progress/history", fresh)).toEqual(history);
  expect(await change("delete")).toBe(200);
  expect(await userNamed(target, "viewer")).toBeUndefined();
  expect(await statusOf(target.request("/api/progress", { cookie: fresh }))).toBe(401);
  const database = target.database();
  try {
    expect(database.query("SELECT actor_username FROM playback_audit_log").all()).toEqual([{ actor_username: "admin" }]);
  } finally {
    database.close();
  }
});

test("a password change revokes sessions and links; only the latest reset link works, once", async () => {
  server = await startLibraryTestServer();
  const target = server;
  const cookie = await viewerCookie(target);
  const path = await viewerPath(target);
  const reset = await resetLink(target, path);
  const password = "a-new-password-set-by-admin";
  const change = target.request(path, { method: "PUT", json: { action: "password", password } });
  expect(await statusOf(change)).toBe(200);
  expect(await statusOf(target.request("/api/progress", { cookie }))).toBe(401);
  expect(await statusOf(login(target, VIEWER_PASSWORD))).toBe(401);
  expect(await statusOf(setUpPassword(target, "viewer", reset))).toBe(401);
  const expired = await resetLink(target, path);
  const database = target.database();
  try {
    database.run("UPDATE users SET reset_expires_at = 1 WHERE username = 'viewer'");
  } finally {
    database.close();
  }
  expect(await statusOf(setUpPassword(target, "viewer", expired))).toBe(401);
  const replaced = await resetLink(target, path);
  const latest = await resetLink(target, path);
  const signedIn = await login(target, password);
  expect(signedIn.status).toBe(200);
  expect(await statusOf(setUpPassword(target, "viewer", replaced))).toBe(401);
  expect(await statusOf(setUpPassword(target, "viewer", latest))).toBe(200);
  expect(await statusOf(setUpPassword(target, "viewer", latest))).toBe(401);
  const previous = sessionCookie(signedIn);
  expect(await statusOf(target.request("/api/progress", { cookie: previous }))).toBe(401);
  expect(await statusOf(login(target, password))).toBe(401);
  expect(await statusOf(login(target, "a-long-enough-test-password"))).toBe(200);
});

test("another admin cannot remove themselves or the built-in admin, and loses access while deactivated", async () => {
  server = await startLibraryTestServer();
  const target = server;
  const invited = await target.request("/api/users", { method: "POST", json: { username: "helper", isAdmin: true } });
  const { setupToken } = await invited.json() as { readonly setupToken: string };
  const signedIn = await setUpPassword(target, "helper", setupToken);
  const cookie = sessionCookie(signedIn);
  const helper = await userNamed(target, "helper");
  const path = `/api/users/${String(helper?.id)}`;
  const remove = { method: "PUT", json: { action: "delete" } };
  expect(await statusOf(target.request(path, { ...remove, cookie }))).toBe(409);
  expect(await statusOf(target.request("/api/users/1", { ...remove, cookie }))).toBe(409);
  const folder = { method: "POST", cookie, json: { parent: null, name: "New Show" } };
  expect(await statusOf(target.request("/api/library/files/folders", folder))).toBe(200);
  const created = await target.request("/api/agent-keys", { method: "POST", cookie, json: { name: "Test" } });
  const { key } = await created.json() as { readonly key: string };
  const headers = { authorization: `Bearer ${key}` };
  const keyed = () => statusOf(target.request("/api/progress", { cookie: null, headers }));
  expect(await keyed()).toBe(200);
  expect(await statusOf(target.request(path, { method: "PUT", json: { action: "deactivate" } }))).toBe(200);
  expect(await keyed()).toBe(401);
  expect(await statusOf(target.request(path, remove))).toBe(200);
  expect(await getJson(target, "/api/library/activity")).toMatchObject([{ actorUsername: "Deleted user", subject: "New Show" }]);
});

interface AdminAction {
  readonly method: string;
  readonly path: string;
  readonly body?: unknown;
}

/** Every admin-only library operation, each with a body the route would otherwise accept. */
const ADMIN_ACTIONS: readonly AdminAction[] = [
  { method: "GET", path: "/api/users" },
  { method: "POST", path: "/api/users", body: { username: "intruder", isAdmin: true } },
  { method: "POST", path: "/api/users/1" },
  { method: "DELETE", path: "/api/users/1" },
  { method: "PUT", path: "/api/users/1", body: { action: "deactivate" } },
  { method: "POST", path: "/api/media/delete", body: { paths: [EPISODE] } },
  { method: "POST", path: "/api/media/prune-tracks", body: { operations: [{ path: EPISODE, audioIndices: [0], subtitleIndices: [] }] } },
  { method: "POST", path: "/api/media/uploads", body: { fileName: "Example Show - 04.mkv", folder: "Example Show/Season 2", size: 4 } },
  { method: "POST", path: "/api/media/scans", body: { paths: [EPISODE] } },
  { method: "POST", path: "/api/transcodes", body: { path: EPISODE, preset: "compatibility" } },
  { method: "POST", path: "/api/transcodes/bulk", body: { paths: [EPISODE], preset: "compatibility" } },
  { method: "POST", path: `/api/torrents/${"a".repeat(40)}/cancel`, body: { deleteFiles: true } },
  { method: "POST", path: "/api/anilist/link", body: { key: "show:Example Show", id: 5, manualTitle: "Hijacked" } },
  { method: "POST", path: "/api/library/refresh" },
  { method: "POST", path: "/api/library/files/folders", body: { parent: null, name: "Intruder" } },
];

/** Every entry under the media root, with each file's contents. */
async function libraryTree(target: LibraryTestServer): Promise<Readonly<Record<string, string>>> {
  const entries = await readdir(target.media, { recursive: true, withFileTypes: true });
  const tree = await Promise.all(entries.map(async (entry) => {
    const path = join(entry.parentPath, entry.name);
    return [path, entry.isFile() ? await readFile(path, "utf8") : "(folder)"] as const;
  }));
  return Object.fromEntries(tree);
}

/** What an admin can see of the library, users and jobs. */
interface AdminView {
  readonly users: unknown;
  readonly transcodes: unknown;
  readonly activity: unknown;
  readonly metadata: unknown;
  readonly files: Readonly<Record<string, string>>;
}

async function adminView(target: LibraryTestServer): Promise<AdminView> {
  return {
    users: await getJson(target, "/api/users"),
    transcodes: await getJson(target, "/api/transcodes"),
    activity: await getJson(target, "/api/library/activity"),
    metadata: await getJson(target, "/api/metadata"),
    files: await libraryTree(target),
  };
}

test("a viewer is refused every admin library operation and nothing changes", async () => {
  server = await startLibraryTestServer();
  const target = server;
  const viewer = await viewerCookie(target);
  const before = await adminView(target);

  const statuses = await Promise.all(ADMIN_ACTIONS.map(async ({ method, path, body }) => {
    const init = body === undefined ? { method, cookie: viewer } : { method, cookie: viewer, json: body };
    const response = await target.request(path, init);
    return `${method} ${path} -> ${String(response.status)}`;
  }));
  const torrent = new FormData();
  torrent.set("magnet", `magnet:?xt=urn:btih:${"b".repeat(40)}`);
  torrent.set("showFolder", "Example Show");
  const added = await target.request("/api/torrents", { method: "POST", body: torrent, cookie: viewer });

  expect(statuses).toEqual(ADMIN_ACTIONS.map(({ method, path }) => `${method} ${path} -> 403`));
  expect(added.status).toBe(403);
  expect(await adminView(target)).toEqual(before);
});
