import type {
  FragmentLoaderConstructor,
  FragmentLoaderContext,
  HlsConfig,
  Loader,
  LoaderCallbacks,
  LoaderConfiguration,
  LoaderContext,
  LoaderStats,
} from "hls.js";

export interface HlsSessionCredentials {
  readonly session: string;
  readonly lease: string;
}

export interface HlsSessionRenewal {
  readonly current: () => HlsSessionCredentials;
  readonly renew: (expiredSession: string, startAt?: number) => Promise<HlsSessionCredentials | null>;
}

const SESSION_EXPIRED_STATUS = new Set([404, 410]);

type FragmentErrorArguments = Parameters<LoaderCallbacks<FragmentLoaderContext>["onError"]>;
type FragmentSuccessArguments = Parameters<LoaderCallbacks<FragmentLoaderContext>["onSuccess"]>;
type FragmentTimeoutArguments = Parameters<LoaderCallbacks<FragmentLoaderContext>["onTimeout"]>;
type FragmentAbortArguments = Parameters<NonNullable<LoaderCallbacks<FragmentLoaderContext>["onAbort"]>>;
type FragmentProgressArguments = Parameters<NonNullable<LoaderCallbacks<FragmentLoaderContext>["onProgress"]>>;

interface RewrittenSegmentUrl {
  readonly url: string;
  readonly session: string | null;
}

interface FragmentRetryContext {
  readonly args: FragmentErrorArguments;
  readonly callbacks: LoaderCallbacks<FragmentLoaderContext>;
  readonly context: FragmentLoaderContext;
  readonly expiredSession: string;
  readonly loaderConfig: LoaderConfiguration;
}

function rewriteSegmentUrl(url: string, credentials: HlsSessionCredentials): RewrittenSegmentUrl {
  const parsed = new URL(url, globalThis.location.href);
  if (parsed.pathname !== "/hls/seg") {
    return { url, session: null };
  }
  parsed.searchParams.set("session", credentials.session);
  parsed.searchParams.set("lease", credentials.lease);
  return { url: parsed.href, session: credentials.session };
}

function forwardRetryCallbacks(
  stats: LoaderStats,
  callbacks: LoaderCallbacks<FragmentLoaderContext>,
): LoaderCallbacks<FragmentLoaderContext> {
  const forwarded: LoaderCallbacks<FragmentLoaderContext> = {
    onSuccess(...args: FragmentSuccessArguments) {
      Object.assign(stats, args[1]);
      callbacks.onSuccess(args[0], stats, args[2], args[3]);
    },
    onError(...args: FragmentErrorArguments) {
      Object.assign(stats, args[3]);
      callbacks.onError(args[0], args[1], args[2], stats);
    },
    onTimeout(...args: FragmentTimeoutArguments) {
      Object.assign(stats, args[0]);
      callbacks.onTimeout(stats, args[1], args[2]);
    },
  };
  if (callbacks.onAbort !== undefined) {
    const { onAbort } = callbacks;
    forwarded.onAbort = (...args: FragmentAbortArguments) => {
      Object.assign(stats, args[0]);
      onAbort(stats, args[1], args[2]);
    };
  }
  if (callbacks.onProgress !== undefined) {
    const { onProgress } = callbacks;
    forwarded.onProgress = (...args: FragmentProgressArguments) => {
      Object.assign(stats, args[0]);
      onProgress(stats, args[1], args[2], args[3]);
    };
  }
  return forwarded;
}

/**
 * Rewrites segment URLs to the active on-demand session and silently opens a
 * fresh session on 404/410 before failing, so expiry never reloads `<video>`.
 */
export function renewableFragmentLoader(renewal: HlsSessionRenewal): FragmentLoaderConstructor {
  return class RenewableFragmentLoader implements Loader<FragmentLoaderContext> {
    context: FragmentLoaderContext | null = null;
    stats: LoaderStats;
    private readonly hlsConfig: HlsConfig;
    private network: Loader<LoaderContext>;
    private aborted = false;
    private renewing = false;
    private activeCallbacks: LoaderCallbacks<FragmentLoaderContext> | null = null;

    constructor(config: HlsConfig) {
      this.hlsConfig = config;
      const NetworkLoader = config.loader;
      this.network = new NetworkLoader(config);
      this.stats = this.network.stats;
    }

    load(
      context: FragmentLoaderContext,
      loaderConfig: LoaderConfiguration,
      callbacks: LoaderCallbacks<FragmentLoaderContext>,
    ): void {
      this.context = context;
      this.activeCallbacks = callbacks;
      const target = rewriteSegmentUrl(context.url, renewal.current());
      const firstContext = target.url === context.url ? context : { ...context, url: target.url };
      this.network.load(firstContext, loaderConfig, {
        ...callbacks,
        onError: (...args: FragmentErrorArguments) => {
          if (target.session === null || !SESSION_EXPIRED_STATUS.has(args[0].code)) {
            callbacks.onError(...args);
            return;
          }
          this.renewAndRetry({ args, callbacks, context, expiredSession: target.session, loaderConfig });
        },
      } as LoaderCallbacks<LoaderContext>);
    }

    private retryWithCredentials(retry: FragmentRetryContext, next: HlsSessionCredentials): void {
      const retryTarget = rewriteSegmentUrl(retry.context.url, next);
      const NetworkLoader = this.hlsConfig.loader;
      this.network.destroy();
      this.network = new NetworkLoader(this.hlsConfig);
      this.network.load(
        { ...retry.context, url: retryTarget.url },
        retry.loaderConfig,
        forwardRetryCallbacks(this.stats, retry.callbacks) as LoaderCallbacks<LoaderContext>,
      );
    }

    private renewAndRetry(retry: FragmentRetryContext): void {
      this.renewing = true;
      const { start } = retry.context.frag;
      const startAt = Number.isFinite(start) && start > 0 ? start : undefined;
      void (async (): Promise<void> => {
        const next = await renewal.renew(retry.expiredSession, startAt);
        this.renewing = false;
        if (this.aborted) {
          return;
        }
        if (next === null) {
          retry.callbacks.onError(...retry.args);
          return;
        }
        this.retryWithCredentials(retry, next);
      })();
    }

    abort(): void {
      this.aborted = true;
      if (this.renewing) {
        this.renewing = false;
        this.stats.aborted = true;
        if (this.context !== null) {
          this.activeCallbacks?.onAbort?.(this.stats, this.context, null);
        }
        return;
      }
      this.network.abort();
    }

    destroy(): void {
      this.aborted = true;
      this.renewing = false;
      this.activeCallbacks = null;
      this.network.destroy();
    }
  };
}
