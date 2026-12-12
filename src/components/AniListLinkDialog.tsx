import { useCallback, useState, type FormEvent } from "react";
import { Search } from "lucide-react";
import type { AniListMedia, MetadataProvider } from "../types.ts";
import { mediaTitle, providerNames } from "../lib/anilist.ts";
import { useLinkMetadata, useMetadataSearch } from "../hooks/useShowMetadata.ts";
import { Input } from "./ui/input.tsx";
import { ManualMetadataLink } from "./ManualMetadataLink.tsx";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "./ui/dialog.tsx";

interface SearchResultProps {
  readonly media: AniListMedia;
  readonly disabled: boolean;
  readonly onSelect: (id: number) => void;
}

function SearchResult({ media, disabled, onSelect }: SearchResultProps): React.JSX.Element {
  const handleClick = useCallback(() => {
    onSelect(media.id);
  }, [media.id, onSelect]);
  const cover = media.coverImage.large ?? media.coverImage.extraLarge;
  const detail = [media.format, media.seasonYear, media.episodes && `${String(media.episodes)} eps`]
    .filter((value) => value !== null)
    .join(" · ");

  return (
    <li className="border-b border-border last:border-b-0">
      <button
        type="button"
        disabled={disabled}
        onClick={handleClick}
        className="flex w-full items-center gap-3 py-3 text-left transition-colors hover:text-primary disabled:cursor-wait focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
      >
        {cover !== null && (
          <img src={cover} alt="" className="h-16 w-11 shrink-0 rounded object-cover" />
        )}
        <span className="min-w-0">
          <span className="block font-semibold">{mediaTitle(media)}</span>
          {media.title.english !== null && media.title.english !== media.title.romaji && (
            <span className="mt-1 block text-sm text-muted-foreground">
              {media.title.romaji}
            </span>
          )}
          <span className="mt-1 block text-xs uppercase tracking-wide text-muted-foreground">
            {detail}
          </span>
        </span>
      </button>
    </li>
  );
}

interface AniListLinkDialogProps {
  readonly showTitle?: string;
  readonly showProvider?: MetadataProvider | undefined;
  readonly currentMedia: AniListMedia | undefined;
  readonly metadataKey: string;
  readonly suggestedSearch: string;
  readonly subject: "show" | "season";
  readonly onClose: () => void;
}

function useLinkAction(metadataKey: string, provider: MetadataProvider, onClose: () => void) {
  const link = useLinkMetadata();
  const handleSelect = useCallback((id: number) => {
    link.mutate({ key: metadataKey, provider, id }, { onSuccess: onClose });
  }, [link, metadataKey, provider, onClose]);
  return { link, handleSelect };
}

export function AniListLinkDialog({
  currentMedia,
  showProvider,
  metadataKey,
  suggestedSearch,
  showTitle = suggestedSearch,
  subject,
  onClose,
}: AniListLinkDialogProps): React.JSX.Element {
  const [provider, setProvider] = useState<MetadataProvider>(currentMedia?.provider ?? showProvider ?? "anilist");
  const initial = provider === "tvmaze" ? showTitle : suggestedSearch;
  const [draft, setDraft] = useState(initial);
  const [searchTerm, setSearchTerm] = useState(initial);
  const results = useMetadataSearch(searchTerm, provider);
  const { link, handleSelect } = useLinkAction(metadataKey, provider, onClose);
  const handleProvider = useCallback((event: React.ChangeEvent<HTMLInputElement>) => {
    const next = event.target.value === "tvmaze" ? "tvmaze" : "anilist";
    const suggestion = next === "tvmaze" ? showTitle : suggestedSearch;
    const term = draft === initial ? suggestion : draft;
    link.reset();
    setProvider(next);
    setDraft(term);
    setSearchTerm(term.trim());
  }, [draft, initial, link, showTitle, suggestedSearch]);
  const handleSubmit = useCallback((event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    setSearchTerm(draft.trim());
  }, [draft]);
  const handleDraftChange = useCallback((event: React.ChangeEvent<HTMLInputElement>) => {
    setDraft(event.target.value);
  }, []);
  return (
    <Dialog open onOpenChange={onClose}>
      <DialogContent className="max-h-[90dvh] grid-cols-[minmax(0,1fr)] overflow-y-auto sm:max-w-xl">
        <DialogHeader>
          <DialogTitle>Match metadata</DialogTitle>
          <DialogDescription className="sr-only">Choose a source and match this {subject}.</DialogDescription>
        </DialogHeader>
        <fieldset disabled={link.isPending} className="flex gap-6 border-b border-border">
          <legend className="sr-only">Metadata source</legend>
          {(["anilist", "tvmaze"] as const).map((source) => (
            <label key={source} className="cursor-pointer">
              <input className="peer sr-only" type="radio" name="metadata-source" value={source} checked={source === provider} onChange={handleProvider} />
              <span className="block border-b-2 border-transparent py-2 text-sm font-medium text-muted-foreground transition-colors hover:text-foreground peer-checked:border-primary peer-checked:text-foreground">
                {providerNames[source]}
              </span>
            </label>
          ))}
        </fieldset>
        <form onSubmit={handleSubmit} className="flex gap-2">
          <Input
            value={draft}
            onChange={handleDraftChange}
            aria-label={`Search ${providerNames[provider]}`}
            placeholder="Show title…"
          />
          <button
            type="submit"
            disabled={draft.trim().length < 2}
            className="inline-flex size-10 shrink-0 items-center justify-center rounded-md bg-primary text-primary-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
          >
            <Search className="size-4" />
            <span className="sr-only">Search</span>
          </button>
        </form>
        <div className="max-h-[55vh] overflow-y-auto">
          {results.status === "pending" && (
            <p className="py-8 text-center text-sm text-muted-foreground">
              {searchTerm.length < 2 ? "Enter at least two characters." : `Searching ${providerNames[provider]}…`}
            </p>
          )}
          {results.status === "error" && (
            <p className="py-8 text-center text-sm text-destructive">
              {results.error.message}
            </p>
          )}
          {results.status === "success" && results.data.length === 0 && (
            <p className="py-8 text-center text-sm text-muted-foreground">No matches found.</p>
          )}
          {results.status === "success" && (
            <ul>
              {results.data.map((media) => (
                <SearchResult
                  key={media.id}
                  media={media}
                  disabled={link.isPending}
                  onSelect={handleSelect}
                />
              ))}
            </ul>
          )}
          {link.isError && (
            <p className="mt-3 text-sm text-destructive">{link.error.message}</p>
          )}
        </div>
        {provider === "anilist" ? (
          <ManualMetadataLink metadataKey={metadataKey} suggestedTitle={suggestedSearch} initialId={currentMedia?.anilistId} onClose={onClose} />
        ) : (
          <p className="text-xs text-muted-foreground">
            Data from <a className="hover:underline" href="https://www.tvmaze.com/" target="_blank" rel="noreferrer">TVmaze</a> · <a className="hover:underline" href="https://creativecommons.org/licenses/by-sa/4.0/" target="_blank" rel="noreferrer">CC BY-SA 4.0</a>
          </p>
        )}
      </DialogContent>
    </Dialog>
  );
}
