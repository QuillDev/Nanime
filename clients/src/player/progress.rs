use crate::{AppState, Progress, request};
use rune::time::Instant;
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::time::Duration;

#[derive(Default)]
pub(crate) struct Saves {
    pending: VecDeque<Pending>,
    owner: Option<u64>,
    retry_at: Option<Instant>,
    attempt: usize,
    prompted: Option<String>,
    sending: Option<u32>,
    pub(super) failed: bool,
}

#[derive(Default)]
pub(super) struct Session {
    started: Option<Instant>,
    last: Option<Instant>,
}

impl Session {
    pub fn active(&self) -> bool {
        self.started.is_some()
    }
    #[cfg(any(target_os = "android", target_arch = "wasm32"))]
    pub fn due(&self) -> bool {
        self.last
            .is_some_and(|last| last.elapsed() >= Duration::from_secs(10))
    }
}

pub(super) fn save(s: &mut AppState, event: &str) {
    let Some(p) = s.player.as_mut().filter(|p| !p.demo && !p.sample) else {
        return;
    };
    if matches!(event, "seeked" | "heartbeat") && p.position <= 30. {
        return;
    }
    let mut body = json!({"rel":p.entry.rel,"position":p.position,"duration":p.duration,
        "event":event,"completed":event=="completed"});
    if let Some(id) = &p.entry.media_identity {
        body["mediaIdentity"] = json!(id);
    }
    if let Some((media, episode, total)) = p.episode().anilist {
        body["anilistMediaId"] = json!(media);
        body["episode"] = json!(episode);
        body["totalEpisodes"] = json!(total);
    }
    let now = Instant::now();
    p.progress.last = Some(now);
    if event == "started" {
        p.progress.started = Some(now);
    }
    if matches!(event, "stopped" | "completed")
        && let Some(start) = p.progress.started.take()
    {
        body["sessionSeconds"] = json!((now - start).as_secs_f64());
    }
    if let Some(id) = random_event_id() {
        body["playbackEventId"] = json!(id);
    }
    let title = p
        .seasons
        .iter()
        .find(|group| group.range.contains(&p.index))
        .map_or(&p.episode().title, |group| &group.media_title)
        .clone();
    let saves = &mut s.saves;
    // Don't replace an outstanding request: its ack belongs to that exact item.
    let queue = &mut saves.pending;
    if intermediate(&body)
        && (queue.len() > 1 || saves.sending.is_none() && !saves.failed)
        && queue.back().is_some_and(|prev| {
            intermediate(&prev.body)
                && prev.body["rel"] == body["rel"]
                && prev.body["mediaIdentity"] == body["mediaIdentity"]
        })
    {
        queue.pop_back();
    }
    queue.push_back(Pending { body, title });
    saves.persist();
    flush(s);
}

fn intermediate(body: &Value) -> bool {
    matches!(body["event"].as_str(), Some("heartbeat" | "seeked"))
        && body["completed"] == false
        && body["sessionSeconds"].is_null()
}

fn random_event_id() -> Option<String> {
    let mut random = [0; 16];
    getrandom::fill(&mut random).ok().map(|()| {
        uuid::Builder::from_random_bytes(random)
            .into_uuid()
            .to_string()
    })
}

#[derive(serde::Deserialize, serde::Serialize)]
struct Pending {
    body: Value,
    title: String,
}

#[cfg(target_arch = "wasm32")]
fn storage(user: u64) -> Option<(web_sys::Storage, String)> {
    let storage = web_sys::window()?.local_storage().ok()??;
    Some((storage, format!("nanime-pending-progress-v1:{user}")))
}

#[cfg(target_arch = "wasm32")]
fn parse_legacy_outbox(raw: &str) -> Option<VecDeque<Pending>> {
    let items = serde_json::from_str::<Vec<Value>>(raw).ok()?;
    let mut out = VecDeque::new();
    for item in items {
        let Some(mut body) = item
            .get("update")
            .filter(|v| v.is_object() && v["rel"].as_str().is_some_and(|r| !r.is_empty()))
            .cloned()
        else {
            continue;
        };
        if body["playbackEventId"].is_null() {
            let id = item
                .get("id")
                .and_then(Value::as_str)
                .filter(|id| !id.is_empty() && id.len() <= 128)
                .map(str::to_owned)
                .or_else(random_event_id);
            if let Some(id) = id {
                body["playbackEventId"] = json!(id);
            }
        }
        out.push_back(Pending {
            body,
            title: String::new(),
        });
    }
    Some(out)
}

