//! The player owns the episode timeline. Hosts only see absolute times, never UI state.
mod glyphs;
mod nav;
mod panels;
pub(crate) mod progress;
mod sync;
mod tracks;
mod view;

pub(crate) use panels::sheet;
pub(crate) use sync::{enable, follow, playback, stall};
pub(crate) use view::{button, label};

pub(crate) use nav::key;
pub(crate) use progress::Saves;
pub(crate) use view::view;

use crate::{AppState, Entry, library, send};
use rune::{Tx, time::Instant};
#[cfg(any(target_os = "android", target_arch = "wasm32"))]
use serde::Deserialize;
use serde_json::json;
use std::time::Duration;

#[derive(Default, Clone)]
pub(crate) struct Episode {
    pub rel: String,
    pub show: String,
    pub title: String,
    pub detail: String,
    pub still: Option<String>,
    pub anilist: Option<(i64, i64, Option<i64>)>,
}

#[derive(Clone, Copy, PartialEq)]
enum Panel {
    Episodes,
    Tracks,
    Speed,
}

#[derive(Default)]
pub(crate) struct Player {
    id: u32,
    pub(crate) episode_id: u32,
    entry: Entry,
    playlist: Vec<Episode>,
    seasons: Vec<library::SeasonGroup>,
    picked_season: usize,
    index: usize,
    demo: bool,
    sample: bool,
    still: Option<rune::Image>,
    opened: bool,
    tracks: tracks::Tracks,
    playing: bool,
    follow_play: bool,
    #[cfg(not(target_os = "android"))]
    frosted: bool,
    buffering: bool,
    ended: bool,
    fullscreen: bool,
    error: String,
    caption: String,
    rate: f32,
    volume: f32,
    muted: bool,
    position: f64,
    duration: f64,
    scrub: Option<f64>,
    seeking: Option<Instant>,
    progress: progress::Session,
    panel: Option<Panel>,
    visible: bool,
    pointer: Option<(f32, f32)>,
    activity: Option<Instant>,
}

#[cfg(any(target_os = "android", target_arch = "wasm32"))]
#[derive(Deserialize)]
struct Status {
    id: u32,
    position: Option<f64>,
    duration: Option<f64>,
    playing: Option<bool>,
    buffering: Option<bool>,
    ended: Option<bool>,
    fullscreen: Option<bool>,
    caption: Option<String>,
    error: Option<String>,
}

fn allocate(next: &mut u32) -> u32 {
    *next = next.wrapping_add(1).max(1);
    *next
}

impl Player {
    fn episode(&self) -> &Episode {
        &self.playlist[self.index]
    }

    fn wake(&mut self) {
        self.visible = true;
        self.activity = Some(Instant::now());
    }

    fn command(&self, op: &str) {
        if !self.demo && self.opened {
            send(json!({"op":op,"id":self.id}));
        }
    }

    fn launch(&mut self, play: bool) {
        self.opened = true;
        self.buffering = !self.demo;
        self.caption.clear();
        self.error.clear();
        self.ended = false;
        self.wake();
        if self.demo {
            self.playing = play;
            return;
        }
        self.seeking = (self.position > 0.).then(Instant::now);
        send(json!({"op":"open", "id": self.id, "rel":self.entry.rel,
            "sample":self.sample, "direct":self.sample || self.entry.direct, "position": self.position, "playing":play,
            "audio":self.tracks.audio, "subtitle":self.tracks.subtitle, "rate":self.rate}));
        if self.volume != 1. || self.muted {
            self.set_volume(self.volume, self.muted);
        }
    }

    fn toggle(&mut self) {
        self.wake();
        if !self.opened {
            return;
        }
        if self.ended {
            self.seek(0.);
        }
        if self.demo {
            self.playing = !self.playing;
        } else {
            self.command(if self.playing { "pause" } else { "play" });
        }
    }

    fn seek(&mut self, position: f64) {
        if !self.opened {
            return;
        }
        self.wake();
        self.ended = false;
        self.caption.clear();
        self.position = if self.duration > 0. {
            position.clamp(0., self.duration)
        } else {
            position.max(0.)
        };
        if !self.demo {
            self.seeking = Some(Instant::now());
            send(json!({"op":"seek","id":self.id,"position":self.position}));
        }
    }

