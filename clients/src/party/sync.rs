use super::{Member, Party, Playback, clear};
use crate::{AppState, library, player, request};
use rune::{Tx, time::Instant};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::time::Duration;

const HEARTBEAT: Duration = Duration::from_millis(500);
const FOLLOW: Duration = Duration::from_millis(250);
const STALE: Duration = Duration::from_secs(3);
const MISSING: &str = "The host’s episode isn’t available in your library.";
const RECONNECTING: &str = "Reconnecting to the party…";
const SHARING_FAILED: &str = "Could not share playback. Retrying…";

#[derive(Default)]
pub(super) struct Sync {
    connected_at: Option<Instant>,
    presence: Option<Instant>,
    broadcast: Option<Instant>,
    last_check: Option<Instant>,
    last_follow: Option<Instant>,
    snapshot: Option<Snapshot>,
    joined_episode: bool,
    refreshed_for: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct State {
    id: String,
    generation: u64,
    is_host: bool,
    member_list: Vec<Member>,
    server_time: i64,
    updated_at: i64,
    #[serde(flatten)]
    playback: Playback,
}

struct Snapshot {
    received: Instant,
    latency: Duration,
    state: State,
}

impl Snapshot {
    fn target(&self) -> Playback {
        let mut target = self.state.playback.clone();
        if !target.paused {
            let age = self.state.server_time.saturating_sub(self.state.updated_at) as f64 / 1000.;
            let elapsed = (self.received.elapsed() + self.latency).as_secs_f64();
            target.position += (age + elapsed).clamp(0., 15.) * f64::from(target.rate);
        }
        target
    }
}

fn accept(p: &mut Party, mut state: State, latency: Duration) {
    if state.generation < p.generation
        || p.sync.snapshot.as_ref().is_some_and(|last| {
            state.generation == p.generation && state.server_time < last.state.server_time
        })
    {
        return;
    }
    if !state.is_host || state.generation != p.generation {
        p.sync.broadcast = None;
        p.leading = false;
        p.confirm = false;
    }
    if p.message == RECONNECTING || (!state.is_host && p.message == SHARING_FAILED) {
        p.message.clear();
    }
    p.generation = state.generation;
    p.members = std::mem::take(&mut state.member_list);
    p.sync.snapshot = Some(Snapshot {
        received: Instant::now(),
        latency,
        state,
    });
}

pub(super) fn presence(s: &mut AppState) {
    let Some(member) = &s.party.member else {
        return;
    };
    let connection = member.credentials.connection_id.clone();
    let started = Instant::now();
    s.party.sync.connected_at.get_or_insert(started);
    s.party.sync.presence = Some(started);
    s.party.sync.last_check = Some(started);
    request(
        "POST",
        &member.path("presence"),
        Some(json!(member.credentials)),
        move |s, status, bytes| {
            if !s.party.connected(&connection) || s.party.sync.presence != Some(started) {
                return;
            }
            s.party.sync.presence = None;
            if matches!(status, 400 | 401 | 403 | 404 | 410 | 422) {
                let ending = s.party.busy && s.party.confirm;
                if s.party.following() {
                    player::stall(s);
                }
                clear(s);
                if !ending {
                    s.party.open = true;
                    s.party.message =
                        "Party unavailable. It may have ended or your connection was replaced."
                            .into();
                }
                return;
            }
            let elapsed = started.elapsed();
            if status == 200
                && elapsed < STALE
                && let Ok(state) = serde_json::from_slice::<State>(&bytes)
                && s.party.member.as_ref().is_some_and(|m| m.id == state.id)
            {
                accept(&mut s.party, state, elapsed / 2);
            } else {
                s.party.message = RECONNECTING.into();
            }
        },
    );
}

fn broadcast(s: &mut AppState) {
    let Some(member) = &s.party.member else {
        return;
    };
    let connection = member.credentials.connection_id.clone();
    let generation = s.party.generation;
    #[derive(Serialize)]
    struct Update<'a> {
        generation: u64,
        #[serde(flatten)]
        credentials: &'a super::session::Credentials,
        #[serde(flatten)]
        playback: Playback,
    }
    let body = json!(Update {
        generation,
        credentials: &member.credentials,
        playback: player::playback(s),
    });
    let started = Instant::now();
    s.party.sync.broadcast = Some(started);
    request(
        "PUT",
        &member.path("party-playback"),
        Some(body),
        move |s, status, _| {
            if !s.party.connected(&connection) || s.party.sync.broadcast != Some(started) {
                return;
            }
            s.party.sync.broadcast = None;
            if generation != s.party.generation || !s.party.leading {
                return;
            }
            if status == 409 {
                s.party.leading = false;
                s.party.confirm = false;
                s.party.sync.snapshot = None;
            }
            if status != 200 {
                s.party.message = SHARING_FAILED.into();
            } else if s.party.message == SHARING_FAILED {
                s.party.message.clear();
            }
        },
    );
}

fn synchronize(s: &mut AppState) -> bool {
    let p = &mut s.party;
    let Some(snapshot) = p
        .sync
        .snapshot
        .as_ref()
        .filter(|last| last.received.elapsed() < STALE)
    else {
        if p.sync.snapshot.is_none() && p.sync.connected_at.is_some_and(|at| at.elapsed() < STALE) {
            if !p.leading {
                player::stall(s);
            }
            return false;
        }
        p.leading = false;
        p.confirm = false;
        p.message = RECONNECTING.into();
        player::stall(s);
        return true;
    };
    if p.leading {
        return false;
    }
    let target = snapshot.target();
    let is_host = snapshot.state.is_host;
    if target.rel.is_some() && library::loading(s) {
        return false;
    }
    let ready = player::follow(s, &target);
    if let Some(rel) = target.rel.as_ref()
        && s.player.is_none()
    {
        if s.party.sync.refreshed_for.as_ref() != Some(rel) {
            s.party.sync.refreshed_for = Some(rel.clone());
            library::load(s);
        } else {
            s.party.message = MISSING.into();
        }
        return true;
    }
    if s.party.message == MISSING {
        s.party.message.clear();
    }
    if !s.party.sync.joined_episode && target.rel.is_some() {
        s.party.sync.joined_episode = true;
        s.party.open = false;
        s.party.copied = None;
    }
    if is_host && ready {
        s.party.leading = true;
    }
    true
}

pub(crate) fn poll(s: &mut AppState, tx: &mut Tx) -> bool {
    if s.demo || s.party.member.is_none() {
        return false;
    }
    if let Some(at) = s.party.sync.last_follow {
        let remaining = FOLLOW.saturating_sub(at.elapsed());
        if !remaining.is_zero() {
            tx.wake_after(remaining);
            return false;
        }
    }
    tx.wake_after(FOLLOW);
    s.party.sync.last_follow = Some(Instant::now());
    let changed = synchronize(s);
    let sync = &s.party.sync;
    if sync.last_check.is_none_or(|at| at.elapsed() >= HEARTBEAT)
        && sync.presence.is_none_or(|at| at.elapsed() >= STALE)
    {
        presence(s);
        if s.party.leading {
            match s.party.sync.broadcast {
                None => broadcast(s),
                Some(at) if at.elapsed() >= STALE => s.party.message = SHARING_FAILED.into(),
                _ => {}
            }
        }
    }
    changed
}
