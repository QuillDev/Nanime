use super::catalog::Episode;
use super::*;
use rune_kit::{Kit, Menu, MenuItem, Placement};
use serde_json::{Value, json};
use std::cmp::Reverse;
use std::collections::VecDeque;

#[derive(Clone, Copy, Default, PartialEq)]
pub(super) enum Filter {
    #[default]
    All,
    Watching,
    New,
    Finished,
    Movies,
}
#[derive(Clone, Copy, Default, PartialEq)]
pub(super) enum Sort {
    #[default]
    Added,
    Title,
    Year,
    Score,
}
const FILTERS: [(Filter, &str); 5] = [
    (Filter::All, "All shows"),
    (Filter::Watching, "Watching"),
    (Filter::New, "Not started"),
    (Filter::Finished, "Finished"),
    (Filter::Movies, "Movies"),
];
const SORTS: [(Sort, &str); 4] = [
    (Sort::Added, "Recently added"),
    (Sort::Title, "A–Z"),
    (Sort::Year, "Release year"),
    (Sort::Score, "Score"),
];

struct Feature<'a> {
    show: usize,
    episode: &'a Episode,
    dismiss: Option<&'a Progress>,
}

fn continuation<'a>(s: &'a AppState, index: usize) -> Option<Feature<'a>> {
    let eps = &s.library.shows[index].episodes;
    let (i, saved) = eps
        .iter()
        .enumerate()
        .filter_map(|(i, e)| Some((i, s.progress.get(&e.rel)?)))
        .max_by_key(|(_, p)| p.updated_at)?;
    if saved.dismissed_at.is_some_and(|at| at >= saved.updated_at) {
        return None;
    }
    if !saved.completed {
        return (saved.position > 30.).then_some(Feature {
            show: index,
            episode: &eps[i],
            dismiss: Some(saved),
        });
    }
    let next = eps[i + 1..].iter().find(|e| unfinished(s, e))?;
    let progress = s
        .progress
        .get(&next.rel)
        .filter(|p| p.position > 30.)
        .unwrap_or(saved);
    Some(Feature {
        show: index,
        episode: next,
        dismiss: Some(progress),
    })
}

fn unfinished(s: &AppState, e: &Episode) -> bool {
    !s.progress.get(&e.rel).is_some_and(|p| p.completed)
}
fn latest(s: &AppState, show: &Show) -> Option<i64> {
    show.episodes
        .iter()
        .filter_map(|e| s.progress.get(&e.rel).map(|p| p.updated_at))
        .max()
}

fn features(s: &AppState) -> Vec<Feature<'_>> {
    let shows = &s.library.shows;
    let mut items: Vec<_> = (0..shows.len())
        .filter_map(|i| continuation(s, i))
        .collect();
    if items.is_empty() {
        for (i, show) in shows
            .iter()
            .enumerate()
            .filter(|(_, show)| latest(s, show).is_none())
        {
            items.push(Feature {
                show: i,
                episode: &show.episodes[0],
                dismiss: None,
            });
        }
        if items.is_empty() {
            items.push(Feature {
                show: 0,
                episode: &shows[0].episodes[0],
                dismiss: None,
            });
        }
        items.sort_by_key(|item| Reverse(shows[item.show].added));
    } else {
        items.sort_by_key(|item| Reverse(item.dismiss.map(|p| p.updated_at)));
    }
    items.truncate(8);
    items
}

fn dismiss(s: &mut AppState, rel: &str) {
    s.library.dismiss_error = false;
    if s.demo {
        if let Some(p) = s.progress.get_mut(rel) {
            p.dismissed_at = Some(p.updated_at);
        }
        return;
    }
    let generation = s.library.generation;
    request(
        "POST",
        "/api/progress/dismiss",
        Some(serde_json::json!({"rel":rel})),
        move |s, status, bytes| {
            if s.library.generation != generation {
                return;
            }
            if status == 200
                && let Ok(p) = serde_json::from_slice::<Progress>(&bytes)
            {
                if s.progress
                    .get(&p.rel)
                    .is_some_and(|old| old.updated_at <= p.updated_at)
                {
                    s.progress.insert(p.rel.clone(), p);
                }
            } else {
                s.library.dismiss_error = true;
            }
        },
    );
}

fn open_show(s: &mut AppState, index: usize) {
    s.library.watched.open = None;
    s.library.selected = Some(index);
    s.library.picked_season = None;
}

