import type {
  AuthUser,
  PlaybackProgress,
  TranscodePreset,
} from "../shared/types.ts";

export type {
  AudioTrackPreference,
  PreferredAudioLanguage,
  ShowTrackPreference,
  ShowTrackPreferences,
  SubtitleTrackPreference,
} from "../shared/audioLanguage.ts";

export type {
  AniListListEntry,
  AuthUser,
  LibraryStatus,
  LibraryActivityEvent,
  LibraryActivityState,
  MappingActivityState,
  MediaEntry,
  MetadataRefreshStatus,
  OfflineMediaArtifact,
  OfflineMediaStatus,
  PlaybackProgress,
  PlaybackAuditAction,
  PlaybackAuditEvent,
  PlaybackAuditOrigin,
  TrickplayManifest,
  DownloadItem,
  DownloadKind,
  DownloadState,
  DownloadStatus,
  TranscodePreset,
  UploadActivityState,
} from "../shared/types.ts";

export interface SubtitleTrack {
  readonly index: number;
  readonly codec: string;
  readonly language: string;
  readonly label: string;
  readonly sizeBytes: number | null;
}

export interface AudioTrack {
  readonly index: number;
  readonly codec: string;
  readonly language: string;
  readonly label: string;
  readonly channels: number;
  readonly isDefault: boolean;
  readonly sizeBytes: number | null;
}

export interface TrackPruneOperation {
  readonly path: string;
  readonly audioIndices: readonly number[];
  readonly subtitleIndices: readonly number[];
}

interface AniListTitle {
  readonly english: string | null;
  readonly romaji: string;
  readonly native: string | null;
}

interface AniListCoverImage {
  readonly extraLarge: string | null;
  readonly large: string | null;
  readonly color: string | null;
}

interface AniListEpisode {
  readonly title: string;
  readonly thumbnail: string | null;
  readonly season?: number | undefined;
  readonly site: string;
}

export interface MediaDate {
  readonly year: number | null;
  readonly month: number | null;
  readonly day: number | null;
}

export type MetadataProvider = "anilist" | "tvmaze";

export interface AniListMedia {
  readonly provider: MetadataProvider;
  readonly id: number;
  readonly anilistId: number | null;
  readonly idMal: number | null;
  readonly title: AniListTitle;
  readonly description: string | null;
  readonly coverImage: AniListCoverImage;
  readonly bannerImage: string | null;
  readonly episodes: number | null;
  readonly duration: number | null;
  readonly season: string | null;
  readonly seasonYear: number | null;
  readonly startDate: MediaDate | null;
  readonly format: string | null;
  readonly status: string | null;
  readonly genres: readonly string[];
  readonly averageScore: number | null;
  readonly siteUrl: string;
  readonly streamingEpisodes: readonly AniListEpisode[];
}

export type ShowMetadata = Readonly<Record<string, AniListMedia>>;

export interface AniListPlaybackTarget {
  readonly mediaId: number;
  readonly episode: number;
  readonly totalEpisodes: number | null;
  readonly title: string;
}

export interface EpisodeDisplay {
  readonly number: number | null;
  readonly title: string;
}

export type PlaybackProgressMap = Readonly<Record<string, PlaybackProgress>>;

export interface AniListAuthConfig {
  readonly enabled: boolean;
}

export interface AniListAccountStatus {
  readonly configured: boolean;
  readonly connected: boolean;
  readonly account: {
    readonly id: number;
    readonly name: string;
    readonly avatarUrl: string | null;
    readonly expiresAt: number;
  } | null;
}

export type AniListWatchStatus =
  | "NONE"
  | "CURRENT"
  | "PLANNING"
  | "COMPLETED"
  | "DROPPED"
  | "PAUSED"
  | "REPEATING";

export interface ProvisionedUser extends Omit<AuthUser, "preferredAudioLanguage"> {
  readonly passwordSet: boolean;
  readonly deactivated: boolean;
}

export interface StorageStatus {
  readonly totalBytes: number;
  readonly availableBytes: number;
}

export interface TranscodeJob {
  readonly id: string;
  readonly sourcePath: string;
  readonly preset: TranscodePreset;
  readonly status: "queued" | "processing" | "complete" | "failed" | "cancelled";
  readonly inputSize: number;
  readonly outputSize: number | null;
  readonly progress: number;
  readonly speed: number;
  readonly startedAt: number | null;
  readonly error: string | null;
  readonly originalDeleted: boolean;
  readonly createdAt: number;
  readonly updatedAt: number;
}

export interface MediaScan {
  readonly sourcePath: string;
  readonly status: "queued" | "scanning" | "complete" | "failed";
  readonly fileSize: number;
  readonly duration: number | null;
  readonly formatName: string | null;
  readonly videoCodec: string | null;
  readonly width: number | null;
  readonly height: number | null;
  readonly audioBytes: number;
  readonly subtitleBytes: number;
  readonly scannedAt: number | null;
  readonly error: string | null;
  readonly updatedAt: number;
}

/** Original or converted video in the player. */
export interface PlayerStreamChoice {
  /** The viewer chose the converted stream over the original video. */
  readonly converted: boolean;
  readonly onConverted: (converted: boolean) => void;
}
