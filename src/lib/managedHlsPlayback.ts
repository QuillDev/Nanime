import { HLS_SESSION_IDLE_MS, HLS_WARM_IDLE_MS } from "../../shared/playback.ts";
import {
  leasedHlsUrl,
  releaseHlsPlayback,
  type HlsPlaybackLease,
} from "../hlsApi.ts";
import type {
  HlsAttachment,
  HlsErrorKind,
  HlsSessionCredentials,
  HlsSessionRenewal,
} from "./hlsPlayback.ts";
import { selectHlsPlaybackEngine } from "./hlsPlaybackSelection.ts";
import { attachNativeHls } from "./nativeHlsPlayback.ts";
import { attachmentLifecycle, type AttachmentLifecycle } from "./attachmentLifecycle.ts";

interface LoadedHlsModule {
  readonly attachHls: (options: HlsAttachment) => (() => void) | undefined;
  readonly hlsJsSupported: () => boolean;
}

interface ResolvedAttachment {
  readonly attachment: HlsAttachment;
  readonly onBackgroundIdleMs?: ((idleMs: number | null) => void) | undefined;
  readonly vod: boolean;
}

function attachLoadedHls(
  module: LoadedHlsModule,
  resolved: ResolvedAttachment,
): (() => void) | undefined {
  const { attachment, onBackgroundIdleMs, vod } = resolved;
  const engine = selectHlsPlaybackEngine(
    module.hlsJsSupported(),
    attachment.video.canPlayType("application/vnd.apple.mpegurl") !== "",
  );
  if (engine === "hls.js") {
    onBackgroundIdleMs?.(null);
    return module.attachHls(attachment);
  }
  if (engine === "native") {
    onBackgroundIdleMs?.(vod ? HLS_WARM_IDLE_MS : HLS_SESSION_IDLE_MS);
    return attachNativeHls(attachment);
  }
  attachment.onError("This browser does not support HLS video playback.");
  return undefined;
}

export interface ManagedHlsAttachment extends HlsAttachment {
  /** Receives the episode time of the session's local zero once the server reports it. */
  readonly onTimelineOffset?: (offset: number) => void;
  /** The codec the session streams untouched (`hevc`, `av1`), or null when it's converted. */
  readonly onPassthroughCodec?: (codec: string | null) => void;
  /** Idle background threshold for engines that cannot renew expired segments underneath. */
  readonly onBackgroundIdleMs?: (idleMs: number | null) => void;
}

interface SessionDetails {
  readonly offset: number | null;
  readonly passthroughCodec: string | null;
  readonly playlist: string | null;
  readonly sessionId: string | null;
  readonly vod: boolean;
}

/**
 * Where a session's playlist begins is the server's call: passthrough and
 * converted-on-demand playlists span the whole episode, live ones start at the
 * requested segment boundary. Opening the session up front reads that start
 * (and whether the video comes untouched); the player then loads the same,
 * already-running session.
 */
async function sessionDetails(url: string): Promise<SessionDetails> {
  const response = await fetch(url, { credentials: "same-origin" });
  if (!response.ok) {
    return { offset: null, passthroughCodec: null, playlist: null, sessionId: null, vod: false };
  }
  const playlist = await response.text();
  const start = Number(response.headers.get("x-nanime-hls-start") ?? Number.NaN);
  return {
    offset: Number.isFinite(start) ? start : null,
    passthroughCodec: response.headers.get("x-nanime-hls-passthrough"),
    playlist,
    sessionId: response.headers.get("x-nanime-hls-session"),
    vod: playlist.includes("#EXT-X-PLAYLIST-TYPE:VOD"),
  };
}

function renewalUrl(baseUrl: string, lease: HlsPlaybackLease, startAt?: number): string {
  const parsed = new URL(leasedHlsUrl(baseUrl, lease), "https://nanime.invalid");
  if (startAt !== undefined && Number.isFinite(startAt) && startAt > 0) {
    parsed.searchParams.set("start", String(startAt));
  }
  return `${parsed.pathname}${parsed.search}`;
}

interface SessionRenewalOptions {
  readonly baseUrl: string;
  readonly initial: HlsSessionCredentials;
  readonly lifecycle: AttachmentLifecycle;
  readonly onLeaseChange: (lease: HlsPlaybackLease) => void;
  readonly playerId: string;
}

async function openRenewedSession(
  options: SessionRenewalOptions,
  nextLease: HlsPlaybackLease,
  startAt?: number,
): Promise<HlsSessionCredentials | null> {
  try {
    const details = await sessionDetails(renewalUrl(options.baseUrl, nextLease, startAt));
    if (!options.lifecycle.active()) {
      void releaseSafely(nextLease);
      return null;
    }
    return details.sessionId === null ? null : { session: details.sessionId, lease: nextLease.leaseId };
  } catch {
    return null;
  }
}

