import { randomUUID } from "node:crypto";
import { mkdir, mkdtemp, readFile, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { SingleFlight } from "./singleFlight.ts";
import {
  HlsStoppingCapacity, hlsCapacityAvailable, isHlsIdleExpired, oldestIdleOnDemandSession, reserveHlsPlaybackCapacity,
} from "./hlsCapacity.ts";
import { HLS_SEGMENT_SECONDS, HLS_SESSION_IDLE_MS, hlsSessionKey, playlistReadyToServe, sessionStreams, transcodeArgs, type HlsSourceOptions } from "./hlsTranscode.ts";
import { stopHlsProcess, type HlsProducer } from "./hlsProcess.ts";
import { onDemand, rewritePlaylist, safeSegmentName, segmentContentType, startOnDemand } from "./hlsPlaylist.ts";
import { hlsOwnershipKey, supersedeHlsLease } from "./hlsLeaseOwnership.ts";

export { audioTracksResponse } from "./audioTracks.ts";
export { playlistReadyToServe, transcodeArgs } from "./hlsTranscode.ts";
export { rewritePlaylist, safeSegmentName } from "./hlsPlaylist.ts";

const PROCESS_STOP_GRACE_MS = 2 * 1000;
const MAX_ACTIVE_SESSIONS = 4;
const MAX_ACTIVE_SESSIONS_PER_USER = 2;
const PLAYLIST_WAIT_MS = 20 * 1000;
const cacheRoot = mkdtemp(join(tmpdir(), "nanime-hls-"));

export interface HlsPlaylistOptions extends HlsSourceOptions {
  readonly abs: string;
  readonly audioIndex: number | null;
  readonly duration: number;
  readonly requestedStart: number;
  readonly userId: number;
  readonly leaseId: string | null;
  readonly playerId: string | null;
  readonly preferredAudioLanguage: string | null;
}
interface HlsSession {
  readonly id: string;
  readonly key: string;
  readonly directory: string;
  readonly playlistPath: string;
  /** Episode time of the playlist's local zero, reported to the player. */
  readonly start: number;
  readonly process: HlsProducer;
  readonly userId: number;
  readonly leases: Set<string>;
  readonly legacyAccess: boolean;
  readonly onDemand: boolean;
  error: string | null;
  lastAccess: number;
  pendingClaims: number;
  removal: Promise<void> | null;
  stopping: boolean;
}

interface HlsLease {
  readonly id: string;
  readonly playerId: string;
  readonly sessionId: string;
  readonly userId: number;
  lastAccess: number;
}

interface HlsSessionPlan {
  readonly segmentIndex: number;
  readonly start: number;
}

const sessionsById = new Map<string, HlsSession>();
const sessionsByKey = new Map<string, HlsSession>();
const leasesById = new Map<string, HlsLease>();
const activeLeaseByPlayer = new Map<string, string>();
const releasedLeases = new Map<string, number>();
const pendingSessions = new SingleFlight<string, HlsSession | null | undefined>();
let pendingSessionCount = 0;
const pendingSessionsByUser = new Map<number, number>();
const stoppingSessions = new HlsStoppingCapacity();

export function hlsSessionPlan(duration: number, requestedStart: number): HlsSessionPlan {
  const safeDuration = Number.isFinite(duration) ? Math.max(0, duration) : 0;
  const maximumStart = Math.max(0, safeDuration - HLS_SEGMENT_SECONDS);
  const requested = Number.isFinite(requestedStart) ? requestedStart : 0;
  const safeStart = Math.min(Math.max(0, requested), maximumStart);
  const segmentIndex = Math.floor(safeStart / HLS_SEGMENT_SECONDS);
  return { segmentIndex, start: segmentIndex * HLS_SEGMENT_SECONDS };
}

async function monitorSession(session: HlsSession): Promise<void> {
  const errorText = await new Response(session.process.stderr).text();
  const exitCode = await session.process.exited;
  if (exitCode !== 0 && !session.stopping) {
    session.error = errorText.trim() || `FFmpeg exited with code ${String(exitCode)}`;
    // eslint-disable-next-line no-console
    console.error(`HLS session failed: id=${session.id} ${session.error}`);
  }
}

async function startProducer(directory: string, start: () => HlsProducer | Promise<HlsProducer>): Promise<HlsProducer> {
  try {
    return await start();
  } catch (error: unknown) {
    await rm(directory, { recursive: true, force: true });
    throw error;
  }
}

async function createSession(
  options: HlsPlaylistOptions,
  segmentIndex: number,
  key: string,
): Promise<HlsSession | undefined> {
  const { audioTrack, source } = await sessionStreams(options);
  if (audioTrack === null) {
    return undefined;
  }
  const root = await cacheRoot;
  const id = randomUUID();
  const directory = join(root, id);
  await mkdir(directory, { recursive: true, mode: 0o700 });
  const start = segmentIndex * HLS_SEGMENT_SECONDS;
  const process = await startProducer(directory, () => (onDemand(source)
    ? startOnDemand({ source, audioTrack, directory, duration: options.duration })
    : Bun.spawn(["ffmpeg", ...transcodeArgs({ ...options, source, audioTrack, directory, segmentIndex, start })], {
      stdout: "ignore", stderr: "pipe",
    })));
  const session: HlsSession = {
    id, key, directory, playlistPath: join(directory, "index.m3u8"), start: process.start ?? start,
    process, userId: options.userId, leases: new Set(), legacyAccess: options.leaseId === null,
    onDemand: onDemand(source), error: null, lastAccess: Date.now(), pendingClaims: 0, removal: null, stopping: false,
  };
  void monitorSession(session);
  return session;
}

function activeProcessCount(userId?: number): number {
  const active = [...sessionsById.values()].filter((session) => (
    session.process.exitCode === null && (userId === undefined || session.userId === userId)
  )).length;
  return active + stoppingSessions.count(userId);
}

function reserveSession(userId: number): boolean {
  const userPending = pendingSessionsByUser.get(userId) ?? 0;
  if (!hlsCapacityAvailable({
    activeGlobal: activeProcessCount(),
    activeUser: activeProcessCount(userId),
    maxGlobal: MAX_ACTIVE_SESSIONS,
    maxUser: MAX_ACTIVE_SESSIONS_PER_USER,
    pendingGlobal: pendingSessionCount,
    pendingUser: userPending,
  })) {
    return false;
  }
  pendingSessionCount += 1;
  pendingSessionsByUser.set(userId, userPending + 1);
  return true;
}

function releaseReservation(userId: number): void {
  pendingSessionCount = Math.max(0, pendingSessionCount - 1);
  const remaining = Math.max(0, (pendingSessionsByUser.get(userId) ?? 1) - 1);
  if (remaining === 0) {
    pendingSessionsByUser.delete(userId);
  } else {
    pendingSessionsByUser.set(userId, remaining);
  }
}

function evictableIdleSession(userId: number): HlsSession | undefined {
  const userFull = activeProcessCount(userId) + (pendingSessionsByUser.get(userId) ?? 0) >= MAX_ACTIVE_SESSIONS_PER_USER;
  const active = [...sessionsById.values()].filter((session) => session.process.exitCode === null && session.pendingClaims === 0);
  return oldestIdleOnDemandSession(active, Date.now() - HLS_SESSION_IDLE_MS, userFull ? userId : undefined);
}

function reservePlaybackSession(options: HlsPlaylistOptions): Promise<boolean> {
  return reserveHlsPlaybackCapacity({
    evictableIdle: () => evictableIdleSession(options.userId),
    managed: options.leaseId !== null,
    reclaim: removeSession,
    sessions: () => [...sessionsById.values()].filter((session) => session.process.exitCode === null),
    tryReserve: () => reserveSession(options.userId),
    userId: options.userId,
    waitForStopping: () => stoppingSessions.waitForChange(),
  });
}

function registerSession(session: HlsSession): HlsSession {
  sessionsById.set(session.id, session);
  sessionsByKey.set(session.key, session);
  return session;
}

async function createReservedSession(
  options: HlsPlaylistOptions,
  segmentIndex: number,
  key: string,
): Promise<HlsSession | null | undefined> {
  if (!await reservePlaybackSession(options)) {
    return null;
  }
  try {
    const session = await createSession(options, segmentIndex, key);
    return session === undefined ? undefined : registerSession(session);
  } finally {
    releaseReservation(options.userId);
  }
}

function activeSession(options: HlsPlaylistOptions): Promise<HlsSession | null | undefined> {
  // An on-demand playlist always spans the whole episode, so every start shares one session.
  const { segmentIndex } = onDemand(options.source)
    ? { segmentIndex: 0 }
    : hlsSessionPlan(options.duration, options.requestedStart);
  const key = hlsSessionKey(options, segmentIndex);
  const existing = sessionsByKey.get(key);
  if (existing !== undefined && existing.error === null) {
    existing.lastAccess = Date.now();
    return Promise.resolve(existing);
  }
  return pendingSessions.run(key, () => createReservedSession(options, segmentIndex, key));
}

async function waitForPlaylist(session: HlsSession): Promise<string | null> {
  const startedAt = Date.now();
  let latest: string | null = null;
  while (Date.now() - startedAt < PLAYLIST_WAIT_MS) {
    const playlist = await readFile(session.playlistPath, "utf8").catch(() => null);
    latest = playlist ?? latest;
    const finished = session.process.exitCode !== null;
    if (latest !== null && (finished || playlistReadyToServe(latest))) {
      return latest;
    }
    if (session.error !== null || session.stopping) {
      return null;
    }
    await Bun.sleep(25);
  }
  return latest;
}

function prepareLease(options: HlsPlaylistOptions): Promise<boolean> {
  const { leaseId, playerId, userId } = options;
  if (leaseId === null || playerId === null) {
    return Promise.resolve(leaseId === null && playerId === null);
  }
  const key = hlsOwnershipKey(userId, leaseId);
  if (releasedLeases.has(key)) {
    return Promise.resolve(false);
  }
  const owner = hlsOwnershipKey(userId, playerId);
  return supersedeHlsLease({
    owners: activeLeaseByPlayer,
    owner,
    leaseId,
    release: async (previous) => {
      await releaseHlsPlayback(userId, playerId, previous);
    },
  });
}

function bindLease(session: HlsSession, options: HlsPlaylistOptions): boolean {
  const { leaseId, playerId, userId } = options;
  if (leaseId === null || playerId === null) {
    session.lastAccess = Date.now();
    return session.legacyAccess;
  }
  const key = hlsOwnershipKey(userId, leaseId);
  const owner = hlsOwnershipKey(userId, playerId);
  if (releasedLeases.has(key) || activeLeaseByPlayer.get(owner) !== leaseId) {
    return false;
  }
  const lease: HlsLease = {
    id: leaseId,
    playerId,
    sessionId: session.id,
    userId,
    lastAccess: Date.now(),
  };
  leasesById.set(key, lease);
  session.leases.add(key);
  session.lastAccess = lease.lastAccess;
  return true;
}

function abandonUnboundLease(options: HlsPlaylistOptions): void {
  const { leaseId, playerId, userId } = options;
  if (leaseId === null || playerId === null) {
    return;
  }
  const owner = hlsOwnershipKey(userId, playerId);
  if (activeLeaseByPlayer.get(owner) === leaseId) {
    activeLeaseByPlayer.delete(owner);
  }
}

function playlistReply(session: HlsSession, playlist: string, leaseId: string | null): Response {
  session.lastAccess = Date.now();
  const headers = new Headers({
    "content-type": "application/vnd.apple.mpegurl", "cache-control": "no-store",
    "x-nanime-hls-session": session.id, "x-nanime-hls-start": String(session.start),
  });
  // Lets a client whose decoder fails on the untouched codec ask for a converted stream instead.
  if (session.process.codec !== undefined) {
    headers.set("x-nanime-hls-passthrough", session.process.codec);
  }
  return new Response(rewritePlaylist(playlist, session.id, leaseId), { headers });
}

export async function hlsPlaylistResponse(options: HlsPlaylistOptions): Promise<Response> {
  if (!await prepareLease(options)) {
    return new Response("Playback lease has ended", { status: 410 });
  }
  let session: HlsSession | null | undefined = null;
  try {
    session = await activeSession(options);
  } catch (error: unknown) {
    console.error("HLS session could not start:", error); // eslint-disable-line no-console
    abandonUnboundLease(options);
    return new Response("Stream could not start", { status: 503 });
  }
  if (session === undefined) {
    abandonUnboundLease(options);
    return new Response("Audio track not found", { status: 404 });
  }
  if (session === null) {
    abandonUnboundLease(options);
    return new Response("No HLS encoder is currently available", {
      status: 429,
      headers: { "retry-after": "2" },
    });
  }
  session.pendingClaims += 1;
  const bound = bindLease(session, options);
  let ready = false;
  try {
    if (!bound) {
      return new Response("Playback lease has ended", { status: 410 });
    }
    session.process.warm?.(options.requestedStart);
    const playlist = await waitForPlaylist(session);
    if (playlist === null) {
      return new Response("Stream could not start", { status: 503 });
    }
    ready = true;
    return playlistReply(session, playlist, options.leaseId);
  } finally {
    if (bound && !ready && options.leaseId !== null && options.playerId !== null) {
      await releaseHlsPlayback(options.userId, options.playerId, options.leaseId);
    }
    session.pendingClaims = Math.max(0, session.pendingClaims - 1);
    if (!ready && session.pendingClaims === 0 && session.leases.size === 0) {
      abandonUnboundLease(options);
      await removeSession(session);
    }
  }
}

export async function hlsSegmentResponse(options: {
  readonly leaseId: string | null;
  readonly name: string | null;
  readonly sessionId: string | null;
  readonly userId: number;
}): Promise<Response> {
  const { leaseId, name, sessionId, userId } = options;
  const session = sessionId === null ? undefined : sessionsById.get(sessionId);
  if (
    session === undefined || session.userId !== userId || !safeSegmentName(name) ||
    !touchSessionLease(session, leaseId, userId)
  ) {
    return new Response("Not found", { status: 404 });
  }
  session.lastAccess = Date.now();
  const path = await segmentPath(session, name);
  if (path === null) {
    // On-demand producers answer 503 so players retry; event playlists never list missing segments.
    const retry = session.error === null && session.process.segmentPath !== undefined;
    return new Response(session.error === null ? "Segment not ready" : "Stream failed", {
      status: session.error === null && !retry ? 425 : 503, headers: retry ? { "retry-after": "1" } : {},
    });
  }
  return new Response(Bun.file(path), {
    headers: {
      "content-type": segmentContentType(name),
      "cache-control": "private, max-age=3600, immutable",
    },
  });
}

async function segmentPath(session: HlsSession, name: string): Promise<string | null> {
  if (session.process.segmentPath !== undefined) {
    return session.process.segmentPath(name);
  }
  const path = join(session.directory, name);
  return await Bun.file(path).exists() ? path : null;
}

function touchSessionLease(session: HlsSession, leaseId: string | null, userId: number): boolean {
  if (leaseId === null) {
    return session.legacyAccess;
  }
  const lease = leasesById.get(hlsOwnershipKey(userId, leaseId));
  if (lease === undefined || lease.sessionId !== session.id) {
    return false;
  }
  lease.lastAccess = Date.now();
  session.lastAccess = lease.lastAccess;
  return true;
}

async function performRemoveSession(session: HlsSession): Promise<void> {
  const countedAsStopping = session.process.exitCode === null;
  session.stopping = true;
  const finishStopping = countedAsStopping ? stoppingSessions.begin(session.userId) : undefined;
  sessionsById.delete(session.id);
  if (sessionsByKey.get(session.key) === session) {
    sessionsByKey.delete(session.key);
  }
  for (const key of session.leases) {
    const lease = leasesById.get(key);
    if (lease !== undefined && lease.sessionId === session.id) {
      leasesById.delete(key);
      const owner = hlsOwnershipKey(lease.userId, lease.playerId);
      if (activeLeaseByPlayer.get(owner) === lease.id) {
        activeLeaseByPlayer.delete(owner);
      }
    }
  }
  session.leases.clear();
  try {
    await stopHlsProcess(session.process, PROCESS_STOP_GRACE_MS);
    await rm(session.directory, { recursive: true, force: true });
  } finally {
    finishStopping?.();
  }
}

function removeSession(session: HlsSession): Promise<void> {
  if (session.removal !== null) {
    return session.removal;
  }
  session.removal = performRemoveSession(session);
  return session.removal;
}

export async function releaseHlsPlayback(
  userId: number,
  playerId: string,
  leaseId: string,
): Promise<boolean> {
  const key = hlsOwnershipKey(userId, leaseId);
  const owner = hlsOwnershipKey(userId, playerId);
  const lease = leasesById.get(key);
  const claimedOwner = [...activeLeaseByPlayer].find((entry) => entry[1] === leaseId)?.[0];
  if (
    lease !== undefined && (lease.userId !== userId || lease.playerId !== playerId) ||
    lease === undefined && claimedOwner !== undefined && claimedOwner !== owner
  ) {
    return false;
  }
  releasedLeases.set(key, Date.now());
  if (activeLeaseByPlayer.get(owner) === leaseId) {
    activeLeaseByPlayer.delete(owner);
  }
  if (lease === undefined) {
    return false;
  }
  leasesById.delete(key);
  const session = sessionsById.get(lease.sessionId);
  session?.leases.delete(key);
  if (session !== undefined && session.leases.size === 0 && session.pendingClaims === 0 &&
    !session.legacyAccess) {
    await removeSession(session);
  }
  return true;
}

function keepsWarm(session: HlsSession | undefined): boolean {
  return session !== undefined && (session.onDemand || session.process.exitCode !== null);
}

async function cleanupSessions(): Promise<void> {
  const now = Date.now();
  const expiredLeases = [...leasesById.values()].filter((lease) => (
    isHlsIdleExpired(lease.lastAccess, now, keepsWarm(sessionsById.get(lease.sessionId)))
  ));
  await Promise.all(expiredLeases.map((lease) => releaseHlsPlayback(lease.userId, lease.playerId, lease.id)));
  const expired = [...sessionsById.values()].filter((session) => (
    session.leases.size === 0 && isHlsIdleExpired(session.lastAccess, now, keepsWarm(session))
  ));
  await Promise.all(expired.map((session) => removeSession(session)));
  const cutoff = now - HLS_SESSION_IDLE_MS;
  for (const [key, releasedAt] of releasedLeases) {
    if (releasedAt <= cutoff) {
      releasedLeases.delete(key);
    }
  }
}
setInterval(() => {
  void cleanupSessions();
}, 60 * 1000).unref();
