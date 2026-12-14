import { afterEach, expect, test } from "bun:test";
import { mkdir, readFile, rename, writeFile } from "node:fs/promises";
import { dirname, join } from "node:path";
import { fixtureMapping, getJson, startLibraryTestServer, statusOf, viewerCookie, type LibraryTestServer } from "./libraryFilesTestServer.ts";
import { withFakeUpstream } from "./testFetch.ts";
import { fetchTvmaze } from "./tvmaze.ts";

const RELEASE = "[Group] Fixture Title (Season 02) [1080p]";
let server: LibraryTestServer | null = null;

afterEach(async () => {
  await server?.close();
  server = null;
});

async function writeTree(media: string, files: Readonly<Record<string, string>>): Promise<void> {
  for (const [path, contents] of Object.entries(files)) {
    const abs = join(media, ...path.split("/"));
    await mkdir(dirname(abs), { recursive: true });
    await writeFile(abs, contents);
  }
}

async function fileText(target: LibraryTestServer, path: string): Promise<string> {
  return await readFile(join(target.media, ...path.split("/")), "utf8");
}

type Metadata = Readonly<Record<string, { readonly id: number; readonly title: { readonly english: string | null } }>>;

test("viewers see renames, new episodes and mapping changes on the next catalog check", async () => {
  server = await startLibraryTestServer((media) => writeTree(media, { "Fixture/Old.mkv": "one" }));
  const target = server;
  const cookie = await viewerCookie(target);
  const path = "/api/library/catalog";
  const check = (since = "") => getJson<{
    readonly revision: string;
    readonly entries?: readonly { readonly rel: string }[];
    readonly metadata?: Metadata;
    readonly progress?: readonly { readonly rel: string }[];
  }>(target, `${path}?since=${since}`, cookie);
  expect(await statusOf(target.request(path, { cookie: null }))).toBe(401);
  const first = await check();
  expect(first.entries?.map((entry) => entry.rel)).toEqual(["Fixture/Old.mkv"]);
  expect(await check(first.revision)).toEqual({ revision: first.revision });

  await rename(join(target.media, "Fixture/Old.mkv"), join(target.media, "Fixture/New.mkv"));
  const renamed = await check(first.revision);
  expect(renamed.entries?.map((entry) => entry.rel)).toEqual(["Fixture/New.mkv"]);
  await writeTree(target.media, {
    "Fixture/Next.mkv": "two",
    "New Show/Pilot.mp4": "pilot",
    "New Show/nanime.json": JSON.stringify({ version: 1, show: { provider: "anilist", id: 42, title: "New Show" } }),
  });
  const added = await check(renamed.revision);
  expect(added.entries?.map((entry) => entry.rel)).toEqual(["Fixture/New.mkv", "Fixture/Next.mkv", "New Show/Pilot.mp4"]);
  expect(added.metadata?.["show:New Show"]?.id).toBe(42);
  const watched = "/api/progress/watched";
  expect(await statusOf(target.request(watched, { method: "POST", json: { rel: "Fixture/New.mkv", watched: true } }))).toBe(200);
  expect(await statusOf(target.request(watched, { method: "POST", cookie, json: { rel: "Fixture/Next.mkv", watched: true } }))).toBe(200);
  await writeTree(target.media, {
    "New Show/nanime.json": JSON.stringify({ version: 1, show: { provider: "anilist", id: 43, title: "Corrected" } }),
  });
  const corrected = await check(added.revision);
  expect(corrected.metadata?.["show:New Show"]?.title.english).toBe("Corrected");
  expect(corrected.progress?.map((item) => item.rel)).toEqual(["Fixture/Next.mkv"]);
});

test("stored mappings move into the folders' nanime.json once, and the files decide from then on", async () => {
  const keptFile = `${JSON.stringify({ version: 1, show: { provider: "anilist", id: 99, title: "Kept by file" } }, null, 2)}\n`;
  server = await startLibraryTestServer((media) => writeTree(media, {
    [`${RELEASE}/Fixture Title - 01.mkv`]: "episode",
    "Kept Show/Kept Show - 01.mkv": "episode",
    "Kept Show/nanime.json": keptFile,
    "Jikan Show/Jikan Show - 01.mkv": "episode",
  }));
  const target = server;
  const database = target.database();
  try {
    const insert = database.query("INSERT INTO media_metadata (key, payload, updated_at) VALUES (?, ?, 1)");
    insert.run("show:Fixture Title", fixtureMapping("Fixture Title", 21));
    insert.run("season:Fixture Title / Season 2", fixtureMapping("Fixture Title Season 2", 22));
    insert.run("show:Kept Show", fixtureMapping("Kept Show from the database", 23));
    insert.run("show:Gone Show", fixtureMapping("Gone Show", 24));
    // Jikan is no longer a provider: its old mappings are dropped, not turned into AniList matches.
    insert.run("show:Jikan Show", fixtureMapping("Jikan Show", 25, "jikan"));
  } finally {
    database.close();
  }

  const migrated = await getJson<Metadata>(target, "/api/metadata");
  expect(Object.keys(migrated).toSorted()).toEqual(["season:Fixture Title / Season 2", "show:Fixture Title", "show:Kept Show"]);
  expect(migrated["show:Fixture Title"]?.title.english).toBe("Fixture Title");
  expect(migrated["season:Fixture Title / Season 2"]?.title.english).toBe("Fixture Title Season 2");
  expect(migrated["show:Kept Show"]?.title.english).toBe("Kept by file");
  expect(await fileText(target, `${RELEASE}/nanime.json`)).toBe(`{
  "version": 1,
  "show": {
    "provider": "anilist",
    "id": 21
  },
  "season": {
    "provider": "anilist",
    "id": 22
  }
}
`);
  expect(await fileText(target, "Kept Show/nanime.json")).toBe(keptFile);
  expect(await Bun.file(join(target.media, "Jikan Show", "nanime.json")).exists()).toBe(false);

  // A hand edit wins over everything the database still holds.
  await writeFile(join(target.media, RELEASE, "nanime.json"), JSON.stringify({ version: 1, show: { provider: "anilist", id: 31, title: "Edited by hand" } }));
  const edited = await getJson<Metadata>(target, "/api/metadata");
  expect(edited["show:Fixture Title"]).toMatchObject({ id: 31, title: { english: "Edited by hand" } });
  expect(edited["season:Fixture Title / Season 2"]).toBeUndefined();
});

