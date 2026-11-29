import { useCallback, useState } from "react";
import type { AudioTrack } from "../types.ts";
import { useAudioTracks } from "./useAudioTracks.ts";
import {
  choosePreferredAudioTrack,
  type AudioTrackPreference,
  type PreferredAudioLanguage,
} from "../../shared/audioLanguage.ts";

const EMPTY_AUDIO_TRACKS: readonly AudioTrack[] = [];

interface AudioSelection {
  readonly error: Error | null;
  readonly tracks: readonly AudioTrack[];
  readonly selectedTrack: number | null;
  readonly handleTrack: (index: number) => void;
}

interface AudioSelectionOptions {
  readonly enabled?: boolean;
  readonly preferredAudio?: AudioTrackPreference | null | undefined;
  readonly preferredLanguage?: PreferredAudioLanguage | null | undefined;
  readonly onSelectPreference?: ((audio: AudioTrackPreference) => void) | undefined;
}

export function useAudioSelection(
  rel: string,
  onTrack: (index: number) => void,
  options: AudioSelectionOptions = {},
): AudioSelection {
  const { enabled = true, preferredAudio = null, preferredLanguage = null, onSelectPreference } = options;
  const audio = useAudioTracks(rel, enabled);
  const [selection, setSelection] = useState<number | null>(null);
  const tracks = audio.data ?? EMPTY_AUDIO_TRACKS;
  const selectedTrack = choosePreferredAudioTrack(tracks, {
    audioIndex: selection,
    preferredAudio,
    preferredLanguage,
  })?.index ?? null;
  const handleTrack = useCallback((index: number) => {
    setSelection(index);
    onTrack(index);
    const track = tracks.find((item) => item.index === index);
    if (track !== undefined) {
      onSelectPreference?.({ language: track.language, label: track.label });
    }
  }, [onSelectPreference, onTrack, tracks]);
  return {
    error: audio.error,
    tracks,
    selectedTrack,
    handleTrack,
  };
}
