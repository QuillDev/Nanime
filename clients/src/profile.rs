mod date;
pub(crate) use date::timestamp;
mod history;
mod media;
mod settings;
mod tv;

use crate::{AppState, request};
use nako_rune_ui::{icons, theme::rgb};
use rune::{Color, Cursor, Cx, El, Family, ScrollSpec, TextStyle, col, el, icon, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit, KitCx};

#[derive(Clone, Copy, PartialEq)]
enum Section {
    Playback,
    AniList,
    History,
    Tv,
}

#[derive(Default)]
pub(crate) struct Profile {
    open: Option<Section>,
    audio: settings::Audio,
    anilist: settings::AniList,
    history: history::History,
    tv: tv::Tv,
}

pub(crate) fn load(s: &mut AppState) {
    s.account.open = None;
    tv::clear(s);
    s.auth.error.clear();
    settings::load(s);
}
pub(crate) fn scene(s: &mut AppState) {
    s.profile = true;
    history::sample(s);
    s.account.anilist.sample();
    s.account.open = None;
    tv::clear(s);
}
pub(crate) fn playback_scene(s: &mut AppState) {
    scene(s);
    s.account.open = Some(Section::Playback);
}
pub(crate) fn back(s: &mut AppState) {
    if !s.auth.pending && s.account.open.take().is_none() {
        s.profile = false;
    }
}
fn heading(label: &str, size: f32) -> El {
    text(label).color(Color::WHITE).font(
        TextStyle::new(size, 800.)
            .family(Family::Named("Bricolage Grotesque 96pt ExtraBold"))
            .tracking(-size * 0.03),
    )
}
fn muted(label: &str) -> El {
    text(label)
        .color(rgb(0xadadb7))
        .font(TextStyle::new(14., 450.))
}
fn error(label: &str) -> El {
    muted(label).color(rgb(0xfb7185))
}
fn pressable(content: El, label: &str) -> El {
    content
        .label(label)
        .role("button")
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .focus_ring(2., 2., rgb(0xec4899))
        .hover_fill(Color::WHITE.alpha(0.06))
}
fn section(s: &AppState, id: Section, title: &'static str, summary: &str, body: El) -> El {
    let open = s.account.open == Some(id);
    let arrow = if open {
        &icons::CHEVRON_DOWN
    } else {
        &icons::CHEVRON_RIGHT
    };
    let summary = if open && id == Section::Playback {
        ""
    } else {
        summary
    };
    let header = section_title(title, arrow, summary);
    let mut block =
        col()
            .w_full()
            .child(pressable(header, title).key(title).expanded(open).on_press(
                move |s: &mut AppState, tx: &mut rune::Tx| {
                    if !open {
                        if id == Section::Playback {
                            tx.scroll_into_view("audio-language");
                        } else {
                            tx.scroll_center(title);
                        }
                        if id == Section::History {
                            history::load(s);
                        }
                    }
                    s.account.open = (!open).then_some(id);
                },
            ));
    if open {
        block = block.child(col().w_full().pl(28.).pb(20.).child(body));
    }
    block.child(divider())
}
fn section_title(title: &str, arrow: &'static rune::Icon, summary: &str) -> El {
    row()
        .w_full()
        .h(58.)
        .pr(12.)
        .center_y()
        .gap(12.)
        .child(icon(arrow, 16.).color(rgb(0xadadb7)))
        .child(heading(title, 19.).grow(1.))
        .child(muted(summary).shrink().min_w(0.).truncate())
}
fn divider() -> El {
    el().w_full().h(1.).fill(rgb(0x27272a))
}
fn identity(s: &AppState, k: &Kit, narrow: bool) -> El {
    let user = s.user.as_ref().unwrap();
    let initial = user
        .username
        .trim()
        .chars()
        .next()
        .unwrap_or('?')
        .to_uppercase()
        .to_string();
    let size = if narrow { 72. } else { 96. };
    let avatar = el()
        .size(size, size)
        .radius(size / 2.)
        .border(4., Color::BLACK)
        .center()
        .fill(rgb(0xec4899))
        .child(heading(&initial, 32.));
    let linked = s.account.anilist.account();
    let avatar = if let Some(url) = linked.and_then(|a| a.avatar_url.as_deref()) {
        avatar.child(
            crate::library::picture(s, Some(url), 160, "profile-avatar")
                .absolute(0., 0.)
                .w_full()
                .h_full()
                .radius(size / 2.),
        )
    } else {
        avatar
    };
    let mut name = col().min_w(0.).grow(1.).shrink().child(
        heading(&user.username, if narrow { 30. } else { 48. })
            .w_full()
            .truncate(),
    );
    let mut details = Vec::new();
    if user.is_admin {
        details.push("Admin".into());
    }
    if let Some(account) = linked {
        details.push(format!("AniList {}", account.name));
    }
    if !details.is_empty() {
        name = name.child(muted(&details.join(" · ")).w_full().truncate());
    }
    row()
        .w_full()
        .center_y()
        .gap(if narrow { 12. } else { 20. })
        .child(avatar)
        .child(name)
        .child(
            Button::new(if s.auth.pending {
                "Signing out…"
            } else {
                "Sign out"
            })
            .control_size(ControlSize::ExtraLarge)
            .variant(ButtonVariant::GhostMuted)
            .disabled(s.auth.pending)
            .on_press(crate::sign_out)
            .build(k),
        )
}

