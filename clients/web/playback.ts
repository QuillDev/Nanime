import { streamUrl } from "./lib/urls.ts";
import { hlsUrl } from "./lib/hlsApi.ts";
import { markCodecUnplayable } from "./lib/hevcPlayback.ts";
import type { HlsErrorKind } from "./lib/hlsPlayback.ts";
import { attachManagedHls } from "./lib/managedHlsPlayback.ts";
import { absolutePlaybackPosition, hlsTimelineOffset, planHlsSeek } from "./lib/mediaTimeline.ts";
import { convertedStreamPreferred } from "./lib/streamPreference.ts";
import { captions, fullscreen } from "./captions.ts";
import type { Open, Status } from "./media.ts";

interface Source {
  readonly video: HTMLVideoElement;
  readonly tracks: ReturnType<typeof captions>;
  readonly events: AbortController;
  detach?: () => void;
  offset: number;
  codec: string | null;
  idleMs: number | null;
}

function releaseVideo(video: HTMLVideoElement): void {
  video.pause();
  video.removeAttribute("src");
  video.load();
  video.remove();
}

export class Playback {
  readonly id: number;
  private readonly state: Open;
  private readonly playerId = crypto.randomUUID();
  private readonly event: (json: string) => void;
  private source: Source | null = null;
  private direct: boolean;
  private level = 1;
  private retried = false;
  private retriedCodec = false;
  private hiddenAt: number | null = null;

  constructor(state: Open, event: (json: string) => void) {
    this.id = state.id;
    this.state = state;
    this.event = event;
    this.direct = state.sample || (state.direct && state.audio === null && !convertedStreamPreferred());
  }

  private emit(status: Status): void {
    const json = JSON.stringify({ id: this.id, ...status });
    queueMicrotask(() => this.event(json));
  }

  private makeVideo(): HTMLVideoElement {
    const video = document.createElement("video");
    video.playsInline = true;
    video.crossOrigin = "anonymous";
    video.preload = "auto";
    video.volume = this.level;
    video.muted = this.level === 0;
    video.defaultPlaybackRate = this.state.rate;
    document.body.prepend(video);
    return video;
  }

  start(): void {
    this.dispose();
    const video = this.makeVideo();
    const tracks = captions(video, this.state.sample ? null : this.state.rel, (status) => {
      if (this.source?.video === video) {
        this.emit(status);
      }
    });
    const source: Source = {
      video, tracks, events: new AbortController(), offset: 0, codec: null, idleMs: null,
    };
    this.source = source;
    this.listen(source);
    this.emit({ buffering: true, playing: this.state.playing, ended: false, error: "", caption: "", fullscreen: document.fullscreenElement !== null });
    this.attach(source);
  }

  private attach(source: Source): void {
    if (this.direct) {
      source.video.src = this.state.sample ? "./sample.mp4" : streamUrl(this.state.rel);
      if (this.state.playing) {
        void this.play();
      }
    } else {
      this.attachHls(source);
    }
  }

  private attachHls(source: Source): void {
    const { rel, audio, position } = this.state;
    source.offset = hlsTimelineOffset(position);
    source.detach = attachManagedHls({
      video: source.video,
      url: hlsUrl(rel, audio, position),
      resumeAt: position,
      timelineOffset: source.offset,
      // Use the latest play/pause intent at loadedmetadata, not a snapshot before fetch.
      shouldPlay: false,
      onTimelineOffset(offset) { source.offset = offset; },
      onPassthroughCodec(codec) { source.codec = codec; },
      onBackgroundIdleMs(idleMs) { source.idleMs = idleMs; },
      onError: (_detail, kind) => this.failed(source, kind),
    }, this.playerId);
  }

  private fallback(codec: string | null): void {
    if (codec !== null) {
      this.retriedCodec = true;
      markCodecUnplayable(codec);
    }
    this.direct = false;
    this.start();
  }

  private failed(source: Source, kind?: HlsErrorKind): void {
    if (this.source !== source) {
      return;
    }
    if (!this.state.sample && kind === "media" && !this.retriedCodec && (source.codec !== null || this.direct)) {
      this.fallback(source.codec);
    } else if (kind === "transcode-required") {
      this.dispose();
      this.emit({ error: "This video needs conversion on the server before it can play.", buffering: false, playing: false });
    } else if (kind === "expired" && !this.retried) {
      this.retried = true;
      this.start();
    } else {
      this.dispose();
      this.emit({ error: "Could not play this episode.", buffering: false, playing: false });
    }
  }

