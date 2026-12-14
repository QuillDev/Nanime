use super::{Player, back, panels, retry, step};
use crate::AppState;
use rune::{Key, KeyEvent, MediaKey, Tx};

pub(crate) fn key(s: &mut AppState, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if s.party.open {
        return false;
    }
    let guest = s.party.following();
    let Some(p) = &mut s.player else {
        return false;
    };
    p.wake();
    let focus = tx.focused().filter(|_| tx.focus_visible());
    match &ev.key {
        Key::Escape | Key::BrowserBack => back(s),
        Key::Media(_) if guest => return true,
        Key::Media(MediaKey::Stop) => super::close(s),
        Key::Media(MediaKey::Next) => step(s, 1),
        Key::Media(MediaKey::Previous) => step(s, -1),
        Key::Media(MediaKey::Rewind) => p.skip(-10.),
        Key::Media(MediaKey::FastForward) => p.skip(10.),
        Key::Media(MediaKey::Pause) => p.command("pause"),
        Key::Media(MediaKey::Play) => p.command("play"),
        Key::Media(MediaKey::PlayPause) => p.toggle(),
        Key::Text(k) if k == "f" => p.command("fullscreen"),
        Key::Text(k) if k == "m" => p.mute(),
        Key::Left | Key::Right | Key::Up | Key::Down => {
            if p.panel.is_some() {
                panels::navigate(p, ev, tx);
            } else if !p.error.is_empty() {
                tx.focus(
                    if focus == Some("retry") {
                        "back"
                    } else {
                        "retry"
                    },
                    true,
                );
            } else {
                return arrow(p, &ev.key, tx, guest);
            }
        }
        _ if focus.is_some() || p.panel.is_some() => return false,
        Key::Enter if guest => super::enable(s),
        Key::Text(_) if guest => return false,
        Key::Enter => {
            if !tx.key_repeat() {
                if p.error.is_empty() {
                    p.toggle();
                } else {
                    retry(s);
                }
            }
        }
        Key::Text(k) if k == " " => {
            if !tx.key_repeat() {
                p.toggle();
            }
        }
        _ => return false,
    }
    true
}

fn arrow(p: &mut Player, key: &Key, tx: &mut Tx, guest: bool) -> bool {
    let Some(here) = tx.focused().filter(|_| tx.focus_visible()) else {
        if guest {
            tx.focus("party", true);
            return true;
        }
        match key {
            Key::Left => p.skip(-10.),
            Key::Right => p.skip(10.),
            _ => tx.focus("play", true),
        }
        return true;
    };
    let target = match key {
        Key::Up => match here {
            "party" => "party",
            _ if guest => "party",
            "back" | "rewind" | "play" | "forward" => "back",
            "intro" => "play",
            "timeline" if p.sample => "play",
            "timeline" => "intro",
            _ => "timeline",
        },
        Key::Down => match here {
            "party" | "back" if guest && !p.playing && p.follow_play && !p.buffering => "enable",
            _ if guest => "tracks",
            "party" | "back" => "play",
            "rewind" | "play" | "forward" if p.sample => "timeline",
            "rewind" | "play" | "forward" => "intro",
            "intro" => "timeline",
            _ => "episodes",
        },
        _ if matches!(here, "timeline" | "volume-level") => return false,
        _ => {
            let mut row = if matches!(here, "back" | "party") {
                vec!["back", "party"]
            } else if guest {
                vec!["tracks", "volume", "fullscreen"]
            } else if matches!(here, "rewind" | "play" | "forward") {
                vec!["rewind", "play", "forward"]
            } else {
                vec![
                    "episodes",
                    "tracks",
                    "speed",
                    "volume",
                    "next",
                    "fullscreen",
                ]
            };
            if p.index + 1 >= p.playlist.len() {
                row.retain(|&key| key != "next");
            }
            let Some(index) = row.iter().position(|&key| key == here) else {
                return true;
            };
            let next = if *key == Key::Left {
                index.saturating_sub(1)
            } else {
                (index + 1).min(row.len() - 1)
            };
            row[next]
        }
    };
    tx.focus(target, true);
    true
}
