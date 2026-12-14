use super::{close, load_episode};
use crate::{AppState, party::Playback};

pub(crate) fn playback(s: &AppState) -> Playback {
    let Some(p) = &s.player else {
        return Playback {
            rel: None,
            position: 0.,
            paused: true,
            rate: 1.,
        };
    };
    Playback {
        rel: Some(p.entry.rel.clone()),
        position: p.position,
        paused: !p.opened || !p.playing || p.ended || p.buffering || p.seeking.is_some(),
        rate: p.rate,
    }
}

pub(crate) fn stall(s: &mut AppState) {
    if let Some(p) = &mut s.player {
        p.follow_play = false;
        if p.playing {
            p.command("pause");
        }
    }
}

pub(crate) fn enable(s: &mut AppState) {
    if let Some(p) = &s.player
        && p.follow_play
    {
        p.command("play");
    }
}

// A promoted guest must catch up before broadcasting its own clock.
pub(crate) fn follow(s: &mut AppState, target: &Playback) -> bool {
    let Some(rel) = &target.rel else {
        if s.player.is_some() {
            close(s);
        }
        return true;
    };
    if s.player.as_ref().is_none_or(|p| p.entry.rel != *rel) {
        if s.player.is_some() && !s.entries.iter().any(|e| e.rel == *rel) {
            close(s);
        }
        load_episode(s, rel);
    }
    let Some(p) = &mut s.player else {
        return false;
    };
    p.follow_play = !target.paused;
    if !p.opened {
        p.position = target.position;
        p.rate = target.rate;
        return false;
    }
    if !p.error.is_empty() {
        return false;
    }
    if matches!(p.panel, Some(super::Panel::Speed | super::Panel::Episodes)) {
        p.dismiss();
    }
    p.scrub = None;
    if p.rate != target.rate {
        p.rate_command(target.rate);
    }
    if p.seeking.is_none() && (p.position - target.position).abs() > 1.25 {
        p.seek(target.position);
    }
    if p.playing && target.paused {
        p.command("pause");
        return false;
    } else if !p.playing && !target.paused && !p.ended && !p.buffering {
        p.command("play");
    }
    !p.buffering && p.seeking.is_none() && (p.position - target.position).abs() <= 1.25
}
