use crate::{
    AppState, party,
    player::{self, button, label},
    send,
};
use nako_rune_ui::TextInput;
use nako_rune_ui::{icons, theme::rgb};
use rune::{Color, Cx, El, Icon, ScrollSpec, col, el, icon, row};
use rune_kit::KitCx;

static FRIENDS: Icon = Icon {
    name: "watch-together",
    view: 24.,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.9" stroke-linejoin="round" stroke-linecap="round"><circle cx="9" cy="8" r="4"/><path d="M2 21a7 7 0 0 1 14 0M16 4a4 4 0 0 1 0 8m2 2a7 7 0 0 1 4 7"/></g>"#,
};

pub(crate) fn trigger(s: &AppState, wide: bool) -> El {
    let color = if s.party.active() {
        rgb(0xec4899)
    } else {
        Color::WHITE
    };
    let name = "Watch together";
    let b = button("party", name).child(icon(&FRIENDS, 21.).color(color));
    let b = if wide {
        b.px(14.).gap(10.).child(label(name, 15.).color(color))
    } else {
        b.size(40., 40.)
    };
    b.on_press(|s: &mut AppState| s.party.open = true)
}

pub(crate) fn dismiss(s: &mut AppState) {
    s.party.open = false;
    s.party.confirm = false;
    s.party.copied = None;
}

#[cfg(any(target_os = "android", target_arch = "wasm32"))]
#[derive(serde::Deserialize)]
pub(crate) struct CopyResult {
    #[serde(rename = "copiedInvite")]
    ok: bool,
}
#[cfg(any(target_os = "android", target_arch = "wasm32"))]
pub(crate) fn copied(s: &mut AppState, reply: CopyResult) {
    if s.party.open && s.party.active() {
        s.party.copied = Some(reply.ok);
    }
}
fn invite(s: &mut AppState) {
    if s.demo {
        s.party.copied = Some(false);
    } else if let Some(url) = s.party.invite(&s.origin) {
        send(serde_json::json!({"op":"copyInvite", "url":url}));
    }
}
fn join(s: &mut AppState) {
    let link = s.party.input.text.clone();
    party::join(s, &link);
}
fn action(key: &str, name: &str, primary: bool, press: fn(&mut AppState)) -> El {
    let b = button(key, name).w_full().gap(8.).on_press(press);
    let color = if primary { Color::BLACK } else { Color::WHITE };
    let mut b = if primary {
        b.fill(Color::WHITE)
            .hover_fill(rgb(0xe5e5e5))
            .press_fill(rgb(0xcccccc))
    } else {
        b.fill(Color::WHITE.alpha(0.15))
            .hover_fill(Color::WHITE.alpha(0.24))
    };
    if key == "invite" {
        b = b.child(icon(&icons::COPY, 16.).color(color));
    }
    b.child(label(name, 15.).color(color))
}
fn note(value: &str) -> El {
    label(value, 14.).w_full().wrap().opacity(0.84)
}
fn start(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let mut content = col()
        .w_full()
        .gap(14.)
        .child(note(if s.sample {
            "Try a sample party with fictional friends. No invites will be sent."
        } else {
            "Friends with an account here can join and watch along."
        }))
        .child(action(
            "create",
            if s.party.busy {
                "Connecting…"
            } else {
                "Start a party"
            },
            true,
            party::create,
        ));
    if !s.sample {
        content = content
            .child(label("Party invite link", 14.).mt(10.))
            .child(
                TextInput::new("party-input", &s.party.input)
                    .width(None)
                    .height(44.)
                    .placeholder("Paste an invite link")
                    .label("Party invite link")
                    .on_edit(|s: &mut AppState| &mut s.party.input)
                    .on_submit(|s: &mut AppState, _| join(s))
                    .build(&cx.kit())
                    .key("invite-input"),
            )
            .child(action("join", "Join party", false, join));
    }
    if s.party.busy {
        content.inert()
    } else {
        content
    }
}
fn members(s: &AppState) -> El {
    let mut list = col().w_full().gap(6.);
    for member in &s.party.members {
        let note = match (member.is_host, member.is_self) {
            (true, true) => "host · you",
            (true, _) => "host",
            (_, true) => "you",
            _ => "",
        };
        let initial = member
            .name
            .chars()
            .next()
            .unwrap_or('?')
            .to_uppercase()
            .to_string();
        let mut line = row()
            .w_full()
            .h(44.)
            .items_center()
            .gap(11.)
            .child(
                el().size(28., 28.)
                    .radius(14.)
                    .center()
                    .fill(Color::WHITE.alpha(0.18))
                    .child(label(&initial, 13.)),
            )
            .child(label(&member.name, 15.).truncate().min_w(0.).shrink())
            .child(label(note, 13.).opacity(0.75));
        if s.party.leading() && !member.is_self {
            let id = member.id.clone();
            line = line.child(el().grow(1.)).child(
                button(&format!("remove-{id}"), &format!("Remove {}", member.name))
                    .w(44.)
                    .child(icon(&icons::CLOSE, 17.).color(Color::WHITE.alpha(0.78)))
                    .on_press(move |s: &mut AppState| party::remove(s, &id)),
            );
        } else if s.television && !s.party.leading() {
            line = line
                .key(format!("member-{}", member.id))
                .role("listitem")
                .focusable(true)
                .focus_fill(Color::WHITE.alpha(0.15));
        }
        list = list.child(line);
    }
    list
}
fn actions(s: &AppState) -> El {
    let p = &s.party;
    if p.leading() && p.confirm {
        return col()
            .w_full()
            .gap(10.)
            .child(note(
                "Leaving hands the party to whoever has been here longest.",
            ))
            .child(action("handoff", "Leave", false, party::leave))
            .child(action("end", "End for everyone", false, party::end))
            .child(action("stay", "Stay", false, |s| s.party.confirm = false));
    }
    let mut footer = col().w_full().gap(12.);
    if p.following() && s.player.is_some() {
        footer = footer.child(action(
            "enable",
            "Video not playing? Start it here",
            false,
            player::enable,
        ));
    }
    let mut line = row().w_full().gap(10.);
    if s.demo {
        if p.copied == Some(false) {
            footer = footer.child(note(
                "Example only: https://nanime.example.test/?watch=sample",
            ));
        }
        line = line.child(
            action("invite", "Sample invite", true, invite)
                .grow(1.)
                .shrink(),
        );
    } else if let Some(link) = p.invite(&s.origin) {
        if p.copied == Some(false) || s.player.is_none() {
            footer = footer.child(note(&link).wrap_anywhere().selectable(true));
        }
        let name = if p.copied == Some(true) {
            "Link copied"
        } else {
            "Invite"
        };
        line = line.child(action("invite", name, true, invite).grow(1.).shrink());
    }
    footer.child(
        line.child(
            action("leave", "Leave", false, |s| {
                if s.party.leading() {
                    s.party.confirm = true;
                } else {
                    party::leave(s);
                }
            })
            .grow(1.)
            .shrink(),
        ),
    )
}