pub(super) fn current_season(s: &AppState, show: &Show) -> usize {
    if let Some(index) = s.library.picked_season {
        return index;
    }
    let latest = show
        .seasons
        .iter()
        .enumerate()
        .flat_map(|(index, season)| {
            show.episodes[season.range.clone()]
                .iter()
                .filter_map(move |ep| Some((index, s.progress.get(&ep.rel)?.updated_at)))
        })
        .max_by_key(|(_, at)| *at);
    let Some((index, _)) = latest else {
        return 0;
    };
    (index..show.seasons.len())
        .find(|&i| {
            show.episodes[show.seasons[i].range.clone()]
                .iter()
                .any(|ep| unfinished(s, ep))
        })
        .unwrap_or(index)
}

pub(super) fn content(s: &AppState, layout: &Layout, k: &Kit, layer: &mut Vec<El>) -> El {
    let lib = &s.library;
    if let Some(i) = lib.selected {
        let show = &lib.shows[i];
        let selected = current_season(s, show);
        let season = &show.episodes[show.seasons[selected].range.clone()];
        let next = season
            .iter()
            .find(|e| unfinished(s, e))
            .unwrap_or(&season[0]);
        let selection = Feature {
            show: i,
            episode: next,
            dismiss: None,
        };
        return col()
            .w_full()
            .child(hero(s, layout, &selection))
            .child(episodes(
                s,
                layout,
                Menus {
                    show,
                    selected,
                    k,
                    layer,
                },
            ));
    }
    let mut home = col().w_full().gap(24.);
    if !lib.search {
        let items = features(s);
        let i = lib.slide.min(items.len() - 1);
        let mut banner = hero(s, layout, &items[i]);
        let count = items.len();
        if count > 1 {
            let side = if layout.narrow() { 12. } else { 18. };
            let y = layout.top
                + if layout.narrow() {
                    84.
                } else {
                    hero_height(layout) * 0.44
                };
            for (label, symbol, x, j) in [
                (
                    "Previous show",
                    &icons::CHEVRON_LEFT,
                    side,
                    (i + count - 1) % count,
                ),
                (
                    "Next show",
                    &icons::CHEVRON_RIGHT,
                    layout.width - side - 40.,
                    (i + 1) % count,
                ),
            ] {
                banner = banner.child(
                    action(symbol, label)
                        .absolute(x, y)
                        .fill(BLACK.alpha(0.5))
                        .on_press(move |s: &mut AppState| s.library.slide = j),
                );
            }
        }
        home = home.child(banner);
        if lib.dismiss_error {
            home = home.child(caption("Could not remove this episode. Try again.").px(layout.edge));
        }
    }
    home.child(wall(s, layout))
}

