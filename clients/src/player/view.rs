use super::{Panel, Player, back, glyphs::*, key, panels, retry, step};
use crate::AppState;
use nako_rune_ui::{icons, theme::rgb};
use rune::{
    Align, Color, Cursor, Cx, El, Family, Icon, SurfaceFit, TextStyle, col, el, icon, row, text,
};
use rune_kit::{ControlSize, Kit, KitCx, Slider, Spinner};

pub(super) fn heading(value: &str, size: f32) -> El {
    text(value)
        .font(
            TextStyle::new(size, 760.)
                .family(Family::Named("Bricolage Grotesque 96pt ExtraBold"))
                .tracking(-0.3),
        )
        .color(Color::WHITE)
}
pub(crate) fn label(value: &str, size: f32) -> El {
    text(value)
        .font(TextStyle::new(size, 500.))
        .color(Color::WHITE)
}
pub(crate) fn button(key: &str, name: &str) -> El {
    row()
        .key(key)
        .h(44.)
        .center()
        .cursor(Cursor::Pointer)
        .role("button")
        .label(name)
        .focusable(true)
        .press_on_return()
        .radius(22.)
        .focus_ring(2., 1., rgb(0xec4899))
        .hover_fill(Color::WHITE.alpha(0.12))
        .press_fill(Color::WHITE.alpha(0.22))
}
fn action(key: &str, name: &str, glyph: &'static Icon, wide: bool) -> El {
    let b = button(key, name).child(icon(glyph, 22.).color(Color::WHITE));
    if wide {
        b.gap(9.).px(13.).child(label(name, 15.))
    } else {
        b.w(44.)
    }
}
fn apply(f: impl Fn(&mut Player) + 'static) -> impl Fn(&mut AppState) {
    move |s| {
        if let Some(p) = &mut s.player {
            p.wake();
            f(p);
        }
    }
}
fn menu(b: El, panel: Panel) -> El {
    b.on_press(move |s: &mut AppState, tx: &mut rune::Tx| {
        if let Some(p) = &mut s.player {
            panels::show(p, panel, tx);
        }
    })
}

fn top(s: &AppState, p: &Player, width: f32, safe: [f32; 4], failed: bool) -> El {
    let ep = p.episode();
    let mut title = col().grow(1.).shrink().min_w(0.).gap(2.).child(
        heading(&ep.title, if width >= 940. { 22. } else { 18. })
            .w_full()
            .truncate(),
    );
    if !ep.detail.is_empty() {
        title = title.child(label(&ep.detail, 14.).w_full().truncate().opacity(0.86));
    }
    if failed {
        title = title.child(label("Progress couldn’t be saved", 13.).color(rgb(0xfbbf24)));
    }
    row()
        .absolute(0., 0.)
        .w_full()
        .items_center()
        .gap(8.)
        .pt(safe[0] + if width >= 640. { 24. } else { 14. })
        .pl(safe[3] + if width >= 640. { 22. } else { 6. })
        .pr(safe[1] + 16.)
        .child(action("back", "Back", &icons::ARROW_LEFT, false).on_press(back))
        .child(title)
        .child(crate::party_ui::trigger(s, width >= 840.))
}

fn jump(seconds: f64, size: f32) -> El {
    let (key, name, glyph) = if seconds < 0. {
        ("rewind", "Back 10 seconds", &REWIND)
    } else {
        ("forward", "Forward 10 seconds", &FORWARD)
    };
    let diameter = if size < 60. { 36. } else { 44. };
    button(key, name)
        .size(size, size)
        .radius(size / 2.)
        .child(icon(glyph, diameter).color(Color::WHITE))
        .child(
            el().absolute(0., 1.).size(size, size).center().child(
                text("10")
                    .font(TextStyle::new(if size < 60. { 12. } else { 14. }, 700.))
                    .color(Color::WHITE),
            ),
        )
        .on_press(apply(move |p| p.skip(seconds)))
}

fn center(p: &Player, width: f32, height: f32, k: &Kit) -> El {
    let compact = width < 700. || height < 450.;
    let size = if compact { 54. } else { 66. };
    let content = if p.buffering {
        Spinner::new()
            .size(size * 0.65)
            .color(Color::WHITE)
            .build(k)
    } else {
        icon(if p.playing { &PAUSE } else { &PLAY }, size * 0.79).color(Color::WHITE)
    };
    let play = button("play", if p.playing { "Pause" } else { "Play" })
        .size(size + 10., size + 10.)
        .radius(size)
        .child(content)
        .on_press(apply(Player::toggle));
    row()
        .key("player-center")
        .absolute(0., 0.)
        .w_full()
        .h_full()
        .center()
        .gap(if compact { 32. } else { 62. })
        .child(jump(-10., size))
        .child(play)
        .child(jump(10., size))
}

