mod art;
mod browse;
mod catalog;
mod preview;
mod refresh;

pub(crate) use catalog::{SeasonGroup, playlist};
pub(crate) use preview::{scene, season_two, watching_scene};
pub(crate) use refresh::poll;
#[cfg(any(target_os = "android", target_arch = "wasm32"))]
pub(crate) use refresh::visibility;

use crate::{AppState, Entry, Progress, request};
use catalog::{Metadata, Show};
use nako_rune_ui::TextInput;
use nako_rune_ui::icons;
use rune::{
    Color, Cursor, Cx, El, Family, Icon, ScrollSpec, TextEdit, TextStyle, col, el, icon, row, text,
};
use rune_kit::{KitCx, Spinner};
use std::sync::atomic::{AtomicU32, Ordering};

#[derive(Default)]
pub(crate) struct Library {
    generation: u32,
    watched: browse::Watched,
    refresh: refresh::Refresh,
    pending: Option<Loading>,
    error: Option<&'static str>,
    shows: Vec<Show>,
    unmatched: Vec<(String, usize)>,
    art: art::Art,
    selected: Option<usize>,
    picked_season: Option<usize>,
    search: bool,
    query: TextEdit,
    filter: browse::Filter,
    hovered_filter: Option<browse::Filter>,
    sort: browse::Sort,
    page: usize,
    slide: usize,
    expanded: bool,
    dismiss_error: bool,
}

#[derive(Default)]
struct Loading {
    entries: Option<Vec<Entry>>,
    metadata: Option<Metadata>,
    progress: Option<Vec<Progress>>,
}

pub(crate) fn loading(s: &AppState) -> bool {
    s.library.pending.is_some()
}

pub(crate) fn load(s: &mut AppState) {
    if s.demo {
        return;
    }
    // A sign-out replaces the entire library. Don't join two users' in-flight responses.
    static GENERATION: AtomicU32 = AtomicU32::new(1);
    let generation = GENERATION.fetch_add(1, Ordering::Relaxed);
    s.library = Library {
        generation,
        pending: Some(Loading::default()),
        ..Default::default()
    };
    s.entries.clear();
    s.progress.clear();
    crate::player::progress::enter(s);
    for path in ["/api/list", "/api/metadata", "/api/progress"] {
        request("GET", path, None, move |s, status, bytes| {
            if s.library.generation != generation {
                return;
            }
            let Some(loading) = s.library.pending.as_mut() else {
                return;
            };
            let parsed = match path {
                "/api/list" => {
                    serde_json::from_slice(&bytes).map(|items| loading.entries = Some(items))
                }
                "/api/metadata" => {
                    serde_json::from_slice(&bytes).map(|items| loading.metadata = Some(items))
                }
                _ => serde_json::from_slice(&bytes).map(|items| loading.progress = Some(items)),
            };
            if status != 200 || parsed.is_err() {
                s.library.pending = None;
                s.library.error = Some(if status == 401 {
                    "Your session expired. Sign in again."
                } else {
                    "Could not load your library."
                });
                return;
            }
            if loading.entries.is_some() && loading.metadata.is_some() && loading.progress.is_some()
            {
                let data = s.library.pending.take().unwrap();
                s.entries = data.entries.unwrap();
                // The login outbox may have acknowledged newer saves during this GET.
                for progress in data.progress.unwrap() {
                    crate::player::progress::apply(s, progress);
                }
                s.library.shows = catalog::index(&s.entries, &data.metadata.unwrap());
                if s.user.as_ref().is_some_and(|u| u.is_admin) {
                    index_unmatched(s);
                }
            }
        });
    }
}

pub(crate) fn index_unmatched(s: &mut AppState) {
    let mapped: std::collections::HashSet<_> = s
        .library
        .shows
        .iter()
        .flat_map(|show| show.episodes.iter().map(|e| e.rel.as_str()))
        .collect();
    let mut missing = std::collections::BTreeMap::new();
    for e in &s.entries {
        if !mapped.contains(e.rel.as_str()) {
            *missing
                .entry(catalog::folder_identity(&e.folder).0)
                .or_default() += 1;
        }
    }
    s.library.unmatched = missing.into_iter().collect();
}
pub(crate) fn unmatched(s: &AppState) -> &[(String, usize)] {
    &s.library.unmatched
}