    fn skip(&mut self, seconds: f64) {
        self.seek(self.position + seconds);
    }

    fn set_volume(&mut self, value: f32, muted: bool) {
        self.wake();
        self.volume = value;
        self.muted = muted;
        if !self.demo && self.opened {
            send(json!({"op":"volume", "id":self.id, "volume":if muted { 0. } else { value }}));
        }
    }

    fn mute(&mut self) {
        if self.volume == 0. {
            self.set_volume(1., false);
        } else {
            self.set_volume(self.volume, !self.muted);
        }
    }

    fn set_rate(&mut self, value: f32) {
        self.dismiss();
        self.rate_command(value);
    }

    fn rate_command(&mut self, value: f32) {
        self.rate = value;
        if !self.demo && self.opened {
            send(json!({"op":"rate","id":self.id,"rate":value}));
        }
    }

    fn dismiss(&mut self) {
        self.panel = None;
        self.wake();
    }

    #[cfg(any(target_os = "android", target_arch = "wasm32"))]
    fn update(&mut self, status: Status) -> bool {
        if let Some(duration) = status.duration.filter(|d| *d > 0.) {
            self.duration = self.duration.max(duration);
        }
        if let Some(value) = status.fullscreen {
            self.fullscreen = value;
        }
        if let Some(value) = status.caption {
            self.caption = value;
        }
        if let Some(value) = status.buffering {
            self.buffering = value;
        }
        if let Some(value) = status.playing {
            self.playing = value;
        }
        if let Some(value) = status.ended {
            self.ended = value;
        }
        if let Some(value) = status.error {
            self.error = value;
        }
        if self.ended || !self.error.is_empty() {
            self.playing = false;
            self.buffering = false;
            self.caption.clear();
            self.wake();
        }
        // Keep a requested position through pre-seek timeupdates from the old segment.
        let Some(position) = status.position.filter(|t| *t >= 0.) else {
            return false;
        };
        if self
            .seeking
            .is_some_and(|at| at.elapsed() < Duration::from_secs(5))
            && (position - self.position).abs() > 2.
            && !self.ended
        {
            return false;
        }
        self.position = position;
        self.seeking.take().is_some()
    }
}

#[cfg(any(target_os = "android", target_arch = "wasm32"))]
pub(crate) fn event(s: &mut AppState, json: &str) {
    let Ok(status) = serde_json::from_str::<Status>(json) else {
        return;
    };
    let Some(p) = s
        .player
        .as_mut()
        .filter(|p| p.opened && p.id == status.id && !p.demo)
    else {
        return;
    };
    let was_ended = p.ended;
    let seeked = p.update(status);
    if p.sample {
        return;
    }
    if !was_ended && p.ended {
        progress::save(s, "completed");
    } else if !p.playing && p.progress.active() && (!p.buffering || !p.error.is_empty()) {
        progress::save(s, "stopped");
    } else if p.playing && !p.buffering && p.seeking.is_none() && !p.progress.active() {
        progress::save(s, "started");
    } else if seeked && !p.ended && !p.buffering {
        progress::save(s, "seeked");
    } else if p.playing && !p.buffering && p.seeking.is_none() && p.progress.due() {
        progress::save(s, "heartbeat");
    }
}

fn stop_progress(s: &mut AppState) {
    if s.player.as_ref().is_some_and(|p| p.progress.active()) {
        progress::save(s, "stopped");
    }
}

pub(crate) fn close(s: &mut AppState) {
    stop_progress(s);
    if let Some(p) = s.player.take()
        && !p.demo
    {
        send(json!({"op":"close","id":p.id}));
    }
}

pub(crate) fn back(s: &mut AppState) {
    if let Some(p) = &mut s.player
        && p.panel.is_some()
    {
        p.dismiss();
    } else if s.party.following() {
        s.party.open = true;
    } else {
        close(s);
    }
}

pub(crate) fn open(s: &mut AppState, rel: &str) {
    if s.party.following() {
        s.party.open = true;
        return;
    }
    load_episode(s, rel);
}

