use super::*;
use nako_rune_ui::{Modal, TextInput};
use rune::TextEdit;
use serde_json::json;

#[derive(Deserialize)]
struct Title {
    english: Option<String>,
    romaji: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Media {
    id: u64,
    title: Title,
    format: Option<String>,
    season_year: Option<u32>,
    episodes: Option<u32>,
}

#[derive(Default)]
pub(super) struct Matcher {
    key: String,
    query: TextEdit,
    tv: bool,
    results: Vec<Media>,
    pub(super) manual: bool,
    id: TextEdit,
    title: TextEdit,
    search_id: u32,
    linking: bool,
    error: Option<String>,
}

impl Matcher {
    pub(super) fn is_open(&self) -> bool {
        !self.key.is_empty()
    }
    fn provider(&self) -> &'static str {
        if self.tv { "tvmaze" } else { "anilist" }
    }
    fn manual_id(&self) -> Option<u64> {
        self.id
            .text
            .trim()
            .parse()
            .ok()
            .filter(|id| (1..=9_007_199_254_740_991).contains(id))
    }
}

pub(crate) fn open(s: &mut AppState, key: String, title: String) {
    if !is_admin(s) {
        return;
    }
    s.management.matcher = Matcher {
        key,
        query: TextEdit::new(title),
        ..Default::default()
    };
    search(s);
}

pub(super) fn close(s: &mut AppState) -> bool {
    let m = &mut s.management.matcher;
    if m.key.is_empty() {
        return false;
    }
    if !m.linking {
        *m = Matcher::default();
    }
    true
}

fn search(s: &mut AppState) {
    if !is_admin(s) {
        return;
    }
    let m = &mut s.management.matcher;
    if m.linking || m.key.is_empty() {
        return;
    }
    let term = m.query.text.trim();
    m.search_id = 0;
    m.error = None;
    m.results.clear();
    if term.chars().count() < 2 {
        return;
    }
    if s.demo {
        m.results = preview_results();
        return;
    }
    static NEXT: AtomicU32 = AtomicU32::new(1);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    m.search_id = id;
    let query = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("provider", m.provider())
        .append_pair("q", term)
        .finish();
    request(
        "GET",
        &format!("/api/anilist/search?{query}"),
        None,
        move |s, status, bytes| {
            if !is_admin(s) || s.management.matcher.search_id != id {
                return;
            }
            let m = &mut s.management.matcher;
            m.search_id = 0;
            if status == 200 {
                match serde_json::from_slice(&bytes) {
                    Ok(items) => m.results = items,
                    Err(_) => m.error = Some("Could not read search results.".into()),
                }
            } else {
                m.error = Some(request_error(status, &bytes));
            }
        },
    );
}

fn link(s: &mut AppState, id: u64, manual: bool) {
    if !is_admin(s) {
        return;
    }
    let m = &mut s.management.matcher;
    if m.linking || m.key.is_empty() {
        return;
    }
    if s.demo {
        m.error = Some("Changes are unavailable in the preview.".into());
        return;
    }
    let mut body = json!({"provider": m.provider(), "key":m.key,"id":id});
    let title = m.title.text.trim();
    if manual && !m.tv && !title.is_empty() {
        body["manualTitle"] = json!(title);
    }
    m.linking = true;
    m.search_id = 0;
    m.error = None;
    let key = m.key.clone();
    request(
        "POST",
        "/api/anilist/link",
        Some(body),
        move |s, status, bytes| {
            if !is_admin(s) {
                return;
            }
            let m = &mut s.management.matcher;
            if (200..300).contains(&status) {
                if m.key == key {
                    *m = Matcher::default();
                }
                crate::library::load(s);
            } else if m.key == key {
                m.linking = false;
                m.error = Some(request_error(status, &bytes));
            }
        },
    );
}

fn result(item: &Media, busy: bool) -> El {
    let id = item.id;
    let name = item.title.english.as_ref().unwrap_or(&item.title.romaji);
    let mut info = col()
        .grow(1.)
        .shrink()
        .gap(4.)
        .child(label(name).wrap_anywhere());
    if name != &item.title.romaji {
        info = info.child(note(&item.title.romaji).wrap_anywhere());
    }
    let details = [
        item.format.clone(),
        item.season_year.map(|y| y.to_string()),
        item.episodes.map(|n| {
            if n == 1 {
                "1 episode".into()
            } else {
                format!("{n} episodes")
            }
        }),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" · ");
    if !details.is_empty() {
        info = info.child(small(details).wrap());
    }
    let entry = row()
        .w_full()
        .gap(8.)
        .px(6.)
        .center_y()
        .py(12.)
        .child(info)
        .child(icon(&icons::CHEVRON_RIGHT, 16.).color(muted()));
    if busy {
        return entry;
    }
    button(entry, &format!("Match {name}"))
        .key(format!("match-{id}"))
        .focus_ring(2., -2., pink())
        .on_press(move |s: &mut AppState| link(s, id, false))
}