pub(crate) fn back(s: &mut AppState) -> bool {
    let lib = &mut s.library;
    if lib.selected.take().is_some() {
        lib.expanded = false;
        return true;
    }
    if lib.search {
        lib.search = false;
        lib.query = TextEdit::default();
        lib.page = 0;
        return true;
    }
    false
}

const WHITE: Color = Color::WHITE;
const BLACK: Color = Color::BLACK;
fn pink() -> Color {
    rune::color::hex("#ec4899").unwrap()
}
fn muted() -> Color {
    rune::color::hex("#adadb7").unwrap()
}
fn heading(label: &str, size: f32) -> El {
    text(label).color(WHITE).font(
        TextStyle::new(size, 800.)
            .family(Family::Named("Bricolage Grotesque 96pt ExtraBold"))
            .lh(size * 1.04)
            .tracking(-size * 0.035),
    )
}
fn button(content: El, label: &str) -> El {
    content
        .label(label)
        .role("button")
        .cursor(Cursor::Pointer)
        .focusable(true)
        .press_on_return()
        .focus_ring(2., 3., pink())
}
fn action(symbol: &'static Icon, label: &str) -> El {
    button(
        el().size(40., 40.)
            .center()
            .radius(20.)
            .hover_fill(WHITE.alpha(0.1))
            .child(icon(symbol, 20.).color(WHITE)),
        label,
    )
    .key(label)
}
fn text_button(label: &str) -> El {
    button(
        row()
            .h(36.)
            .px(12.)
            .center()
            .radius(8.)
            .hover_fill(WHITE.alpha(0.1))
            .child(caption(label)),
        label,
    )
}
fn caption(label: &str) -> El {
    text(label).font(TextStyle::new(14., 550.)).color(WHITE)
}

struct Layout {
    width: f32,
    height: f32,
    edge: f32,
    top: f32,
}
impl Layout {
    fn narrow(&self) -> bool {
        self.width < 640.
    }
    fn inner(&self) -> f32 {
        (self.width - 2. * self.edge).max(1.)
    }
}

fn header(s: &AppState, cx: &mut Cx<AppState>, layout: &Layout, scroll_key: &'static str) -> El {
    let lib = &s.library;
    let searching = lib.search && lib.selected.is_none();
    let mut bar = row()
        .w_full()
        .pl(if searching {
            layout.edge
        } else {
            layout.edge - 8.
        })
        .pr(layout.edge)
        .pt(layout.top)
        .h(70. + layout.top)
        .center_y()
        .gap(if layout.width < 380. { 1. } else { 6. })
        .on_focus_within_change(move |_: &mut AppState, within, tx| {
            if within && tx.focus_visible() {
                tx.scroll_to(scroll_key, 0., 0.);
            }
        });
    if searching {
        let search = TextInput::new("lib-query", &lib.query)
            .leading_icon(&icons::SEARCH)
            .width(None)
            .placeholder("Search your library")
            .label("Search your library")
            .on_edit(|s: &mut AppState| &mut s.library.query)
            .on_change(|s: &mut AppState, _| s.library.page = 0)
            .on_submit(browse::focus_results)
            .on_key(|s: &mut AppState, ev, tx| {
                if ev.key != rune::Key::Down {
                    return false;
                }
                browse::focus_results(s, tx);
                true
            })
            .build(&cx.kit())
            .key("search-input")
            .on_mount(|_: &mut AppState, tx| tx.focus("search-input", false));
        return bar.child(el().grow(1.).shrink().child(search)).child(
            action(&icons::CLOSE, "Close search").on_press(|s: &mut AppState| {
                back(s);
            }),
        );
    }
    bar = bar
        .child(
            button(
                crate::brand()
                    .h(40.)
                    .px(8.)
                    .radius(8.)
                    .hover_fill(WHITE.alpha(0.1)),
                "Go to library",
            )
            .key("library-home")
            .on_mount(|s: &mut AppState, tx| {
                if s.library.shows.is_empty() {
                    tx.focus("library-home", false);
                }
            })
            .on_press(|s: &mut AppState, tx: &mut rune::Tx| {
                s.library.selected = None;
                s.library.search = false;
                s.library.query = TextEdit::default();
                s.library.page = 0;
                s.library.expanded = false;
                tx.scroll_to_instant("library", 0., 0.);
            }),
        )
        .child(el().grow(1.))
        .child(
            action(&icons::SEARCH, "Search").on_press(|s: &mut AppState| {
                s.library.selected = None;
                s.library.search = true;
                s.library.page = 0;
                s.library.expanded = false;
            }),
        );
    bar = bar.child(crate::party_ui::trigger(s, false));
    if s.user.as_ref().is_some_and(|u| u.is_admin) {
        bar = bar
            .child(crate::admin::notifications::bell(s))
            .child(action(&icons::SETTINGS, "Admin").on_press(crate::open_admin));
    }
    bar.child(action(&icons::USER, "Profile").on_press(crate::open_profile))
}

