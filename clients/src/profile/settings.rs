use super::*;
use rune_kit::{SegmentedControl, State};
use serde_json::json;

const LANGUAGES: [Option<&str>; 3] = [None, Some("ja"), Some("en")];
const LABELS: [&str; 3] = ["Auto", "Japanese", "English"];

#[derive(Default)]
pub(super) struct Audio {
    saving: Option<usize>,
    error: bool,
}

fn select(s: &mut AppState, index: usize) {
    let audio = &mut s.account.audio;
    if audio.saving.is_some() || s.auth.pending {
        return;
    }
    let language = LANGUAGES[index];
    if s.demo {
        if let Some(user) = &mut s.user {
            user.preferred_audio_language = language.map(str::to_owned);
        }
        return;
    }
    audio.saving = Some(index);
    audio.error = false;
    request(
        "PUT",
        "/api/auth/preferences",
        Some(json!({"audioLanguage":language})),
        |s, status, bytes| {
            s.account.audio.saving = None;
            if status == 200
                && let Ok(user) = serde_json::from_slice::<crate::User>(&bytes)
                && s.user.as_ref().is_some_and(|old| old.id == user.id)
            {
                s.user = Some(user);
            } else {
                s.account.audio.error = true;
            }
        },
    );
}

pub(super) fn playback(s: &AppState, k: &Kit, narrow: bool) -> El {
    let audio = &s.account.audio;
    let language = s
        .user
        .as_ref()
        .and_then(|u| u.preferred_audio_language.as_deref());
    let index = audio
        .saving
        .unwrap_or_else(|| LANGUAGES.iter().position(|v| *v == language).unwrap_or(0));
    let mut picker = SegmentedControl::new(&LABELS, Some(index))
        .segment_size(84., 36.)
        .label("Default audio language")
        .on_pick(|s: &mut AppState, i, _| select(s, i));
    if narrow {
        picker = picker.width(None);
    }
    if audio.saving.is_some() {
        for i in 0..3 {
            picker = picker.segment_state(i, State::Disabled);
        }
    }
    let mut body = if narrow { col() } else { row().center_y() }
        .w_full()
        .gap(10.)
        .pr(12.)
        .child(
            text("Audio language")
                .font(TextStyle::new(14., 500.))
                .color(Color::WHITE)
                .grow(if narrow { 0. } else { 1. }),
        )
        .child(picker.build(k).key("audio-language"));
    if audio.error {
        body = col()
            .gap(8.)
            .child(body)
            .child(error("Could not save audio language. Try again."));
    }
    section(
        s,
        Section::Playback,
        "Playback",
        &format!("{} audio", LABELS[index]),
        body,
    )
}

#[derive(Default)]
pub(super) struct AniList {
    status: Option<Status>,
    pending: bool,
    error: Option<&'static str>,
}

#[derive(serde::Deserialize)]
struct Status {
    configured: bool,
    connected: bool,
    account: Option<Account>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Account {
    pub name: String,
    pub avatar_url: Option<String>,
}

impl AniList {
    pub fn account(&self) -> Option<&Account> {
        self.status.as_ref()?.account.as_ref()
    }
    pub fn sample(&mut self) {
        self.status.get_or_insert_with(|| Status {
            configured: true,
            connected: true,
            account: Some(Account {
                name: "Mika".into(),
                avatar_url: None,
            }),
        });
    }
}

pub(super) fn load(s: &mut AppState) {
    let a = &mut s.account.anilist;
    if s.demo || a.pending {
        return;
    }
    a.pending = true;
    a.error = None;
    request("GET", "/api/anilist/account", None, |s, status, bytes| {
        let a = &mut s.account.anilist;
        a.pending = false;
        if status == 200
            && let Ok(data) = serde_json::from_slice(&bytes)
        {
            a.status = Some(data);
        } else {
            a.error = Some("Could not load your AniList account.");
        }
    });
}

fn disconnect(s: &mut AppState) {
    let a = &mut s.account.anilist;
    if a.pending || s.auth.pending {
        return;
    }
    if s.demo {
        a.status = Some(Status {
            configured: true,
            connected: false,
            account: None,
        });
        return;
    }
    a.pending = true;
    a.error = None;
    request("DELETE", "/api/anilist/account", None, |s, status, _| {
        let a = &mut s.account.anilist;
        a.pending = false;
        if status == 204 {
            a.status = Some(Status {
                configured: true,
                connected: false,
                account: None,
            });
        } else {
            a.error = Some("Could not disconnect AniList.");
        }
    });
}

fn connect(s: &AppState, k: &Kit) -> El {
    if s.demo {
        return Button::new("Connect sample account")
            .on_press(|s: &mut AppState| {
                s.account.anilist.status = None;
                s.account.anilist.sample();
            })
            .build(k);
    }
    #[cfg(target_arch = "wasm32")]
    return Button::new("Connect AniList")
        .variant(ButtonVariant::Submit)
        .control_size(ControlSize::ExtraLarge)
        .on_press(|s: &mut AppState, tx: &mut rune::Tx| {
            if !s.demo && !s.auth.pending {
                let _ = tx.open_url_same_tab("/api/auth/anilist/start");
            }
        })
        .build(k);
    #[cfg(not(target_arch = "wasm32"))]
    muted("Connect AniList from your profile in a browser, then refresh here.").wrap()
}

pub(super) fn anilist(s: &AppState, k: &Kit) -> El {
    let a = &s.account.anilist;
    let mut summary = "";
    let mut body = col().w_full().gap(10.);
    if let Some(status) = &a.status {
        if !status.configured {
            body = body.child(muted("AniList is not configured."));
        } else if let Some(account) = a.account().filter(|_| status.connected) {
            summary = &account.name;
            let name = account.name.clone();
            body = body.child(
                row()
                    .w_full()
                    .center_y()
                    .gap(12.)
                    .child(
                        Button::new("View profile")
                            .control_size(ControlSize::ExtraLarge)
                            .disabled(s.demo)
                            .on_press(move |s: &mut AppState, tx: &mut rune::Tx| {
                                if !s.demo {
                                    let mut url =
                                        url::Url::parse("https://anilist.co/user/").unwrap();
                                    url.path_segments_mut().unwrap().pop_if_empty().push(&name);
                                    let _ = tx.open_url(url.as_str());
                                }
                            })
                            .build(k),
                    )
                    .child(
                        Button::new("Disconnect")
                            .control_size(ControlSize::ExtraLarge)
                            .variant(ButtonVariant::Danger)
                            .disabled(a.pending)
                            .on_press(disconnect)
                            .build(k),
                    ),
            );
        } else {
            summary = "Not connected";
            body = body.child(connect(s, k));
        }
    }
    if let Some(msg) = a.error {
        body = body.child(error(msg).wrap());
    }
    if a.pending {
        body = body.child(muted("Please wait…"));
    } else if !s.demo
        && (a.error.is_some()
            || a.status
                .as_ref()
                .is_some_and(|v| v.configured && !v.connected))
    {
        body = body.child(
            Button::new("Refresh")
                .variant(ButtonVariant::GhostMuted)
                .on_press(load)
                .build(k),
        );
    }
    section(s, Section::AniList, "AniList", summary, body)
}
