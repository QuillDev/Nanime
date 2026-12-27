import { afterEach, beforeEach, expect, test } from "bun:test";
import { getJson, startLibraryTestServer, statusOf, viewerCookie, type LibraryTestServer } from "./testServer.ts";

const EPISODE = "Example Show/Season 1/Example Show - 01.mkv";
const OTHER = "Other Show/Episode 1.mp4";
const PLAYBACK = { rel: EPISODE, position: 35, paused: true, rate: 1 };

interface Seat { readonly memberToken: string; readonly connectionId: string; readonly incarnation: number }
type Change = Readonly<Record<string, string | number | boolean | null | undefined>>;
interface Room { readonly id: string; readonly hostToken: string }
interface Party {
  readonly rel: string | null;
  readonly position: number;
  readonly paused: boolean;
  readonly isHost: boolean;
  readonly generation: number;
  readonly members: number;
  readonly memberList: readonly { readonly id: string; readonly name: string; readonly isHost: boolean; readonly isSelf: boolean }[];
}

let server: LibraryTestServer | null = null;
let viewer = "";

beforeEach(async () => {
  server = await startLibraryTestServer();
  viewer = await viewerCookie(server);
});

afterEach(async () => {
  await server?.close();
  server = null;
});

function target(): LibraryTestServer {
  if (server === null) {
    throw new Error("Test server is not running");
  }
  return server;
}

const seat = (name: string, incarnation = 1, tab = name): Seat => ({ memberToken: name.repeat(43), connectionId: tab.repeat(36), incarnation });

function send(path: string, json: unknown, options: { readonly method?: string; readonly cookie?: string | undefined } = {}): Promise<Response> {
  return target().request(`/api/watch-together${path}`, { method: options.method ?? "POST", json, cookie: options.cookie });
}

async function create(member?: Seat): Promise<Room> {
  const response = await send("", { ...PLAYBACK, member });
  expect(response.status).toBe(200);
  return await response.json() as Room;
}

/** What a member sees, or null once the party refuses them. */
async function present(room: Room, member: Seat, cookie?: string): Promise<Party | null> {
  const response = await send(`/${room.id}/presence`, member, { cookie });
  return response.ok ? await response.json() as Party : null;
}

function play(room: Room, change: Change & Seat, cookie?: string): Promise<number> {
  return statusOf(send(`/${room.id}/party-playback`, { ...PLAYBACK, ...change }, { method: "PUT", cookie }));
}

/** As if nobody had been heard from for `ms`. */
function silence(ms: number, member?: string): void {
  const database = target().database();
  database.query("UPDATE watch_together SET updated_at = updated_at - ?").run(ms);
  if (member !== undefined) {
    database.query("UPDATE watch_together_members SET seen_at = seen_at - ? WHERE id = ?").run(ms, member);
  }
  database.close();
}

test("only the host's own token changes or ends a session, and one left alone for 15 seconds is over", async () => {
  const room = await create();
  const state = (): Promise<Response> => target().request(`/api/watch-together/${room.id}`, { cookie: viewer });
  const shown = await getJson<object>(target(), `/api/watch-together/${room.id}`, viewer);
  expect(shown).toMatchObject({ rel: EPISODE, position: 35 });
  expect(shown).not.toHaveProperty("hostToken");

  const change = (body: Change, cookie?: string): Promise<number> =>
    statusOf(send(`/${room.id}`, { ...PLAYBACK, hostToken: room.hostToken, ...body }, { method: "PUT", cookie }));
  expect(await change({}, viewer)).toBe(403);
  expect(await change({ hostToken: "x".repeat(43) })).toBe(403);
  expect(await change({ rel: "Missing.mkv" })).toBe(404);
  expect(await change({ position: -1 })).toBe(400);
  expect(await change({ rel: OTHER, position: 0 })).toBe(200);
  expect(await getJson<object>(target(), `/api/watch-together/${room.id}`, viewer)).toMatchObject({ rel: OTHER, position: 0 });
  expect(await change({ rel: null })).toBe(200);
  expect(await getJson<object>(target(), `/api/watch-together/${room.id}`, viewer)).toMatchObject({ rel: null });

  expect(await statusOf(send(`/${room.id}`, { hostToken: room.hostToken }, { method: "DELETE", cookie: viewer }))).toBe(403);
  await target().restart();
  expect(await statusOf(state())).toBe(200);
  silence(16_000);
  expect(await statusOf(state())).toBe(410);
  expect(await change({})).toBe(403);
  expect(await statusOf(send("", { ...PLAYBACK, rel: "Missing.mkv" }))).toBe(404);
});