fn hero_height(l: &Layout) -> f32 {
    if l.narrow() {
        (l.height * 0.66).clamp(425., 600.)
    } else {
        (l.height * 0.63).clamp(350., 560.)
    }
}
fn hero(s: &AppState, l: &Layout, item: &Feature<'_>) -> El {
    let show = &s.library.shows[item.show];
    let media = &show.media;
    let detail = s.library.selected.is_some();
    // Detail artwork belongs to the show, not the season's play target.
    let artwork = if detail {
        &show.episodes[0]
    } else {
        item.episode
    };
    let banner = media.banner_image.as_deref();
    let source = if l.narrow() {
        media.cover().or(banner)
    } else {
        banner.or(media.cover())
    }
    .or(artwork.still.as_deref());
    let width = if l.narrow() {
        640
    } else if l.width <= 960. {
        960
    } else {
        1280
    };
    let layer = |key: &str| el().key(key).absolute(0., 0.).w_full().h_full();
    let height = if detail && l.narrow() {
        (l.height * 0.47).clamp(360., 460.)
    } else {
        hero_height(l)
    };
    let mut hero = col().w_full().min_h(height + l.top).child(
        s.library
            .art
            .picture(source, width, &artwork.rel, s.demo)
            .absolute(0., 0.)
            .w_full()
            .h_full(),
    );
    if !l.narrow() {
        hero = hero.child(layer("hero-side").linear_gradient(
            std::f32::consts::FRAC_PI_2,
            [
                (0., BLACK.alpha(0.94)),
                (0.33, BLACK.alpha(0.76)),
                (0.75, BLACK.alpha(0.07)),
                (1., Color::TRANSPARENT),
            ],
        ));
    }
    hero = hero.child(layer("hero-fade").linear_gradient(
        std::f32::consts::PI,
        [
            (0., BLACK.alpha(0.8)),
            (0.25, Color::TRANSPARENT),
            (0.43, Color::TRANSPARENT),
            (0.8, BLACK.alpha(0.8)),
            (1., BLACK),
        ],
    ));
    let pad = if !detail && !l.narrow() {
        l.edge.max(80.)
    } else {
        l.edge
    };
    let width = if l.narrow() {
        l.inner()
    } else {
        (l.width - pad * 2.).min(if detail { 690. } else { 580. })
    };
    let size = if l.narrow() {
        36.
    } else if l.height < 600. {
        44.
    } else {
        58.
    };
    let mut copy = col()
        .w(width)
        .gap(13.)
        .child(heading(media.name(), size).w_full().max_lines(3));
    if detail {
        hero = hero.child(
            row()
                .pt(l.top + 76.)
                .pl(if l.narrow() { l.edge } else { l.edge - 10. })
                .pr(l.edge)
                .child(
                    button(
                        row()
                            .h(36.)
                            .px(if l.narrow() { 12. } else { 10. })
                            .radius(18.)
                            .fill(if l.narrow() {
                                BLACK.alpha(0.6)
                            } else {
                                Color::TRANSPARENT
                            })
                            .hover_fill(WHITE.alpha(0.1))
                            .center_y()
                            .gap(8.)
                            .child(icon(&icons::ARROW_LEFT, 16.).color(WHITE))
                            .child(caption("All titles")),
                        "All titles",
                    )
                    .on_press(|s: &mut AppState| {
                        back(s);
                    }),
                ),
        );
        copy = copy.child(caption(&facts(show, true)).color(muted()));
        if !l.narrow() {
            copy = copy.child(about(s, show));
        }
    } else if let Some(p) = item.dismiss {
        let label = if p.completed {
            "Up next".to_string()
        } else {
            let time = (p.duration - p.position).max(0.) as u64;
            format!("{}:{:02} left", time / 60, time % 60)
        };
        let ep = item.episode;
        let title = if ep.code.is_empty() {
            ep.name.clone()
        } else {
            format!("{} · {}", ep.code, ep.name)
        };
        copy = copy.child(
            row()
                .w_full()
                .center_y()
                .gap(8.)
                .child(caption(&title).shrink().min_w(0.).truncate())
                .child(caption(&format!("·  {label}")).color(muted())),
        );
        if !p.completed && p.duration > 0. {
            copy = copy.child(progress_bar(p, width.min(290.)));
        }
    } else {
        copy = copy.child(caption(&facts(show, false)).color(muted()));
    }
    hero.child(el().grow(1.).min_h(if detail { 18. } else { 138. + l.top }))
        .child(
            col()
                .pl(pad)
                .pb(20.)
                .gap(22.)
                .child(copy)
                .child(actions(s, item)),
        )
}

fn facts(show: &Show, detail: bool) -> String {
    let media = &show.media;
    let mut parts = Vec::new();
    if let Some(year) = media.year() {
        parts.push(year.to_string());
    }
    if media.movie() {
        parts.push("Movie".into())
    } else if detail {
        parts.push(format!("{} episodes", show.episodes.len()));
    } else if let Some(n) = media.episodes {
        parts.push(format!("{n} eps"));
    }
    if detail && let Some(score) = media.average_score {
        parts.push(format!("{score}% score"));
    }
    parts.join("  ·  ")
}

fn about(s: &AppState, show: &Show) -> El {
    let mut about = col().w_full().gap(8.);
    if !show.media.genres.is_empty() {
        about = about.child(caption(&show.media.genres.join("  ·  ")).truncate());
    }
    if let Some(desc) = &show.media.description {
        let long = desc.chars().count() > 180;
        let expanded = s.library.expanded;
        about = about.child(
            text(desc)
                .color(muted())
                .font(TextStyle::new(14., 450.).lh(21.))
                .w_full()
                .wrap()
                .max_lines(if long && !expanded { 2 } else { 0 }),
        );
        if long {
            let label = if expanded { "Less" } else { "More" };
            about = about.child(
                text_button(label)
                    .self_start()
                    .on_press(move |s: &mut AppState| s.library.expanded = !expanded),
            );
        }
    }
    about
}

