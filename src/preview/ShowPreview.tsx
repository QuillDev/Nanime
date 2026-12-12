import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { AniListLinkDialog } from "../components/AniListLinkDialog.tsx";
import { homeMetadata } from "./homeFixtures.ts";
import { MediaHeader } from "../components/MediaHeader.tsx";
import { ShowPage } from "../components/ShowPage.tsx";
import type { ShowGroup } from "../lib/library.ts";
import type { PlaybackProgressMap } from "../types.ts";
import { previewMedia, previewUser } from "./fixtures.ts";
import { showPageMetadata } from "./seasonsFixtures.ts";

const noop = (): void => undefined;
const NO_SHOWS: readonly ShowGroup[] = [];

/** The real show page over fixture data, as an admin sees it. */
export function ShowPreview({ show, progress }: { readonly show: ShowGroup; readonly progress: PlaybackProgressMap }): React.JSX.Element {
  return (
    <>
      <MediaHeader user={previewUser} view="library" query="" shows={NO_SHOWS} metadata={showPageMetadata} onQueryChange={noop} onShowSelect={noop} overlay />
      <main className="mx-auto max-w-7xl px-6 py-6">
        <ShowPage
          show={show}
          media={previewMedia}
          metadata={showPageMetadata}
          progress={progress}
          canTranscode
          onBack={noop}
          onEpisodeSelect={noop}
        />
      </main>
    </>
  );
}

const matchTitle = "Lantern Street";
const matchClient = new QueryClient();
for (const matchSource of ["anilist", "tvmaze"] as const) {
  const titles = ["Lantern Street Detectives", "Lantern Street", "Lantern Street: After Dark"];
  const match = (name: string, index: number) => ({
    ...previewMedia,
    id: index + 1, provider: matchSource, title: { english: name, romaji: name, native: null },
    format: matchSource === "tvmaze" ? "Scripted" : "TV", seasonYear: 2026 - index * 3,
    episodes: matchSource === "tvmaze" ? null : 12,
    coverImage: Object.values(homeMetadata)[2 * index + 1]?.coverImage ?? previewMedia.coverImage,
  });
  matchClient.setQueryData(["metadata-search", matchSource, matchTitle], titles.map((name, index) => match(name, index)));
}

export function MatchPreview({ source }: { readonly source: "anilist" | "tvmaze" }): React.JSX.Element {
  return (
    <QueryClientProvider client={matchClient}>
      <AniListLinkDialog currentMedia={undefined} showProvider={source} metadataKey="show:Lantern Street" suggestedSearch={matchTitle} subject="show" onClose={noop} />
    </QueryClientProvider>
  );
}
