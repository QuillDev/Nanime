import { api, unwrap } from "./api.ts";
import type { AniListMedia, MetadataProvider, ShowMetadata } from "./types.ts";
import {
  canUseOfflineFallback,
  offlineMetadataFallback,
  rememberOfflineMetadata,
} from "./offline/runtime.ts";

export async function fetchShowMetadata(signal: AbortSignal): Promise<ShowMetadata> {
  try {
    const metadata = unwrap(
      await api.api.metadata.get({ fetch: { signal } }),
      "Metadata request",
    );
    rememberOfflineMetadata(metadata);
    return metadata;
  } catch (error: unknown) {
    if (canUseOfflineFallback(error)) {
      return offlineMetadataFallback();
    }
    throw error;
  }
}

export async function searchMetadata(search: string, provider: MetadataProvider, signal: AbortSignal): Promise<readonly AniListMedia[]> {
  return unwrap(
    await api.api.anilist.search.get({ query: { q: search, provider }, fetch: { signal } }),
    "Metadata search",
  );
}

export interface MetadataLink {
  readonly key: string;
  readonly id: number;
  readonly provider?: MetadataProvider;
  readonly manualTitle?: string;
}

export async function linkMetadata(link: MetadataLink): Promise<AniListMedia> {
  const { key, id, manualTitle, provider = "anilist" } = link;
  if (manualTitle === undefined) { return unwrap(await api.api.anilist.link.post({ key, id, provider }), "Metadata link"); }
  return unwrap(await api.api.anilist.link.post({ key, id, manualTitle }), "Manual AniList link");
}