static PLAY: Icon = Icon {
    name: "nanime-start",
    view: 24.,
    body: r#"<path fill="currentColor" d="M5 3Q5 1 7 2L22 11Q23 12 22 13L7 22Q5 23 5 21Z"/>"#,
};
fn actions(s: &AppState, item: &Feature<'_>) -> El {
    let show = item.show;
    let ep = item.episode;
    let detail = s.library.selected.is_some();
    let mut label = if item.dismiss.is_some_and(|p| !p.completed) {
        "Resume"
    } else {
        "Play"
    }
    .to_string();
    if detail {
        if !unfinished(s, ep) {
            label = "Watch again".into();
        } else if latest(s, &s.library.shows[show]).is_some() {
            label = "Continue".into();
        }
        if !ep.code.is_empty() {
            label.push_str(&format!(": {}", ep.code));
        }
    }
    let rel = ep.rel.clone();
    let pill = || row().h(44.).px(18.).radius(22.).center().gap(8.);
    let play = pill()
        .fill(WHITE)
        .hover_fill(WHITE.alpha(0.9))
        .child(icon(&PLAY, 16.).color(BLACK))
        .child(caption(&label).color(BLACK));
    let mut actions = row().gap(10.).center_y().child(
        button(play, &label)
            .key("play")
            .on_mount(|_: &mut AppState, tx| tx.focus("play", false))
            .on_press(move |s: &mut AppState| crate::player::open(s, &rel)),
    );
    if !detail {
        actions = actions.child(
            button(
                pill()
                    .fill(WHITE.alpha(0.13))
                    .hover_fill(WHITE.alpha(0.22))
                    .child(caption("Episodes")),
                "Episodes",
            )
            .on_press(move |s: &mut AppState| open_show(s, show)),
        );
        if let Some(progress) = item.dismiss {
            let rel = progress.rel.clone();
            actions = actions.child(
                action(&icons::CLOSE, "Remove from Continue Watching")
                    .on_press(move |s: &mut AppState| dismiss(s, &rel)),
            );
        }
    }
    actions
}
fn progress_bar(p: &Progress, width: f32) -> El {
    let fraction = (p.position / p.duration).clamp(0., 1.) as f32;
    el().w(width)
        .h(3.)
        .radius(2.)
        .fill(WHITE.alpha(0.18))
        .child(el().w(width * fraction).h(3.).radius(2.).fill(pink()))
}

fn filtered(s: &AppState) -> Vec<usize> {
    let lib = &s.library;
    let query = lib.query.text.trim().to_lowercase();
    let mut result = Vec::new();
    for (i, show) in lib.shows.iter().enumerate() {
        let keep = if lib.search {
            show.search.contains(&query)
        } else {
            match lib.filter {
                Filter::All => true,
                Filter::Watching => {
                    latest(s, show).is_some() && show.episodes.iter().any(|e| unfinished(s, e))
                }
                Filter::New => latest(s, show).is_none(),
                Filter::Finished => show.episodes.iter().all(|e| !unfinished(s, e)),
                Filter::Movies => show.media.movie(),
            }
        };
        if keep {
            result.push(i);
        }
    }
    result.sort_by_cached_key(|i| {
        let show = &lib.shows[*i];
        Reverse(if !lib.search && lib.filter == Filter::Watching {
            latest(s, show).unwrap_or_default()
        } else {
            match lib.sort {
                Sort::Added => show.added,
                Sort::Title => 0,
                Sort::Year => show.media.year().unwrap_or_default(),
                Sort::Score => show.media.average_score.unwrap_or_default(),
            }
        })
    });
    result
}

pub(super) fn focus_results(s: &mut AppState, tx: &mut rune::Tx) {
    if let Some(i) = filtered(s).first() {
        let key = format!("show-{}", s.library.shows[*i].key);
        tx.focus(&key, true);
        tx.scroll_into_view_in("search", key);
    } else {
        tx.focus("Close search", true);
    }
}

fn tab(label: &str, active: bool) -> El {
    let content = text(label)
        .font(TextStyle::new(13., 550.))
        .color(if active { WHITE } else { muted() });
    button(
        col()
            .gap(6.)
            .px(8.)
            .pt(8.)
            .pb(4.)
            .radius(8.)
            .child(content)
            .child(el().h(2.).w_full().radius(1.).fill(if active {
                pink()
            } else {
                Color::TRANSPARENT
            })),
        label,
    )
    .key(label)
    .hover_fill(WHITE.alpha(0.06))
}