pub(crate) fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let (width, height) = cx.window_size();
    let [top, right, bottom, left] = cx.safe_area();
    let edge = ((width - 1232.) * 0.5)
        .max(if width < 640. { 18. } else { 32. })
        .max(left.max(right) + 8.);
    let layout = Layout {
        width,
        height,
        edge,
        top,
    };
    let lib = &s.library;
    let key = if lib.selected.is_some() {
        "show"
    } else if lib.search {
        "search"
    } else {
        "library"
    };
    let mut layer = Vec::new();
    let mut body = col().w_full().pb(40. + bottom.max(cx.keyboard_inset()));
    if lib.selected.is_some() || (!lib.shows.is_empty() && !lib.search) {
        body = body
            .child(browse::content(s, &layout, &cx.kit(), &mut layer))
            .child(header(s, cx, &layout, key).absolute(0., 0.));
    } else {
        body = body.child(header(s, cx, &layout, key));
        if lib.pending.is_some() {
            body = body.child(
                el().pt(100.)
                    .center()
                    .child(Spinner::new().build(&cx.kit())),
            );
        } else if let Some(reason) = lib.error {
            body = body.child(
                col()
                    .center()
                    .pt(80.)
                    .gap(20.)
                    .child(caption(reason))
                    .child(text_button("Try again").on_press(load))
                    .child(text_button("Sign out").on_press(crate::sign_out)),
            );
        } else if lib.shows.is_empty() {
            body = body.child(
                el().pt(80.)
                    .center()
                    .child(caption(if s.entries.is_empty() {
                        "No videos found yet."
                    } else {
                        "No mapped shows available yet."
                    })),
            )
        } else {
            body = body.child(browse::content(s, &layout, &cx.kit(), &mut layer));
        }
    }
    let page = col()
        .w_full()
        .h_full()
        .fill(BLACK)
        .directional_focus()
        .key(key)
        .scroll(ScrollSpec::default())
        .scroll_margin(20.)
        .child(body);
    el().w_full().h_full().child(page).children(layer)
}

type EpisodeInfo<'a> = (&'a str, &'a str, Option<&'a str>, Option<&'a str>);

pub(crate) fn episode<'a>(s: &'a AppState, rel: &str) -> Option<EpisodeInfo<'a>> {
    s.library.shows.iter().find_map(|show| {
        let ep = show.episodes.iter().find(|ep| ep.rel == rel)?;
        Some((
            show.media.name(),
            ep.code.as_str(),
            ep.still.as_deref(),
            show.media.banner_image.as_deref().or(show.media.cover()),
        ))
    })
}

pub(crate) fn picture(s: &AppState, source: Option<&str>, width: u32, rel: &str) -> El {
    s.library.art.picture(source, width, rel, s.demo)
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn location(s: &AppState) -> (Option<&str>, &str) {
    let lib = &s.library;
    let show = lib
        .selected
        .and_then(|i| lib.shows.get(i))
        .and_then(|show| show.episodes.first())
        .map(|episode| episode.show.as_str());
    (show, if lib.search { &lib.query.text } else { "" })
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn navigate(s: &mut AppState, name: Option<&str>, query: &str) {
    let lib = &mut s.library;
    lib.selected = name.and_then(|name| {
        lib.shows
            .iter()
            .position(|show| show.episodes.iter().any(|e| e.show == name))
            .or_else(|| lib.shows.iter().position(|show| show.media.name() == name))
    });
    lib.picked_season = None;
    lib.expanded = false;
    lib.page = 0;
    lib.search = !query.is_empty();
    lib.query = TextEdit::new(query);
}
