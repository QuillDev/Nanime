import { z } from "zod";
import type { AnimeMetadata, MediaDate } from "./metadataTypes.ts";

const image = z.object({ medium: z.string().nullish(), original: z.string().nullish() }).nullable();
const show = z.object({
  id: z.number().int().positive(), name: z.string(), url: z.string().startsWith("https://www.tvmaze.com/shows/"),
  image, summary: z.string().nullable(), premiered: z.string().nullable(), genres: z.array(z.string()),
  type: z.string(), status: z.string(), averageRuntime: z.number().nullable(),
  rating: z.object({ average: z.number().nullable() }),
});
const episode = z.object({
  season: z.number().int(), number: z.number().int().nullable(), name: z.string(), image,
});
const original = z.object({ url: z.string() });
const artwork = z.object({
  type: z.string().nullable(), main: z.boolean(), resolutions: z.object({ original }),
});
const details = show.extend({ _embedded: z.object({ episodes: z.array(episode), images: z.array(artwork) }) });

export class TvmazeError extends Error {
  public override readonly name = "TvmazeError";
}

async function request<T>(path: string, schema: z.ZodType<T>): Promise<T> {
  try {
    const response = await fetch(`https://api.tvmaze.com/${path}`, { signal: AbortSignal.timeout(15_000) });
    if (!response.ok) {
      throw new TvmazeError(`TVmaze returned ${String(response.status)}. Try again later.`);
    }
    return schema.parse(await response.json());
  } catch (error) {
    if (error instanceof TvmazeError) { throw error; }
    throw new TvmazeError("Could not load TVmaze metadata. Try again later.", { cause: error });
  }
}

function premiere(value: string | null): MediaDate | null {
  if (value === null) { return null; }
  const [year, month, day] = value.split("-").map(Number);
  return { year: year ?? null, month: month ?? null, day: day ?? null };
}

function metadata(item: z.infer<typeof show>): AnimeMetadata {
  const startDate = premiere(item.premiered);
  return {
    provider: "tvmaze", id: item.id, anilistId: null, idMal: null,
    title: { english: item.name, romaji: item.name, native: null },
    description: item.summary?.replaceAll(/<[^>]*>/gu, "").trim() ?? null,
    coverImage: { extraLarge: item.image?.original ?? null, large: item.image?.medium ?? null, color: null },
    bannerImage: null, episodes: null, duration: item.averageRuntime, season: null,
    seasonYear: startDate?.year ?? null, startDate, format: item.type, status: item.status, genres: item.genres,
    averageScore: item.rating.average === null ? null : Math.round(item.rating.average * 10),
    siteUrl: item.url, streamingEpisodes: [],
  };
}

export async function searchTvmaze(search: string): Promise<readonly AnimeMetadata[]> {
  const suffix = /\s+\((?<year>\d{4})\)$/u;
  const year = Number(suffix.exec(search)?.groups?.["year"]);
  const query = search.replace(suffix, "");
  const results = await request(`search/shows?q=${encodeURIComponent(query)}`, z.array(z.object({ show })));
  return results.map((result) => metadata(result.show)).toSorted((a, b) =>
    Number(b.seasonYear === year) - Number(a.seasonYear === year));
}

export async function fetchTvmaze(id: number): Promise<AnimeMetadata> {
  const item = await request(`shows/${String(id)}?embed[]=episodes&embed[]=images`, details);
  const { _embedded: { episodes, images } } = item;
  const backgrounds = images.filter((art) => art.type === "background");
  const backdrop = backgrounds.find((art) => art.main) ?? backgrounds[0] ?? images.find((art) => art.type === "banner");
  const streamingEpisodes = episodes.flatMap((entry) => entry.number === null ? [] : [{
    season: entry.season, title: `Episode ${String(entry.number)} - ${entry.name}`,
    thumbnail: entry.image?.original ?? entry.image?.medium ?? null, site: "TVmaze",
  }]);
  return { ...metadata(item), bannerImage: backdrop?.resolutions.original.url ?? null, episodes: streamingEpisodes.length, streamingEpisodes };
}