fn filter_button(lib: &Library, filter: Filter, label: &str) -> El {
    let active = filter == lib.filter;
    let hovered = lib.hovered_filter == Some(filter);
    let text = heading(label, if active { 20. } else { 17. }).color(if active || hovered {
        WHITE
    } else {
        muted()
    });
    button(
        row()
            .h(40.)
            .px(10.)
            .center_y()
            .radius(8.)
            .hover_fill(WHITE.alpha(0.06))
            .child(text),
        label,
    )
    .key(label)
    .self_start()
    .on_hover_change(move |s: &mut AppState, over, _| {
        if over {
            s.library.hovered_filter = Some(filter);
        } else if s.library.hovered_filter == Some(filter) {
            s.library.hovered_filter = None;
        }
    })
    .on_press(move |s: &mut AppState| {
        s.library.filter = filter;
        s.library.page = 0;
    })
}

fn wall(s: &AppState, l: &Layout) -> El {
    let lib = &s.library;
    let wide = l.width >= 1024. && !lib.search;
    let mut wall = if wide {
        row().gap(40.).pl(l.edge - 10.).pr(l.edge)
    } else {
        col().gap(14.)
    }
    .w_full();
    let mut title = "Results";
    if !lib.search {
        let mut filters = if wide {
            col().w(178.).gap(6.).self_start().sticky_top(l.top + 92.)
        } else {
            row()
                .w_full()
                .scroll_x()
                .scroll_margin(8.)
                .gap(8.)
                .px(l.edge - 10.)
                .py(6.)
        };
        for (filter, label) in FILTERS {
            if filter == lib.filter {
                title = label;
            }
            filters = filters.child(filter_button(lib, filter, label));
        }
        wall = wall.child(filters);
    }
    let width = if wide { l.inner() - 208. } else { l.inner() };
    let mut header = if width < 540. {
        col().gap(5.)
    } else {
        row().center_y().justify_between()
    };
    header = header.child(heading(title, 25.));
    if lib.search || lib.filter != Filter::Watching {
        let mut sorts = row().gap(if width < 400. { 4. } else { 8. }).flex_wrap();
        for (sort, label) in SORTS {
            sorts = sorts.child(
                tab(label, lib.sort == sort).on_press(move |s: &mut AppState| {
                    s.library.sort = sort;
                    s.library.page = 0;
                }),
            );
        }
        header = header.child(sorts);
    }
    let mut grid = col().w(width).gap(18.).child(header);
    let shows = filtered(s);
    if shows.is_empty() {
        grid = grid.child(
            caption(if lib.search {
                "No matches for your search."
            } else {
                "Nothing here yet."
            })
            .color(muted()),
        );
    }
    let columns = if l.narrow() {
        3
    } else {
        ((width + 16.) / 168.).floor().clamp(4., 8.) as usize
    };
    let gap = if l.narrow() { 12. } else { 16. };
    let tile = (width + gap) / columns as f32 - gap;
    let limit = (lib.page + 1) * 72;
    for chunk in shows[..limit.min(shows.len())].chunks(columns) {
        let mut line = row().gap(gap);
        for &i in chunk {
            let show = &lib.shows[i];
            let title = show.media.name();
            let mut art = s
                .library
                .art
                .picture(show.media.cover(), 320, &show.episodes[0].rel, s.demo)
                .w(tile)
                .h(tile * 1.5)
                .radius(10.);
            if show.episodes.iter().all(|e| !unfinished(s, e)) {
                art = art.child(checkmark());
            }
            let content = col()
                .w(tile)
                .gap(4.)
                .radius(10.)
                .child(art)
                .child(caption(title).pt(4.).w_full().truncate())
                .child(
                    text(facts(show, false))
                        .w_full()
                        .truncate()
                        .font(TextStyle::new(12., 450.))
                        .color(muted()),
                );
            line = line.child(
                button(content, title)
                    .key(format!("show-{}", show.key))
                    .hover_fill(WHITE.alpha(0.06))
                    .on_press(move |s: &mut AppState| open_show(s, i)),
            );
        }
        grid = grid.child(line);
    }
    if shows.len() > limit {
        grid = grid.child(
            text_button("Show more")
                .self_center()
                .on_press(|s: &mut AppState| s.library.page += 1),
        );
    }
    wall.child(if wide { grid } else { grid.w_full().px(l.edge) })
}

fn checkmark() -> El {
    el().absolute(8., 8.)
        .size(24., 24.)
        .radius(12.)
        .fill(BLACK.alpha(0.8))
        .center()
        .child(icon(&icons::CHECK, 16.).color(WHITE))
}

