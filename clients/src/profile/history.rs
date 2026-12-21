use super::*;
use crate::{Progress, library};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Event {
    id: u64,
    rel: String,
    action: String,
    next: Option<Progress>,
    created_at: i64,
}

#[derive(Default)]
pub(super) struct History {
    events: Vec<Event>,
    loading: bool,
    limit: usize,
    restoring: Option<u64>,
    error: Option<&'static str>,
    refresh_failed: bool,
}

pub(super) fn sample(s: &mut AppState) {
    let h = &mut s.account.history;
    if !h.events.is_empty() {
        return;
    }
    let now = chrono::Local::now().timestamp_millis();
    let mut progress: Vec<_> = s.progress.values().collect();
    progress.sort_unstable_by_key(|p| (std::cmp::Reverse(p.updated_at), &p.rel));
    for (i, p) in progress.into_iter().enumerate() {
        h.events.push(Event {
            id: i as u64 + 1,
            rel: p.rel.clone(),
            next: Some(p.clone()),
            action: if p.completed {
                "completed"
            } else {
                "playback-stopped"
            }
            .into(),
            created_at: now - i as i64 * 3_600_000,
        });
    }
}

pub(super) fn load(s: &mut AppState) {
    let h = &mut s.account.history;
    h.limit = 8;
    if s.demo || h.loading || h.restoring.is_some() {
        return;
    }
    if h.refresh_failed {
        return refresh_progress(s);
    }
    fetch(s);
}

fn fetch(s: &mut AppState) {
    s.account.history.loading = true;
    s.account.history.error = None;
    request(
        "GET",
        "/api/progress/history?limit=100",
        None,
        |s, status, bytes| {
            let h = &mut s.account.history;
            h.loading = false;
            if status == 200
                && let Ok(events) = serde_json::from_slice(&bytes)
            {
                h.events = events;
            } else {
                h.error = Some("Could not load history.");
            }
        },
    );
}

fn undo(s: &mut AppState, id: u64) {
    let h = &mut s.account.history;
    if h.restoring.is_some() || h.loading || h.refresh_failed || s.auth.pending {
        return;
    }
    if s.demo {
        if let Some(event) = h.events.iter().find(|e| e.id == id) {
            let rel = event.rel.clone();
            s.progress.remove(&rel);
            h.events.insert(
                0,
                Event {
                    id: h.events.len() as u64 + 1,
                    rel,
                    action: "restored".into(),
                    next: None,
                    created_at: chrono::Local::now().timestamp_millis(),
                },
            );
        }
        return;
    }
    h.restoring = Some(id);
    h.error = None;
    request(
        "POST",
        &format!("/api/progress/history/{id}/restore"),
        None,
        |s, status, bytes| {
            let h = &mut s.account.history;
            h.restoring = None;
            if status == 200
                && let Ok(restored) = serde_json::from_slice::<Option<Progress>>(&bytes)
            {
                // The event path is immutable. A move can change the progress key, and a
                // null restore supplies no key at all. Refetch instead of guessing it.
                if let Some(p) = restored {
                    s.progress.insert(p.rel.clone(), p);
                }
                refresh_progress(s);
            } else {
                h.error = Some(if status == 404 {
                    "This episode is no longer available."
                } else {
                    "Could not restore this change."
                });
            }
        },
    );
}

fn refresh_progress(s: &mut AppState) {
    s.account.history.loading = true;
    s.account.history.error = None;
    let before: std::collections::HashMap<_, _> = s
        .progress
        .iter()
        .map(|(rel, p)| (rel.clone(), p.updated_at))
        .collect();
    request("GET", "/api/progress", None, move |s, status, bytes| {
        if status == 200
            && let Ok(progress) = serde_json::from_slice::<Vec<Progress>>(&bytes)
        {
            // Keep any newer player saves that arrived during this read.
            s.progress
                .retain(|rel, p| before.get(rel) != Some(&p.updated_at));
            for p in progress {
                s.progress.entry(p.rel.clone()).or_insert(p);
            }
            s.account.history.refresh_failed = false;
            fetch(s);
        } else {
            let h = &mut s.account.history;
            h.loading = false;
            h.refresh_failed = true;
            h.error = Some("Restored, but could not refresh progress.");
        }
    });
}