pub(crate) fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let p = &s.party;
    let (width, height) = cx.window_size();
    let mut safe = cx.safe_area();
    safe[2] = safe[2].max(cx.keyboard_inset());
    let panel = player::sheet("Watch together", width, safe, dismiss)
        .key(format!(
            "party-panel-{}",
            s.player.as_ref().map_or(0, |p| p.episode_id)
        ))
        .modal(true, dismiss)
        .directional_focus()
        .on_mount(|_: &mut AppState, tx| tx.focus("close-panel", tx.focus_visible()));
    let scroll = col()
        .key("party-list")
        .w_full()
        .grow(1.)
        .shrink()
        .min_h(0.)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .scroll_margin(8.)
        .gap(14.)
        .px(10.)
        .py(4.);
    let mut content = if p.active() {
        let status = if s.demo {
            "Sample party · No live invites"
        } else if s.player.is_none() && p.following() {
            "Waiting for the host to choose an episode…"
        } else if s.player.is_none() {
            "Choose an episode to start watching."
        } else if p.leading() {
            "You control playback."
        } else {
            "Following the host."
        };
        scroll.child(note(status)).child(members(s))
    } else {
        scroll.child(start(s, cx))
    };
    if !p.message.is_empty() {
        content = content.child(note(&p.message).color(rgb(0xfbbf24)));
    }
    if !p.active() {
        return panel.child(content);
    }
    let footer = actions(s).padding(8.);
    if height - safe[0] - safe[2] < 420. || p.copied == Some(false) {
        panel.child(content.child(footer))
    } else {
        panel.child(content).child(footer)
    }
}
