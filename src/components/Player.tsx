import { useWatchTogether, useWatchTogetherPosition } from "./WatchTogether.tsx";
import { useCallback } from "react";
import type {
  AniListPlaybackTarget,
  AudioTrackPreference,
  EpisodeDisplay,
  MediaEntry,
  PlaybackProgress,
  PreferredAudioLanguage,
  ShowTrackPreference,
  SubtitleTrackPreference,
} from "../types.ts";
import { usePlayerProgress, playerResumePosition } from "../hooks/usePlayerProgress.ts";
import { useVideoSource } from "../hooks/useVideoSource.ts";
import { PlayerDescription } from "./EpisodeNavigation.tsx";
import { CopyableErrorBoundary } from "./CopyableErrorBoundary.tsx";
import { CopyablePlaybackError } from "./CopyablePlaybackError.tsx";
import { PlayerSurface } from "./PlayerSurface.tsx";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "./ui/dialog.tsx";

// Escape and the TV remote's Back close an open side panel before they close the player.
function closeOpenPanel(event: Event): void {
  const close = document.querySelector<HTMLElement>("[data-player-panel-close]");
  if (close !== null) {
    event.preventDefault();
    close.click();
  }
}

// Focus the player itself rather than its first control, so OK and the arrows start out playing and seeking.
function focusPlayerFrame(event: Event): void {
  event.preventDefault();
  if (event.currentTarget instanceof HTMLElement) {
    event.currentTarget.focus();
  }
}

interface PlayerProps {
  readonly entry: MediaEntry;
  readonly episodeDisplay: EpisodeDisplay | null;
  readonly nextAvailable: boolean;
  readonly library: React.ComponentProps<typeof PlayerSurface>["library"];
  readonly initialProgress: PlaybackProgress | undefined;
  readonly onClose: () => void;
  readonly onNext: () => void;
  readonly anilistTarget: AniListPlaybackTarget | null;
  readonly knownDuration: number;
  readonly preferredAudioLanguage: PreferredAudioLanguage | null;
  readonly showPreference: ShowTrackPreference | null;
  readonly onSaveAudioPreference?: ((audio: AudioTrackPreference) => void) | undefined;
  readonly onSaveSubtitlePreference?: ((subtitle: SubtitleTrackPreference) => void) | undefined;
}

export function Player({
  entry,
  episodeDisplay,
  nextAvailable,
  library,
  initialProgress,
  onClose,
  onNext,
  anilistTarget,
  knownDuration,
  preferredAudioLanguage,
  showPreference,
  onSaveAudioPreference,
  onSaveSubtitlePreference,
}: PlayerProps): React.JSX.Element {
  const resumeAt = useWatchTogetherPosition(entry.rel, playerResumePosition(initialProgress));
  const hasAudioPreference = preferredAudioLanguage !== null || (showPreference?.audio ?? null) !== null;
  const {
    playbackError,
    videoRef,
    setVideo,
    handleVideoError,
    handlePlaying,
    handleSourceMetadata,
    handleAudioTrack,
    handleTimelineSeek,
    timelineOffset,
    playbackPosition,
    playbackMode,
    stream,
  } = useVideoSource(entry, resumeAt, hasAudioPreference);

  const together = useWatchTogether({ rel: entry.rel, videoRef, playbackPosition, onSeek: handleTimelineSeek });
  const progress = usePlayerProgress({
    anilistTarget,
    entry,
    knownDuration,
    resumeAt,
    timelineOffset,
    playbackPosition,
  });

  const handleClose = useCallback(() => {
    if (videoRef.current !== null && !videoRef.current.ended && !videoRef.current.paused) {
      progress.saveCurrentProgress(videoRef.current, false, "stopped");
    }
    onClose();
  }, [onClose, progress, videoRef]);
  const handleOpenChange = useCallback((open: boolean) => {
    if (!open) {
      handleClose();
    }
  }, [handleClose]);

  return (
    <Dialog open onOpenChange={handleOpenChange}>
      <DialogContent onOpenAutoFocus={focusPlayerFrame} onEscapeKeyDown={closeOpenPanel} className="left-0 top-0 block h-[100dvh] max-h-none w-screen max-w-none sm:max-w-none translate-x-0 translate-y-0 gap-0 border-0 p-0 rounded-none [&>[data-slot=dialog-close]]:hidden">
        <DialogHeader className="sr-only">
          <DialogTitle className="truncate pr-8">{entry.name}</DialogTitle>
          <DialogDescription>
            <PlayerDescription entry={entry} resumeAt={resumeAt} />
          </DialogDescription>
        </DialogHeader>
        <CopyableErrorBoundary title="The player encountered an error" onRecover={onClose}>
          <PlayerSurface
            playbackLocked={together.guestId !== null}
            entry={entry}
            preferredAudioLanguage={preferredAudioLanguage}
            showPreference={showPreference}
            onSaveAudioPreference={onSaveAudioPreference}
            onSaveSubtitlePreference={onSaveSubtitlePreference}
            playbackMode={playbackMode}
            episodeDisplay={episodeDisplay}
            timelineOffset={timelineOffset}
            knownDuration={knownDuration}
            videoRef={videoRef}
            setVideo={setVideo}
            handleVideoError={handleVideoError}
            handlePlaying={handlePlaying}
            handleSourceMetadata={handleSourceMetadata}
            onAudioTrack={handleAudioTrack}
            onTimelineSeek={handleTimelineSeek}
            playbackPosition={playbackPosition}
            progress={progress}
            nextAvailable={nextAvailable && together.guestId === null}
            onNext={onNext}
            onClose={handleClose}
            library={library}
            party={entry.offlineUrl === undefined ? together : null}
            stream={stream}
          />
        </CopyableErrorBoundary>
        {playbackError !== null && (
          <CopyablePlaybackError detail={playbackError} />
        )}
      </DialogContent>
    </Dialog>
  );
}
