use super::*;
use nako_rune_ui::{Modal, TextInput, dropdown, is_phone, slide_to_confirm};
use rune_kit::{Checkbox, ComboboxOption, ComboboxState};
use serde_json::{Value, json};
use std::collections::BTreeSet;

#[derive(Default)]
pub(super) struct Media {
    magnet: rune::TextEdit,
    destination: Destination,
    removal: Option<Removal>,
    pending: bool,
    feedback: Option<Result<String, String>>,
    upload: Option<Result<String, String>>,
    fraction: Option<f32>,
    next: Option<f64>,
    reading: bool,
    refresh_again: bool,
}

#[derive(Default)]
pub(super) struct Destination {
    pub folder: String,
    pub picker: ComboboxState,
}

impl Destination {
    pub fn view(
        &self,
        s: &AppState,
        k: &Kit,
        layer: &mut Vec<El>,
        access: fn(&mut AppState) -> &mut Destination,
    ) -> El {
        let mut options = vec![ComboboxOption::new("", "New show")];
        let folders = s
            .entries
            .iter()
            .filter_map(|e| e.folder.split('/').next())
            .filter(|f| !f.is_empty())
            .collect::<BTreeSet<_>>();
        options.extend(folders.into_iter().map(|f| ComboboxOption::new(f, f)));
        dropdown(
            k,
            "media-folder",
            "Destination",
            Some(&self.folder),
            &self.picker,
            &options,
            move |s| &mut access(s).picker,
        )
        .configure(|c| {
            c.search_placeholder("Search library folders")
                .on_choose(move |s, id, _| access(s).folder = id.into())
        })
        .build(k, layer)
    }
}

pub(super) fn feedback(value: &Result<String, String>) -> El {
    match value {
        Ok(msg) => note(msg),
        Err(msg) => note(msg).color(amber()),
    }
    .wrap_anywhere()
}

pub(super) fn enabled(s: &AppState) -> bool {
    s.admin && !s.demo && s.user.as_ref().is_some_and(|u| u.is_admin)
}

// A tab change replaces Admin. Never deliver a late result to the new visit.
pub(super) fn api<T: DeserializeOwned>(
    s: &AppState,
    path: &str,
    body: Option<Value>,
    done: impl FnOnce(&mut AppState, Result<T, String>) + Send + 'static,
) {
    if !enabled(s) {
        return;
    }
    let generation = s.management.generation;
    request(
        if body.is_some() { "POST" } else { "GET" },
        path,
        body,
        move |s, status, bytes| {
            if !enabled(s) || s.management.generation != generation {
                return;
            }
            let result = match status {
                200..=299 => {
                    serde_json::from_slice(&bytes).map_err(|_| "Unexpected server response.".into())
                }
                0 => Err("Could not reach the server.".into()),
                401 => Err("Session expired. Sign in again.".into()),
                403 => Err("Admin access required.".into()),
                _ => {
                    let message = String::from_utf8_lossy(&bytes);
                    Err(if message.is_empty() || message.starts_with(['{', '<']) {
                        format!("Request failed ({status}).")
                    } else {
                        message.chars().take(300).collect()
                    })
                }
            };
            done(s, result);
        },
    );
}

pub(super) fn refresh(s: &mut AppState) {
    let m = &mut s.management.media;
    if m.reading {
        m.refresh_again = true;
        return;
    }
    m.reading = true;
    m.next = None;
    api(s, "/api/downloads", None, |s, result| {
        let m = &mut s.management.media;
        m.reading = false;
        if std::mem::take(&mut m.refresh_again) {
            refresh(s);
            return;
        }
        s.management.downloads = match result {
            Ok(data) => Read::Ready(data),
            Err(_) => Read::Failed("Could not load downloads. Retrying…"),
        };
    });
}

