import type {
  HlsConfig,
  Loader,
  LoaderCallbacks,
  LoaderConfiguration,
  LoaderContext,
  LoaderStats,
  PlaylistLoaderConstructor,
  PlaylistLoaderContext,
  RetryConfig,
} from "hls.js";
import hlsWorkerUrl from "hls.js/dist/hls.worker.js?url";
import { renewableFragmentLoader, type HlsSessionRenewal } from "./hlsFragmentRenewal.ts";

interface StreamOptions {
  readonly url: string;
  readonly resumeAt: number;
  readonly timelineOffset: number;
  readonly playlist?: string;
  readonly sessionRenewal?: HlsSessionRenewal;
}

const RETRYABLE_MANIFEST_STATUS = new Set([404, 425, 429, 503]);
type ManifestRetryArguments = Parameters<NonNullable<RetryConfig["shouldRetry"]>>;

function retryTransientManifest(
  ...arguments_: ManifestRetryArguments
): boolean {
  const [retryConfig, retryCount, , response, retry] = arguments_;
  const retriesRemain = retryConfig !== null && retryConfig !== undefined &&
    retryCount < retryConfig.maxNumRetry;
  return retry || retriesRemain && RETRYABLE_MANIFEST_STATUS.has(response?.code ?? 0);
}

function servedStats(bytes: number): LoaderStats {
  const now = performance.now();
  return {
    aborted: false, loaded: bytes, retry: 0, total: bytes, chunkCount: 0, bwEstimate: 0,
    loading: { start: now, first: now, end: now },
    parsing: { start: 0, end: 0 },
    buffering: { start: 0, first: 0, end: 0 },
  };
}

function prefetchedPlaylistLoader(url: string, playlist: string): PlaylistLoaderConstructor {
  const target = new URL(url, globalThis.location.href).href;
  let unused = true;
  return class PrefetchedPlaylistLoader implements Loader<PlaylistLoaderContext> {
    context: PlaylistLoaderContext | null = null;
    stats: LoaderStats = servedStats(0);
    private readonly network: Loader<LoaderContext>;
    private timer: ReturnType<typeof setTimeout> | undefined = undefined;

    constructor(config: HlsConfig) {
      const NetworkLoader = config.loader;
      this.network = new NetworkLoader(config);
    }

    load(context: PlaylistLoaderContext, config: LoaderConfiguration, callbacks: LoaderCallbacks<PlaylistLoaderContext>): void {
      if (!unused || new URL(context.url, globalThis.location.href).href !== target) {
        this.network.load(context, config, callbacks as LoaderCallbacks<LoaderContext>);
        return;
      }
      unused = false;
      this.context = context;
      this.stats = servedStats(playlist.length);
      this.timer = setTimeout(() => {
        callbacks.onSuccess({ url: target, data: playlist, code: 200 }, this.stats, context, null);
      }, 0);
    }

    abort(): void {
      clearTimeout(this.timer);
      this.network.abort();
    }

    destroy(): void {
      clearTimeout(this.timer);
      this.network.destroy();
    }
  };
}

export function hlsConfig(options: StreamOptions): Partial<HlsConfig> {
  const config: Partial<HlsConfig> = {
    autoStartLoad: false,
    maxBufferLength: 30,
    maxMaxBufferLength: 30,
    enableWorker: true,
    workerPath: hlsWorkerUrl,
    manifestLoadPolicy: {
      default: {
        maxTimeToFirstByteMs: 10_000,
        maxLoadTimeMs: 20_000,
        timeoutRetry: { maxNumRetry: 2, retryDelayMs: 0, maxRetryDelayMs: 0 },
        errorRetry: {
          maxNumRetry: 3,
          retryDelayMs: 250,
          maxRetryDelayMs: 1000,
          shouldRetry: retryTransientManifest,
        },
      },
    },
    startPosition: Math.max(0, options.resumeAt - options.timelineOffset),
  };
  if (options.playlist !== undefined) {
    config.pLoader = prefetchedPlaylistLoader(options.url, options.playlist);
  }
  if (options.sessionRenewal !== undefined) {
    config.fLoader = renewableFragmentLoader(options.sessionRenewal);
  }
  return config;
}
