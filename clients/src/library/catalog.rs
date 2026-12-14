//! Metadata keys and episode order match shared/folderIdentity.ts and src/lib/library.ts.
use crate::{AppState, Entry, player};
use regex_lite::Regex;
use serde::Deserialize;
use std::{
    collections::{BTreeMap, HashMap},
    sync::LazyLock,
};

pub(super) type Metadata = HashMap<String, Media>;

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub(super) struct Media {
    id: i64,
    pub provider: String,
    pub site_url: Option<String>,
    title: Title,
    pub anilist_id: Option<i64>,
    pub description: Option<String>,
    pub genres: Vec<String>,
    format: Option<String>,
    pub episodes: Option<i64>,
    pub average_score: Option<i64>,
    season_year: Option<i64>,
    start_date: Option<Date>,
    pub banner_image: Option<String>,
    cover_image: Cover,
    streaming_episodes: Vec<Still>,
}

#[derive(Deserialize, Default)]
struct Title {
    english: Option<String>,
    romaji: String,
    native: Option<String>,
}
#[derive(Deserialize)]
struct Date {
    year: Option<i64>,
}
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Cover {
    extra_large: Option<String>,
    large: Option<String>,
}
#[derive(Deserialize)]
struct Still {
    title: String,
    thumbnail: Option<String>,
    season: Option<i64>,
}

impl Media {
    pub fn name(&self) -> &str {
        self.title.english.as_deref().unwrap_or(&self.title.romaji)
    }
    pub fn movie(&self) -> bool {
        self.format.as_deref() == Some("MOVIE")
    }
    fn total_episodes(&self) -> Option<i64> {
        if self.movie() { Some(1) } else { self.episodes }
    }
    pub fn cover(&self) -> Option<&str> {
        self.cover_image
            .extra_large
            .as_deref()
            .or(self.cover_image.large.as_deref())
    }
    pub fn year(&self) -> Option<i64> {
        self.season_year.or_else(|| self.start_date.as_ref()?.year)
    }
    fn identity(&self) -> String {
        format!("{}:{}", self.provider, self.id)
    }
}

#[derive(Clone)]
pub(crate) struct SeasonGroup {
    pub(super) key: String,
    pub provider: String,
    pub site_url: Option<String>,
    pub anilist_id: Option<i64>,
    pub total_episodes: Option<i64>,
    pub media_title: String,
    pub title: String,
    pub cover: Option<String>,
    pub range: std::ops::Range<usize>,
}

pub(super) struct Show {
    pub key: String,
    pub seasons: Vec<SeasonGroup>,
    pub media: Media,
    pub episodes: Vec<Episode>,
    pub added: i64,
    pub search: String,
}

pub(super) struct Episode {
    pub rel: String,
    pub media_identity: Option<String>,
    pub(super) show: String,
    pub code: String,
    pub name: String,
    pub still: Option<String>,
    pub anilist: Option<(i64, i64, Option<i64>)>,
}

pub(crate) fn playlist(s: &AppState, rel: &str) -> (Vec<player::Episode>, Vec<SeasonGroup>) {
    let Some(show) = s
        .library
        .shows
        .iter()
        .find(|show| show.episodes.iter().any(|e| e.rel == rel))
    else {
        return Default::default();
    };
    let episodes = show
        .episodes
        .iter()
        .map(|e| player::Episode {
            rel: e.rel.clone(),
            show: e.show.clone(),
            still: e.still.clone(),
            title: show.media.name().to_owned(),
            detail: if e.code.is_empty() {
                e.name.clone()
            } else {
                format!("{} · {}", e.code, e.name)
            },
            anilist: e.anilist,
        })
        .collect();
    (episodes, show.seasons.clone())
}

static TAG: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i:\(Season\s+(\d+)(?:\s*(?:pt\.?|part)\s*(\d+))?\))|\sS(0*\d{1,2})(?:[^\dE]|$)")
        .unwrap()
});
static SEASON: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:season|s)\s*(\d+)|(\d+)(?:st|nd|rd|th)\s+season|第\s*(\d+)\s*期").unwrap()
});
static PART: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\b(?:part|pt\.?)\s*(\d+)").unwrap());
static NUMBERED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\d{1,4})\.\s+(\S.*)$").unwrap());
static CODE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)s(\d+)e(\d+)").unwrap());
static EP: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\b(?:episode|ep|e)\s*(\d+)|\s-\s(\d+)[\s._-]").unwrap());
static STREAM: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^Episode\s+(\d+)(?:\s*-\s*)?").unwrap());

fn number(re: &Regex, text: &str) -> Option<i64> {
    re.captures(text)?
        .iter()
        .skip(1)
        .flatten()
        .find_map(|m| m.as_str().parse().ok())
}