test("a refreshed tab replaces its old one, and leaving hands the party to a guest, paused", async () => {
  const host = seat("a");
  const guest = seat("b");
  const room = await create(host);
  expect(await present(room, host)).toMatchObject({ isHost: true, generation: 1 });
  expect(await present(room, guest, viewer)).toMatchObject({ isHost: false, members: 2 });
  // Someone else's seat can't be taken with another account.
  expect(await present(room, host, viewer)).toBeNull();

  const refreshed = seat("a", 2, "r");
  expect(await present(room, refreshed)).toMatchObject({ isHost: true, generation: 2, members: 2 });
  expect(await present(room, host)).toBeNull();
  expect(await play(room, { ...host, generation: 1 })).toBe(409);
  expect(await statusOf(send(`/${room.id}/end`, { ...host, generation: 1 }))).toBe(403);
  expect(await play(room, { ...refreshed, generation: 2, paused: false })).toBe(200);

  const left = await send(`/${room.id}/leave`, refreshed);
  expect(await left.json()).toEqual({ left: true });
  expect(await present(room, guest, viewer)).toMatchObject({ isHost: true, paused: true, generation: 3 });
  expect(await present(room, refreshed)).toBeNull();
  expect(await play(room, { ...guest, generation: 3, position: 20 }, viewer)).toBe(200);
  expect(await present(room, guest, viewer)).toMatchObject({ position: 20 });
});

test("a host gone for 30 seconds loses the party for good, and a restart keeps the new host", async () => {
  const host = seat("a");
  const guest = seat("b");
  const room = await create(host);
  const before = await present(room, guest, viewer);
  silence(31_000, before?.memberList.find((member) => member.isHost)?.id);
  expect(await present(room, guest, viewer)).toMatchObject({ isHost: true, generation: 2 });
  expect(await play(room, { ...host, generation: 1 })).toBe(409);
  expect(await present(room, host)).toMatchObject({ isHost: false });

  await target().restart("crash");
  expect(await present(room, guest, viewer)).toMatchObject({ isHost: true });
  expect(await statusOf(send(`/${room.id}/end`, { ...host, generation: 2 }))).toBe(403);
  expect(await statusOf(send(`/${room.id}/end`, { ...guest, generation: 2 }, { cookie: viewer }))).toBe(200);
  expect(await present(room, host)).toBeNull();
});

test("only the current host removes members, and a removed tab can't come back", async () => {
  const host = seat("a");
  const guest = seat("b");
  const room = await create(host);
  const seen = await present(room, guest, viewer);
  const list = seen?.memberList ?? [];
  expect(list.map((member) => member.name).toSorted()).toEqual(["admin", "viewer"]);
  const hostId = list.find((member) => member.isHost)?.id;
  const guestId = list.find((member) => member.isSelf)?.id;
  const remove = (member: Seat, body: Change, cookie?: string): Promise<number> =>
    statusOf(send(`/${room.id}/remove`, { ...member, ...body }, { cookie }));
  expect(await remove(guest, { memberId: hostId, generation: 1 }, viewer)).toBe(403);
  expect(await remove(host, { memberId: hostId, generation: 1 })).toBe(403);
  expect(await remove(host, { memberId: guestId, generation: 2 })).toBe(403);
  expect(await remove(host, { memberId: guestId, generation: 1 })).toBe(200);
  expect(await present(room, guest, viewer)).toBeNull();
  expect(await present(room, seat("b", 2, "z"), viewer)).toBeNull();
  expect(await present(room, host)).toMatchObject({ members: 1 });
});