fn clock(value: f64) -> String {
    let t = value as u64;
    if t >= 3600 {
        format!("{}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60)
    } else {
        format!("{}:{:02}", t / 60, t % 60)
    }
}
fn tick(value: f64) -> El {
    text(clock(value))
        .font(TextStyle::new(14., 500.).features("'tnum' 1"))
        .color(Color::WHITE.alpha(0.86))
}
fn timeline(p: &Player, k: &Kit) -> El {
    let time = p.scrub.unwrap_or(p.position);
    let slider = Slider::new("timeline", time as f32)
        .range(0.0..=p.duration.max(1.) as f32)
        .label("Playback position")
        .hide_label()
        .value_text(clock(time))
        .keyboard_step(10.)
        .fill()
        .control_size(ControlSize::Large)
        .on_change(|s: &mut AppState, t, done| {
            if let Some(p) = &mut s.player {
                p.wake();
                p.scrub = (!done).then_some(t as f64);
                if done {
                    p.seek(t as f64);
                }
            }
        })
        .on_cancel(apply(|p| p.scrub = None))
        .build(k);
    row()
        .w_full()
        .items_center()
        .gap(13.)
        .h(36.)
        .child(tick(time))
        .child(el().grow(1.).shrink().min_w(0.).child(slider))
        .child(tick(p.duration))
}

fn controls(p: &Player, width: f32, k: &Kit, guest: bool) -> El {
    let wide = width >= 660.;
    let loud = !p.muted && p.volume > 0.;
    let mut bar = row().w_full().items_center();
    if !guest {
        bar = bar.child(menu(
            action("episodes", "Episodes", &EPISODES, wide),
            Panel::Episodes,
        ));
    }
    bar = bar
        .child(menu(
            action("tracks", "Audio & subtitles", &CC, wide),
            Panel::Tracks,
        ))
        .child(el().grow(1.));
    if !guest {
        bar = bar.child(menu(
            button("speed", "Playback speed")
                .px(10.)
                .min_w(44.)
                .child(label(&format!("{}×", p.rate), 15.)),
            Panel::Speed,
        ));
    }
    bar = bar.child(
        action(
            "volume",
            if loud { "Mute" } else { "Unmute" },
            if loud { &VOLUME } else { &MUTED },
            false,
        )
        .on_press(apply(Player::mute)),
    );
    if width >= 840. {
        bar = bar.child(
            Slider::new("volume-level", if loud { p.volume } else { 0. })
                .width(84.)
                .label("Volume")
                .hide_label()
                .step(0.05)
                .control_size(ControlSize::Small)
                .on_change(|s: &mut AppState, v, _| {
                    if let Some(p) = &mut s.player {
                        p.set_volume(v, false);
                    }
                })
                .build(k)
                .mr(12.),
        );
    }
    if !guest && p.index + 1 < p.playlist.len() {
        bar = bar.child(
            action("next", "Next episode", &NEXT, width >= 840.)
                .on_press(|s: &mut AppState| step(s, 1)),
        );
    }
    bar.child(
        action(
            "fullscreen",
            if p.fullscreen {
                "Exit fullscreen"
            } else {
                "Fullscreen"
            },
            if p.fullscreen { &EXIT } else { &FULL },
            false,
        )
        .on_press(apply(|p| p.command("fullscreen"))),
    )
}

fn bottom(s: &AppState, p: &Player, width: f32, safe: [f32; 4], k: &Kit) -> El {
    let guest = s.party.following();
    let width = width - safe[1] - safe[3];
    let pad = if width >= 640. { 32. } else { 16. };
    let intro = button("intro", "Skip intro")
        .h(36.)
        .px(16.)
        .fill(Color::WHITE)
        .hover_fill(rgb(0xe5e5e5))
        .press_fill(rgb(0xcccccc))
        .child(
            text("Skip intro")
                .font(TextStyle::new(14., 650.))
                .color(Color::BLACK),
        )
        .on_press(apply(|p| p.skip(85.)));
    let bar = col()
        .pin(Some(0.), None, Some(0.), Some(0.))
        .pl(pad + safe[3])
        .pr(pad + safe[1])
        .pb(safe[2] + if width >= 640. { 20. } else { 10. });
    let bar = if p.sample || guest || p.panel.is_some() || s.party.open {
        bar
    } else {
        bar.child(row().w_full().justify_end().pb(6.).child(intro))
    };
    let timeline = timeline(p, k);
    bar.child(if guest { timeline.inert() } else { timeline })
        .child(controls(p, width, k, guest))
}

fn caption(p: &Player, w: f32, h: f32, safe: [f32; 4]) -> El {
    let offset = if p.visible && p.panel.is_none() {
        if h < 455. { 90. } else { 153. }
    } else {
        (h * 0.065).max(20.)
    };
    let size = (w * 0.025).clamp(17., 38.);
    col()
        .pin(Some(safe[3]), None, Some(safe[1]), Some(safe[2] + offset))
        .items_center()
        .child(
            text(&p.caption)
                .font(TextStyle::new(size, 650.))
                .wrap()
                .align(Align::Center)
                .w_frac(0.88)
                .color(Color::WHITE)
                .text_shadow(0., 1., 4., Color::BLACK)
                .text_stroke(0.65, Color::BLACK),
        )
}
fn error(p: &Player) -> El {
    col()
        .w_full()
        .h_full()
        .absolute(0., 0.)
        .center()
        .gap(16.)
        .px(24.)
        .child(label(&p.error, 16.).max_w(520.).wrap().align(Align::Center))
        .child(
            button("retry", "Try again")
                .fill(rgb(0xec4899))
                .px(22.)
                .child(label("Try again", 15.))
                .on_press(retry),
        )
}

pub(crate) fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let Some(p) = &s.player else {
        return el();
    };
    let (w, h) = cx.window_size();
    let safe = cx.safe_area();
    let mut k = (*cx.kit()).clone();
    k.c.bg_accent = rgb(0xec4899);
    k.c.layer_03 = Color::WHITE.alpha(0.32);
    k.c.knob = Color::WHITE;
    let video = if let Some(still) = &p.still {
        el().w_full()
            .h_full()
            .fill(Color::BLACK)
            .pixels_fit(still.pixels(), SurfaceFit::Fit)
    } else {
        crate::surface()
    };
    let mut root = el()
        .key("player")
        .w_full()
        .h_full()
        .on_key_preview(key)
        .on_pointer_move_local(|s: &mut AppState, point, _| {
            // Rune also sends a move on mouse release, even for a stationary click.
            if let Some(p) = &mut s.player
                && !point.touch()
            {
                let here = (point.window_x, point.window_y);
                if p.pointer.replace(here) != Some(here) && !point.pressing {
                    p.wake();
                }
            }
        })
        .child(video.absolute(0., 0.));
    let mut scrim = el()
        .absolute(0., 0.)
        .w_full()
        .h_full()
        .on_press(|s: &mut AppState, tx: &mut rune::Tx| {
            if let Some(p) = &mut s.player {
                if p.panel.is_some() {
                    p.dismiss();
                } else if p.visible && p.error.is_empty() {
                    p.visible = false;
                    tx.blur();
                } else {
                    p.wake();
                }
            }
        })
        .focusable(false);
    let panel_open = s.party.open || p.panel.is_some();
    if p.visible && !panel_open {
        let black = Color::BLACK;
        scrim = scrim.linear_gradient(
            std::f32::consts::PI,
            [
                (0., black.alpha(0.78)),
                (0.32, black.alpha(0.22)),
                (0.58, black.alpha(0.22)),
                (1., black.alpha(0.9)),
            ],
        );
    }
    root = root.child(scrim);
    if !panel_open && !p.caption.is_empty() {
        root = root.child(caption(p, w, h, safe));
    }
    if panel_open {
        let room = w - panels::sheet_width(w);
        if room >= 310. {
            let inset = [safe[0], 0., safe[2], safe[3]];
            let chrome = el()
                .absolute(0., 0.)
                .w(room)
                .h_full()
                .inert()
                .linear_gradient(
                    std::f32::consts::PI,
                    [
                        (0., Color::BLACK.alpha(0.65)),
                        (0.35, Color::BLACK.alpha(0.08)),
                        (0.65, Color::BLACK.alpha(0.08)),
                        (1., Color::BLACK.alpha(0.72)),
                    ],
                )
                .child(top(s, p, room, inset, s.saves.failed))
                .child(bottom(s, p, room, inset, &k));
            root = root.child(if s.party.following() {
                chrome
            } else {
                chrome.child(center(p, room, h, &k))
            });
        }
        if let Some(panel) = p.panel {
            root = root.child(panels::view(s, p, panel, w, safe));
        }
        return root;
    }
    if p.visible {
        root = root.child(top(s, p, w, safe, s.saves.failed));
        if !p.error.is_empty() {
            return root.child(error(p));
        }
        let guest = s.party.following();
        if !guest {
            root = root.child(center(p, w, h, &k));
        } else if p.follow_play && !p.playing && !p.buffering {
            root = root.child(
                el().absolute(0., 0.).w_full().h_full().center().child(
                    button("enable", "Start playback")
                        .px(22.)
                        .fill(Color::WHITE)
                        .child(label("Start playback", 15.).color(Color::BLACK))
                        .on_press(super::enable),
                ),
            );
        }
        root = root.child(bottom(s, p, w, safe, &k));
    } else if !p.playing && !s.party.following() && p.error.is_empty() {
        root = root.child(center(p, w, h, &k));
    } else if p.buffering {
        root = root.child(
            el().w_full()
                .h_full()
                .center()
                .child(Spinner::new().size(44.).build(&k)),
        );
    }
    root
}