pub(super) fn folder_identity(folder: &str) -> (String, String) {
    let mut parts = folder.split('/').filter(|s| !s.is_empty());
    let top = parts.next().unwrap_or("Unsorted");
    let nested = parts.collect::<Vec<_>>().join(" / ");
    if !nested.is_empty() {
        return (top.into(), nested);
    }
    let Some(tag) = TAG.captures(top) else {
        return (top.into(), "Episodes".into());
    };
    let prefix = top[..tag.get(0).unwrap().start()].trim();
    let alias = prefix
        .strip_suffix(')')
        .and_then(|t| t.rsplit_once('('))
        .map(|(_, t)| t.trim())
        .filter(|s| !s.is_empty());
    let title = alias
        .or_else(|| {
            prefix
                .strip_prefix('[')?
                .split_once(']')
                .map(|(_, s)| s.trim())
        })
        .unwrap_or(prefix);
    let n = tag
        .get(1)
        .or_else(|| tag.get(3))
        .unwrap()
        .as_str()
        .parse::<i64>()
        .unwrap_or(1);
    let part = tag
        .get(2)
        .and_then(|m| m.as_str().parse::<i64>().ok())
        .map(|n| format!(" Part {n}"))
        .unwrap_or_default();
    (title.to_owned(), format!("Season {n}{part}"))
}

struct Season<'a> {
    show: String,
    name: String,
    order: Option<i64>,
    media: Option<&'a Media>,
    entries: Vec<&'a Entry>,
}

fn season_title(season: &Season<'_>, primary: &Media) -> String {
    let own = season.media.filter(|m| m.provider != "tvmaze");
    if let Some(n) = season.order
        && !own.is_some_and(Media::movie)
    {
        let part = PART
            .captures(&season.name)
            .map(|m| format!(" Part {}", &m[1]))
            .unwrap_or_default();
        return format!("Season {n}{part}");
    }
    let name = own.map(Media::name).unwrap_or(&season.name);
    let name = NUMBERED
        .captures(name)
        .map_or(name, |m| m.get(2).unwrap().as_str());
    name.strip_prefix(primary.name())
        .map(|s| s.trim_start_matches([' ', ':', '-', '–', '—']))
        .filter(|s| !s.is_empty())
        .unwrap_or(name)
        .to_owned()
}

fn season_number(name: &str, show: &str, media: Option<&Media>) -> Option<i64> {
    number(&NUMBERED, name)
        .or_else(|| {
            let title = &media?.title;
            [
                title.english.as_deref(),
                Some(&title.romaji),
                title.native.as_deref(),
            ]
            .into_iter()
            .flatten()
            .find_map(|s| number(&SEASON, s))
        })
        .or_else(|| number(&SEASON, name))
        .or_else(|| number(&SEASON, show))
}

// Separate TVmaze seasons share a series id. Only season-specific matches may merge.
fn group<'a>(
    entries: &'a [Entry],
    metadata: &'a Metadata,
) -> BTreeMap<String, BTreeMap<String, Season<'a>>> {
    let mut shows = BTreeMap::new();
    let mut folders: BTreeMap<&str, Vec<&Entry>> = BTreeMap::new();
    for e in entries {
        folders.entry(&e.folder).or_default().push(e);
    }
    for (folder, files) in folders {
        let (show, name) = folder_identity(folder);
        let root = format!("show:{show}");
        let series = metadata.get(&root);
        let key = format!("{show} / {name}");
        let own = metadata
            .get(&format!("season:{key}"))
            .or_else(|| metadata.get(&key))
            .or_else(|| series.filter(|m| m.provider == "tvmaze"));
        let season = own
            .filter(|m| m.provider != "tvmaze")
            .map(Media::identity)
            .unwrap_or(key);
        let seasons = shows
            .entry(series.map(Media::identity).unwrap_or(root))
            .or_insert_with(BTreeMap::new);
        seasons
            .entry(season)
            .or_insert_with(|| Season {
                order: season_number(&name, &show, own),
                show,
                name,
                media: own,
                entries: Vec::new(),
            })
            .entries
            .extend(files);
    }
    shows
}

fn episode_numbers(file: &Entry) -> (Option<i64>, Option<i64>) {
    let code = CODE.captures(&file.name);
    let season = code.as_ref().and_then(|m| m[1].parse().ok());
    let episode = number(&NUMBERED, &file.name)
        .or_else(|| code.and_then(|m| m[2].parse().ok()))
        .or_else(|| number(&EP, &file.name));
    (season, episode)
}

// Compare digit runs numerically without assuming they fit in a machine integer.
fn natural_name(name: &str) -> Vec<(String, usize, String)> {
    let mut rest = name;
    let mut parts = Vec::new();
    while !rest.is_empty() {
        let (prefix, tail) = rest.split_at(
            rest.find(|c: char| c.is_ascii_digit())
                .unwrap_or(rest.len()),
        );
        let (digits, tail) = tail.split_at(
            tail.find(|c: char| !c.is_ascii_digit())
                .unwrap_or(tail.len()),
        );
        let digits = digits.trim_start_matches('0');
        parts.push((prefix.to_lowercase(), digits.len(), digits.to_owned()));
        rest = tail;
    }
    parts
}

