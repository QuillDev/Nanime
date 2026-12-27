/** ASS subtitles as they were written, and the fonts packed with the video that they use. */
import { mkdtemp, readFile, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { probeStreams } from "./ffprobe.ts";
import { fontNames } from "./fontNames.ts";
import { sidecarSubtitlePaths, subtitleTracks } from "./subtitles.ts";

const STYLED_CODECS = new Set(["ass", "ssa"]);
const CACHED = { "cache-control": "private, max-age=604800" };

async function styledSubtitle(abs: string, index: number): Promise<string | null> {
  const tracks = await subtitleTracks(abs);
  const track = tracks.find((candidate) => candidate.index === index);
  if (track === undefined || !STYLED_CODECS.has(track.codec)) {
    return null;
  }
  const [sidecar] = await sidecarSubtitlePaths(abs, new Set([index]));
  const proc = Bun.spawn([
    "ffmpeg", "-nostdin", "-hide_banner", "-loglevel", "error", "-i", sidecar ?? abs,
    "-map", sidecar === undefined ? `0:${String(index)}` : "0:0", "-c", "copy", "-f", "ass", "pipe:1",
  ], { stdout: "pipe", stderr: "ignore" });
  const text = await new Response(proc.stdout).text();
  return await proc.exited === 0 ? text : null;
}

function usedFonts(subtitle: string): ReadonlySet<string> {
  const named = [...subtitle.matchAll(/^Style:[^,]*,(?<font>[^,]*)/gmu), ...subtitle.matchAll(/\\fn(?<font>[^\\}]*)/gu)];
  return new Set(named.map((match) => (match.groups?.["font"] ?? "").trim().replace(/^@/u, "").toLowerCase()));
}

async function attachmentIndexes(abs: string): Promise<readonly number[]> {
  const streams = await probeStreams({ input: abs, selectStreams: "t", showEntries: "stream=index" });
  return streams.flatMap(({ index }) => typeof index === "number" ? [index] : []);
}

/** Reads attachments by number. Their own file names come from the video, so they never become paths here. */
async function readAttachments(abs: string, indexes: readonly number[]): Promise<ReadonlyMap<number, Buffer>> {
  const directory = await mkdtemp(join(tmpdir(), "nanime-fonts-"));
  try {
    const dumps = indexes.flatMap((index) => [`-dump_attachment:${String(index)}`, join(directory, String(index))]);
    // With nothing to encode, ffmpeg exits with an error after writing them.
    await Bun.spawn(["ffmpeg", "-nostdin", "-hide_banner", "-loglevel", "error", ...dumps, "-i", abs], { stdout: "ignore", stderr: "ignore" }).exited;
    const files = await Promise.all(indexes.map(async (index) => ({ index, bytes: await readFile(join(directory, String(index))).catch(() => null) })));
    return new Map(files.flatMap(({ index, bytes }) => bytes === null ? [] : [[index, bytes] as const]));
  } finally {
    await rm(directory, { recursive: true, force: true });
  }
}

async function fontListResponse(abs: string, index: number): Promise<Response> {
  const subtitle = await styledSubtitle(abs, index);
  if (subtitle === null) {
    return new Response("Styled subtitles not found", { status: 404 });
  }
  const used = usedFonts(subtitle);
  const attachments = await readAttachments(abs, await attachmentIndexes(abs));
  return Response.json([...attachments].flatMap(([font, bytes]) => [...fontNames(bytes)].some((name) => used.has(name)) ? [font] : []));
}

async function fontResponse(abs: string, index: number): Promise<Response> {
  const indexes = await attachmentIndexes(abs);
  const fonts = await readAttachments(abs, indexes.filter((known) => known === index));
  const bytes = fonts.get(index);
  return bytes === undefined || fontNames(bytes).size === 0
    ? new Response("Font not found", { status: 404 })
    : new Response(new Uint8Array(bytes), { headers: { ...CACHED, "content-type": "font/sfnt" } });
}

/** `/subtitle/styled` and `/subtitle/fonts` take a subtitle's index. `/subtitle/font` takes one from that list. */
export async function styledSubtitleResponse(abs: string, pathname: string, index: number): Promise<Response> {
  if (!Number.isInteger(index)) {
    return new Response("Bad request", { status: 400 });
  }
  if (pathname === "/subtitle/fonts") {
    return fontListResponse(abs, index);
  }
  if (pathname === "/subtitle/font") {
    return fontResponse(abs, index);
  }
  const text = pathname === "/subtitle/styled" ? await styledSubtitle(abs, index) : null;
  return text === null
    ? new Response("Styled subtitles not found", { status: 404 })
    : new Response(text, { headers: { "cache-control": "private, no-cache", "content-type": "text/x-ssa; charset=utf-8" } });
}