function createSessionRenewal(options: SessionRenewalOptions): HlsSessionRenewal {
  let credentials = options.initial;
  let inFlight: Promise<HlsSessionCredentials | null> | null = null;
  const startRenewal = async (startAt?: number): Promise<HlsSessionCredentials | null> => {
    const nextLease: HlsPlaybackLease = { playerId: options.playerId, leaseId: crypto.randomUUID() };
    options.onLeaseChange(nextLease);
    try {
      const next = await openRenewedSession(options, nextLease, startAt);
      if (next !== null) {
        credentials = next;
      }
      return next;
    } finally {
      inFlight = null;
    }
  };
  return {
    current: () => credentials,
    renew(expiredSession: string, startAt?: number): Promise<HlsSessionCredentials | null> {
      if (!options.lifecycle.active()) {
        return Promise.resolve(null);
      }
      if (credentials.session !== expiredSession) {
        return Promise.resolve(credentials);
      }
      inFlight ??= startRenewal(startAt);
      return inFlight;
    },
  };
}

interface ResolveAttachmentOptions {
  readonly baseUrl: string;
  readonly leasedOptions: ManagedHlsAttachment;
  readonly lease: HlsPlaybackLease;
  readonly lifecycle: AttachmentLifecycle;
  readonly onLeaseChange: (lease: HlsPlaybackLease) => void;
}

function mergeAttachmentDetails(
  leasedOptions: ManagedHlsAttachment,
  details: SessionDetails,
  sessionRenewal: HlsSessionRenewal | undefined,
): HlsAttachment {
  let attachment: HlsAttachment = details.playlist === null ? leasedOptions : { ...leasedOptions, playlist: details.playlist };
  if (sessionRenewal !== undefined) {
    attachment = { ...attachment, sessionRenewal };
  }
  if (details.offset !== null) {
    leasedOptions.onTimelineOffset?.(details.offset);
    attachment = { ...attachment, timelineOffset: details.offset };
  }
  return attachment;
}

async function resolvedAttachment(options: ResolveAttachmentOptions): Promise<ResolvedAttachment> {
  const { baseUrl, lease, leasedOptions, lifecycle, onLeaseChange } = options;
  const details = await sessionDetails(leasedOptions.url);
  leasedOptions.onPassthroughCodec?.(details.passthroughCodec);
  const sessionRenewal = details.vod && details.sessionId !== null
    ? createSessionRenewal({
        baseUrl,
        initial: { session: details.sessionId, lease: lease.leaseId },
        lifecycle,
        onLeaseChange,
        playerId: lease.playerId,
      })
    : undefined;
  return {
    attachment: mergeAttachmentDetails(leasedOptions, details, sessionRenewal),
    onBackgroundIdleMs: leasedOptions.onBackgroundIdleMs,
    vod: details.vod,
  };
}

async function releaseSafely(lease: HlsPlaybackLease): Promise<void> {
  try {
    await releaseHlsPlayback(lease);
  } catch {
    // Idle expiry is the fallback when the best-effort release cannot arrive.
  }
}

export function attachManagedHls(options: ManagedHlsAttachment, playerId: string): () => void {
  let activeLease: HlsPlaybackLease = { playerId, leaseId: crypto.randomUUID() };
  const lifecycle = attachmentLifecycle(() => {
    void releaseSafely(activeLease);
  });
  const leasedOptions: ManagedHlsAttachment = {
    ...options,
    url: leasedHlsUrl(options.url, activeLease),
    onError: (message: string, kind?: HlsErrorKind) => {
      if (lifecycle.active()) {
        options.onError(message, kind);
      }
    },
  };
  void (async (): Promise<void> => {
    try {
      const [module, resolved] = await Promise.all([
        import("./hlsPlayback.ts"),
        resolvedAttachment({
          baseUrl: options.url,
          lease: activeLease,
          leasedOptions,
          lifecycle,
          onLeaseChange: (next) => {
            activeLease = next;
          },
        }),
      ]);
      if (lifecycle.active()) {
        lifecycle.attach(attachLoadedHls(module, resolved));
      }
    } catch (error: unknown) {
      if (lifecycle.active()) {
        const detail = error instanceof Error ? error.message : "Unknown loading error";
        leasedOptions.onError(`Could not load HLS playback support: ${detail}`, "network");
      }
    }
  })();
  return lifecycle.dispose;
}