fn season_episodes(season: Season<'_>, primary: &Media) -> Vec<Episode> {
    let media = season.media.unwrap_or(primary);
    let mut stills = HashMap::new();
    for still in &media.streaming_episodes {
        if let Some(n) = number(&STREAM, &still.title) {
            stills
                .entry((still.season.unwrap_or(1), n))
                .or_insert(still);
        }
    }
    let mut files = season.entries;
    files.sort_by_cached_key(|e| {
        let (sn, ep) = episode_numbers(e);
        (sn.or(season.order).unwrap_or(1), ep, natural_name(&e.name))
    });
    files
        .into_iter()
        .map(|file| {
            let (explicit, ep) = episode_numbers(file);
            let sn = explicit.or(season.order).unwrap_or(1);
            let target = if media.movie() { Some(1) } else { ep };
            let anilist = media
                .anilist_id
                .zip(target.filter(|n| *n > 0))
                .map(|(id, n)| (id, n, media.total_episodes()));
            let key = if media.provider == "tvmaze" { sn } else { 1 };
            let still = ep.and_then(|n| stills.get(&(key, n)));
            let stem = file
                .name
                .rsplit_once('.')
                .map_or(file.name.as_str(), |(s, _)| s);
            let name = if media.movie() {
                media.name().to_owned()
            } else {
                NUMBERED
                    .captures(stem)
                    .map(|m| m[2].trim().to_owned())
                    .or_else(|| {
                        still
                            .map(|s| STREAM.replace(&s.title, "").trim().to_owned())
                            .filter(|s| !s.is_empty())
                    })
                    .unwrap_or_else(|| {
                        ep.map_or_else(|| stem.to_owned(), |n| format!("Episode {n}"))
                    })
            };
            Episode {
                rel: file.rel.clone(),
                media_identity: file.media_identity.clone(),
                show: folder_identity(&file.folder).0,
                code: ep
                    .filter(|_| !media.movie())
                    .map(|n| format!("S{sn}E{n}"))
                    .unwrap_or_default(),
                name,
                still: still.and_then(|s| s.thumbnail.clone()),
                anilist,
            }
        })
        .collect()
}

pub(super) fn index(entries: &[Entry], metadata: &Metadata) -> Vec<Show> {
    let mut shows = Vec::new();
    for (key, seasons) in group(entries, metadata) {
        let mut seasons: Vec<_> = seasons.into_iter().collect();
        seasons.sort_by_key(|(_, s)| s.order.unwrap_or(i64::MAX));
        let first = &seasons[0].1;
        let main = metadata.get(&format!("show:{}", first.show));
        let own = first
            .media
            .filter(|m| seasons.len() == 1 && (main.is_none() || !m.movie()));
        let Some(primary) = own.or(main) else {
            continue;
        };
        let mut search = format!(
            "{} {} {}",
            primary.name(),
            primary.title.romaji,
            primary.title.native.as_deref().unwrap_or_default()
        );
        let mut added = 0;
        for file in seasons.iter().flat_map(|(_, s)| &s.entries) {
            search.push('\n');
            search.push_str(&file.rel);
            added = added.max(file.added_at.unwrap_or_default());
        }
        let mut episodes = Vec::new();
        let mut groups = Vec::new();
        for (key, season) in seasons {
            let title = season_title(&season, primary);
            let cover = season
                .media
                .and_then(Media::cover)
                .or_else(|| primary.cover())
                .map(str::to_owned);
            let start = episodes.len();
            let media = season.media.unwrap_or(primary);
            episodes.extend(season_episodes(season, primary));
            groups.push(SeasonGroup {
                key,
                provider: media.provider.clone(),
                site_url: media.site_url.clone(),
                anilist_id: media.anilist_id,
                total_episodes: media.total_episodes(),
                media_title: media.name().to_owned(),
                title,
                cover,
                range: start..episodes.len(),
            });
        }
        shows.push(Show {
            key,
            seasons: groups,
            media: Media {
                id: primary.id,
                provider: primary.provider.clone(),
                site_url: primary.site_url.clone(),
                anilist_id: primary.anilist_id,
                title: Title {
                    english: Some(primary.name().to_owned()),
                    ..Default::default()
                },
                season_year: primary.year(),
                average_score: primary.average_score,
                episodes: primary.episodes,
                description: primary.description.clone(),
                genres: primary.genres.clone(),
                format: primary.format.clone(),
                banner_image: primary.banner_image.clone(),
                cover_image: Cover {
                    extra_large: primary.cover().map(str::to_owned),
                    large: None,
                },
                ..Default::default()
            },
            episodes,
            search: search.to_lowercase(),
            added,
        });
    }
    shows.sort_by_cached_key(|s| s.media.name().to_lowercase());
    shows
}
