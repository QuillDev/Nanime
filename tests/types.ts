/** What the server answers, as the tests read it. */

export type PreferredAudioLanguage = "en" | "ja";

export interface AudioTrackPreference {
  readonly language: string;
  readonly label: string;
}

export type SubtitleTrackPreference =
  | { readonly mode: "off" }
  | { readonly mode: "track"; readonly language: string; readonly label: string };

export interface ShowTrackPreference {
  readonly seasonNames: boolean;
  readonly audio: AudioTrackPreference | null;
  readonly subtitle: SubtitleTrackPreference | null;
}

export type ShowTrackPreferences = Readonly<Record<string, ShowTrackPreference>>;

export interface MediaEntry {
  /** Filesystem occupant identity: stable across managed moves, captured by queued edits. */
  readonly mediaIdentity?: string;
  readonly rel: string;
  readonly name: string;
  readonly folder: string;
  readonly size: number;
  readonly direct: boolean;
  /** When the file landed in the library (its modification time, epoch ms). */
  readonly addedAt?: number;
  /** Device-local service-worker source; absent from server library responses. */
  readonly offlineUrl?: string;
}

export interface PlaybackProgress {
  readonly rel: string;
  readonly position: number;
  readonly duration: number;
  readonly completed: boolean;
  readonly updatedAt: number;
  readonly dismissedAt: number | null;
}

export type PlaybackAuditAction =
  | "completed"
  | "playback-started"
  | "playback-stopped"
  | "restored"
  | "snapshot-imported"
  | "watched"
  | "unwatched";

export type PlaybackAuditOrigin =
  | "episode-menu"
  | "history"
  | "home"
  | "media-library"
  | "migration"
  | "player"
  | "season-menu"
  | "series-menu";

export interface PlaybackAuditEvent {
  readonly id: number;
  readonly userId: number;
  readonly actorUserId: number | null;
  readonly actorUsername: string;
  readonly rel: string;
  readonly action: PlaybackAuditAction;
  readonly origin: PlaybackAuditOrigin;
  readonly previous: PlaybackProgress | null;
  readonly next: PlaybackProgress | null;
  readonly anilistMediaId: number | null;
  readonly episode: number | null;
  readonly totalEpisodes: number | null;
  readonly sessionSeconds: number | null;
  readonly revertsEventId: number | null;
  readonly createdAt: number;
}

export interface AuthUser {
  readonly id: number;
  readonly username: string;
  readonly isAdmin: boolean;
  readonly preferredAudioLanguage: PreferredAudioLanguage | null;
}

/** Who fetches a download: qBittorrent for torrents, Nanime itself for direct links. */
export type DownloadKind = "torrent" | "file";

export type DownloadState = "queued" | "downloading" | "paused" | "stalled" | "failed";

/** One unfinished download, whichever backend runs it. */
export interface DownloadStatus {
  /** `torrent:<hash>` for torrents, a UUID for direct downloads. */
  readonly id: string;
  readonly kind: DownloadKind;
  readonly name: string;
  readonly showFolder: string | null;
  readonly state: DownloadState;
  readonly progress: number;
  readonly downloadSpeed: number;
  /** Seconds left, or 0 when unknown. */
  readonly eta: number;
  readonly completed: number;
  /** Total bytes, or 0 when unknown (a stream whose size shows only at the end). */
  readonly size: number;
  /** Unix seconds. */
  readonly addedOn: number;
  readonly error: string | null;
}

/** An admin-created key an agent (the MCP server) signs requests with. */
export interface AgentKey {
  readonly id: number;
  readonly name: string;
  /** The admin it acts as. */
  readonly createdBy: string;
  /** Epoch ms. */
  readonly createdAt: number;
  readonly lastUsedAt: number | null;
}

/** What to download. A season is one torrent, or one file item per episode. */
export type DownloadItem =
  | { readonly kind: "torrent"; readonly magnet: string }
  | {
    readonly kind: "file";
    readonly url: string;
    /** File name in the show folder; HLS streams are saved as `.mp4`. */
    readonly fileName: string;
    readonly headers?: Readonly<Record<string, string>>;
  };
