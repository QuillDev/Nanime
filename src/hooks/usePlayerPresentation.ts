import { useCallback, useEffect, useMemo, useRef, useState, type SyntheticEvent } from "react";
import type { PlayerPanelName } from "../components/PlayerChrome.tsx";
import type { SubtitleAppearance } from "../components/PlayerTracks.tsx";
import type { SubtitleTrack, SubtitleTrackPreference } from "../types.ts";
import {
  audioLanguageMatches,
  normalizedAudioLanguage,
  normalizedTrackLabel,
} from "../../shared/audioLanguage.ts";
import { ControlVisibilityController } from "../lib/controlVisibility.ts";
import type { PlaybackHandlers } from "./usePlayerProgress.ts";
import type { VideoControls } from "./useVideoControls.ts";

export { usePlayerSurfaceInteraction } from "./usePlayerSurfaceInteraction.ts";
const EMPTY_SUBTITLES: readonly SubtitleTrack[] = [];
const DEFAULT_APPEARANCE: SubtitleAppearance = { size: "medium" };
const APPEARANCE_KEY = "nanime-subtitle-appearance-v1";

function parseAppearance(value: unknown): SubtitleAppearance {
  if (typeof value === "object" && value !== null && "size" in value) {
    const { size } = value;
    if (size === "small" || size === "medium" || size === "large" || size === "xl" || size === "xxl") {
      return { size };
    }
  }
  return DEFAULT_APPEARANCE;
}

function loadAppearance(): SubtitleAppearance {
  try {
    const stored = localStorage.getItem(APPEARANCE_KEY);
    return stored === null ? DEFAULT_APPEARANCE : parseAppearance(JSON.parse(stored));
  } catch {
    return DEFAULT_APPEARANCE;
  }
}

export function subtitleClass(appearance: SubtitleAppearance): string {
  return `player-subtitle player-subtitle-${appearance.size} max-w-[90%] whitespace-pre-line text-center font-semibold leading-snug text-white`;
}

function subtitlePreference(track: SubtitleTrack): number {
  const english = /^(?:en|eng)$/iu.test(track.language) ? 100 : 0;
  const signsOnly = /signs?|songs?/iu.test(track.label) ? -50 : 0;
  const closedCaptions = /\bcc\b|\[cc\]/iu.test(track.label) ? -10 : 0;
  const plainEnglish = /^english$/iu.test(track.label.trim()) ? 20 : 0;
  return english + signsOnly + closedCaptions + plainEnglish;
}

function preferredSubtitleIndex(tracks: readonly SubtitleTrack[] | undefined): number | null {
  return (tracks ?? EMPTY_SUBTITLES).reduce<SubtitleTrack | null>((preferred, track) => (
    preferred === null || subtitlePreference(track) > subtitlePreference(preferred)
      ? track
      : preferred
  ), null)?.index ?? null;
}

function matchSubtitleTrack(
  tracks: readonly SubtitleTrack[],
  preference: Extract<SubtitleTrackPreference, { readonly mode: "track" }>,
): number | null {
  const targetLabel = normalizedTrackLabel(preference.label);
  const exact = tracks.find((track) => (
    audioLanguageMatches(track.language, preference.language) &&
    normalizedTrackLabel(track.label) === targetLabel
  ));
  if (exact !== undefined) {
    return exact.index;
  }
  const normalizedLanguage = normalizedAudioLanguage(preference.language);
  if (normalizedLanguage !== "" && normalizedLanguage !== "und") {
    const sameLanguage = tracks.filter((track) => audioLanguageMatches(track.language, preference.language));
    if (sameLanguage.length > 0) {
      return preferredSubtitleIndex(sameLanguage);
    }
  }
  return preferredSubtitleIndex(tracks);
}

function chosenSubtitleIndex(
  tracks: readonly SubtitleTrack[] | undefined,
  saved: SubtitleTrackPreference | null,
): number | null {
  if (saved === null) {
    return preferredSubtitleIndex(tracks);
  }
  if (saved.mode === "off") {
    return null;
  }
  const list = tracks ?? EMPTY_SUBTITLES;
  return list.length === 0 ? null : matchSubtitleTrack(list, saved);
}

export function useControlVisibility() {
  const [visible, setVisible] = useState(true);
  const controllerRef = useRef<ControlVisibilityController | null>(null);
  controllerRef.current ??= new ControlVisibilityController(setVisible);
  const handleActivity = useCallback(() => controllerRef.current?.activity(), []);
  const handleInteractionStart = useCallback(() => (
    controllerRef.current?.interactionStart()
  ), []);
  const handleInteractionEnd = useCallback(() => (
    controllerRef.current?.interactionEnd()
  ), []);
  const handleHide = useCallback(() => controllerRef.current?.hide(), []);
  useEffect(() => () => controllerRef.current?.dispose(), []);
  return {
    visible,
    handleActivity,
    handleHide,
    handleInteractionStart,
    handleInteractionEnd,
  };
}