impl Saves {
    fn persist(&self) -> bool {
        #[cfg(target_arch = "wasm32")]
        if let Some((store, key)) = self.owner.and_then(storage) {
            return if self.pending.is_empty() {
                store.remove_item(&key).is_ok()
            } else {
                serde_json::to_string(&self.pending)
                    .ok()
                    .is_some_and(|data| store.set_item(&key, &data).is_ok())
            };
        }
        true
    }

    pub(crate) fn pending(&self) -> bool {
        !self.pending.is_empty()
    }
}

// Called by library::load on login. AppState replacement on logout only clears memory.
pub(crate) fn enter(s: &mut AppState) {
    let owner = s.user.as_ref().map(|user| user.id);
    if s.saves.owner == owner {
        return;
    }
    s.saves = Saves {
        owner,
        ..Default::default()
    };
    crate::anilist::enter(s);
    #[cfg(target_arch = "wasm32")]
    if let Some(user) = owner
        && let Some((store, key)) = storage(user)
    {
        let existing = store
            .get_item(&key)
            .ok()
            .flatten()
            .and_then(|data| serde_json::from_str::<Vec<Value>>(&data).ok())
            .map(|items| {
                items
                    .into_iter()
                    .filter_map(|v| serde_json::from_value::<Pending>(v).ok())
                    .collect::<VecDeque<_>>()
            })
            .unwrap_or_default();
        let legacy_key = format!("nanime.offline.playback-outbox.{user}");
        if let Ok(Some(raw)) = store.get_item(&legacy_key)
            && let Some(mut legacy) = parse_legacy_outbox(&raw)
        {
            let migrated = !legacy.is_empty();
            legacy.extend(existing);
            s.saves.pending = legacy;
            if !migrated || s.saves.persist() {
                let _ = store.remove_item(&legacy_key);
            }
        } else {
            s.saves.pending = existing;
        }
    }
    flush(s);
}

pub(crate) fn poll(s: &mut AppState, tx: &mut rune::Tx) {
    if let Some(at) = s.saves.retry_at {
        let left = at.saturating_duration_since(Instant::now());
        if left.is_zero() {
            s.saves.retry_at = None;
            flush(s);
        } else {
            tx.wake_after(left);
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn listen() {
    use wasm_bindgen::{JsCast, closure::Closure};
    let Some(window) = web_sys::window() else {
        return;
    };
    let retry = Closure::<dyn Fn()>::new(|| {
        crate::update(|s| {
            s.saves.retry_at = None;
            flush(s);
        });
    });
    let callback = retry.as_ref().unchecked_ref();
    let _ = window.add_event_listener_with_callback("online", callback);
    if let Some(document) = window.document() {
        let _ = document.add_event_listener_with_callback("visibilitychange", callback);
    }
    retry.forget();
}

pub(crate) fn apply(s: &mut AppState, saved: Progress) {
    if s.progress
        .get(&saved.rel)
        .is_none_or(|old| old.updated_at <= saved.updated_at)
    {
        s.progress.insert(saved.rel.clone(), saved);
    }
}

fn flush(s: &mut AppState) {
    let saves = &mut s.saves;
    if saves.sending.is_some()
        || saves.retry_at.is_some()
        || saves.owner.is_none()
        || saves.owner != s.user.as_ref().map(|user| user.id)
    {
        return;
    }
    let Some(front) = saves.pending.front() else {
        return;
    };
    let id = super::allocate(&mut s.next_id);
    saves.sending = Some(id);
    request(
        "PUT",
        "/api/progress",
        Some(front.body.clone()),
        move |s, status, bytes| {
            let saves = &mut s.saves;
            if saves.sending != Some(id) || saves.owner != s.user.as_ref().map(|user| user.id) {
                return;
            }
            saves.sending = None;
            saves.failed = status != 200;
            if !matches!(status, 200 | 400 | 404) {
                const BACKOFF: [u64; 5] = [2, 5, 10, 30, 60];
                saves.retry_at = Some(Instant::now() + Duration::from_secs(BACKOFF[saves.attempt]));
                saves.attempt = (saves.attempt + 1).min(BACKOFF.len() - 1);
                return;
            }
            saves.attempt = 0;
            let item = saves.pending.pop_front().unwrap();
            saves.persist();
            if status == 200
                && let Ok(saved) = serde_json::from_slice::<Progress>(&bytes)
            {
                let completed = saved.completed && saves.prompted.as_ref() != Some(&saved.rel);
                if completed {
                    saves.prompted = Some(saved.rel.clone());
                }
                if !saved.completed && saves.prompted.as_ref() == Some(&saved.rel) {
                    saves.prompted = None;
                }
                apply(s, saved);
                if completed && !item.title.is_empty() {
                    crate::anilist::completed(s, &item.body, item.title);
                }
            }
            flush(s);
        },
    );
}