  private listen(source: Source): void {
    const { video, tracks } = source;
    const options = { signal: source.events.signal };
    video.addEventListener("loadedmetadata", () => {
      video.currentTime = Math.max(0, this.state.position - source.offset);
      video.playbackRate = this.state.rate;
      tracks.select(this.state.subtitle, source.offset);
      if (this.state.playing) {
        void this.play();
      }
    }, options);
    this.listenProgress(source);
    this.listenWindow(source);
    video.addEventListener("error", () => {
      this.failed(source, video.error?.code === MediaError.MEDIA_ERR_NETWORK ? "network" : "media");
    }, options);
  }

  private listenProgress(source: Source): void {
    const { video } = source;
    const options = { signal: source.events.signal };
    let last = 0;
    const report = (): void => {
      if (video.readyState < HTMLMediaElement.HAVE_METADATA) {
        return;
      }
      last = performance.now();
      this.state.position = absolutePlaybackPosition(video.currentTime, source.offset, null);
      const duration = video.duration + source.offset;
      this.emit({
        position: this.state.position, playing: !video.paused, ended: video.ended,
        buffering: video.seeking || (!video.paused && video.readyState < HTMLMediaElement.HAVE_FUTURE_DATA),
        duration: Number.isFinite(duration) && duration > 0 ? duration : undefined,
      });
    };
    video.addEventListener("timeupdate", () => {
      if (performance.now() - last >= 220) {
        report();
      }
    }, options);
    video.addEventListener("playing", () => {
      this.retried = false;
      this.state.playing = true;
      report();
    }, options);
    video.addEventListener("pause", () => {
      this.state.playing = false;
      report();
    }, options);
    for (const name of ["seeked", "waiting", "canplay", "ended"]) {
      video.addEventListener(name, report, options);
    }
  }

  private listenWindow(source: Source): void {
    const options = { signal: source.events.signal };
    document.addEventListener("fullscreenchange", () => {
      this.emit({ fullscreen: document.fullscreenElement !== null });
    }, options);
    document.addEventListener("visibilitychange", () => {
      if (document.hidden) {
        this.hiddenAt = Date.now();
      } else if (this.state.playing && this.stale()) {
        this.start();
      }
    }, options);
  }

  private stale(): boolean {
    const idle = this.source?.idleMs ?? null;
    return idle !== null && this.hiddenAt !== null && Date.now() - this.hiddenAt >= idle;
  }

  async play(): Promise<void> {
    this.state.playing = true;
    if (this.stale()) {
      this.start();
      return;
    }
    const { source } = this;
    if (source !== null && (this.direct || source.video.src !== "" || source.video.srcObject !== null)) {
      try {
        await source.video.play();
      } catch {
        if (this.source === source && source.video.paused) {
          this.pause();
        }
      }
    }
  }

  pause(): void {
    this.state.playing = false;
    this.source?.video.pause();
    this.emit({ playing: false, buffering: false });
  }

  seek(position: number): void {
    const { source } = this;
    this.state.position = position;
    if (source === null) {
      return;
    }
    const plan = planHlsSeek(position, source.offset, source.video.seekable);
    if (this.direct) {
      source.video.currentTime = position;
    } else if (plan.kind === "local") {
      source.video.currentTime = plan.time;
    } else {
      this.start();
    }
  }

  subtitle(index: number | null): void {
    this.state.subtitle = index;
    if (this.source !== null && this.source.video.readyState >= HTMLMediaElement.HAVE_METADATA) {
      this.source.tracks.select(index, this.source.offset);
    }
  }

  rate(rate: number): void {
    this.state.rate = rate;
    if (this.source !== null) {
      this.source.video.playbackRate = rate;
    }
  }

  volume(level: number): void {
    this.level = level;
    if (this.source !== null) {
      this.source.video.volume = level;
      this.source.video.muted = level === 0;
    }
  }

  async fullscreen(): Promise<void> {
    try {
      await fullscreen(this.source?.video);
    } catch {
      this.emit({ fullscreen: false });
    }
  }

  suspend(): void {
    this.pause();
    this.dispose();
  }

  resume(): void {
    if (this.source === null) {
      this.start();
    }
  }

  dispose(): void {
    const { source } = this;
    this.source = null;
    this.hiddenAt = null;
    if (source !== null) {
      source.events.abort();
      source.detach?.();
      releaseVideo(source.video);
    }
  }
}