fn load_episode(s: &mut AppState, rel: &str) {
    let Some(entry) = s.entries.iter().find(|e| e.rel == rel).cloned() else {
        return;
    };
    let (mut playlist, seasons) = library::playlist(s, rel);
    let index = playlist
        .iter()
        .position(|ep| ep.rel == rel)
        .unwrap_or_else(|| {
            playlist = vec![Episode {
                rel: rel.into(),
                title: entry.name.clone(),
                ..Episode::default()
            }];
            0
        });
    let (rate, volume, muted) = s
        .player
        .as_ref()
        .map_or((1., 1., false), |p| (p.rate, p.volume, p.muted));
    #[cfg(not(target_os = "android"))]
    if s.player.as_ref().is_some_and(|p| p.frosted) {
        send(json!({"op":"frost","fraction":0}));
    }
    let id = allocate(&mut s.next_id);
    // Release the old decoder during track lookup, without leaving the player route.
    if !s.demo {
        stop_progress(s);
        #[cfg(target_arch = "wasm32")]
        send(json!({"op":"loading","id":id}));
        #[cfg(target_os = "android")]
        if let Some(previous) = &s.player {
            previous.command("close");
        }
    }
    let saved = s.progress.get(rel);
    let mut player = Player {
        id,
        episode_id: id,
        entry,
        playlist,
        seasons,
        index,
        rate,
        volume,
        muted,
        demo: s.demo && !s.sample,
        sample: s.sample,
        duration: saved.map_or(0., |p| p.duration),
        position: saved
            .filter(|p| !p.completed && (s.sample || p.position > 30.))
            .map_or(0., |p| p.position),
        buffering: !s.demo,
        ..Player::default()
    };
    player.wake();
    if s.sample {
        player.launch(true);
    }
    s.player = Some(player);
    if !s.demo && !s.sample {
        tracks::load(s);
    } else if !s.sample {
        preview(s);
    }
}

fn step(s: &mut AppState, delta: isize) {
    let Some(p) = &s.player else {
        return;
    };
    if let Some(index) = p.index.checked_add_signed(delta)
        && let Some(ep) = p.playlist.get(index)
    {
        open(s, &ep.rel.clone());
    }
}

fn retry(s: &mut AppState) {
    if let Some(p) = &mut s.player {
        p.id = allocate(&mut s.next_id);
        p.launch(!s.party.following() || p.follow_play);
    }
}

pub(crate) fn poll(s: &mut AppState, _now: f64, tx: &mut Tx) -> bool {
    let Some(p) = &mut s.player else {
        return false;
    };
    #[cfg(not(target_os = "android"))]
    if p.frosted && p.panel.is_none() && !s.party.open {
        p.frosted = false;
        send(json!({"op":"frost","fraction":0}));
        p.wake();
    }
    if s.party.open
        || !p.visible
        || p.demo
        || !p.playing
        || p.panel.is_some()
        || p.scrub.is_some()
        || p.buffering
    {
        return false;
    }
    let Some(at) = p.activity else {
        return false;
    };
    let left = Duration::from_secs(3).saturating_sub(at.elapsed());
    if !left.is_zero() {
        tx.wake_after(left);
        return false;
    }
    p.visible = false;
    tx.blur();
    true
}

pub(crate) fn scene(s: &mut AppState) {
    s.demo = true;
    if let Some(entry) = s.entries.get(4).or(s.entries.first()) {
        open(s, &entry.rel.clone());
    }
}

pub(crate) fn paused_scene(s: &mut AppState) {
    scene(s);
    if let Some(p) = &mut s.player {
        p.visible = false;
    }
}

pub(crate) fn episodes_scene(s: &mut AppState) {
    scene(s);
    if let Some(p) = &mut s.player {
        p.panel = Some(Panel::Episodes);
    }
}

fn preview(s: &mut AppState) {
    if let Some(p) = &mut s.player {
        p.opened = true;
        p.duration = 1440.;
        p.tracks = tracks::preview();
        p.caption = "Meet me under the last lantern.".into();
        #[cfg(target_os = "linux")]
        {
            let cache = rune::ImageCache::new(std::sync::Arc::new(|| {}));
            let frame = cache.load(&include_bytes!("../assets/preview/ep05.jpg")[..]);
            let _ = frame.wait();
            p.still = Some(frame);
        }
    }
}
