use super::{
    Panel, Player, back, open, tracks,
    view::{button, heading, label},
};
use crate::AppState;
use nako_rune_ui::{icons, theme::rgb};
use rune::{Color, El, Key, KeyEvent, ScrollSpec, Tx, col, icon, row};

const RATES: [f32; 6] = [0.5, 0.75, 1., 1.25, 1.5, 2.];

pub(super) fn show(p: &mut Player, panel: Panel, tx: &mut Tx) {
    p.panel = Some(panel);
    p.wake();
    let initial = match panel {
        Panel::Episodes => {
            p.picked_season = p
                .seasons
                .iter()
                .position(|season| season.range.contains(&p.index))
                .unwrap_or(0);
            tx.scroll_into_view_in(
                "episode-seasons",
                format!("panel-season-{}", p.picked_season),
            );
            p.index - episode_range(p).start
        }
        Panel::Speed => RATES.iter().position(|r| *r == p.rate).unwrap_or(0),
        Panel::Tracks => 0,
    };
    focus_choice(tx, initial);
}

fn focus_choice(tx: &mut Tx, index: usize) {
    let key = format!("choice-{index}");
    tx.focus(&key, tx.press_point().is_none());
    tx.scroll_into_view_in("player-choices", key);
}

fn episode_range(p: &Player) -> std::ops::Range<usize> {
    p.seasons
        .get(p.picked_season)
        .map_or(0..p.playlist.len(), |season| season.range.clone())
}

fn pick_season(p: &mut Player, index: usize, tx: &mut Tx) {
    p.picked_season = index;
    tx.scroll_into_view_in("episode-seasons", format!("panel-season-{index}"));
    focus_choice(tx, 0);
}

pub(super) fn navigate(p: &mut Player, ev: &KeyEvent, tx: &mut Tx) {
    let count = match p.panel {
        Some(Panel::Episodes) => {
            if p.seasons.len() > 1 && matches!(ev.key, Key::Left | Key::Right) {
                let index = if ev.key == Key::Left {
                    p.picked_season.saturating_sub(1)
                } else {
                    (p.picked_season + 1).min(p.seasons.len() - 1)
                };
                if index != p.picked_season {
                    pick_season(p, index, tx);
                }
                return;
            }
            episode_range(p).len()
        }
        Some(Panel::Tracks) => p.tracks.voices.len() + p.tracks.captions.len() + 1,
        Some(Panel::Speed) => RATES.len(),
        None => return,
    };
    let here = tx
        .focused()
        .and_then(|k| k.strip_prefix("choice-"))
        .and_then(|n| n.parse::<usize>().ok())
        .map_or(0, |n| n + 1);
    let next = match ev.key {
        Key::Up => here.saturating_sub(1),
        Key::Down => (here + 1).min(count),
        _ => 0,
    };
    if next == 0 {
        tx.focus("close-panel", true);
    } else {
        focus_choice(tx, next - 1);
    }
}

fn choice(i: usize, name: &str, selected: bool) -> El {
    let mut item = button(&format!("choice-{i}"), name)
        .w_full()
        .px(10.)
        .gap(10.)
        .radius(7.)
        .child(label(name, 15.).truncate().grow(1.).shrink().min_w(0.));
    if selected {
        item = item.child(icon(&icons::CHECK, 18.).color(rgb(0xec4899)));
    }
    item
}

fn tracks(p: &Player) -> El {
    let mut list = col().w_full().child(heading("Audio", 18.).padding(10.));
    let current = p.tracks.audio.or_else(|| p.tracks.default_voice());
    for (i, t) in p.tracks.voices.iter().enumerate() {
        let index = t.index;
        list = list.child(
            choice(i, &t.label, current == Some(index))
                .on_press(move |s: &mut AppState| tracks::audio(s, index)),
        );
    }
    if p.tracks.voices.is_empty() {
        list = list.child(label("Default", 15.).padding(10.));
    }
    let offset = p.tracks.voices.len();
    list = list
        .child(heading("Subtitles", 18.).padding(10.).mt(16.))
        .child(
            choice(offset, "Off", p.tracks.subtitle.is_none())
                .on_press(|s: &mut AppState| tracks::subtitle(s, None)),
        );
    for (i, t) in p.tracks.captions.iter().enumerate() {
        let index = t.index;
        list = list.child(
            choice(offset + i + 1, &t.label, p.tracks.subtitle == Some(index))
                .on_press(move |s: &mut AppState| tracks::subtitle(s, Some(index))),
        );
    }
    if p.tracks.failed {
        list = list.child(
            label("Some track settings are unavailable.", 14.)
                .padding(10.)
                .wrap(),
        );
    }
    list
}

