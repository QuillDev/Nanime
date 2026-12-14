import sign from "../assets/startup/sign.webp";
import sound from "../assets/startup/sign.wav";

function requestSound(context: AudioContext, signal: AbortSignal) {
  async function resume() {
    if (!document.hidden && context.state === "suspended") {
      try {
        await context.resume();
      } catch {
        // The dialog can close while the browser is waiting for a gesture.
      }
    }
  }
  for (const event of ["pointerdown", "click", "keydown"]) {
    document.addEventListener(event, resume, { capture: true, signal });
  }
  void resume();
}

async function audio(signal: AbortSignal) {
  try {
    const context = new AudioContext();
    signal.addEventListener("abort", () => { void context.close(); }, { once: true });
    requestSound(context, signal);
    const file = await fetch(sound, { signal });
    if (file.ok) {
      const buffer = await context.decodeAudioData(await file.arrayBuffer());
      return { context, buffer };
    }
  } catch {
    // The sign works without audio.
  }
  return null;
}

type Track = NonNullable<Awaited<ReturnType<typeof audio>>>;

function join(track: Track, ms: number) {
  const { context, buffer } = track;
  const source = context.createBufferSource();
  source.buffer = buffer;
  source.loop = true;
  source.loopStart = 2;
  source.connect(context.destination);
  // If audio was delayed, join the current frame rather than replaying the knocks.
  const seconds = ms / 1000;
  source.start(0, seconds < 4 ? seconds : 2 + seconds % 2);
}

function draw(view: HTMLElement, ms: number) {
  const frame = Math.floor(ms / 40);
  const index = frame < 100 ? frame : 50 + frame % 50;
  view.style.backgroundPosition = `${(index % 10) * 100 / 9}% ${Math.floor(index / 10) * 100 / 9}%`;
}

function dismiss(status: HTMLDialogElement, view: HTMLElement) {
  if (view.isConnected) {
    status.close();
    status.remove();
    document.querySelector<HTMLCanvasElement>("canvas[data-rune-canvas]")?.focus();
  }
}

function soundtrack(events: AbortController) {
  let track: Track | null = null;
  let started = false;
  async function prepare() {
    track = await audio(events.signal);
    if (document.hidden && !events.signal.aborted) {
      void track?.context.suspend();
    }
  }
  void prepare();
  return {
    sync(ms: number) {
      if (!started && track?.context.state === "running" && !document.hidden) {
        started = true;
        join(track, ms);
      }
    },
    pause() { void track?.context.suspend(); },
    resume() { void track?.context.resume(); },
  };
}

async function showSign(view: HTMLElement) {
  const image = new Image();
  image.src = sign;
  await image.decode();
  view.style.backgroundImage = `url(${sign})`;
}

async function play(status: HTMLDialogElement, view: HTMLElement) {
  const events = new AbortController();
  const track = soundtrack(events);
  try {
    await showSign(view);
  } catch {
    events.abort();
    dismiss(status, view);
    return;
  }
  animate(status, view, { events, track });
}

interface Playback {
  readonly events: AbortController;
  readonly track: ReturnType<typeof soundtrack>;
}

function animate(status: HTMLDialogElement, view: HTMLElement, playback: Playback) {
  const { track, events } = playback;
  let start = performance.now();
  let hidden = document.hidden ? start : null;
  document.addEventListener("visibilitychange", () => {
    if (document.hidden) {
      hidden = performance.now();
      track.pause();
    } else if (hidden !== null) {
      start += performance.now() - hidden;
      hidden = null;
      track.resume();
    }
  }, { signal: events.signal });
  function tick() {
    const ms = (hidden ?? performance.now()) - start;
    const done = ms >= 2000 && status.dataset["ready"] !== undefined;
    if (!view.isConnected || done || document.querySelector("[data-rune-error]")) {
      events.abort();
      dismiss(status, view);
      return;
    }
    track.sync(ms);
    draw(view, ms);
    requestAnimationFrame(tick);
  }
  tick();
}

export function startup() {
  const status = document.querySelector<HTMLDialogElement>("#status");
  const view = document.querySelector<HTMLElement>("#sign");
  if (!status || !view) {
    throw new Error("Missing startup screen");
  }
  status.addEventListener("cancel", (event) => event.preventDefault());
  status.showModal();
  void play(status, view);
  return () => {
    if (!status.isConnected) {
      document.body.append(status);
      status.showModal();
    }
    status.textContent = "Could not start nanime. Reload the page to try again.";
  };
}