fn season_rail(s: &AppState, show: &Show, selected: usize, wide: bool, edge: f32) -> El {
    let width = if wide { 230. } else { 156. };
    let cover = if wide { 44. } else { 36. };
    let selected_key = format!("season-{}", show.seasons[selected].key);
    let mut rail = if wide {
        col().w(width)
    } else {
        row()
            .key("season-rail")
            .w_full()
            .scroll_x()
            .scroll_margin(8.)
            .px(edge)
            .on_mount(move |_: &mut AppState, tx| {
                tx.scroll_into_view_in("season-rail", selected_key.clone())
            })
    }
    .gap(10.)
    .py(6.);
    for (i, season) in show.seasons.iter().enumerate() {
        let episodes = &show.episodes[season.range.clone()];
        let watched = episodes.iter().filter(|e| !unfinished(s, e)).count();
        let art = s
            .library
            .art
            .picture(season.cover.as_deref(), 160, &episodes[0].rel, s.demo)
            .size(cover, cover * 1.5)
            .radius(6.);
        let mut info = col().grow(1.).min_w(0.).shrink().gap(6.).child(
            heading(&season.title, if wide { 17. } else { 15. })
                .w_full()
                .wrap()
                .max_lines(2),
        );
        if watched > 0 && watched < episodes.len() {
            info = info.child(
                row().w_full().h(3.).fill(WHITE.alpha(0.2)).child(
                    el().w_frac(watched as f32 / episodes.len() as f32)
                        .h(3.)
                        .fill(pink()),
                ),
            );
        }
        let mut item = row()
            .w(width)
            .center_y()
            .padding(8.)
            .gap(10.)
            .radius(12.)
            .child(art)
            .child(info);
        if watched == episodes.len() {
            item = item.child(icon(&icons::CHECK, 16.).color(pink()));
        }
        if selected == i {
            item = item.fill(WHITE.alpha(0.14));
        }
        rail = rail.child(
            button(item, &season.title)
                .key(format!("season-{}", season.key))
                .hover_fill(WHITE.alpha(0.1))
                .on_press(move |s: &mut AppState, tx: &mut rune::Tx| {
                    tx.instant();
                    s.library.picked_season = Some(i);
                }),
        );
    }
    rail
}

fn episode_row(s: &AppState, ep: &Episode, width: f32) -> El {
    let height = width * 9. / 16.;
    let mut still = s
        .library
        .art
        .picture(ep.still.as_deref(), 480, &ep.rel, s.demo)
        .size(width, height)
        .radius(9.);
    if let Some(p) = s.progress.get(&ep.rel) {
        if p.completed {
            still = still.child(checkmark());
        } else if p.duration > 0. {
            still = still.child(progress_bar(p, width - 14.).absolute(7., height - 9.));
        }
    }
    let mut info = col().grow(1.).shrink().min_w(0.).gap(4.);
    if !ep.code.is_empty() {
        info = info.child(caption(&ep.code).color(muted()));
    }
    info = info.child(
        heading(&ep.name, if width < 140. { 16. } else { 19. })
            .w_full()
            .wrap()
            .max_lines(2),
    );
    let item = row()
        .radius(9.)
        .gap(14.)
        .center_y()
        .child(still)
        .child(info);
    let rel = ep.rel.clone();
    button(item, &format!("{} {}", ep.code, ep.name))
        .key(format!("episode-{rel}"))
        .hover_fill(WHITE.alpha(0.06))
        .on_press(move |s: &mut AppState| crate::player::open(s, &rel))
}

#[derive(Default)]
pub(super) struct Watched {
    pub(super) open: Option<String>,
    busy: bool,
    retry: Option<Batch>,
}

struct Batch {
    title: String,
    updates: VecDeque<Value>,
}

