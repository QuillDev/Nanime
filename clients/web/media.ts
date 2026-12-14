import { z } from "zod";
import { copyText } from "./lib/clipboard.ts";
import { pickAndUpload } from "./lib/upload.ts";
import { Playback } from "./playback.ts";

export interface Status {
  readonly position?: number;
  readonly duration?: number | undefined;
  readonly playing?: boolean;
  readonly buffering?: boolean;
  readonly ended?: boolean;
  readonly caption?: string;
  readonly error?: string;
  readonly fullscreen?: boolean;
}

const id = z.uint32();
const position = z.number().nonnegative();
const subtitle = z.int32().nullable();
const rate = z.number().positive();
const open = z.object({
  op: z.literal("open"), id, position, rate, subtitle, sample: z.boolean().default(false),
  rel: z.string(), direct: z.boolean(), playing: z.boolean(), audio: z.int32().nullable(),
});
const command = z.discriminatedUnion("op", [
  open,
  z.object({ op: z.enum(["play", "pause", "fullscreen", "close", "loading"]), id }),
  z.object({ op: z.literal("seek"), id, position }),
  z.object({ op: z.literal("subtitle"), id, subtitle }),
  z.object({ op: z.literal("rate"), id, rate }),
  z.object({ op: z.literal("volume"), id, volume: z.number().min(0).max(1) }),
  z.object({ op: z.literal("frost"), fraction: z.number().min(0).max(1) }),
  z.object({ op: z.literal("copyInvite"), url: z.string() }),
  z.object({ op: z.literal("copyText"), tag: z.string(), text: z.string() }),
  z.object({
    op: z.literal("pickUpload"),
    kind: z.enum(["media", "subtitle"]),
    folder: z.string().optional(),
    path: z.string().optional(),
    offsetSeconds: z.number().optional(),
  }),
  z.object({ op: z.literal("route"), path: z.string(), replace: z.boolean().default(false) }),
]);
export type Open = z.infer<typeof open>;
type Command = z.infer<typeof command>;

function control(player: Playback, action: Command): void {
  switch (action.op) {
    case "play": { return void player.play(); }
    case "pause": { return player.pause(); }
    case "seek": { return player.seek(action.position); }
    case "subtitle": { return player.subtitle(action.subtitle); }
    case "rate": { return player.rate(action.rate); }
    case "volume": { return player.volume(action.volume); }
    case "fullscreen": { return void player.fullscreen(); }
    default: { break; }
  }
}

async function copyInvite(url: string, event: (json: string) => void): Promise<void> {
  const copiedInvite = await copyText(url).catch(() => false);
  event(JSON.stringify({ copiedInvite }));
}

async function copyTaggedText(tag: string, text: string, event: (json: string) => void): Promise<void> {
  const ok = await copyText(text).catch(() => false);
  event(JSON.stringify({ copiedText: tag, ok }));
}

function frost(fraction: number): void {
  const layer = document.querySelector<HTMLElement>("#frost");
  if (layer !== null) {
    layer.hidden = fraction === 0;
    layer.style.width = `${String(fraction * 100)}%`;
  }
}

function applyRoute(path: string, replace: boolean): void {
  if (!path.startsWith("/") || path.startsWith("//") || path.includes("#setup=")) {
    return;
  }
  const current = `${location.pathname}${location.search}${location.hash}`;
  if (path === current) {
    return;
  }
  if (replace) {
    history.replaceState(null, "", path);
  } else {
    history.pushState(null, "", path);
  }
}

export function mediaHost(event: (json: string) => void) {
  let active: Playback | null = null;
  let current: number | null = null;
  function activate(playerId: number, player: Playback | null): void {
    active?.dispose();
    current = playerId;
    active = player;
    active?.start();
  }
  function close(): void {
    current = null;
    frost(0);
    active?.dispose();
    active = null;
    if (document.fullscreenElement !== null) {
      void document.exitFullscreen();
    }
  }
  globalThis.addEventListener("popstate", () => {
    event(JSON.stringify({
      routeChange: {
        pathname: location.pathname,
        search: location.search,
        hash: location.hash,
      },
    }));
  });
  globalThis.addEventListener("pagehide", () => {
    active?.suspend();
  });
  globalThis.addEventListener("pageshow", () => {
    active?.resume();
  });
  return (json: string): void => {
    const action = command.parse(JSON.parse(json));
    if (action.op === "frost") {
      frost(action.fraction);
    } else if (action.op === "copyInvite") {
      void copyInvite(action.url, event);
    } else if (action.op === "copyText") {
      void copyTaggedText(action.tag, action.text, event);
    } else if (action.op === "pickUpload") {
      pickAndUpload(action, (payload) => event(JSON.stringify({ uploadEvent: payload })));
    } else if (action.op === "route") {
      applyRoute(action.path, action.replace);
    } else if (action.op === "open" || action.op === "loading") {
      activate(action.id, action.op === "open" ? new Playback(action, event) : null);
    } else if (action.op === "close" && current === action.id) {
      close();
    } else if (active?.id === action.id) {
      control(active, action);
    }
  };
}