pub(crate) fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let k = &cx.kit();
    let (width, _) = cx.window_size();
    let [top, right, bottom, left] = cx.safe_area();
    let narrow = width < 640.;
    let edge = left.max(right).max(if narrow { 16. } else { 32. });
    let recent = media::recent(s);
    let mut body = col()
        .w_full()
        .max_w(960.)
        .self_center()
        .pt(if narrow { 32. } else { 80. })
        .child(identity(s, k, narrow));
    if !s.auth.error.is_empty() {
        body = body.child(error(&s.auth.error));
    }
    body = body.child(el().h(36.));
    if !recent.is_empty() {
        body = body.child(media::tiles(
            s,
            &recent,
            (width - 2. * edge).clamp(1., 960.),
        ));
    }
    body = body
        .child(divider())
        .child(settings::playback(s, k, narrow))
        .child(settings::anilist(s, k))
        .child(history::view(s, k, narrow))
        .child(tv::view(s, k));
    if s.user.as_ref().is_some_and(|u| u.is_admin) {
        let title = "Library activity";
        body = body
            .child(
                pressable(section_title(title, &icons::CHEVRON_RIGHT, ""), title)
                    .on_press(crate::admin::open_activity),
            )
            .child(divider());
    }
    let header = row()
        .h(68.)
        .w_full()
        .center_y()
        .gap(12.)
        .on_focus_within_change(|_: &mut AppState, within, tx| {
            if within && tx.focus_visible() {
                tx.scroll_to("profile", 0., 0.);
            }
        })
        .child(
            pressable(
                row()
                    .h(40.)
                    .px(8.)
                    .radius(8.)
                    .gap(10.)
                    .center_y()
                    .child(icon(&icons::ARROW_LEFT, 20.).color(Color::WHITE))
                    .child(crate::brand()),
                "Back to library",
            )
            .on_press(|s: &mut AppState| {
                if !s.auth.pending {
                    s.profile = false;
                }
            }),
        );
    col()
        .key("profile")
        .w_full()
        .h_full()
        .fill(Color::BLACK)
        .directional_focus()
        .scroll(ScrollSpec::default())
        .scroll_margin(20.)
        .child(media::banner(
            s,
            &recent,
            top + if narrow { 172. } else { 244. },
        ))
        .child(
            col()
                .w_full()
                .px(edge)
                .pt(top)
                .pb(48. + bottom.max(cx.keyboard_inset()))
                .child(
                    header
                        .child(rune::el().grow(1.))
                        .child(crate::admin::notifications::bell(s))
                        .child(crate::party_ui::trigger(s, false)),
                )
                .child(body),
        )
}
