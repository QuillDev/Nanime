use super::*;
use serde::Deserialize;

const INTERVAL: f64 = 30.;

#[derive(Default)]
pub(super) struct Refresh {
    next: Option<f64>,
    pending: bool,
    revision: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Snapshot {
    user_id: u64,
    revision: String,
    entries: Vec<Entry>,
    metadata: Metadata,
    progress: Vec<Progress>,
}

#[cfg(any(target_os = "android", target_arch = "wasm32"))]
pub(crate) fn visibility(s: &mut AppState, hidden: bool) {
    if s.hidden && !hidden {
        s.library.refresh.next = Some(0.);
    }
    s.hidden = hidden;
}

pub(crate) fn poll(s: &mut AppState, now: f64, tx: &mut rune::Tx) {
    if s.demo || s.user.is_none() || loading(s) || s.hidden {
        return;
    }
    let refresh = &mut s.library.refresh;
    if s.player.is_some() {
        refresh.next = Some(0.);
        return;
    }
    if refresh.pending {
        return;
    }
    let next = *refresh.next.get_or_insert(now + INTERVAL);
    if now < next {
        tx.wake_at_key(rune::WakeKey::new(0x6c696272), next);
        return;
    }
    refresh.next = Some(now + INTERVAL);
    refresh.pending = true;
    let generation = s.library.generation;
    let path = format!("/api/library/catalog?since={}", refresh.revision);
    request("GET", &path, None, move |s, status, bytes| {
        if s.library.generation != generation {
            return;
        }
        s.library.refresh.pending = false;
        if s.player.is_some() || s.hidden || s.library.refresh.next == Some(0.) {
            s.library.refresh.next = Some(0.);
            return;
        }
        // A revision-only reply, like a failed request, leaves the current view intact.
        if status == 200
            && let Ok(snapshot) = serde_json::from_slice::<Snapshot>(&bytes)
            && s.user
                .as_ref()
                .is_some_and(|user| user.id == snapshot.user_id)
        {
            apply(s, snapshot);
        }
    });
}

fn selection(s: &AppState, shows: &[Show]) -> Option<(usize, Option<usize>)> {
    let old = s.library.shows.get(s.library.selected?)?;
    let season = old.seasons.get(browse::current_season(s, old))?;
    let anchor = &old.episodes[season.range.start];
    let same_episode = |e: &catalog::Episode| {
        e.rel == anchor.rel
            || (e.media_identity.is_some() && e.media_identity == anchor.media_identity)
    };
    let index = shows
        .iter()
        .position(|show| show.key == old.key)
        .or_else(|| {
            shows
                .iter()
                .position(|show| show.episodes.iter().any(same_episode))
        })?;
    let show = &shows[index];
    let picked = show
        .seasons
        .iter()
        .position(|item| item.key == season.key)
        .or_else(|| {
            show.seasons
                .iter()
                .position(|item| show.episodes[item.range.clone()].iter().any(same_episode))
        });
    Some((index, picked))
}

fn apply(s: &mut AppState, snapshot: Snapshot) {
    let shows = catalog::index(&snapshot.entries, &snapshot.metadata);
    let selected = selection(s, &shows);
    s.library.selected = selected.map(|(show, _)| show);
    s.library.picked_season = selected.and_then(|(_, season)| season);
    if selected.is_none() {
        s.library.expanded = false;
    }
    s.library.watched.open = None;
    s.library.shows = shows;
    s.entries = snapshot.entries;
    for progress in snapshot.progress {
        crate::player::progress::apply(s, progress);
    }
    if s.user.as_ref().is_some_and(|u| u.is_admin) {
        index_unmatched(s);
    }
    s.library.error = None;
    s.library.refresh.revision = snapshot.revision;
}