pub(crate) fn poll(s: &mut AppState, now: f64, tx: &mut rune::Tx) {
    if !enabled(s) {
        return;
    }
    let a = &mut s.management;
    if a.media.reading
        || (a.tab != Tab::Downloads
            && !matches!(&a.downloads, Read::Ready(data) if data.downloads.iter().any(|job| !job.stopped())))
    {
        return;
    }
    let next = *a.media.next.get_or_insert(now + 3.);
    if now >= next {
        refresh(s);
    } else {
        tx.wake_at(next);
    }
}

#[cfg(target_arch = "wasm32")]
#[derive(Deserialize)]
pub(crate) struct UploadEvent {
    #[serde(rename = "uploadEvent")]
    event: MediaEvent,
}

#[cfg(target_arch = "wasm32")]
#[derive(Deserialize)]
#[serde(tag = "kind")]
enum MediaEvent {
    #[serde(rename = "media")]
    Media {
        state: String,
        file: Option<String>,
        fraction: Option<f32>,
        message: Option<String>,
    },
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn handle_upload_event(s: &mut AppState, UploadEvent { event }: UploadEvent) {
    if !enabled(s) {
        return;
    }
    let MediaEvent::Media {
        state,
        file,
        fraction,
        message,
    } = event;
    let media = &mut s.management.media;
    let message = message.as_deref().filter(|m| !m.is_empty());
    media.fraction = None;
    match state.as_str() {
        "progress" => {
            let file = file.unwrap_or_default();
            let fraction = fraction.unwrap_or_default().clamp(0., 1.);
            media.fraction = Some(fraction);
            media.upload = Some(Ok(format!("Uploading {file} · {:.0}%", fraction * 100.)));
        }
        "error" => media.upload = Some(Err(message.unwrap_or("Upload failed.").into())),
        "done" => {
            media.upload = Some(Ok(message.unwrap_or("Upload complete.").into()));
            refresh(s);
        }
        _ => {}
    }
}

fn post(s: &mut AppState, path: &str, body: Value, magnet: Option<String>) {
    if !enabled(s) || s.management.media.pending {
        return;
    }
    let media = &mut s.management.media;
    media.pending = true;
    media.feedback = None;
    api::<Value>(s, path, Some(body), move |s, result| {
        let media = &mut s.management.media;
        media.pending = false;
        match result {
            Err(error) => media.feedback = Some(Err(error)),
            Ok(_) => {
                media.removal = None;
                if let Some(sent) = magnet {
                    if media.magnet.text.trim() == sent {
                        media.magnet.clear();
                    }
                    media.feedback = Some(Ok("Sent to qBittorrent.".into()));
                }
                refresh(s);
            }
        }
    });
}

fn add(s: &mut AppState) {
    let media = &mut s.management.media;
    let magnet = media.magnet.text.trim().to_owned();
    if !magnet.to_ascii_lowercase().starts_with("magnet:?") {
        media.feedback = Some(Err("Paste a magnet link starting with “magnet:?”".into()));
        return;
    }
    let body =
        json!({"showFolder":media.destination.folder,"items":[{"kind":"torrent","magnet":magnet}]});
    post(s, "/api/downloads", body, Some(magnet));
}

#[cfg(not(target_os = "android"))]
fn upload(s: &mut AppState) {
    if !enabled(s) {
        return;
    }
    let media = &mut s.management.media;
    media.upload = None;
    crate::send(json!({"op":"pickUpload","kind":"media","folder":media.destination.folder}));
}

fn add_bar(s: &AppState, k: &Kit, width: f32, layer: &mut Vec<El>) -> El {
    let m = &s.management.media;
    let input = TextInput::new("add-magnet", &m.magnet)
        .label("Magnet link")
        .placeholder("Paste a magnet link")
        .width(None)
        .on_edit(|s: &mut AppState| &mut s.management.media.magnet)
        .on_submit(|s, _| add(s))
        .build(k);
    let add_button = Button::new("Add")
        .icon(&icons::PLUS)
        .variant(ButtonVariant::Contrast)
        .press_on_return(true)
        .control_size(ControlSize::Large)
        .disabled(m.pending || m.magnet.text.trim().is_empty())
        .on_press(add)
        .build(k);
    let destination = m
        .destination
        .view(s, k, layer, |s| &mut s.management.media.destination);
    #[cfg(not(target_os = "android"))]
    let files = Some(
        Button::new("Upload files")
            .icon(&icons::PAPERCLIP)
            .variant(ButtonVariant::Outline)
            .press_on_return(true)
            .control_size(ControlSize::Large)
            .disabled(m.fraction.is_some())
            .on_press(upload)
            .build(k),
    );
    #[cfg(target_os = "android")]
    let files: Option<El> = None;
    let mut bar = col().w_full().gap(10.);
    let entry = row()
        .w_full()
        .center_y()
        .gap(8.)
        .child(el().grow(1.).shrink().min_w(0.).child(input))
        .child(add_button);
    if width < 440. && !m.destination.folder.is_empty() {
        bar = bar.child(entry).child(destination.self_start());
        if let Some(files) = files {
            bar = bar.child(files.self_start());
        }
    } else if width < 680. {
        let mut actions = row().w_full().center_y().gap(10.).child(destination);
        if let Some(files) = files {
            actions = actions.child(files);
        }
        bar = bar.child(entry).child(actions);
    } else {
        let mut line = entry.child(destination);
        if let Some(files) = files {
            line = line.child(files);
        }
        bar = bar.child(line);
    }
    if let Some(status) = &m.upload {
        bar = bar.child(feedback(status));
    }
    if let Some(fraction) = m.fraction {
        bar = bar.child(meter(fraction, pink(), 3.));
    }
    if let Some(status) = &m.feedback
        && m.removal.is_none()
    {
        bar = bar.child(feedback(status));
    }
    bar
}

struct Removal {
    id: String,
    name: String,
    torrent: bool,
    delete_files: bool,
}

pub(super) fn open_remove(s: &mut AppState, id: &str) {
    if let Read::Ready(data) = &s.management.downloads
        && let Some(job) = data.downloads.iter().find(|job| job.id == id)
    {
        s.management.media.feedback = None;
        s.management.media.removal = Some(Removal {
            id: id.into(),
            name: job.name.clone(),
            torrent: job.kind == "torrent",
            delete_files: false,
        });
    }
}

pub(super) fn dismiss(s: &mut AppState) -> bool {
    let m = &mut s.management.media;
    if m.destination.picker.is_open() {
        m.destination.picker.close();
        return true;
    }
    if m.removal.is_none() {
        return false;
    }
    if !m.pending {
        m.removal = None;
        m.feedback = None;
    }
    true
}

fn control(s: &mut AppState, id: &str, action: &str, delete_files: bool) {
    let encoded = url::form_urlencoded::byte_serialize(id.as_bytes())
        .collect::<String>()
        .replace('+', "%20");
    let path = format!("/api/downloads/{encoded}/{action}");
    let body = if action == "cancel" {
        json!({"deleteFiles":delete_files})
    } else {
        json!({})
    };
    post(s, &path, body, None);
}

fn confirm(s: &mut AppState) {
    if let Some(r) = &s.management.media.removal {
        control(s, &r.id.clone(), "cancel", r.torrent && r.delete_files);
    }
}

pub(super) fn media_kit(k: &Kit) -> Kit {
    let mut kit = k.clone();
    kit.metrics.checkbox = Some(rune_kit::CheckboxColors {
        fill: pink(),
        border: pink(),
        mark: Color::BLACK,
        unchecked_border: Some(rgb(0x71717a)),
        ..rune_kit::CheckboxColors::kit(k)
    });
    kit
}

fn remove_modal(m: &Media, r: &Removal, cx: &Cx<AppState>, k: &Kit, layer: &mut Vec<El>) {
    let mut body = col()
        .w_full()
        .gap(10.)
        .child(label(&r.name).wrap_anywhere());
    if r.torrent {
        body = body
            .child(note("This stops the download and removes it from qBittorrent.").wrap())
            .child(
                Checkbox::new(r.delete_files)
                    .label("Also delete downloaded files")
                    .disabled(m.pending)
                    .on_toggle(|s: &mut AppState| {
                        if let Some(r) = &mut s.management.media.removal {
                            r.delete_files = !r.delete_files;
                        }
                    })
                    .build(k)
                    .py(6.),
            );
    } else {
        body = body.child(note("This stops the download and deletes the unfinished file.").wrap());
    }
    if let Some(status) = &m.feedback {
        body = body.child(feedback(status));
    }
    let footer = if is_phone(cx) {
        slide_to_confirm(
            "slide-remove",
            "Slide to remove",
            m.pending,
            cx.window_size().0 - 2. * nako_rune_ui::modal::MODAL_PADDING,
            k,
            cx,
            confirm,
        )
    } else {
        row()
            .w_full()
            .gap(8.)
            .child(el().grow(1.))
            .child(
                Button::new("Cancel")
                    .variant(ButtonVariant::GhostMuted)
                    .press_on_return(true)
                    .control_size(ControlSize::Large)
                    .disabled(m.pending)
                    .on_press(|s: &mut AppState| {
                        dismiss(s);
                    })
                    .build(k),
            )
            .child(
                Button::new(if m.pending {
                    "Removing…"
                } else {
                    "Remove download"
                })
                .press_on_return(true)
                .control_size(ControlSize::Large)
                .variant(ButtonVariant::Danger)
                .disabled(m.pending)
                .on_press(confirm)
                .build(k),
            )
    };
    Modal::new("remove-download", "Remove download?")
        .width(460.)
        .child(body)
        .footer(footer)
        .on_close(|s| {
            dismiss(s);
        })
        .build(k, cx, layer);
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Downloads {
    pub downloads: Vec<Download>,
    pub torrent_error: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Download {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub show_folder: Option<String>,
    pub state: String,
    pub progress: f32,
    pub size: u64,
    pub completed: u64,
    pub download_speed: f64,
    pub eta: u64,
    pub error: Option<String>,
}

impl Downloads {
    pub fn progress(&self) -> Option<f32> {
        let total = self.downloads.iter().map(|d| d.size as f64).sum::<f64>();
        let done = self
            .downloads
            .iter()
            .map(|d| d.completed as f64)
            .sum::<f64>();
        (total > 0.).then(|| (done / total) as f32)
    }
}

impl Download {
    fn stopped(&self) -> bool {
        matches!(self.state.as_str(), "paused" | "failed")
    }
}

fn download_row(job: &Download, k: &Kit, compact: bool, busy: bool) -> El {
    let (state, tone) = match job.state.as_str() {
        "downloading" => ("Downloading", pink()),
        "stalled" => ("Stalled", amber()),
        "failed" => ("Failed", amber()),
        "paused" => ("Paused", muted()),
        _ => ("Queued", muted()),
    };
    let mut detail = size(job.completed);
    if job.size > 0 {
        detail.push_str(&format!(" of {}", size(job.size)));
    }
    if job.download_speed > 0. {
        detail.push_str(&format!(" · {}/s", size(job.download_speed as u64)));
    }
    if job.eta > 0 {
        detail.push_str(&format!(" · {}:{:02} left", job.eta / 60, job.eta % 60));
    }
    let title = job
        .show_folder
        .as_ref()
        .filter(|f| !f.is_empty())
        .unwrap_or(&job.name);
    let (action, title_action) = if job.stopped() {
        ("resume", "Resume")
    } else {
        ("pause", "Pause")
    };
    let id = job.id.clone();
    let remove = id.clone();
    let actions = row()
        .gap(4.)
        .child(
            Button::new(title_action)
                .variant(ButtonVariant::Outline)
                .press_on_return(true)
                .control_size(ControlSize::Large)
                .disabled(busy)
                .on_press(move |s: &mut AppState| control(s, &id, action, false))
                .build(k),
        )
        .child(
            Button::new("Remove")
                .variant(ButtonVariant::GhostMuted)
                .press_on_return(true)
                .control_size(ControlSize::Large)
                .disabled(busy)
                .on_press(move |s: &mut AppState| open_remove(s, &remove))
                .build(k),
        );
    let mut item = col()
        .grow(1.)
        .shrink()
        .min_w(0.)
        .gap(6.)
        .child(label(title).wrap_anywhere());
    if title != &job.name {
        item = item.child(small(&job.name).wrap_anywhere());
    }
    let status = || note(state).color(tone);
    if !compact {
        item = item.child(
            row()
                .gap(12.)
                .child(status())
                .child(note(&detail).shrink().wrap()),
        );
    } else {
        item = item.child(small(&detail).wrap());
    }
    if job.size > 0 || job.progress > 0. {
        item = item.child(meter(job.progress, tone, 3.));
    }
    if let Some(error) = &job.error {
        item = item.child(note(error).wrap_anywhere().color(amber()));
    }
    if compact {
        item.w_full().py(14.).child(
            row()
                .w_full()
                .center_y()
                .pt(4.)
                .child(status())
                .child(el().grow(1.))
                .child(actions),
        )
    } else {
        row()
            .w_full()
            .center_y()
            .py(18.)
            .gap(24.)
            .child(item)
            .child(actions)
    }
}

pub(super) fn downloads(s: &AppState, cx: &Cx<AppState>, k: &Kit, layer: &mut Vec<El>) -> El {
    let a = &s.management;
    let (w, _) = cx.window_size();
    let width = w - if w >= 900. {
        317.
    } else if w >= 640. {
        64.
    } else {
        36.
    };
    let compact = width < 600.;
    if let Some(r) = &a.media.removal {
        remove_modal(&a.media, r, cx, &media_kit(k), layer);
    }
    let bar = add_bar(s, k, width, layer);
    let rows = a.downloads.show(|data| {
        let mut body = col().w_full().gap(10.);
        if let Some(error) = &data.torrent_error {
            body = body.child(note(format!("{error}. Torrents aren’t shown.")).color(amber()));
            if data.downloads.is_empty() {
                return body;
            }
        }
        body.child(list(a, k, &data.downloads, "Nothing downloading.", |job| {
            download_row(job, k, compact, a.media.pending)
        }))
    });
    col().w_full().gap(18.).child(bar).child(rows)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Event {
    pub actor_username: String,
    pub action: String,
    pub subject: String,
    pub next: Change,
    pub created_at: i64,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub(super) enum Change {
    Upload { size: u64 },
    Mapping { title: String },
    Files { entries: Vec<Movement> },
}
#[derive(Deserialize)]
pub(super) struct Movement {
    pub to: String,
}

fn event_row(event: &Event) -> El {
    let action = match event.action.as_str() {
        "mapping-updated" => "Updated metadata match",
        "media-uploaded" => "Uploaded media",
        "folder-created" => "Created folder",
        "files-trashed" => "Moved to trash",
        "files-reverted" => "Reverted change",
        "files-renamed" => "Renamed",
        "files-moved" => "Moved",
        _ => "Changed library",
    };
    let mut subject = event.subject.clone();
    match &event.next {
        Change::Mapping { title } => subject = format!("{title} · {subject}"),
        Change::Upload { size: bytes } => subject.push_str(&format!(" · {}", size(*bytes))),
        Change::Files { entries } => {
            if let [target] = entries.as_slice()
                && matches!(event.action.as_str(), "files-moved" | "files-renamed")
            {
                subject.push_str(&format!(" → {}", target.to));
            }
        }
    }
    col()
        .w_full()
        .py(13.)
        .gap(4.)
        .child(label(action))
        .child(note(subject).wrap_anywhere())
        .child(small(format!(
            "{} · {}",
            event.actor_username,
            timestamp(event.created_at)
        )))
}

pub(super) fn history(a: &Admin, k: &Kit) -> El {
    a.history.show(|events| {
        list(a, k, events, "No library activity yet.", |event| {
            reading_row(event_row(event))
        })
    })
}