fn mark(s: &mut AppState, selected: usize, index: Option<usize>, watched: bool) {
    let Some(show) = s.library.selected.and_then(|i| s.library.shows.get(i)) else {
        return;
    };
    let season = &show.seasons[selected];
    let range = index.map_or_else(|| season.range.clone(), |i| i..i + 1);
    let origin = if index.is_some() {
        "episode-menu"
    } else {
        "season-menu"
    };
    let mut updates = VecDeque::new();
    for ep in &show.episodes[range] {
        let mut body = json!({"rel": ep.rel, "watched":watched, "origin":origin});
        if let Some(identity) = &ep.media_identity {
            body["mediaIdentity"] = json!(identity);
        }
        if let Some((id, n, total)) = ep.anilist {
            body["anilistMediaId"] = json!(id);
            body["episode"] = json!(n);
            body["totalEpisodes"] = json!(total);
        }
        // AniList can only decrease the frontier one episode at a time.
        if watched {
            updates.push_back(body);
        } else {
            updates.push_front(body);
        }
    }
    let batch = Batch {
        title: season.media_title.clone(),
        updates,
    };
    s.library.picked_season = Some(selected);
    s.library.watched.open = None;
    send_next(s, batch);
}

fn send_next(s: &mut AppState, mut batch: Batch) {
    let Some(body) = batch.updates.front().cloned() else {
        return;
    };
    s.library.watched.busy = true;
    s.library.watched.retry = None;
    let generation = s.library.generation;
    let done = move |s: &mut AppState, status, bytes: Vec<u8>| {
        if s.library.generation != generation {
            return;
        }
        s.library.watched.busy = false;
        if status == 200
            && let Ok(saved) = serde_json::from_slice::<Progress>(&bytes)
        {
            crate::player::progress::apply(s, saved);
            let body = batch.updates.pop_front().unwrap();
            if !batch.updates.is_empty() {
                send_next(s, batch);
            } else {
                if body["watched"] != true || !crate::anilist::completed(s, &body, batch.title) {
                    crate::anilist::refresh(s);
                }
            }
        } else {
            s.library.watched.retry = Some(batch);
            crate::anilist::refresh(s);
        }
    };
    if s.demo {
        let bytes = serde_json::to_vec(&json!({"rel":body["rel"],"position":0,"duration":1440,
            "completed":body["watched"],"updatedAt":chrono::Utc::now().timestamp_millis(),"dismissedAt":null})).unwrap();
        done(s, 200, bytes);
    } else {
        request("POST", "/api/progress/watched", Some(body), done);
    }
}

fn admin_menu(
    s: &AppState,
    mut menu: Menu,
    season: &SeasonGroup,
    episode: Option<&Episode>,
    episodes: &[Episode],
) -> Menu {
    if let Some(ep) = episode {
        let rel = ep.rel.clone();
        menu = menu.item(
            MenuItem::new("Rename episode").on_select(move |s: &mut AppState| {
                s.library.watched.open = None;
                crate::admin::videos::open_rename_episode(s, &rel);
            }),
        );
    } else {
        let first_folder = episodes
            .first()
            .and_then(|ep| s.entries.iter().find(|entry| entry.rel == ep.rel))
            .map(|entry| entry.folder.as_str());
        if let Some(folder) = first_folder {
            let (show, season_name) = catalog::folder_identity(folder);
            let key = if season_name == "Episodes" {
                format!("show:{show}")
            } else {
                format!("season:{show} / {season_name}")
            };
            let title = season.media_title.clone();
            menu = menu.item(MenuItem::new("Change metadata match").on_select(
                move |s: &mut AppState| {
                    s.library.watched.open = None;
                    crate::admin::metadata::open(s, key.clone(), title.clone());
                },
            ));
        }
        let rels: Vec<String> = episodes.iter().map(|ep| ep.rel.clone()).collect();
        if !rels.is_empty() {
            menu = menu.item(MenuItem::new("Rename episodes").on_select(
                move |s: &mut AppState| {
                    s.library.watched.open = None;
                    crate::admin::videos::open_rename_season(s, &rels);
                },
            ));
        }
    }
    menu
}

struct Menus<'a> {
    show: &'a Show,
    selected: usize,
    k: &'a Kit,
    layer: &'a mut Vec<El>,
}

