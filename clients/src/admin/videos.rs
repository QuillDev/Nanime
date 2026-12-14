use super::*;
use files::{Item, name, parent};
use nako_rune_ui::{Modal, TextInput};
use rune_kit::Checkbox;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};

const LIMIT: usize = 100;
const SCANS: &str = "/api/media/scans";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Scan {
    source_path: String,
    status: String,
    video_codec: Option<String>,
    height: Option<u32>,
    error: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Track {
    index: i32,
    label: String,
    size_bytes: Option<u64>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Kind {
    Audio,
    Subtitles,
}

#[derive(Default)]
pub(super) struct Videos {
    selected: BTreeSet<String>,
    scans: HashMap<String, Scan>,
    scan_error: String,
    revision: u32,
    fetching: bool,
    next_scan: f64,
    tracks: HashMap<(String, Kind), Read<Vec<Track>>>,
    dialog: Option<Dialog>,
    offset: rune::TextEdit,
    upload: String,
    removals: BTreeMap<String, BTreeSet<i32>>,
    title: rune::TextEdit,
}

enum Dialog {
    Delete,
    Upload,
    Prune(Kind),
    Rename(Plan),
}

pub(super) fn active(a: &Admin) -> bool {
    a.videos.dialog.is_some()
}
pub(super) fn close(a: &mut Admin) {
    a.videos.dialog = None;
    a.videos.removals.clear();
    a.videos.upload.clear();
}

pub(super) fn reset(a: &mut Admin) {
    a.videos = Videos {
        revision: a.videos.revision.wrapping_add(1),
        ..Default::default()
    };
}

// Discard reads from before a write, including a scan list already in flight.
fn invalidate(v: &mut Videos, paths: &BTreeSet<String>) {
    v.revision = v.revision.wrapping_add(1);
    v.fetching = false;
    v.tracks
        .retain(|(path, _), result| !paths.contains(path) && !matches!(result, Read::Loading));
}

pub(super) fn load(a: &mut Admin) {
    let generation = a.generation;
    let v = &mut a.videos;
    if v.fetching {
        return;
    }
    let revision = v.revision;
    v.fetching = true;
    request("GET", SCANS, None, move |s, status, bytes| {
        let a = &mut s.management;
        if !s.admin || a.generation != generation || a.videos.revision != revision {
            return;
        }
        let v = &mut a.videos;
        v.fetching = false;
        if status == 200
            && let Ok(rows) = serde_json::from_slice::<Vec<Scan>>(&bytes)
        {
            v.scans = rows
                .into_iter()
                .map(|scan| (scan.source_path.clone(), scan))
                .collect();
            v.scan_error.clear();
        } else {
            v.scan_error = "Could not load media scans.".into();
        }
    });
}

fn matching(a: &Admin) -> Vec<&Item> {
    let Read::Ready(data) = &a.files else {
        return vec![];
    };
    let query = a.query.text.trim().to_lowercase();
    let mut items: Vec<_> = data
        .items
        .iter()
        .filter(|item| {
            item.media.as_deref() == Some("video")
                && (query.is_empty() || item.path.to_lowercase().contains(&query))
        })
        .collect();
    items.sort_by_key(|i| parent(&i.path));
    items
}

// Scan summaries carry sizes, not counts. Probe only the current page and bound
// concurrent track reads, including when the dialog spans several pages.
pub(crate) fn poll(s: &mut AppState, now: f64, tx: &mut rune::Tx) {
    if !s.admin || !files::allowed(s) || s.management.tab != Tab::Videos {
        return;
    }
    let a = &mut s.management;
    let v = &a.videos;
    if v.scans
        .values()
        .any(|scan| matches!(scan.status.as_str(), "queued" | "scanning"))
        && !v.fetching
    {
        if now >= v.next_scan {
            a.videos.next_scan = now + 2.;
            load(a);
        } else {
            tx.wake_at(v.next_scan);
        }
    }
    let v = &a.videos;
    let free = 4usize.saturating_sub(
        v.tracks
            .values()
            .filter(|t| matches!(t, Read::Loading))
            .count(),
    );
    if free == 0 {
        return;
    }
    let mut queue = vec![];
    match v.dialog {
        Some(Dialog::Prune(kind)) => queue.extend(v.selected.iter().map(|p| (p.clone(), kind))),
        Some(Dialog::Upload) => {
            queue.extend(v.selected.iter().map(|p| (p.clone(), Kind::Subtitles)))
        }
        _ => {
            for item in matching(a)
                .iter()
                .skip(a.page * super::LIMIT)
                .take(super::LIMIT)
            {
                if v.scans
                    .get(&item.path)
                    .is_some_and(|scan| scan.status == "complete")
                {
                    queue.push((item.path.clone(), Kind::Audio));
                    queue.push((item.path.clone(), Kind::Subtitles));
                }
            }
        }
    }
    queue.retain(|key| !v.tracks.contains_key(key));
    for (path, kind) in queue.into_iter().take(free) {
        let endpoint = if kind == Kind::Audio {
            "audio-tracks"
        } else {
            "subtitles"
        };
        let query = url::form_urlencoded::Serializer::new(String::new())
            .append_pair("path", &path)
            .finish();
        let generation = a.generation;
        let revision = a.videos.revision;
        let key = (path, kind);
        a.videos.tracks.insert(key.clone(), Read::Loading);
        request(
            "GET",
            &format!("/api/{endpoint}?{query}"),
            None,
            move |s, status, bytes| {
                let a = &mut s.management;
                if a.generation != generation || !s.admin || a.videos.revision != revision {
                    return;
                }
                let result = if status == 200 {
                    serde_json::from_slice(&bytes)
                        .map(Read::Ready)
                        .unwrap_or(Read::Failed("Invalid tracks."))
                } else {
                    Read::Failed("Could not load tracks. Reload and try again.")
                };
                a.videos.tracks.insert(key, result);
            },
        );
    }
}

fn scan(s: &mut AppState) {
    if !files::allowed(s) || s.management.editor.busy {
        return;
    }
    let a = &mut s.management;
    let generation = a.generation;
    let paths = a.videos.selected.clone();
    a.editor.busy = true;
    a.editor.error.clear();
    request(
        "POST",
        SCANS,
        Some(json!({"paths":paths})),
        move |s, status, bytes| {
            let a = &mut s.management;
            if !s.admin || a.generation != generation {
                return;
            }
            a.editor.busy = false;
            if !(200..300).contains(&status) {
                a.editor.error = files::failure(status, &bytes);
                return;
            }
            invalidate(&mut a.videos, &paths);
            a.videos.scans.retain(|p, _| !paths.contains(p));
            load(a);
        },
    );
}

fn video_status(v: &Videos, item: &Item) -> El {
    let mut parts = vec![];
    let mut color = muted();
    if let Some(bytes) = item.size {
        parts.push(size(bytes));
    }
    if let Some(scan) = v.scans.get(&item.path) {
        match scan.status.as_str() {
            "complete" => {
                parts.push(
                    scan.video_codec
                        .as_ref()
                        .map_or_else(|| "Scanned".into(), |c| c.to_uppercase()),
                );
                if let Some(h) = scan.height {
                    parts.push(format!("{h}p"));
                }
                for (kind, label) in [(Kind::Audio, "audio"), (Kind::Subtitles, "subtitles")] {
                    match v.tracks.get(&(item.path.clone(), kind)) {
                        Some(Read::Ready(t)) => parts.push(format!("{} {label}", t.len())),
                        Some(Read::Failed(_)) => parts.push(format!("{label} unavailable")),
                        _ => {}
                    }
                }
            }
            "failed" => {
                color = amber();
                parts.push(scan.error.clone().unwrap_or_else(|| "Scan failed".into()));
            }
            "queued" => parts.push("Scan queued".into()),
            _ => parts.push("Scanning…".into()),
        }
    } else {
        parts.push("Not scanned".into());
    }
    small(parts.join(" · ")).color(color).wrap_anywhere()
}

fn toggle(v: &mut Videos, paths: &[String]) {
    let clear = paths.iter().all(|p| v.selected.contains(p));
    for p in paths {
        if clear {
            v.selected.remove(p);
        } else if v.selected.len() < LIMIT {
            v.selected.insert(p.clone());
        }
    }
}

fn check(k: &Kit, v: &Videos, title: &str, paths: Vec<String>) -> El {
    let n = paths.iter().filter(|p| v.selected.contains(*p)).count();
    Checkbox::new(n == paths.len())
        .indeterminate(n > 0 && n < paths.len())
        .label(format!("Select {title}"))
        .hide_label()
        .disabled(n == 0 && v.selected.len() == LIMIT)
        .on_toggle(move |s: &mut AppState| toggle(&mut s.management.videos, &paths))
        .build(k)
        .padding(9.)
}

fn row_for(v: &Videos, k: &Kit, item: &Item, folder: Option<Vec<String>>) -> El {
    let mut block = col().w_full();
    if let Some(paths) = folder {
        let dir = parent(&item.path);
        let title = if dir.is_empty() { "Library root" } else { dir };
        let count = paths.len();
        block = block
            .child(
                row()
                    .w_full()
                    .gap(7.)
                    .center_y()
                    .pt(10.)
                    .pb(6.)
                    .child(check(k, v, title, paths))
                    .child(icon(&icons::FOLDER, 16.).color(pink()))
                    .child(label(title).grow(1.).shrink().wrap_anywhere())
                    .child(small(count.to_string())),
            )
            .child(rule());
    }
    let path = item.path.clone();
    let details = col()
        .grow(1.)
        .shrink()
        .gap(4.)
        .py(11.)
        .child(note(&item.name).color(WHITE).wrap_anywhere())
        .child(video_status(v, item));
    block.child(
        row()
            .w_full()
            .pl(18.)
            .gap(6.)
            .center_y()
            .child(check(k, v, &path, vec![path.clone()]))
            .child(
                button(details, &item.name).on_press(move |s: &mut AppState| {
                    toggle(&mut s.management.videos, std::slice::from_ref(&path))
                }),
            ),
    )
}

fn open_tracks(s: &mut AppState, kind: Kind) {
    let a = &mut s.management;
    let v = &mut a.videos;
    v.dialog = Some(Dialog::Prune(kind));
    v.removals.clear();
    a.editor.error.clear();
    if s.demo {
        return;
    }
    v.tracks.retain(|(p, k), result| {
        *k != kind || !v.selected.contains(p) || matches!(result, Read::Loading)
    });
}

pub(super) fn bulk(a: &Admin, k: &Kit, compact: bool) -> Option<El> {
    let paths = &a.videos.selected;
    let count = paths.len();
    let busy = a.editor.busy;
    let first_path = paths.first()?;
    let one_folder = paths.iter().all(|p| parent(p) == parent(first_path));
    let btn = |title: &str| {
        Button::new(title)
            .variant(ButtonVariant::Ghost)
            .control_size(ControlSize::Large)
            .disabled(busy)
    };
    let mut first = row()
        .center_y()
        .gap(3.)
        .child(btn("Scan").on_press(scan).build(k))
        .child(
            btn("Remove tracks")
                .on_press(|s: &mut AppState, tx: &mut rune::Tx| {
                    open_tracks(s, Kind::Audio);
                    tx.request_poll();
                })
                .build(k),
        );
    if !cfg!(target_os = "android") {
        first = first.child(
            btn("Add subtitles")
                .disabled(count != 1 || busy)
                .on_press(|s: &mut AppState, tx: &mut rune::Tx| {
                    let a = &mut s.management;
                    a.editor.error.clear();
                    a.videos.offset = rune::TextEdit::new("0");
                    a.videos.dialog = Some(Dialog::Upload);
                    tx.request_poll();
                })
                .build(k),
        );
    }
    let last = row()
        .center_y()
        .gap(3.)
        .child(
            btn(if count == 1 {
                "Rename episode"
            } else {
                "Rename episodes"
            })
            .disabled(!one_folder || busy)
            .on_press(|s: &mut AppState| {
                let paths = s
                    .management
                    .videos
                    .selected
                    .iter()
                    .cloned()
                    .collect::<Vec<_>>();
                if paths.len() == 1 {
                    open_rename_episode(s, &paths[0]);
                } else {
                    open_rename_season(s, &paths);
                }
            })
            .build(k),
        )
        .child(
            btn("Delete")
                .skin_with(|skin| skin.ink(rgb(0xfb7185)))
                .on_press(|s: &mut AppState| {
                    s.management.editor.error.clear();
                    s.management.videos.dialog = Some(Dialog::Delete);
                })
                .build(k),
        );
    let label = if count == LIMIT {
        "100 selected (limit)".into()
    } else {
        format!("{count} selected")
    };
    let summary = row()
        .center_y()
        .gap(8.)
        .child(note(label).color(pink()))
        .child(
            btn("Clear")
                .variant(ButtonVariant::GhostMuted)
                .on_press(|s: &mut AppState| s.management.videos.selected.clear())
                .build(k),
        );
    let mut bar = if compact {
        col().w_full().child(summary).child(first).child(last)
    } else {
        row()
            .w_full()
            .center_y()
            .child(summary)
            .child(el().grow(1.))
            .child(first)
            .child(last)
    };
    if !one_folder {
        bar = col()
            .w_full()
            .child(bar)
            .child(small("Choose one folder to rename episodes."));
    }
    Some(bar)
}

pub(super) fn view(a: &Admin, k: &Kit) -> El {
    let k = &files::editor_kit(k);
    let v = &a.videos;
    let mut body = col()
        .w_full()
        .gap(6.)
        .child(files::search(a, k, "Search videos and folders"))
        .child(files::status(a, k));
    if !v.scan_error.is_empty() {
        body = body.child(note(&v.scan_error).color(amber()));
    }
    body.child(a.files.show(|_| {
        let items = matching(a);
        let start = a.page.min(items.len().saturating_sub(1) / super::LIMIT) * super::LIMIT;
        let rows: Vec<_> = items.iter().enumerate().collect();
        list(a, k, &rows, "No videos match.", |(i, item)| {
            let dir = parent(&item.path);
            let first = *i == start || *i == 0 || parent(&items[*i - 1].path) != dir;
            let paths = first.then(|| {
                items
                    .iter()
                    .filter(|x| parent(&x.path) == dir)
                    .map(|x| x.path.clone())
                    .collect()
            });
            row_for(v, k, item, paths)
        })
    }))
}

fn prune_options(a: &Admin, k: &Kit, kind: Kind) -> El {
    let v = &a.videos;
    let mut tabs = row().w_full().gap(16.);
    for (choice, title) in [(Kind::Audio, "Audio"), (Kind::Subtitles, "Subtitles")] {
        let selected = choice == kind;
        let tab = col()
            .gap(8.)
            .pt(8.)
            .child(label(title).color(if selected { WHITE } else { muted() }))
            .child(
                rule()
                    .h(2.)
                    .fill(if selected { pink() } else { Color::BLACK }),
            );
        tabs = tabs.child(button(tab, title).on_press(
            move |s: &mut AppState, tx: &mut rune::Tx| {
                if !selected && !s.management.editor.busy {
                    open_tracks(s, choice);
                    tx.request_poll();
                }
            },
        ));
    }
    let mut body = col().w_full().gap(8.).child(tabs);
    let mut groups = BTreeMap::<&str, Vec<(String, i32)>>::new();
    let mut individual = col().w_full().gap(6.);
    for path in &v.selected {
        let tracks = match v.tracks.get(&(path.clone(), kind)) {
            Some(Read::Ready(t)) => t,
            Some(Read::Failed(reason)) => return body.child(note(*reason).color(amber()).wrap()),
            _ => return body.child(note("Loading tracks…")),
        };
        individual = individual.child(rule()).child(note(path).wrap_anywhere());
        if tracks.is_empty() {
            individual = individual.child(small("No tracks found."));
        }
        for track in tracks {
            let target = (path.clone(), track.index);
            groups.entry(&track.label).or_default().push(target.clone());
            let bytes = track
                .size_bytes
                .map(|n| format!(" · {}", size(n)))
                .unwrap_or_default();
            individual = individual.child(track_choice(
                a,
                k,
                kind,
                &format!("{} · #{}{bytes}", track.label, track.index),
                vec![target],
            ));
        }
    }
    if kind == Kind::Audio {
        body = body.child(small("Keep at least one audio track per video.").wrap());
    }
    if v.selected.len() > 1 && !groups.is_empty() {
        body = body.child(label("Across selected videos").pt(6.));
        for (title, targets) in groups {
            body = body.child(track_choice(
                a,
                k,
                kind,
                &format!("{title} · {}", targets.len()),
                targets,
            ));
        }
    }
    body.child(individual)
}

fn track_choice(a: &Admin, k: &Kit, kind: Kind, title: &str, targets: Vec<(String, i32)>) -> El {
    let v = &a.videos;
    let checked = targets
        .iter()
        .filter(|(p, i)| v.removals.get(p).is_some_and(|set| set.contains(i)))
        .count();
    let can_add = |p: &String| {
        let count = v.removals.get(p).map_or(0, BTreeSet::len);
        count < 100
            && (kind == Kind::Subtitles
                || matches!(v.tracks.get(&(p.clone(),kind)),Some(Read::Ready(t)) if count+1<t.len()))
    };
    let clear = checked == targets.len()
        || !targets
            .iter()
            .any(|(p, i)| can_add(p) && !v.removals.get(p).is_some_and(|set| set.contains(i)));
    Checkbox::new(checked == targets.len())
        .indeterminate(checked > 0 && checked < targets.len())
        .label(title)
        .disabled(a.editor.busy || (clear && checked == 0))
        .on_toggle(move |s: &mut AppState| {
            let v = &mut s.management.videos;
            for (p, i) in &targets {
                let Some(Read::Ready(t)) = v.tracks.get(&(p.clone(), kind)) else {
                    continue;
                };
                let set = v.removals.entry(p.clone()).or_default();
                if clear {
                    set.remove(i);
                } else if set.len() < 100 && (kind == Kind::Subtitles || set.len() + 1 < t.len()) {
                    set.insert(*i);
                }
            }
        })
        .build(k)
        .py(6.)
        .w_full()
}

fn offset(v: &Videos) -> Option<f64> {
    v.offset
        .text
        .trim()
        .parse()
        .ok()
        .filter(|f| (-3600.0..=3600.0).contains(f))
}

fn pick(s: &mut AppState) {
    let v = &s.management.videos;
    if files::allowed(s)
        && !s.management.editor.busy
        && let Some(seconds) = offset(v)
        && let Some(path) = v.selected.first()
    {
        crate::platform::send(
            json!({"op":"pickUpload","kind":"subtitle","path":path,"offsetSeconds":seconds}),
        );
    }
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn handle_upload_event(s: &mut AppState, event: &Value) {
    if event["kind"] != "subtitle" || !files::allowed(s) {
        return;
    }
    let a = &mut s.management;
    if !matches!(a.videos.dialog, Some(Dialog::Upload)) {
        return;
    }
    let file = event["file"].as_str().unwrap_or("Subtitle");
    let message = event["message"].as_str().unwrap_or_default();
    a.editor.busy = event["state"] == "progress";
    a.editor.error.clear();
    a.videos.upload = match event["state"].as_str() {
        Some("progress") => format!(
            "{file} · {:.0}%",
            100. * event["fraction"].as_f64().unwrap_or_default().clamp(0., 1.)
        ),
        Some("done") => {
            let paths = a.videos.selected.clone();
            invalidate(&mut a.videos, &paths);
            get(a.generation, "/api/library/files", |a| &mut a.files);
            load(a);
            format!("Added {file}.")
        }
        _ => {
            a.editor.error = if message.is_empty() {
                "Upload failed.".into()
            } else {
                message.into()
            };
            String::new()
        }
    };
}

fn upload(a: &Admin, k: &Kit) -> El {
    let v = &a.videos;
    let mut body = col()
        .w_full()
        .gap(10.)
        .child(files::paths(&v.selected))
        .child(label("Offset in seconds"))
        .child(
            TextInput::new("subtitle-offset", &v.offset)
                .width(None)
                .label("Offset in seconds")
                .disabled(a.editor.busy)
                .on_edit(|s: &mut AppState| &mut s.management.videos.offset)
                .build(k),
        )
        .child(note("Positive values show subtitles later, negative values earlier.").wrap());
    if offset(v).is_none() {
        body = body.child(note("Enter a number from -3600 to 3600.").color(amber()));
    }
    if let Some(path) = v.selected.first()
        && let Some(Read::Ready(t)) = v.tracks.get(&(path.clone(), Kind::Subtitles))
        && !t.is_empty()
    {
        body = body.child(
            small(format!(
                "Existing tracks: {}",
                t.iter()
                    .map(|t| t.label.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ))
            .wrap_anywhere(),
        );
    }
    if !v.upload.is_empty() {
        body = body.child(note(&v.upload).color(WHITE).wrap_anywhere());
    }
    body
}

struct Plan {
    folder: String,
    show_folder: Option<String>,
    season_folder: Option<String>,
    episodes: Vec<Episode>,
    single: bool,
}
struct Episode {
    rel: String,
    number: usize,
    title: String,
}

fn numbered(n: usize, title: &str) -> String {
    let clean = title.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut result = String::new();
    let mut slash = false;
    for c in clean.trim_end_matches([' ', '.']).chars() {
        let replace = "/\\".contains(c);
        if !replace || !slash {
            result.push(if replace { '-' } else { c });
        }
        slash = replace;
    }
    if result.is_empty() {
        String::new()
    } else {
        format!("{n:03}. {result}")
    }
}

pub(crate) fn open_rename_episode(s: &mut AppState, path: &str) {
    plan(s, &[path.to_owned()], true);
}

pub(crate) fn open_rename_season(s: &mut AppState, paths: &[String]) {
    plan(s, paths, false);
}

fn plan(s: &mut AppState, paths: &[String], single: bool) {
    if !s.user.as_ref().is_some_and(|u| u.is_admin) || paths.is_empty() {
        return;
    }
    let folder = parent(&paths[0]);
    let (playlist, seasons) = crate::library::playlist(s, &paths[0]);
    let season = seasons.iter().enumerate().find(|(_, season)| {
        playlist[season.range.clone()]
            .iter()
            .any(|e| e.rel == paths[0])
    });
    let mut show_folder = None;
    let mut season_folder = None;
    let entire = !single
        && s.entries
            .iter()
            .filter(|e| e.folder == folder)
            .all(|e| paths.contains(&e.rel));
    if entire && let Some((i, season)) = season {
        let ep = &playlist[season.range.start];
        if !folder.contains('/') && ep.show != folder {
            show_folder = Some(ep.show.clone());
        }
        if folder.contains('/') || show_folder.is_some() {
            let n = season
                .title
                .strip_prefix("Season ")
                .and_then(|t| t.split_whitespace().next()?.parse().ok())
                .unwrap_or(i + 1);
            let target = numbered(n, &season.title);
            if !target.is_empty() && target != name(folder) {
                season_folder = Some(target);
            }
        }
    }
    let mut episodes = vec![];
    for (i, path) in paths.iter().enumerate() {
        let mut number = s
            .entries
            .iter()
            .filter(|e| e.folder == folder)
            .position(|e| e.rel == *path)
            .unwrap_or(i)
            + 1;
        let mut title = None;
        if let Some((index, episode)) = playlist.iter().enumerate().find(|(_, ep)| ep.rel == *path)
        {
            number = season.map_or(index + 1, |(_, group)| {
                index.saturating_sub(group.range.start) + 1
            });
            if let Some((code, text)) = episode.detail.split_once(" · ")
                && let Some((_, num)) = code.split_once('E')
                && let Ok(n) = num.parse()
            {
                number = n;
                title = Some(text.to_owned());
            } else if !episode.detail.is_empty() {
                title = Some(episode.detail.clone());
            }
        }
        episodes.push(Episode {
            rel: path.clone(),
            number,
            title: title.unwrap_or_else(|| format!("Episode {number}")),
        });
    }
    let a = &mut s.management;
    a.editor.error.clear();
    a.videos.title = rune::TextEdit::new(&episodes[0].title);
    a.videos.dialog = Some(Dialog::Rename(Plan {
        folder: folder.into(),
        show_folder,
        season_folder,
        episodes,
        single,
    }));
}

impl Plan {
    fn target(&self, ep: &Episode, draft: &str) -> String {
        let title = if self.single { draft } else { &ep.title };
        let mut target = numbered(ep.number, title);
        if !target.is_empty()
            && let Some((_, ext)) = name(&ep.rel).rsplit_once('.')
        {
            target.push('.');
            target.push_str(ext);
        }
        target
    }

    fn changes(&self, draft: &str) -> Result<Value, String> {
        let mut names = BTreeSet::new();
        let mut changes = vec![];
        for ep in &self.episodes {
            if parent(&ep.rel) != self.folder {
                return Err("Choose episodes in a single folder.".into());
            }
            let target = self.target(ep, draft);
            if target.is_empty() {
                return Err("Enter a title.".into());
            }
            if target.len() > 255 {
                return Err("Choose a shorter title.".into());
            }
            if !names.insert(target.to_lowercase()) {
                return Err(format!(
                    "Two episodes would share “{target}”. Rename one first."
                ));
            }
            if target != name(&ep.rel) {
                changes.push(json!({"rel":ep.rel,"name":target}));
            }
        }
        if changes.len() > 500 {
            return Err("Rename up to 500 episodes at once.".into());
        }
        if changes.is_empty() && self.season_folder.is_none() && self.show_folder.is_none() {
            return Err("No name changes.".into());
        }
        Ok(
            json!({"folder":self.folder,"showFolder":self.show_folder,"seasonFolder":self.season_folder,"episodes":changes}),
        )
    }

    fn preview(&self, a: &Admin, k: &Kit) -> El {
        let v = &a.videos;
        let mut body = col().w_full().gap(9.);
        if self.single {
            body = body.child(label("Title")).child(
                TextInput::new("episode-title", &v.title)
                    .label("Title")
                    .width(None)
                    .disabled(a.editor.busy)
                    .on_edit(|s: &mut AppState| &mut s.management.videos.title)
                    .build(k),
            );
        }
        let change = |from: &str, to: &str| {
            col()
                .w_full()
                .gap(3.)
                .child(label(to).wrap_anywhere())
                .child(small(from).wrap_anywhere())
        };
        if self.season_folder.is_some() || self.show_folder.is_some() {
            let dir = self.show_folder.as_deref().unwrap_or(parent(&self.folder));
            let folder = self.season_folder.as_deref().unwrap_or(name(&self.folder));
            body = body.child(change(&self.folder, &format!("{dir}/{folder}")));
        }
        for ep in &self.episodes {
            let target = self.target(ep, &v.title.text);
            if name(&ep.rel) != target {
                body = body.child(rule()).child(change(name(&ep.rel), &target));
            }
        }
        if let Err(reason) = self.changes(&v.title.text) {
            body = body.child(note(reason).wrap_anywhere().color(amber()));
        }
        body
    }
}

fn submit(s: &mut AppState) {
    if !files::allowed(s) || s.management.editor.busy {
        return;
    }
    let a = &mut s.management;
    let v = &a.videos;
    let (url, body, success) = match &v.dialog {
        Some(Dialog::Delete) => (
            "/api/media/delete",
            json!({"paths":v.selected}),
            "Deleted selected videos.",
        ),
        Some(Dialog::Prune(kind)) => {
            let mut ops = vec![];
            for (path, indices) in &v.removals {
                if !indices.is_empty() {
                    let mut op = json!({"path":path,"audioIndices":[],"subtitleIndices":[]});
                    op[if *kind == Kind::Audio {
                        "audioIndices"
                    } else {
                        "subtitleIndices"
                    }] = json!(indices);
                    ops.push(op);
                }
            }
            if ops.is_empty() {
                return;
            }
            (
                "/api/media/prune-tracks",
                json!({"operations":ops}),
                "Removed selected tracks.",
            )
        }
        Some(Dialog::Rename(plan)) => {
            let Ok(body) = plan.changes(&v.title.text) else {
                return;
            };
            // episode-names is the write, not a dry run. Only root files need a direct rename.
            if plan.folder.is_empty() {
                let Read::Ready(data) = &a.files else { return };
                let Some(item) = data.items.iter().find(|i| i.path == plan.episodes[0].rel) else {
                    return;
                };
                (
                    "/api/library/files/rename",
                    json!({"item":item.reference(),"name":body["episodes"][0]["name"]}),
                    "Renamed episode.",
                )
            } else {
                (
                    "/api/library/files/episode-names",
                    body,
                    "Renamed episodes.",
                )
            }
        }
        _ => return,
    };
    a.editor.busy = true;
    a.editor.error.clear();
    let generation = a.generation;
    request("POST", url, Some(body), move |s, status, bytes| {
        if !files::allowed(s) || s.management.generation != generation {
            return;
        }
        let a = &mut s.management;
        a.editor.busy = false;
        if status != 200 {
            a.editor.error = files::failure(status, &bytes);
            if s.admin {
                files::refresh(s);
            }
            return;
        }
        let result = serde_json::from_slice::<Value>(&bytes).unwrap_or_default();
        a.editor.status = success.into();
        a.editor.undo = if result["revertible"] == true {
            result["operationId"].as_str().map(str::to_owned)
        } else {
            None
        };
        files::refresh(s);
    });
}

pub(super) fn dialog(a: &Admin, cx: &Cx<AppState>, k: &Kit) -> Modal<AppState> {
    let v = &a.videos;
    let count = v.selected.len();
    let confirm = |title: &str, destructive: bool, disabled: bool| {
        files::confirm(cx, k, &a.editor, title, destructive, disabled, submit)
    };
    match v.dialog.as_ref().unwrap() {
        Dialog::Delete => {
            let unit = if count == 1 { "video" } else { "videos" };
            Modal::new("video-delete", format!("Delete {count} {unit}?"))
                .width(540.)
                .description("This permanently deletes the selected files and removes any qBittorrent tasks containing them. Unselected episodes stay on disk.")
                .child(files::paths(&v.selected))
                .footer(confirm("Delete permanently", true, false))
        }
        Dialog::Upload => Modal::new("video-upload", "Add subtitles")
            .description("Attach an SRT or ASS file to this video.")
            .child(upload(a, k))
            .footer(files::confirm(
                cx,
                k,
                &a.editor,
                "Choose subtitle file",
                false,
                offset(v).is_none(),
                pick,
            )),
        Dialog::Prune(kind) => {
            let n: usize = v.removals.values().map(BTreeSet::len).sum();
            let label = format!("Remove {n} {}", if n == 1 { "track" } else { "tracks" });
            Modal::new("video-prune", "Remove tracks")
                .width(580.)
                .description("Removal is permanent. Video quality stays the same. Associated qBittorrent tasks will be detached.")
                .child(prune_options(a, k, *kind))
                .footer(confirm(&label, true, n == 0))
        }
        Dialog::Rename(plan) => {
            let title = if plan.single {
                "Rename episode"
            } else {
                "Rename episodes"
            };
            let mut invalid = plan.changes(&v.title.text).is_err();
            let mut modal = Modal::new("episode-names", title)
                .width(560.)
                .description("Renames files on disk. If the season is seeding, its torrent is removed from qBittorrent and the files stay.")
                .child(plan.preview(a, k));
            if plan.folder.is_empty() {
                let unlocked = matches!(&a.files, Read::Ready(data) if data.torrent_ownership != "unavailable"
                    && data.items.iter().any(|i| i.path == plan.episodes[0].rel && i.lock.is_none()));
                if !plan.single || !unlocked {
                    invalid = true;
                    modal = modal.child(
                        note("Rename one unlocked root file at a time in Files.")
                            .wrap()
                            .color(amber()),
                    );
                }
            }
            modal.footer(confirm("Rename", false, invalid))
        }
    }
}

pub(super) fn preview(s: &mut AppState, scene: &str) {
    let a = &mut s.management;
    a.tab = Tab::Videos;
    let v = &mut a.videos;
    for (i, entry) in s
        .entries
        .iter()
        .filter(|e| e.folder == "Fernhollow Delivery Co.")
        .take(6)
        .enumerate()
    {
        let path = &entry.rel;
        if i < 2 {
            v.selected.insert(path.clone());
        }
        v.scans.insert(
            path.clone(),
            Scan {
                source_path: path.clone(),
                status: if i == 4 { "scanning" } else { "complete" }.into(),
                video_codec: Some("h264".into()),
                height: Some(1080),
                error: None,
            },
        );
        for (kind, labels) in [
            (Kind::Audio, vec!["Japanese · Stereo", "English · Stereo"]),
            (Kind::Subtitles, vec!["English", "Spanish", "French"]),
        ] {
            let tracks = labels
                .into_iter()
                .enumerate()
                .map(|(j, title)| Track {
                    index: j as i32 + 1,
                    label: title.into(),
                    size_bytes: Some(31000000),
                })
                .collect();
            v.tracks.insert((path.clone(), kind), Read::Ready(tracks));
        }
    }
    match scene {
        "admin-delete-video" => v.dialog = Some(Dialog::Delete),
        "admin-prune" => {
            v.dialog = Some(Dialog::Prune(Kind::Audio));
            for p in &v.selected {
                v.removals.insert(p.clone(), BTreeSet::from([2]));
            }
        }
        _ => {}
    }
}
