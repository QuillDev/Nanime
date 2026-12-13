import { treaty } from "@elysiajs/eden";
import type { UserChange as AccountChange } from "../server/schemas.ts";
import type { App } from "../server/app.ts";
import { apiError } from "./apiError.ts";
import {
  activeOfflineProfile,
  canUseOfflineFallback,
  clearOfflineIdentity,
  completedOfflineDownloads,
  rememberOfflineUser,
} from "./offline/runtime.ts";
import type {
  AniListAccountStatus,
  AniListAuthConfig,
  AniListListEntry,
  AniListWatchStatus,
  AuthUser,
  MediaScan,
  SubtitleTrack,
  ProvisionedUser,
  StorageStatus,
  TranscodeJob,
  TrickplayManifest,
  TranscodePreset,
} from "./types.ts";
import type { PreferredAudioLanguage } from "../shared/audioLanguage.ts";

// Dates in responses are contractually strings. Eden otherwise revives date-like
// JSON strings into Date objects even when the Elysia response schema says string.
export const api = treaty<App>(globalThis.location.origin, { parseDate: false });

export function streamUrl(rel: string): string {
  return `/stream?path=${encodeURIComponent(rel)}`;
}

export function thumbnailUrl(rel: string): string {
  return `/thumbnail?path=${encodeURIComponent(rel)}`;
}

export function trickplaySheetUrl(rel: string, version: string, index: number): string {
  return `/trickplay/sheet?path=${encodeURIComponent(rel)}&version=${encodeURIComponent(version)}&index=${String(index)}`;
}

export function trickplayFrameUrl(rel: string, time: number): string {
  return `/trickplay/frame?path=${encodeURIComponent(rel)}&time=${String(time)}`;
}

export function subtitleUrl(rel: string, index: number, offset = 0): string {
  return `/subtitle?path=${encodeURIComponent(rel)}&index=${String(index)}&offset=${String(offset)}`;
}

export function unwrap<T>(
  result: { readonly data: T; readonly error: null } | {
    readonly data: null;
    readonly error: Parameters<typeof apiError>[0];
  },
  label: string,
): T {
  if (result.error !== null) {
    throw apiError(result.error, label);
  }
  return result.data;
}

export async function fetchTrickplayManifest(
  rel: string,
  signal: AbortSignal,
): Promise<TrickplayManifest> {
  return unwrap(
    await api.api.trickplay.get({ query: { path: rel }, fetch: { signal } }),
    "Trickplay request",
  );
}

export async function fetchSubtitleTracks(
  rel: string,
  signal: AbortSignal,
): Promise<readonly SubtitleTrack[]> {
  return unwrap(
    await api.api.subtitles.get({ query: { path: rel }, fetch: { signal } }),
    "Subtitle tracks request",
  );
}

async function rememberSessionUser(user: AuthUser | null): Promise<AuthUser | null> {
  if (user === null) {
    clearOfflineIdentity();
  } else {
    await rememberOfflineUser(user);
  }
  return user;
}

async function fallbackSessionUser(error: unknown): Promise<AuthUser | null> {
  if (!canUseOfflineFallback(error)) {
    return null;
  }
  const downloadsPromise = completedOfflineDownloads();
  const profile = await activeOfflineProfile();
  const downloads = await downloadsPromise;
  return profile !== null && downloads.length > 0 ? profile.user : null;
}

export async function fetchCurrentUser(signal: AbortSignal): Promise<AuthUser | null> {
  try {
    const user = unwrap(await api.api.auth.me.get({ fetch: { signal } }), "Session request");
    return await rememberSessionUser(user);
  } catch (error: unknown) {
    const fallback = await fallbackSessionUser(error);
    if (fallback !== null) {
      return fallback;
    }
    throw error;
  }
}

export async function updatePlaybackPreferences(
  audioLanguage: PreferredAudioLanguage | null,
): Promise<AuthUser> {
  return unwrap(
    await api.api.auth.preferences.put({ audioLanguage }),
    "Updating playback preferences",
  );
}

export async function fetchAniListAuthConfig(signal: AbortSignal): Promise<AniListAuthConfig> {
  return unwrap(
    await api.api.auth.anilist.config.get({ fetch: { signal } }),
    "AniList login configuration",
  );
}

export async function fetchAniListAccount(signal: AbortSignal): Promise<AniListAccountStatus> {
  return unwrap(
    await api.api.anilist.account.get({ fetch: { signal } }),
    "AniList account request",
  );
}

export async function disconnectAniList(): Promise<void> {
  unwrap(await api.api.anilist.account.delete(), "Disconnecting AniList");
}

