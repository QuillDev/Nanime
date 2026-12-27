import { afterEach, expect, test } from "bun:test";
import { mkdir, rm, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { shimTools, temporaryDirectory } from "./testProcess.ts";
import { startLibraryTestServer, type LibraryTestServer } from "./testServer.ts";

const PLAYS = String.raw`printf '%s\n' '{"streams":[{"codec_name":"h264","pix_fmt":"yuv420p"}],"format":{"tags":{}}}'`;
let server: LibraryTestServer | null = null;
let directory = "";

afterEach(async () => {
  await server?.close();
  server = null;
  await rm(directory, { recursive: true, force: true });
});

/** A server over videos named `names`, with a stand-in ffprobe that runs `script`. */
async function start(names: readonly string[], script: (directory: string) => string, env: Readonly<Record<string, string>> = {}): Promise<LibraryTestServer> {
  directory = await temporaryDirectory("nanime-readiness-");
  const path = await shimTools(directory, { ffprobe: script(directory) });
  server = await startLibraryTestServer(async (media) => {
    await mkdir(media, { recursive: true });
    await Promise.all(names.map((name) => writeFile(join(media, name), "stub")));
  }, { env: { ...env, PATH: path } });
  return server;
}

async function ready(target: LibraryTestServer, paths: readonly string[]): Promise<readonly boolean[]> {
  const response = await target.request("/api/playback-readiness", { method: "POST", json: { paths } });
  expect(response.status).toBe(200);
  const { items } = await response.json() as { readonly items: readonly { readonly ready: boolean }[] };
  return items.map((item) => item.ready);
}

async function lines(name: string): Promise<readonly string[]> {
  const text = await Bun.file(join(directory, name)).text();
  return text.trim().split("\n");
}

const names = (prefix: string, count: number): readonly string[] => Array.from({ length: count }, (_, index) => `${prefix}-${String(index)}.mkv`);

test("a video that couldn't be read is left alone for a while, then tried again", async () => {
  const target = await start(["episode.mkv"], (at) => `echo call >> ${at}/calls\n[ "$(wc -l < ${at}/calls)" -gt 1 ] || exit 1\n${PLAYS}`, { NANIME_PROBE_FAILURE_TTL_MS: "1500" });
  expect(await ready(target, ["episode.mkv"])).toEqual([false]);
  expect(await ready(target, ["episode.mkv"])).toEqual([false]);
  expect(await lines("calls")).toHaveLength(1);
  await Bun.sleep(1600);
  expect(await ready(target, ["episode.mkv"])).toEqual([true]);
  expect(await lines("calls")).toHaveLength(2);
}, 30_000);

test("a whole season is read a few videos at a time, and pressing play doesn't wait for the rest", async () => {
  const season = names("batch", 16);
  const target = await start([...season, "wanted.mkv"], (at) => [
    `mkdir -p ${at}/active`, `: > ${at}/active/$$`, `ls ${at}/active | wc -l >> ${at}/counts`,
    'for target in "$@"; do :; done', `basename "$target" >> ${at}/order`, "sleep 0.2", `rm -f ${at}/active/$$`, PLAYS,
  ].join("\n"));
  const batch = ready(target, season);
  await Bun.sleep(100);
  expect(await ready(target, ["wanted.mkv"])).toEqual([true]);
  expect(await batch).toEqual(season.map(() => true));
  const counts = await lines("counts");
  expect(Math.max(...counts.map(Number))).toBeLessThanOrEqual(4);
  const order = await lines("order");
  expect(order.indexOf("wanted.mkv")).toBeLessThanOrEqual(7);
}, 30_000);

test("a reader that hangs is stopped, and other videos still play", async () => {
  const hung = names("hung", 4);
  const target = await start([...hung, "healthy.mkv"], () => `for target in "$@"; do :; done\ncase "$target" in *hung-*) exec sleep 20 ;; esac\n${PLAYS}`, { NANIME_PROBE_TIMEOUT_MS: "300" });
  const waiting = ready(target, hung);
  expect(await ready(target, ["healthy.mkv"])).toEqual([true]);
  expect(await waiting).toEqual(hung.map(() => false));
}, 15_000);
