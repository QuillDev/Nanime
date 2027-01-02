/** Nanime's side of the shared player: which address an episode has, and keeping its server session alive. */
import { z } from "zod";
import { markCodecUnplayable } from "./lib/hevcPlayback.ts";
import { hlsUrl, leasedHlsUrl, type HlsPlaybackLease } from "./lib/hlsApi.ts";
import { ConversionNeededError, createSessionRenewal, releaseSafely, sessionDetails } from "./lib/managedHlsPlayback.ts";
import { convertedStreamPreferred } from "./lib/streamPreference.ts";
import { localUrl } from "./locals.ts";
import { streamUrl, subtitleUrl } from "./lib/urls.ts";
import { streamHost, type Found, type Problem } from "nako-stream";

// The same as blood/server/sessions.blood.
const HLS_SEGMENT_SECONDS = 2;
const HLS_SESSION_IDLE_MS = 60 * 1000;
/** Sessions without an active encoder stay warm across pauses. */
const HLS_WARM_IDLE_MS = 15 * 60 * 1000;

const episode = z.object({ rel: z.string(), sample: z.boolean(), direct: z.boolean(), audio: z.int32().nullable(), local: z.string().nullable() });
const read = (source: string): z.infer<typeof episode> => episode.parse(JSON.parse(source));

const NEEDS_CONVERSION = "This video needs conversion on the server before it can play.";

type NanimeFound = Found & { readonly codec?: string | null };
interface Wanted { readonly rel: string; readonly audio: number | null; readonly position: number; readonly signal: AbortSignal }
async function openSession({ rel, audio, position, signal }: Wanted): Promise<NanimeFound> {
  const baseUrl = hlsUrl(rel, audio, position);
  const playerId = crypto.randomUUID();
  let lease: HlsPlaybackLease = { playerId, leaseId: crypto.randomUUID() };
  // The host aborts on stop, including when a stream fails or is still opening.
  signal.addEventListener("abort", () => { void releaseSafely(lease); }, { once: true });
  const url = leasedHlsUrl(baseUrl, lease);
  const [{ hlsConfig }, details] = await Promise.all([import("./lib/hlsPlayback.ts"), sessionDetails(url)]);
  const offset = details.offset ?? Math.floor(position / HLS_SEGMENT_SECONDS) * HLS_SEGMENT_SECONDS;
  // A finished stream's session is renewed in place, so a long pause doesn't start it over.
  const renewal = details.vod && details.sessionId !== null
    ? { sessionRenewal: createSessionRenewal({ baseUrl, initial: { session: details.sessionId, lease: lease.leaseId }, signal, onLeaseChange(next) { lease = next; }, playerId }) }
    : null;
  const playlist = details.playlist === null ? null : { playlist: details.playlist };
  return {
    url, hls: true, offset, codec: details.passthroughCodec,
    idleMs: details.vod ? HLS_WARM_IDLE_MS : HLS_SESSION_IDLE_MS, config: () => hlsConfig({ url, resumeAt: position, timelineOffset: offset, ...playlist, ...renewal }),
  };
}

/** Which way each episode plays here, after its own file or codec has failed. */
function playbackChoices() {
  const converted = new Set<string>();
  const retried = new Set<string>();
  return {
    failed: (source: string): boolean => converted.has(source),
    direct: (source: string): boolean => !converted.has(source) && !convertedStreamPreferred(),
    /** Whether a failed video is worth trying another way, which happens once. */
    fallBack({ kind, source, found }: Problem<NanimeFound>): boolean {
      const codec = found?.codec ?? null;
      const isDirect = found !== null && !found.hls;
      if (kind !== "media" || read(source).sample || retried.has(source) || (codec === null && !isDirect)) {
        return false;
      }
      retried.add(source);
      converted.add(source);
      if (codec !== null) {
        markCodecUnplayable(codec);
      }
      return true;
    },
  };
}

async function loadHls() {
  const module = await import("hls.js");
  return module.default;
}

export function nanimeStreams(event: (json: string) => void): (json: string) => void {
  const choices = playbackChoices();
  return streamHost<NanimeFound>({
    event,
    hls: loadHls,
    async resolve({ source, position, signal }) {
      const { rel, sample, direct, audio, local } = read(source);
      if (sample) {
        return { url: "/sample.mp4", hls: false };
      }
      if (local !== null && !choices.failed(source)) {
        const url = await localUrl(local);
        return { url, hls: false, release() { URL.revokeObjectURL(url); } };
      }
      if (direct && audio === null && choices.direct(source)) {
        return { url: streamUrl(rel), hls: false };
      }
      return await openSession({ rel, audio, position: Number.isFinite(position) ? Math.max(0, position) : 0, signal });
    },
    captions: ({ source, track, offset }) => subtitleUrl(read(source).rel, Number(track), offset),
    async styled({ source, track, ...player }) {
      const { drawStyledSubtitles } = await import("./styledSubtitles.ts");
      return await drawStyledSubtitles({ rel: read(source).rel, index: Number(track), ...player });
    },
    recover(problem) {
      if (problem.error instanceof ConversionNeededError || problem.status === 409) {
        return NEEDS_CONVERSION;
      }
      const again = choices.fallBack(problem) || (problem.kind === "expired" && problem.attempts === 0);
      return again || "Could not play this episode.";
    },
  });
}