test("an unreadable nanime.json leaves only its own folder unmatched", async () => {
  server = await startLibraryTestServer((media) => writeTree(media, {
    "Broken Show/Broken Show - 01.mkv": "episode",
    "Broken Show/nanime.json": "{ not json",
    "Jikan Show/Jikan Show - 01.mkv": "episode",
    "Jikan Show/nanime.json": JSON.stringify({ version: 1, show: { provider: "jikan", id: 5 } }),
    "Fine Show/Fine Show - 01.mkv": "episode",
    "Fine Show/nanime.json": JSON.stringify({ version: 1, show: { provider: "anilist", id: 7, title: "Fine Show" } }),
  }));
  const metadata = await getJson<Metadata>(server, "/api/metadata");
  expect(Object.keys(metadata)).toEqual(["show:Fine Show"]);
  expect(server.log()).toContain("Ignoring nanime.json in “Broken Show”");
});

test("a show cached with TVmaze episodes by an older version still loads, without them", async () => {
  server = await startLibraryTestServer((media) => writeTree(media, {
    "Cached Show/Cached Show - 01.mkv": "episode",
    "Cached Show/nanime.json": JSON.stringify({ version: 1, show: { provider: "anilist", id: 41 } }),
  }));
  const database = server.database();
  try {
    const payload = { ...JSON.parse(fixtureMapping("Cached Show", 41)), tvmaze: { id: 9, episodes: [] }, tvmazeCheckedAt: 1 };
    database.query("INSERT INTO metadata_cache (ref, payload, updated_at) VALUES (?, ?, 1)").run("show|anilist:41", JSON.stringify(payload));
  } finally {
    database.close();
  }
  const metadata = await getJson<Metadata>(server, "/api/metadata");
  expect(metadata["show:Cached Show"]).toMatchObject({ id: 41, title: { english: "Cached Show" } });
  expect(Object.keys(metadata["show:Cached Show"] ?? {})).not.toContain("tvmaze");
});

test("linking a show writes every release folder that shares its card, and records the change", async () => {
  server = await startLibraryTestServer((media) => writeTree(media, {
    "[Group] Shared Show (Season 01)/Shared Show - 01.mkv": "episode",
    "[Other] Shared Show (Season 02)/Shared Show - 01.mkv": "episode",
  }));
  const target = server;
  const link = await target.request("/api/anilist/link", { method: "POST", json: { key: "show:Shared Show", id: 41, manualTitle: "Shared Show" } });
  expect(link.status).toBe(200);
  const files = await Promise.all(["[Group] Shared Show (Season 01)", "[Other] Shared Show (Season 02)"].map((folder) => fileText(target, `${folder}/nanime.json`)));
  expect(files.map((text) => JSON.parse(text) as unknown)).toEqual([0, 1].map(() => ({ version: 1, show: { provider: "anilist", id: 41, title: "Shared Show" } })));
  const activity = await getJson<readonly { readonly action: string; readonly subject: string }[]>(target, "/api/library/activity");
  expect(activity.map((event) => [event.action, event.subject])).toEqual([["mapping-updated", "show:Shared Show"]]);

  const linked = await getJson<Metadata>(target, "/api/metadata");
  expect(linked["show:Shared Show"]).toMatchObject({ id: 41, title: { english: "Shared Show" } });

  const relink = (body: { readonly key?: string; readonly id?: number; readonly manualTitle?: string }): Promise<number> => statusOf(target.request("/api/anilist/link", {
    method: "POST", json: { key: "show:Shared Show", id: 41, manualTitle: "Shared Show", ...body },
  }));
  expect(await relink({ key: "show:Not In Library" })).toBe(404);
  expect(await relink({ manualTitle: "   " })).toBe(400);
  expect(await relink({ id: 0 })).toBe(400);
  const rejected = await getJson<readonly unknown[]>(target, "/api/library/activity");
  expect(rejected).toHaveLength(1);

  expect(await relink({ manualTitle: "Shared Show (Renamed)" })).toBe(200);
  const relinked = await fileText(target, "[Group] Shared Show (Season 01)/nanime.json");
  expect(JSON.parse(relinked)).toEqual({ version: 1, show: { provider: "anilist", id: 41, title: "Shared Show (Renamed)" } });
  const history = await getJson<readonly { readonly action: string }[]>(target, "/api/library/activity");
  expect(history.map((event) => event.action)).toEqual(["mapping-updated", "mapping-updated"]);
});

