/** Draws ASS subtitles over the video with their own fonts, colours and places. */
import Renderer from "jassub";
import { z } from "zod";

interface Track { readonly rel: string; readonly index: number }
interface Wanted extends Track {
  readonly signal: AbortSignal;
  /** Where the video element's clock starts in the whole episode. */
  readonly offset: number;
  readonly video: HTMLVideoElement;
}

function address(kind: string, rel: string, index: number): string {
  return new URL(`/subtitle/${kind}?path=${encodeURIComponent(rel)}&index=${String(index)}`, location.href).href;
}

interface Loaded { readonly subContent: string; readonly fonts: string[] }
async function load({ rel, index }: Track): Promise<Loaded | null> {
  const [subtitle, fonts] = await Promise.all([
    fetch(address("styled", rel, index)), fetch(address("fonts", rel, index)),
  ]);
  if (!subtitle.ok) {
    return null;
  }
  const used = fonts.ok ? z.array(z.int32()).parse(await fonts.json()) : [];
  return { subContent: await subtitle.text(), fonts: used.map((font) => address("font", rel, font)) };
}

let last: { readonly key: string; readonly track: Promise<Loaded | null> } | null = null;
/** Seeking can restart the stream, so the last track is kept for the next player. */
async function kept(track: Track): Promise<Loaded | null> {
  const key = address("styled", track.rel, track.index);
  if (last?.key !== key) {
    last = { key, track: load(track) };
  }
  try {
    return await last.track;
  } catch (error) {
    last = null;
    throw error;
  }
}

/** A paused video has no new frame to draw with. */
async function drawNow(renderer: Renderer, video: HTMLVideoElement): Promise<void> {
  try {
    await renderer.ready;
  } catch (error) {
    await renderer.destroy();
    throw error;
  }
  if (video.paused) {
    await renderer.manualRender({ expectedDisplayTime: performance.now(), width: video.videoWidth, height: video.videoHeight, mediaTime: video.currentTime });
  }
}

/** False when the track has no styling of its own, so the app shows plain words. */
export async function drawStyledSubtitles({ offset, video, signal, ...track }: Wanted): Promise<boolean> {
  const loaded = await kept(track);
  signal.throwIfAborted();
  if (loaded === null) {
    return false;
  }
  const renderer = new Renderer({ ...loaded, video, timeOffset: offset, queryFonts: false });
  signal.addEventListener("abort", () => { void renderer.destroy(); });
  await drawNow(renderer, video);
  return true;
}