impl Menus<'_> {
    fn actions(&mut self, s: &AppState, index: Option<usize>) -> El {
        let selected = self.selected;
        let season = &self.show.seasons[selected];
        let ep = index.map(|i| &self.show.episodes[i]);
        let (key, label, watched) = if let Some(ep) = ep {
            (
                format!("actions-{}", ep.rel),
                "Episode actions",
                !unfinished(s, ep),
            )
        } else {
            (
                format!("season-actions-{selected}"),
                "Season actions",
                self.show.episodes[season.range.clone()]
                    .iter()
                    .all(|ep| !unfinished(s, ep)),
            )
        };
        let open = s.library.watched.open.as_ref() == Some(&key);
        let trigger_key = key.clone();
        let trigger = action(&icons::MORE, label).on_press(move |s: &mut AppState| {
            s.library.watched.open = Some(trigger_key.clone());
        });
        let mut menu = Menu::new(key)
            .standard()
            .label(label)
            .placement(if ep.is_some() {
                Placement::BottomEnd
            } else {
                Placement::TopEnd
            })
            .min_width(240.)
            .trigger(trigger)
            .open(open)
            .on_close(|s: &mut AppState| s.library.watched.open = None);
        if open {
            let title = match (ep.is_some(), watched) {
                (true, true) => "Mark as unwatched",
                (true, false) => "Mark as watched",
                (false, true) => "Mark season as unwatched",
                (false, false) => "Mark season as watched",
            };
            menu = menu.item(
                MenuItem::new(title)
                    .disabled(s.library.watched.busy || s.saves.pending())
                    .on_select(move |s: &mut AppState| mark(s, selected, index, !watched)),
            );
            if ep.is_none()
                && let Some(url) = season
                    .site_url
                    .as_ref()
                    .filter(|url| url.starts_with("https://"))
            {
                let url = url.clone();
                let provider = if season.provider == "tvmaze" {
                    "TVmaze"
                } else {
                    "AniList"
                };
                menu = menu.item(
                    MenuItem::new(format!("View on {provider}"))
                        .icon(&icons::EXTERNAL)
                        .on_select_tx(move |s: &mut AppState, tx| {
                            s.library.watched.open = None;
                            if !s.demo {
                                let _ = tx.open_url(&url);
                            }
                        }),
                );
            }
            if s.user.as_ref().is_some_and(|u| u.is_admin) {
                menu = admin_menu(
                    s,
                    menu,
                    season,
                    ep,
                    &self.show.episodes[season.range.clone()],
                );
            }
        }
        menu.build(self.k, self.layer)
    }
}

fn episodes(s: &AppState, l: &Layout, mut menus: Menus<'_>) -> El {
    let show = menus.show;
    let selected = menus.selected;
    let season = &show.seasons[selected];
    let wide = l.width >= 1024.;
    let mut section = col().w_full().pt(16.).gap(20.);
    if wide {
        section = section.px(l.edge);
    } else if l.narrow() {
        section = section.child(about(s, show).px(l.edge));
    }
    let mut body = if wide { row().gap(32.) } else { col().gap(10.) }.w_full();
    let mut list = col().gap(14.);
    let title = if show.seasons.len() > 1 {
        body = body.child(season_rail(s, show, selected, wide, l.edge));
        &season.title
    } else if show.media.movie() {
        "Movie"
    } else {
        "Episodes"
    };
    list = if wide {
        list.grow(1.).shrink().min_w(0.)
    } else {
        list.w_full().px(l.edge)
    };
    list = list.child(
        row()
            .w_full()
            .center_y()
            .gap(10.)
            .child(heading(title, 25.).grow(1.).min_w(0.).shrink().wrap())
            .child(menus.actions(s, None)),
    );
    if let Some(bar) = crate::anilist::controls(s, season, menus.k, menus.layer) {
        list = list.child(bar);
    }
    if s.library.watched.busy || s.saves.pending() {
        list = list.child(
            caption(if s.library.watched.busy {
                "Updating watched status…"
            } else {
                "Syncing playback progress…"
            })
            .color(muted()),
        );
    } else if let Some(body) = s
        .library
        .watched
        .retry
        .as_ref()
        .and_then(|b| b.updates.front())
        && show.episodes[season.range.clone()]
            .iter()
            .any(|ep| ep.rel == body["rel"])
    {
        list = list.child(
            row()
                .center_y()
                .gap(10.)
                .flex_wrap()
                .child(caption("Could not update watched status.").color(crate::rgb(0xfbbf24)))
                .child(text_button("Retry").on_press(|s: &mut AppState| {
                    if let Some(batch) = s.library.watched.retry.take() {
                        send_next(s, batch);
                    }
                })),
        );
    }
    let width = (l.inner() * 0.32).clamp(100., 176.);
    for i in season.range.clone() {
        list = list.child(
            row()
                .w_full()
                .gap(6.)
                .center_y()
                .child(
                    episode_row(s, &show.episodes[i], width)
                        .grow(1.)
                        .shrink()
                        .min_w(0.),
                )
                .child(menus.actions(s, Some(i))),
        );
    }
    section.child(body.child(list))
}