export async function fetchAniListListEntry(
  mediaId: number,
  signal: AbortSignal,
): Promise<AniListListEntry | null> {
  return unwrap(
    await api.api.anilist.list({ id: String(mediaId) }).get({ fetch: { signal } }),
    "AniList list entry request",
  );
}

export interface AniListListUpdate {
  readonly status: AniListWatchStatus;
  readonly progress: number;
  readonly score: number;
}

export async function updateAniListListEntry(
  mediaId: number,
  update: AniListListUpdate,
): Promise<AniListListEntry | null> {
  return unwrap(
    await api.api.anilist.list({ id: String(mediaId) }).put(update),
    "Updating AniList list entry",
  );
}

async function authenticate(
  endpoint: "login" | "setup",
  credentials: { readonly username: string; readonly password: string; readonly setupToken?: string },
): Promise<AuthUser> {
  const result = endpoint === "login"
    ? await api.api.auth.login.post(credentials)
    : await api.api.auth.setup.post({
        username: credentials.username,
        password: credentials.password,
        setupToken: credentials.setupToken ?? "",
      });
  const user = unwrap(result, "Authentication");
  await rememberOfflineUser(user);
  return user;
}

export function login(username: string, password: string): Promise<AuthUser> {
  return authenticate("login", { username, password });
}

export function setupPassword(
  username: string,
  password: string,
  setupToken: string,
): Promise<AuthUser> {
  return authenticate("setup", { username, password, setupToken });
}

export async function logout(): Promise<void> {
  unwrap(await api.api.auth.logout.post(), "Logout");
  clearOfflineIdentity();
}

export async function fetchUsers(signal: AbortSignal): Promise<readonly ProvisionedUser[]> {
  return unwrap(await api.api.users.get({ fetch: { signal } }), "Users request");
}

export async function provisionUser(username: string, isAdmin: boolean): Promise<string> {
  return unwrap(await api.api.users.post({ username, isAdmin }), "Provisioning").setupToken;
}

export async function replaceInvite(userId: number): Promise<string> {
  return unwrap(await api.api.users({ id: String(userId) }).post(), "Replacing invite").setupToken;
}

export interface UserChange extends AccountChange { readonly id: number }

export async function manageUser({ id, ...change }: UserChange): Promise<string | null> {
  return unwrap(await api.api.users({ id: String(id) }).put(change), "Updating account").setupToken;
}

export async function cancelUserProvision(userId: number): Promise<void> {
  unwrap(
    await api.api.users({ id: String(userId) }).delete(),
    "Cancelling user provision",
  );
}

export async function addTorrent(
  file: File | null,
  magnet: string,
  showFolder: string,
): Promise<void> {
  const body = torrentBody(file, magnet, showFolder);
  unwrap(await api.api.torrents.post(body), "Adding torrent");
}

function torrentBody(file: File | null, magnet: string, showFolder: string) {
  if (file === null) {
    return magnet === "" ? { showFolder } : { magnet, showFolder };
  }
  return magnet === "" ? { torrent: file, showFolder } : { torrent: file, magnet, showFolder };
}

export async function fetchStorageStatus(signal: AbortSignal): Promise<StorageStatus> {
  return unwrap(
    await api.api.storage.get({ fetch: { signal } }),
    "Storage status request",
  );
}

export async function fetchMediaScans(signal: AbortSignal): Promise<readonly MediaScan[]> {
  return unwrap(await api.api.media.scans.get({ fetch: { signal } }), "Media scans request");
}

export async function startMediaScans(paths: readonly string[]): Promise<readonly MediaScan[]> {
  return unwrap(
    await api.api.media.scans.post({ paths: [...paths] }),
    "Starting media scans",
  );
}

export async function fetchTranscodes(signal: AbortSignal): Promise<readonly TranscodeJob[]> {
  return unwrap(await api.api.transcodes.get({ fetch: { signal } }), "Transcode jobs request");
}

export async function startTranscodes(
  paths: readonly string[],
  preset: TranscodePreset,
): Promise<readonly TranscodeJob[]> {
  return unwrap(
    await api.api.transcodes.bulk.post({ paths: [...paths], preset }),
    "Starting transcodes",
  );
}

export async function deleteTranscode(id: string): Promise<void> {
  unwrap(await api.api.transcodes({ id }).delete(), "Deleting optimized copy");
}

export async function deleteTranscodeOriginal(id: string): Promise<TranscodeJob> {
  return unwrap(await api.api.transcodes({ id }).original.delete(), "Deleting original");
}

export async function cancelTranscode(id: string): Promise<TranscodeJob> {
  return unwrap(await api.api.transcodes({ id }).cancel.post(), "Cancelling transcode");
}

export async function deleteMedia(paths: readonly string[]): Promise<number> {
  return unwrap(
    await api.api.media.delete.post({ paths: [...paths] }),
    "Deleting media",
  ).deleted;
}
