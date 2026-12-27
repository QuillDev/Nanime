/** Nanime's side of the shared player: which address an episode has, and keeping its server session alive. */
import { z } from "zod";
import { HLS_SESSION_IDLE_MS, HLS_WARM_IDLE_MS } from "../../../shared/playback.ts";
import { attachmentLifecycle } from "../../../clients/web/lib/attachmentLifecycle.ts";
import { markCodecUnplayable } from "../../../clients/web/lib/hevcPlayback.ts";
import { hlsUrl, leasedHlsUrl, type HlsPlaybackLease } from "../../../clients/web/lib/hlsApi.ts";
import { createSessionRenewal, releaseSafely, sessionDetails } from "../../../clients/web/lib/managedHlsPlayback.ts";
import { hlsTimelineOffset } from "../../../clients/web/lib/mediaTimeline.ts";
import { convertedStreamPreferred } from "../../../clients/web/lib/streamPreference.ts";
import { streamUrl, subtitleUrl } from "../../../clients/web/lib/urls.ts";
import { streamHost, type Found, type Problem } from "nako-stream";

const episode = z.object({ rel: z.string(), sample: z.boolean(), direct: z.boolean(), audio: z.int32().nullable() });
const read = (source: string): z.infer<typeof episode> => episode.parse(JSON.parse(source));

const NEEDS_CONVERSION = "This video needs conversion on the server before it can play.";
class ConversionNeededError extends Error {
  override readonly name = "ConversionNeededError";
}

type NanimeFound = Found & { readonly codec?: string | null };
interface Wanted { readonly rel: string; readonly audio: number | null; readonly position: number; readonly signal: AbortSignal }
async function openSession({ rel, audio, position, signal }: Wanted): Promise<NanimeFound> {
  const baseUrl = hlsUrl(rel, audio, position);
  const playerId = crypto.randomUUID();
  let lease: HlsPlaybackLease = { playerId, leaseId: crypto.randomUUID() };
  const lifecycle = attachmentLifecycle(() => { void releaseSafely(lease); });
  signal.addEventListener("abort", lifecycle.dispose);
  async function attach(): Promise<NanimeFound> {
    const url = leasedHlsUrl(baseUrl, lease);
    const [{ hlsConfig }, details] = await Promise.all([import("../../../clients/web/lib/hlsPlayback.ts"), sessionDetails(url)]);
    if (details.transcodeRequired) {
      throw new ConversionNeededError();
    }
    const offset = details.offset ?? hlsTimelineOffset(position);
    // A finished stream's session is renewed in place, so a long pause doesn't start it over.
    const renewal = details.vod && details.sessionId !== null
      ? { sessionRenewal: createSessionRenewal({ baseUrl, initial: { session: details.sessionId, lease: lease.leaseId }, lifecycle, onLeaseChange(next) { lease = next; }, playerId }) }
      : null;
    const playlist = details.playlist === null ? null : { playlist: details.playlist };
    return {
      url, hls: true, offset, codec: details.passthroughCodec, release: lifecycle.dispose,
      idleMs: details.vod ? HLS_WARM_IDLE_MS : HLS_SESSION_IDLE_MS, config: () => hlsConfig({ url, resumeAt: position, timelineOffset: offset, ...playlist, ...renewal }),
    };
  }
  try {
    return await attach();
  } catch (error) {
    lifecycle.dispose();
    throw error;
  }
}

/** Which way each episode plays here, after its own file or codec has failed. */
function playbackChoices() {
  const converted = new Set<string>();
  const retried = new Set<string>();
  return {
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
      const { rel, sample, direct, audio } = read(source);
      if (sample) {
        return { url: "/sample.mp4", hls: false };
      }
      if (direct && audio === null && choices.direct(source)) {
        return { url: streamUrl(rel), hls: false };
      }
      const session = await openSession({ rel, audio, position, signal });
      return session;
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