fn manual(m: &Matcher, k: &Kit) -> El {
    let heading = "Manual AniList ID";
    let chevron = if m.manual {
        &icons::CHEVRON_DOWN
    } else {
        &icons::CHEVRON_RIGHT
    };
    let mut block = col().w_full().gap(10.).child(
        button(
            row()
                .w_full()
                .h(36.)
                .center_y()
                .gap(8.)
                .child(icon(chevron, 16.).color(muted()))
                .child(label(heading)),
            heading,
        )
        .expanded(m.manual)
        .on_press(|s: &mut AppState| s.management.matcher.manual = !s.management.matcher.manual),
    );
    if !m.manual {
        return block;
    }
    let id = m.manual_id();
    let valid = id.is_some() && m.title.text.trim().encode_utf16().count() <= 300;
    block = block
        .child(
            note("Add a title to save without contacting AniList. The ID won’t be verified.")
                .wrap(),
        )
        .child(
            TextInput::new("manual-title", &m.title)
                .label("Manual title")
                .placeholder("Title (optional)")
                .width(None)
                .height(40.)
                .read_only(m.linking)
                .on_edit(|s: &mut AppState| &mut s.management.matcher.title)
                .build(k),
        );
    block.child(
        row()
            .w_full()
            .center_y()
            .gap(10.)
            .child(
                el().grow(1.).shrink().child(
                    TextInput::new("manual-id", &m.id)
                        .label("AniList ID")
                        .placeholder("AniList ID")
                        .width(None)
                        .height(40.)
                        .read_only(m.linking)
                        .on_edit(|s: &mut AppState| &mut s.management.matcher.id)
                        .build(k),
                ),
            )
            .child(
                Button::new("Link ID")
                    .control_size(ControlSize::ExtraLarge)
                    .variant(ButtonVariant::Submit)
                    .disabled(!valid || m.linking)
                    .on_press(move |s: &mut AppState| {
                        if let Some(id) = id {
                            link(s, id, true);
                        }
                    })
                    .build(k),
            ),
    )
}

pub(super) fn modal(s: &AppState, cx: &Cx<AppState>, k: &Kit) -> Option<Modal<AppState>> {
    let m = &s.management.matcher;
    if m.key.is_empty() {
        return None;
    }
    let mut providers = row().gap(22.);
    for (title, tv) in [("AniList", false), ("TVmaze", true)] {
        providers = providers.child(tab_button(title, m.tv == tv).on_press(
            move |s: &mut AppState| {
                let m = &mut s.management.matcher;
                if m.tv != tv && !m.linking {
                    m.tv = tv;
                    search(s);
                }
            },
        ));
    }
    let short = m.query.text.trim().chars().count() < 2;
    let search_row = row()
        .w_full()
        .gap(10.)
        .center_y()
        .child(
            el().grow(1.).shrink().child(
                TextInput::new("match-query", &m.query)
                    .label("Show title")
                    .placeholder("Show title")
                    .width(None)
                    .height(42.)
                    .read_only(m.linking)
                    .on_edit(|s: &mut AppState| &mut s.management.matcher.query)
                    .on_submit(|s, _| search(s))
                    .build(k),
            ),
        )
        .child(
            Button::new("Search")
                .icon(&icons::SEARCH)
                .variant(ButtonVariant::Submit)
                .control_size(ControlSize::ExtraLarge)
                .disabled(short || m.linking)
                .on_press(search)
                .build(k),
        );
    let mut body = col()
        .w_full()
        .gap(12.)
        .child(
            note(
                m.key
                    .split_once(':')
                    .map_or(m.key.as_str(), |(_, name)| name),
            )
            .wrap_anywhere(),
        )
        .child(providers)
        .child(search_row);
    if m.linking {
        body = body.child(note("Saving match…"));
    }
    if let Some(error) = &m.error {
        body = body.child(note(error).color(amber()).wrap_anywhere());
    }
    if !m.results.is_empty() {
        let mut results = col().w_full();
        for media in &m.results {
            results = results.child(result(media, m.linking)).child(rule());
        }
        body = body.child(
            col()
                .w_full()
                .key("metadata-results")
                .max_h(cx.window_size().1 * if m.manual && !m.tv { 0.32 } else { 0.45 })
                .scroll(ScrollSpec::default())
                .scroll_margin(8.)
                .child(results),
        );
    } else if m.error.is_none() && !m.linking {
        body = body.child(
            note(if m.search_id != 0 {
                "Searching…"
            } else if short {
                "Enter at least two characters."
            } else {
                "No matches found."
            })
            .py(12.),
        );
    }
    if !m.tv {
        body = body.child(manual(m, k));
    } else {
        body = body.child(small("Data from TVmaze · CC BY-SA 4.0"));
    }
    Some(
        Modal::new("match-metadata", "Match metadata")
            .width(570.)
            .child(body),
    )
}

fn preview_results() -> Vec<Media> {
    [
        (
            "Letters from the Dusk Line",
            "Tasogare-sen no Tegami",
            "TV",
            2025,
            12,
        ),
        (
            "Letters from the Dusk Line: Echoes",
            "Tasogare-sen no Tegami: Hibiki",
            "MOVIE",
            2026,
            1,
        ),
        ("Dusk Line Shorts", "Dusk Line Shorts", "OVA", 2024, 3),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, (name, romaji, kind, year, count))| Media {
        id: i as u64 + 1,
        title: Title {
            english: Some(name.into()),
            romaji: romaji.into(),
        },
        format: Some(kind.into()),
        season_year: Some(year),
        episodes: Some(count),
    })
    .collect()
}
