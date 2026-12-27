import type Hls from "hls.js";
import type { HlsConfig } from "hls.js";

export interface Found {
  readonly url: string;
  readonly hls: boolean;
  readonly offset?: number;
  readonly idleMs?: number;
  readonly config?: (hls: typeof Hls) => Partial<HlsConfig>;
  readonly release?: () => void;
}
export interface Problem<F extends Found> {
  readonly kind: "expired" | "media" | "network" | "unsupported";
  readonly status?: number;
  readonly error?: unknown;
  readonly source: string;
  readonly found: F | null;
  readonly attempts: number;
}
export function streamHost<F extends Found>(options: {
  readonly event: (json: string) => void;
  readonly resolve: (want: { source: string; position: number; signal: AbortSignal }) => Promise<F>;
  readonly hls?: () => Promise<typeof Hls>;
  readonly captions?: (want: { source: string; track: string; offset: number }) => string;
  readonly styled?: (want: { source: string; track: string; offset: number; video: HTMLVideoElement; signal: AbortSignal }) => Promise<boolean>;
  readonly recover?: (problem: Problem<F>) => boolean | string;
  readonly surface?: HTMLElement;
}): (json: string) => void;