fn action(event: &Event) -> String {
    match event.action.as_str() {
        "completed" => "Finished",
        "playback-started" => "Started",
        "playback-stopped" => {
            if let Some(p) = &event.next {
                return format!("Stopped at {}", media::duration(p.position));
            } else {
                "Stopped"
            }
        }
        "restored" => "Restored an earlier state",
        "watched" => "Marked watched",
        "unwatched" => "Marked unwatched",
        _ => "Recorded existing state",
    }
    .into()
}

fn event_row(s: &AppState, k: &Kit, event: &Event, time: &str, narrow: bool) -> El {
    let rel = &event.rel;
    let fallback = rel
        .split_once('/')
        .map(|(folder, _)| folder)
        .or_else(|| rel.rsplit_once('.').map(|(stem, _)| stem))
        .unwrap_or(rel);
    let (title, code, still, _) = library::episode(s, rel).unwrap_or((fallback, "", None, None));
    let width = if narrow { 68. } else { 96. };
    let image = library::picture(s, still, 320, rel)
        .key(format!("history-thumb:{}", event.id))
        .size(width, width * 9. / 16.)
        .radius(6.);
    let text = col()
        .min_w(0.)
        .grow(1.)
        .shrink()
        .gap(2.)
        .child(
            muted(&format!("{title} {}", media::episode_code(code)))
                .color(Color::WHITE)
                .w_full()
                .truncate(),
        )
        .child(
            muted(&format!("{} · {time}", action(event)))
                .font(TextStyle::new(13., 450.))
                .w_full()
                .max_lines(2),
        );
    let mut line = row()
        .w_full()
        .center_y()
        .gap(if narrow { 8. } else { 14. })
        .child(image)
        .child(text);
    if matches!(event.action.as_str(), "watched" | "unwatched" | "completed") {
        let id = event.id;
        let h = &s.account.history;
        line = line.child(
            Button::new(if h.restoring == Some(id) {
                "Undoing…"
            } else {
                "Undo"
            })
            .control_size(ControlSize::ExtraLarge)
            .variant(ButtonVariant::GhostMuted)
            .disabled(h.restoring.is_some() || h.loading || h.refresh_failed)
            .on_press(move |s: &mut AppState| undo(s, id))
            .build(k)
            .key(format!("undo:{id}")),
        );
    } else if s.television {
        line = line
            .key(format!("event:{}", event.id))
            .role("listitem")
            .focusable(true)
            .focus_fill(Color::WHITE.alpha(0.15));
    }
    line
}

pub(super) fn view(s: &AppState, k: &Kit, narrow: bool) -> El {
    let h = &s.account.history;
    let mut body = col().w_full().gap(14.);
    if let Some(message) = h.error {
        body = body
            .child(error(message).wrap())
            .child(Button::new("Refresh").on_press(load).build(k));
    } else if h.loading {
        body = body.child(muted("Loading…"));
    } else if h.events.is_empty() {
        body = body.child(muted("No playback changes yet."));
    }
    if s.account.open == Some(Section::History) {
        let mut previous = String::new();
        for event in h.events.iter().take(h.limit) {
            let (day, time) = date::parts(event.created_at);
            if previous != day {
                body = body.child(muted(&day).font(TextStyle::new(13., 600.)));
                previous = day;
            }
            body = body.child(event_row(s, k, event, &time, narrow));
        }
        if h.limit < h.events.len() {
            body = body.child(
                Button::new("Show older")
                    .variant(ButtonVariant::GhostMuted)
                    .control_size(ControlSize::ExtraLarge)
                    .on_press(|s: &mut AppState| s.account.history.limit += 8)
                    .build(k),
            );
        }
    }
    section(s, Section::History, "History", "", body)
}