interface SubtitleDisplayOptions {
  readonly preferredSubtitle?: SubtitleTrackPreference | null | undefined;
  readonly onSelectPreference?: ((preference: SubtitleTrackPreference) => void) | undefined;
}

function useVideoPictureStyle() {
  const [videoAspect, setVideoAspect] = useState<number | null>(null);
  const handleVideoResize = useCallback((event: SyntheticEvent<HTMLVideoElement>) => {
    const { videoWidth, videoHeight } = event.currentTarget;
    setVideoAspect(videoWidth > 0 && videoHeight > 0 ? videoWidth / videoHeight : null);
  }, []);
  const pictureStyle = useMemo(() => (
    videoAspect === null
      ? undefined
      : { width: `min(100%, ${String(videoAspect * 100)}cqh)`, height: `min(100%, ${String(100 / videoAspect)}cqw)` }
  ), [videoAspect]);
  return { pictureStyle, handleVideoResize };
}

export function useSubtitleDisplay(
  tracks: readonly SubtitleTrack[] | undefined,
  options: SubtitleDisplayOptions = {},
) {
  const { preferredSubtitle = null, onSelectPreference } = options;
  const [trackSelection, setTrackSelection] = useState<number | null | undefined>(undefined);
  const [cueText, setCueText] = useState("");
  const [appearance, setAppearance] = useState<SubtitleAppearance>(loadAppearance);
  const { pictureStyle, handleVideoResize } = useVideoPictureStyle();
  const selectedTrack = trackSelection === undefined
    ? chosenSubtitleIndex(tracks, preferredSubtitle)
    : trackSelection;
  const handleAppearance = useCallback((nextAppearance: SubtitleAppearance) => {
    setAppearance(nextAppearance);
    try {
      localStorage.setItem(APPEARANCE_KEY, JSON.stringify(nextAppearance));
    } catch {
      // Browser privacy settings may disable storage; the in-memory setting still works.
    }
  }, []);
  const handleTrack = useCallback((index: number | null) => {
    setTrackSelection(index);
    if (index === null) {
      onSelectPreference?.({ mode: "off" });
      return;
    }
    const track = (tracks ?? EMPTY_SUBTITLES).find((item) => item.index === index);
    if (track !== undefined) {
      onSelectPreference?.({ mode: "track", language: track.language, label: track.label });
    }
  }, [onSelectPreference, tracks]);
  return {
    appearance,
    cueText,
    pictureStyle,
    selectedTrack,
    handleAppearance,
    handleCueText: setCueText,
    handleTrack,
    handleVideoResize,
  };
}

/** Which side panel is open. A button opens its panel, or closes it when it is the one showing. */
export function usePlayerPanel() {
  const [panel, setPanel] = useState<PlayerPanelName | null>(null);
  const handleToggle = useCallback((name: PlayerPanelName) => {
    setPanel((open) => (open === name ? null : name));
  }, []);
  const handleParty = useCallback(() => {
    handleToggle("party");
  }, [handleToggle]);
  const handleClose = useCallback(() => {
    setPanel(null);
  }, []);
  return { panel, handleToggle, handleParty, handleClose };
}

interface PlaybackEventCallbacks {
  readonly onPlay: () => void;
  readonly onSourceMetadata: (event: SyntheticEvent<HTMLVideoElement>) => void;
}

export function usePlaybackEvents(
  progress: PlaybackHandlers,
  controls: VideoControls,
  callbacks: PlaybackEventCallbacks,
) {
  const { onPlay, onSourceMetadata } = callbacks;
  const {
    handleDurationChange,
    handlePause: handleControlsPause,
    handlePlay: handleControlsPlay,
  } = controls;
  const {
    handleEnded: handleProgressEnded,
    handleLoadedMetadata: handleProgressLoadedMetadata,
    handlePause: handleProgressPause,
    handlePlay: handleProgressPlay,
  } = progress;
  const handlePlay = useCallback((event: SyntheticEvent<HTMLVideoElement>) => {
    handleControlsPlay();
    handleProgressPlay(event);
    onPlay();
  }, [handleControlsPlay, handleProgressPlay, onPlay]);
  const handleLoadedMetadata = useCallback((event: SyntheticEvent<HTMLVideoElement>) => {
    onSourceMetadata(event);
    handleProgressLoadedMetadata(event);
    handleDurationChange(event);
  }, [handleDurationChange, handleProgressLoadedMetadata, onSourceMetadata]);
  const handlePause = useCallback((event: SyntheticEvent<HTMLVideoElement>) => {
    handleProgressPause(event);
    handleControlsPause();
  }, [handleControlsPause, handleProgressPause]);
  const handleEnded = useCallback((event: SyntheticEvent<HTMLVideoElement>) => {
    handleProgressEnded(event);
    handleControlsPause();
  }, [handleControlsPause, handleProgressEnded]);
  return { handlePlay, handleLoadedMetadata, handlePause, handleEnded };
}
