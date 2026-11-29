import type { AudioTrackSelectionOptions } from "../shared/audioLanguage.ts";
import { audioTracks, chooseAudioTrack } from "./audioTracks.ts";

export { probeDuration } from "./mediaInfo.ts";

export async function selectedAudioIndex(
  abs: string,
  options: AudioTrackSelectionOptions,
): Promise<{ readonly index: number | null; readonly requiresSelection: boolean } | undefined> {
  const tracks = await audioTracks(abs);
  if (tracks.length === 0) {
    return options.audioIndex === null ? { index: null, requiresSelection: false } : undefined;
  }
  const fallback = chooseAudioTrack(tracks, { audioIndex: null });
  const selected = chooseAudioTrack(tracks, options);
  return selected === null
    ? undefined
    : { index: selected?.index ?? null, requiresSelection: selected?.index !== fallback?.index };
}
