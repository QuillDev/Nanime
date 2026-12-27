import {
  leasedHlsUrl,
  releaseHlsPlayback,
  type HlsPlaybackLease,
} from "./hlsApi.ts";
import type { HlsSessionCredentials, HlsSessionRenewal } from "./hlsFragmentRenewal.ts";

export class ConversionNeededError extends Error {
  override readonly name = "ConversionNeededError";
}

interface SessionDetails {
  readonly offset: number | null;
  readonly passthroughCodec: string | null;
  readonly playlist: string | null;
  readonly sessionId: string | null;
  readonly vod: boolean;
}

export async function sessionDetails(url: string): Promise<SessionDetails> {
  const response = await fetch(url, { credentials: "same-origin" });
  if (response.status === 409) {
    throw new ConversionNeededError();
  }
  if (!response.ok) {
    return {
      offset: null,
      passthroughCodec: null,
      playlist: null,
      sessionId: null,
      vod: false,
    };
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
  readonly signal: AbortSignal;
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
    if (options.signal.aborted) {
      void releaseSafely(nextLease);
      return null;
    }
    return details.sessionId === null ? null : { session: details.sessionId, lease: nextLease.leaseId };
  } catch {
    return null;
  }
}

export function createSessionRenewal(options: SessionRenewalOptions): HlsSessionRenewal {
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
      if (options.signal.aborted) {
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

export async function releaseSafely(lease: HlsPlaybackLease): Promise<void> {
  try {
    await releaseHlsPlayback(lease);
  } catch {
    // Idle expiry is the fallback when the best-effort release cannot arrive.
  }
}
