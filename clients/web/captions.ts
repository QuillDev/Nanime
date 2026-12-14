import { subtitleUrl } from "./lib/urls.ts";

function activeCaption(track: TextTrack): string {
  const lines: string[] = [];
  for (const cue of track.activeCues ?? []) {
    if (cue instanceof VTTCue) {
      lines.push(cue.getCueAsHTML().textContent ?? "");
    }
  }
  return lines.join("\n");
}

interface NativeVideo extends HTMLVideoElement {
  readonly webkitEnterFullscreen?: () => void;
}

export async function fullscreen(video?: NativeVideo): Promise<void> {
  if (document.fullscreenElement) {
    await document.exitFullscreen();
  } else if (document.fullscreenEnabled) {
    await document.documentElement.requestFullscreen();
  } else {
    video?.webkitEnterFullscreen?.();
  }
}

export function captions(video: HTMLVideoElement, rel: string | null, emit: (value: { caption: string } | { fullscreen: boolean }) => void) {
  let element: HTMLTrackElement | null = null;
  let native = false;
  function sync(): void {
    if (element !== null) {
      element.track.mode = native ? "showing" : "hidden";
      emit({ caption: native ? "" : activeCaption(element.track) });
    }
  }
  function clear(): void {
    if (element !== null) {
      element.track.removeEventListener("cuechange", sync);
      element.track.mode = "disabled";
      element.remove();
      element = null;
      emit({ caption: "" });
    }
  }
  function select(index: number | null, offset: number): void {
    clear();
    if (index !== null && rel !== null) {
      element = document.createElement("track");
      element.kind = "captions";
      element.src = subtitleUrl(rel, index, offset);
      video.append(element);
      element.track.addEventListener("cuechange", sync);
      sync();
    }
  }
  function fullscreenChanged(event: Event): void {
    native = event.type === "webkitbeginfullscreen";
    emit({ fullscreen: native });
    sync();
  }
  video.addEventListener("webkitbeginfullscreen", fullscreenChanged);
  video.addEventListener("webkitendfullscreen", fullscreenChanged);
  video.addEventListener("seeked", sync);
  return { select };
}
