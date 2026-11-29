export type PreferredAudioLanguage = "en" | "ja";

export interface AudioTrackPreference {
  readonly language: string;
  readonly label: string;
}

export type SubtitleTrackPreference =
  | { readonly mode: "off" }
  | { readonly mode: "track"; readonly language: string; readonly label: string };

export interface ShowTrackPreference {
  readonly audio: AudioTrackPreference | null;
  readonly subtitle: SubtitleTrackPreference | null;
}

export type ShowTrackPreferences = Readonly<Record<string, ShowTrackPreference>>;

export interface SelectableAudioTrack {
  readonly index: number;
  readonly language: string;
  readonly label: string;
  readonly isDefault: boolean;
}

export interface AudioTrackSelectionOptions {
  readonly audioIndex: number | null;
  readonly preferredAudio?: AudioTrackPreference | null | undefined;
  readonly preferredLanguage?: string | null | undefined;
}

const LANGUAGE_ALIASES = new Map<string, PreferredAudioLanguage>([
  ["en", "en"],
  ["eng", "en"],
  ["ja", "ja"],
  ["jpn", "ja"],
]);

export function normalizedAudioLanguage(language: string): string {
  const base = language.trim().toLowerCase().replaceAll("_", "-").split("-", 1)[0] ?? "";
  return LANGUAGE_ALIASES.get(base) ?? base;
}

export function normalizedTrackLabel(label: string): string {
  return label.trim().toLowerCase();
}

export function isPreferredAudioLanguage(value: unknown): value is PreferredAudioLanguage {
  return value === "en" || value === "ja";
}

export function audioLanguageMatches(trackLanguage: string, preferredLanguage: string): boolean {
  return normalizedAudioLanguage(trackLanguage) === normalizedAudioLanguage(preferredLanguage);
}

function isKnownLanguage(language: string): boolean {
  const normalized = normalizedAudioLanguage(language);
  return normalized !== "" && normalized !== "und";
}

function matchShowAudioTrack<T extends SelectableAudioTrack>(
  tracks: readonly T[],
  preference: AudioTrackPreference,
): T | undefined {
  const targetLabel = normalizedTrackLabel(preference.label);
  const exact = tracks.find((track) => (
    audioLanguageMatches(track.language, preference.language) &&
    normalizedTrackLabel(track.label) === targetLabel
  ));
  if (exact !== undefined) {
    return exact;
  }
  return isKnownLanguage(preference.language)
    ? tracks.find((track) => audioLanguageMatches(track.language, preference.language))
    : undefined;
}

export function choosePreferredAudioTrack<T extends SelectableAudioTrack>(
  tracks: readonly T[],
  options: AudioTrackSelectionOptions,
): T | undefined | null {
  if (options.audioIndex !== null) {
    return tracks.find((track) => track.index === options.audioIndex) ?? null;
  }
  const byShow = options.preferredAudio === undefined || options.preferredAudio === null
    ? undefined
    : matchShowAudioTrack(tracks, options.preferredAudio);
  if (byShow !== undefined) {
    return byShow;
  }
  const byLanguage = options.preferredLanguage === undefined || options.preferredLanguage === null
    ? undefined
    : tracks.find((track) => audioLanguageMatches(track.language, options.preferredLanguage ?? ""));
  return byLanguage ?? tracks.find((track) => track.isDefault) ?? tracks[0];
}