test("re-reads nanime.json after same-length hand edits or deletion and reflects direct cache updates", async () => {
  server = await startLibraryTestServer((media) => writeTree(media, {
    "Edit Show/Edit Show - 01.mkv": "episode",
    "Edit Show/nanime.json": JSON.stringify({ version: 1, show: { provider: "anilist", id: 51, title: "Title A" } }),
  }));
  const target = server;
  const first = await getJson<Metadata>(target, "/api/metadata");
  expect(first["show:Edit Show"]).toMatchObject({ id: 51, title: { english: "Title A" } });

  // Same-length in-place edit must invalidate the folder metadata cache immediately.
  await writeFile(
    join(target.media, "Edit Show", "nanime.json"),
    JSON.stringify({ version: 1, show: { provider: "anilist", id: 52, title: "Title B" } }),
  );
  const edited = await getJson<Metadata>(target, "/api/metadata");
  expect(edited["show:Edit Show"]).toMatchObject({ id: 52, title: { english: "Title B" } });

  // Direct SQLite cache update for a non-manual match must not serve stale parsed payloads.
  await writeFile(
    join(target.media, "Edit Show", "nanime.json"),
    JSON.stringify({ version: 1, show: { provider: "anilist", id: 53 } }),
  );
  const database = target.database();
  try {
    database.query("INSERT OR REPLACE INTO metadata_cache (ref, payload, updated_at) VALUES (?, ?, 1)")
      .run("show|anilist:53", fixtureMapping("Cached One", 53));
  } finally {
    database.close();
  }
  const cachedFirst = await getJson<Metadata>(target, "/api/metadata");
  expect(cachedFirst["show:Edit Show"]?.title.english).toBe("Cached One");

  const databaseAgain = target.database();
  try {
    databaseAgain.query("INSERT OR REPLACE INTO metadata_cache (ref, payload, updated_at) VALUES (?, ?, 1)")
      .run("show|anilist:53", fixtureMapping("Cached Two", 53));
  } finally {
    databaseAgain.close();
  }
  const cachedSecond = await getJson<Metadata>(target, "/api/metadata");
  expect(cachedSecond["show:Edit Show"]?.title.english).toBe("Cached Two");

  // Deleting nanime.json clears the match on the next load.
  await Bun.file(join(target.media, "Edit Show", "nanime.json")).delete();
  const removed = await getJson<Metadata>(target, "/api/metadata");
  expect(removed["show:Edit Show"]).toBeUndefined();
});

test("a TVmaze match with unclassified artwork keeps its backdrop and both season premieres without AniList sync", async () => {
  server = await startLibraryTestServer((media) => writeTree(media, {
    "Night Line/S01E01.mkv": "first",
    "Night Line/S02E01.mkv": "second",
    "Night Line/nanime.json": JSON.stringify({ version: 1, show: { provider: "tvmaze", id: 41 } }),
  }));
  const backdrop = "https://static.tvmaze.com/background.jpg";
  const show = {
    id: 41, name: "Night Line", url: "https://www.tvmaze.com/shows/41/night-line",
    image: null, summary: null, premiered: null, genres: [], type: "Scripted", status: "Ended",
    averageRuntime: null, rating: { average: null },
    _embedded: {
      episodes: [
        { season: 1, number: 1, name: "Departure", image: null },
        { season: 2, number: 1, name: "Arrival", image: null },
      ],
      images: [
        { type: null, main: true, resolutions: { original: { url: "https://static.tvmaze.com/legacy.jpg" } } },
        { type: "background", main: false, resolutions: { original: { url: backdrop } } },
      ],
    },
  };
  const payload = await withFakeUpstream(() => Response.json(show), () => fetchTvmaze(41));
  const database = server.database();
  try {
    database.query("INSERT INTO metadata_cache (ref, payload, updated_at) VALUES (?, ?, 1)").run("show|tvmaze:41", JSON.stringify(payload));
  } finally {
    database.close();
  }
  const metadata = await getJson<Metadata>(server, "/api/metadata");
  expect(metadata["show:Night Line"]).toMatchObject({
    provider: "tvmaze", anilistId: null, bannerImage: backdrop,
    streamingEpisodes: [
      { season: 1, title: "Episode 1 - Departure" },
      { season: 2, title: "Episode 1 - Arrival" },
    ],
  });
});
