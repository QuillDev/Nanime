// What happens when two things want the same part of the library at once.
import { afterEach, expect, test } from "bun:test";
import { mkdir, readFile, rm, symlink, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { makeClip, probeStreams } from "./testMedia.ts";
import { shimTools, temporaryDirectory, waitUntil } from "./testProcess.ts";
import { getJson, idAt, operationStatus, reference, startLibraryTestServer, statusOf, type LibraryTestServer } from "./testServer.ts";

const EPISODE = "Show/episode.mkv";
const HASH = "ab".repeat(20);
let server: LibraryTestServer | null = null;
let directory = "";

afterEach(async () => {
  await server?.close();
  server = null;
  if (directory !== "") {
    await rm(directory, { recursive: true, force: true });
    directory = "";
  }
});

const missing = (path: string): Promise<boolean> => Bun.file(path).exists().then((exists) => !exists);

/** One real episode with two audio tracks. While `hold-ffmpeg` or `hold-ffprobe` exists, that tool waits and notes itself in `held-…`. */
async function start(env: Readonly<Record<string, string>> = {}): Promise<LibraryTestServer> {
  directory = await temporaryDirectory("nanime-writers-");
  const held = (name: string): string => `while [ -e ${directory}/hold-${name} ]; do : > ${directory}/held-${name}; sleep 0.05; done\nexec ${Bun.which(name) ?? name} "$@"`;
  const path = await shimTools(directory, { ffmpeg: held("ffmpeg"), ffprobe: held("ffprobe") });
  server = await startLibraryTestServer(async (media) => {
    await mkdir(join(media, "Show"), { recursive: true });
    await makeClip(join(media, EPISODE), { seconds: 2, audio: ["jpn", "eng"] });
  }, { env: { ...env, PATH: path } });
  return server;
}

const hold = (tool: string): Promise<void> => writeFile(join(directory, `hold-${tool}`), "");
const release = (tool: string): Promise<void> => rm(join(directory, `hold-${tool}`), { force: true });
const untilHeld = (tool: string): Promise<true> => waitUntil(`${tool} to start`, async () => await missing(join(directory, `held-${tool}`)) ? undefined : true);

const post = (target: LibraryTestServer, path: string, json: unknown): Promise<Response> => target.request(path, { method: "POST", json });
const remove = (target: LibraryTestServer, path = EPISODE): Promise<number> => statusOf(post(target, "/api/media/delete", { paths: [path] }));
const rename = async (target: LibraryTestServer, name = "renamed.mkv"): Promise<number> => await operationStatus(target, "rename", { item: await reference(target, EPISODE), name });

function subtitle(target: LibraryTestServer, path = EPISODE): Promise<Response> {
  const form = new FormData();
  form.set("path", path);
  form.set("offsetSeconds", "0");
  form.set("subtitle", new File(["1\n00:00:00,000 --> 00:00:01,000\nHello\n"], "English.srt"));
  return target.request("/api/subtitles", { method: "POST", body: form });
}

/** Every request that would change or read `path` for a while. */
function writers(target: LibraryTestServer, path: string): Promise<readonly number[]> {
  return Promise.all([
    remove(target, path),
    statusOf(target.request("/api/audio-tracks", { method: "DELETE", json: { path, index: 1 } })),
    statusOf(post(target, "/api/media/prune-tracks", { operations: [{ path, audioIndices: [1], subtitleIndices: [] }] })),
    statusOf(subtitle(target, path)),
    statusOf(post(target, "/api/offline-media", { path })),
    statusOf(post(target, "/api/transcodes", { path, preset: "compatibility" })),
    statusOf(post(target, "/api/transcodes/bulk", { paths: [path], preset: "compatibility" })),
  ]);
}

function count(target: LibraryTestServer, table: string): number {
  const database = target.database();
  try {
    return database.query<{ readonly n: number }, []>(`SELECT count(*) AS n FROM ${table}`).get()?.n ?? -1;
  } finally {
    database.close();
  }
}

test("an interrupted operation keeps every writer out of the places it touched, and an unreadable record keeps them out of everything", async () => {
  const target = await start();
  await mkdir(join(target.media, "Elsewhere"));
  const database = target.database();
  const record = (steps: string): void => {
    database.query("INSERT OR REPLACE INTO library_file_operations (id, kind, status, actor_user_id, actor_username, steps, created_at, updated_at) VALUES ('stuck', 'move', 'recovery-required', 1, 'admin', ?, 1, 1)").run(steps);
  };
  const upload = (folder: string): Promise<Response> => post(target, "/api/media/uploads", { folder, fileName: "new.mkv", size: 8 });
  record(JSON.stringify([{ kind: "move-folder", from: "Show", to: "Moved", id: "x" }]));
  expect(await writers(target, EPISODE)).toEqual([423, 423, 423, 423, 423, 423, 423]);
  expect(await statusOf(upload("Show/New"))).toBe(423);
  expect(await statusOf(upload("Moved"))).toBe(423);
  expect(await statusOf(post(target, "/api/downloads", { showFolder: "Show", items: [{ kind: "torrent", magnet: `magnet:?xt=urn:btih:${HASH}` }] }))).toBe(423);
  expect(target.qbittorrent.torrents()).toEqual([]);
  expect([count(target, "transcode_jobs"), count(target, "offline_media_artifacts"), count(target, "library_torrent_additions")]).toEqual([0, 0, 0]);
  expect(await missing(join(target.media, "Show/New"))).toBe(true);
  expect(await statusOf(upload("Elsewhere"))).toBe(200);
  for (const broken of ["not-json", "null", "[]", '[{"kind":"mkdir","from":null,"to":"../escape"}]']) {
    record(broken);
    expect(await statusOf(upload("Another"))).toBe(423);
  }
  database.close();
}, 60_000);

test("other spellings of a path and links to it are refused by every writer", async () => {
  const target = await start();
  const before = await readFile(join(target.media, EPISODE));
  await symlink(join(target.media, "Show"), join(target.media, "Alias"));
  for (const path of ["Show/./episode.mkv", "Show/../Show/episode.mkv", join(target.media, EPISODE), "Alias/episode.mkv"]) {
    const statuses = await writers(target, path);
    expect(statuses.every((status) => status >= 400 && status < 500)).toBe(true);
  }
  expect([count(target, "transcode_jobs"), count(target, "offline_media_artifacts")]).toEqual([0, 0]);
  expect(await readFile(join(target.media, EPISODE))).toEqual(before);
}, 60_000);

test("an upload keeps its folder until it finishes", async () => {
  const target = await start();
  const started = await post(target, "/api/media/uploads", { folder: "Show", fileName: "uploaded.mkv", size: 8 });
  const { id } = await started.json() as { readonly id: string };
  const renameShow = async (): Promise<number> => await operationStatus(target, "rename", { item: { path: "Show", id: await idAt(target, "Show") }, name: "Renamed" });
  expect(await renameShow()).toBe(423);
  const form = new FormData();
  form.set("offset", "0");
  form.set("chunk", new File(["uploaded"], "chunk"));
  expect(await statusOf(target.request(`/api/media/uploads/${id}`, { method: "POST", body: form }))).toBe(200);
  expect(await statusOf(post(target, `/api/media/uploads/${id}/complete`, {}))).toBe(200);
  expect(await renameShow()).toBe(200);
  expect(await readFile(join(target.media, "Renamed/uploaded.mkv"), "utf8")).toBe("uploaded");
}, 60_000);

test("removing a track holds the episode while it is rewritten, and removes only that track", async () => {
  const target = await start();
  expect(await statusOf(subtitle(target))).toBe(200);
  await hold("ffmpeg");
  const pruning = post(target, "/api/media/prune-tracks", { operations: [{ path: EPISODE, audioIndices: [1], subtitleIndices: [-1] }] });
  await untilHeld("ffmpeg");
  expect(await rename(target)).toBe(423);
  expect(await remove(target)).toBe(423);
  await release("ffmpeg");
  expect(await statusOf(pruning)).toBe(200);
  const streams = await probeStreams(join(target.media, EPISODE));
  expect(streams.map((stream) => stream.tags?.language ?? stream.codec_type)).toEqual(["video", "eng"]);
  expect(await missing(join(target.media, "Show/episode.English.srt"))).toBe(true);
  expect(await rename(target)).toBe(200);
}, 60_000);

test("a cancelled transcode keeps its video until the encoder has gone, then leaves nothing behind", async () => {
  const target = await start();
  await hold("ffmpeg");
  const queued = await post(target, "/api/transcodes", { path: EPISODE, preset: "compatibility" });
  expect(queued.status).toBe(201);
  const { id } = await queued.json() as { readonly id: string };
  await untilHeld("ffmpeg");
  expect(await rename(target)).toBe(423);
  expect(await remove(target)).toBe(423);
  expect(await statusOf(target.request(`/api/transcodes/${id}/cancel`, { method: "POST" }))).toBe(200);
  await waitUntil("the video to be free", async () => await rename(target) === 200 ? true : undefined);
  const jobs = await getJson<readonly { readonly status: string }[]>(target, "/api/transcodes");
  expect(jobs.map((job) => job.status)).toEqual(["cancelled"]);
  await release("ffmpeg");
  expect(await Array.fromAsync(new Bun.Glob("*.mkv").scan({ cwd: join(target.media, ".nanime-transcodes"), dot: true }))).toEqual([]);
  expect(await statusOf(target.request(`/api/transcodes/${id}`, { method: "DELETE" }))).toBe(204);
}, 60_000);

test("a finished transcode can take its original's place, detaching the torrent first", async () => {
  const target = await start();
  await post(target, "/api/transcodes", { path: EPISODE, preset: "compatibility" });
  const job = await waitUntil("the transcode", async () => {
    const [first] = await getJson<readonly { readonly id: string; readonly status: string }[]>(target, "/api/transcodes");
    return first?.status === "complete" ? first : undefined;
  });
  target.qbittorrent.setTorrents([{ hash: HASH, name: "Episode", content: join(target.media, EPISODE), progress: 1 }]);
  const promoted = await target.request(`/api/transcodes/${job.id}/original`, { method: "DELETE" });
  expect(promoted.status).toBe(200);
  expect(target.qbittorrent.torrents()).toEqual([]);
  expect(await missing(join(target.media, EPISODE))).toBe(true);
  const streams = await probeStreams(join(target.media, "Show/episode.compatibility.mkv"));
  expect(streams.map((stream) => stream.codec_name)).toEqual(["h264", "aac", "aac"]);
  expect(await statusOf(target.request(`/api/transcodes/${job.id}`, { method: "DELETE" }))).toBe(409);
}, 60_000);

test("an offline copy holds its video until it is ready", async () => {
  const target = await start();
  await hold("ffmpeg");
  const asked = await post(target, "/api/offline-media", { path: EPISODE });
  expect(asked.status).toBe(202);
  const { id } = await asked.json() as { readonly id: string };
  await untilHeld("ffmpeg");
  expect(await rename(target)).toBe(423);
  expect(await remove(target)).toBe(423);
  await release("ffmpeg");
  await waitUntil("the video to be free", async () => await rename(target) === 200 ? true : undefined);
  expect(await statusOf(target.request(`/offline-media/${id}/media`))).toBe(200);
}, 60_000);

test("deleting an episode detaches the torrent that seeds it, even through a link", async () => {
  const target = await start();
  await symlink(join(target.media, "Show"), join(target.media, "Alias"));
  target.qbittorrent.setTorrents([{ hash: HASH, name: "Seeding", content: join(target.media, "Alias/episode.mkv"), progress: 1 }]);
  target.qbittorrent.setReachable(false);
  expect(await remove(target)).toBe(502);
  expect(await missing(join(target.media, EPISODE))).toBe(false);
  target.qbittorrent.setReachable(true);
  expect(await remove(target)).toBe(200);
  expect(target.qbittorrent.torrents()).toEqual([]);
  expect(await missing(join(target.media, EPISODE))).toBe(true);
}, 60_000);

test("progress still saves for an episode whose torrent is seeding", async () => {
  const target = await start();
  target.qbittorrent.setTorrents([{ hash: HASH, name: "Seeding", content: join(target.media, "Show"), progress: 1 }]);
  expect(await rename(target)).toBe(423);
  const saved = await target.request("/api/progress", { method: "PUT", json: { rel: EPISODE, position: 300, duration: 1440, completed: false } });
  expect(saved.status).toBe(200);
}, 60_000);

test("a torrent qBittorrent hasn't listed yet holds its whole folder, across a restart, until it is seen", async () => {
  const target = await start({ NANIME_TORRENT_RECONCILE_MS: "100" });
  target.qbittorrent.setListed(false);
  const magnet = `magnet:?xt=urn:btih:${HASH}&dn=New%20Season`;
  expect(await statusOf(post(target, "/api/downloads", { showFolder: "Show", items: [{ kind: "torrent", magnet }] }))).toBe(502);
  expect(await rename(target)).toBe(423);
  await target.restart("crash");
  expect(await rename(target)).toBe(423);
  target.qbittorrent.setListed(true);
  await waitUntil("the folder to be free", async () => await rename(target) === 200 ? true : undefined);
  target.qbittorrent.setTorrents([]);
}, 60_000);