fn season_tabs(p: &Player) -> El {
    let mut tabs = row()
        .key("episode-seasons")
        .w_full()
        .scroll_x()
        .scroll_margin(8.)
        .gap(8.)
        .px(6.)
        .py(4.);
    for (i, season) in p.seasons.iter().enumerate() {
        let color = if i == p.picked_season {
            rgb(0xec4899)
        } else {
            Color::TRANSPARENT
        };
        let tab = button(&format!("panel-season-{i}"), &season.title)
            .h(36.)
            .px(10.)
            .radius(8.)
            .child(
                col()
                    .gap(6.)
                    .child(label(&season.title, 14.).max_w(190.).truncate())
                    .child(row().w_full().h(2.).radius(1.).fill(color)),
            )
            .on_press(move |s: &mut AppState, tx: &mut rune::Tx| {
                if let Some(p) = &mut s.player {
                    pick_season(p, i, tx);
                }
            });
        tabs = tabs.child(tab);
    }
    tabs
}

fn episodes(s: &AppState, p: &Player, wide: bool) -> El {
    let mut list = col().w_full();
    let range = episode_range(p);
    for (i, ep) in p.playlist[range.clone()].iter().enumerate() {
        let rel = ep.rel.clone();
        let name = if ep.detail.is_empty() {
            &ep.title
        } else {
            &ep.detail
        };
        let thumb = if wide { 124. } else { 92. };
        let mut info = col()
            .grow(1.)
            .shrink()
            .min_w(0.)
            .gap(6.)
            .child(label(name, 15.).w_full().wrap().max_lines(2));
        if let Some(saved) = s.progress.get(&rel).filter(|v| v.duration > 0.) {
            info = info.child(
                row().w(90.).h(3.).fill(Color::WHITE.alpha(0.25)).child(
                    row()
                        .w_frac((saved.position / saved.duration).clamp(0., 1.) as f32)
                        .h(3.)
                        .fill(rgb(0xec4899)),
                ),
            );
        }
        let item = button(&format!("choice-{i}"), name)
            .w_full()
            .h(thumb * 0.5625 + 16.)
            .padding(8.)
            .gap(12.)
            .radius(10.)
            .child(
                crate::library::picture(s, ep.still.as_deref(), 320, &rel)
                    .size(thumb, thumb * 0.5625)
                    .radius(6.),
            )
            .child(info);
        let item = if range.start + i == p.index {
            item.fill(Color::WHITE.alpha(0.15))
        } else {
            item
        };
        list = list.child(item.on_press(move |s: &mut AppState| {
            if s.player.as_ref().is_some_and(|p| p.entry.rel == rel) {
                back(s);
            } else {
                open(s, &rel);
            }
        }));
    }
    list
}

fn speed(p: &Player) -> El {
    col()
        .w_full()
        .children(RATES.into_iter().enumerate().map(|(i, r)| {
            choice(i, &format!("{r}×"), p.rate == r).on_press(move |s: &mut AppState| {
                if let Some(p) = &mut s.player {
                    p.set_rate(r);
                }
            })
        }))
}

pub(super) fn view(s: &AppState, p: &Player, panel: Panel, width: f32, safe: [f32; 4]) -> El {
    let (title, content) = match panel {
        Panel::Episodes => ("Episodes", episodes(s, p, width >= 1024.)),
        Panel::Tracks => ("Audio & subtitles", tracks(p)),
        Panel::Speed => ("Playback speed", speed(p)),
    };
    let mut panel_view = sheet(title, width, safe, back);
    if panel == Panel::Episodes && p.seasons.len() > 1 {
        panel_view = panel_view.child(season_tabs(p));
    }
    panel_view.child(
        col()
            .key("player-choices")
            .w_full()
            .grow(1.)
            .shrink()
            .min_h(0.)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .scroll_margin(8.)
            .child(content.padding(4.)),
    )
}

pub(super) fn sheet_width(width: f32) -> f32 {
    if width < 640. {
        width
    } else if width < 1024. {
        328.
    } else {
        400.
    }
}

pub(crate) fn sheet(title: &str, width: f32, safe: [f32; 4], dismiss: fn(&mut AppState)) -> El {
    let w = sheet_width(width);
    let panel = col()
        .key("player-panel")
        .absolute(width - w, 0.)
        .w(w)
        .h_full()
        .fill(Color::BLACK.alpha(if cfg!(target_os = "android") {
            0.92
        } else {
            0.5
        }));
    #[cfg(not(target_os = "android"))]
    let panel = panel
        .backdrop_blur(24.)
        // Video sits below the Rune surface. Give that layer the same glass bounds.
        .on_layout(|s: &mut AppState, [x, _, w, _]| {
            if let Some(p) = &mut s.player
                && !p.demo
                && w > 0.
            {
                p.frosted = true;
                crate::send(serde_json::json!({"op":"frost","fraction":(w/(x+w)).clamp(0.,1.)}));
            }
        });
    panel
        .hit()
        .pt(safe[0] + 12.)
        .pb(safe[2] + 12.)
        .pl(14. + if width == w { safe[3] } else { 0. })
        .pr(14. + safe[1])
        .child(
            row()
                .w_full()
                .items_center()
                .pl(10.)
                .pb(12.)
                .child(heading(title, 22.).grow(1.).shrink().truncate())
                .child(
                    button("close-panel", "Close")
                        .w(44.)
                        .child(icon(&icons::CLOSE, 22.).color(Color::WHITE))
                        .on_press(dismiss),
                ),
        )
}
