use super::*;
use nako_rune_ui::{Modal, TextInput, dropdown, is_phone, slide_to_confirm};
use rune_kit::{Checkbox, ComboboxOption, ComboboxState};
use serde_json::{Value, json};
use std::collections::BTreeSet;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Snapshot {
    pub items: Vec<Item>,
    pub torrent_ownership: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Item {
    pub id: String,
    pub name: String,
    pub path: String,
    pub kind: String,
    pub size: Option<u64>,
    pub media: Option<String>,
    pub modified_at: i64,
    pub lock: Option<Lock>,
}
#[derive(Deserialize)]
pub(super) struct Lock {
    pub source: String,
    pub reason: String,
}

impl Item {
    pub(super) fn reference(&self) -> Value {
        json!({"id": self.id, "path": self.path})
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Action {
    Create,
    Rename,
    Move,
    Trash,
}

#[derive(Default)]
pub(super) struct Editor {
    pub selected: BTreeSet<String>,
    pub status: String,
    pub undo: Option<String>,
    pub busy: bool,
    pub error: String,
    dialog: Option<Action>,
    paths: Vec<String>,
    name: rune::TextEdit,
    picker: ComboboxState,
    target: Option<String>,
}

fn open(s: &mut AppState, path: &str, tx: &mut rune::Tx) {
    let a = &mut s.management;
    a.folder = path.into();
    a.query.clear();
    a.editor.selected.clear();
    a.page = 0;
    tx.scroll_to_instant("admin-page", 0., 0.);
}

pub(super) fn up(a: &mut Admin) -> bool {
    if !a.query.text.is_empty() {
        a.query.clear();
    } else if !a.folder.is_empty() {
        a.folder = parent(&a.folder).into();
    } else {
        return false;
    }
    a.editor.selected.clear();
    a.page = 0;
    true
}

pub(super) fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(dir, _)| dir)
}

pub(super) fn name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or_default()
}

pub(super) fn search(a: &Admin, k: &Kit, placeholder: &str) -> El {
    TextInput::new("a-query", &a.query)
        .width(None)
        .leading_icon(&icons::SEARCH)
        .placeholder(placeholder)
        .label(placeholder)
        .on_edit(|s: &mut AppState| &mut s.management.query)
        .on_change(|s: &mut AppState, tx| {
            tx.request_poll();
            s.management.page = 0;
            s.management.editor.selected.clear();
        })
        .build(k)
}

pub(super) fn failure(status: u16, bytes: &[u8]) -> String {
    let message = serde_json::from_slice::<Value>(bytes).ok();
    let reason = message
        .as_ref()
        .and_then(|v| v["message"].as_str())
        .or_else(|| {
            std::str::from_utf8(bytes)
                .ok()
                .filter(|t| !t.starts_with(['<', '{']))
        });
    match status {
        0 => "Connection lost. Reload to check what changed.".into(),
        401 => "Session expired. Sign in again.".into(),
        403 => "Admin access required.".into(),
        _ => reason
            .filter(|t| !t.trim().is_empty())
            .map(|t| t.chars().take(450).collect())
            .unwrap_or_else(|| format!("Request failed ({status}). Reload and try again.")),
    }
}

pub(super) fn allowed(s: &AppState) -> bool {
    !s.demo && s.user.as_ref().is_some_and(|u| u.is_admin)
}

pub(super) fn refresh(s: &mut AppState) {
    let a = &mut s.management;
    a.editor.selected.clear();
    videos::reset(a);
    if s.admin {
        a.files = Read::Loading;
        get(a.generation, "/api/library/files", |a| &mut a.files);
        if a.tab == Tab::Videos {
            videos::load(a);
        }
    }
    // File operations start a background reindex. Wait for it before reloading cached paths.
    request("POST", "/api/library/refresh", None, |s, _, _| {
        if allowed(s) {
            crate::library::load(s);
        }
    });
}

fn mutate(s: &mut AppState, action: &str, body: Option<Value>) {
    if !allowed(s) || s.management.editor.busy {
        return;
    }
    let a = &mut s.management;
    let generation = a.generation;
    a.editor.busy = true;
    a.editor.error.clear();
    request(
        "POST",
        &format!("/api/library/files/{action}"),
        body,
        move |s, status, bytes| {
            if !allowed(s) || s.management.generation != generation {
                return;
            }
            let e = &mut s.management.editor;
            e.busy = false;
            let result = serde_json::from_slice::<Value>(&bytes).unwrap_or_default();
            if status != 200 || !result["operationId"].is_string() {
                e.error = failure(status, &bytes);
                return;
            }
            e.dialog = None;
            e.status = match result["kind"].as_str() {
                Some("trash") => "Moved to Nanime’s trash.",
                Some("rename") => "Renamed successfully.",
                Some("move") => "Moved successfully.",
                Some("create-folder") => "Folder created.",
                _ => "Change undone.",
            }
            .into();
            e.undo = if result["revertible"] == true {
                result["operationId"].as_str().map(str::to_owned)
            } else {
                None
            };
            refresh(s);
        },
    );
}

fn submit(s: &mut AppState) {
    let a = &s.management;
    let (Read::Ready(data), Some(kind)) = (&a.files, a.editor.dialog) else {
        return;
    };
    let e = &a.editor;
    let find = |path: &str| data.items.iter().find(|i| i.path == path);
    let folder = |path: &str| {
        if path.is_empty() {
            Some(Value::Null)
        } else {
            find(path)
                .filter(|i| i.kind == "folder")
                .map(Item::reference)
        }
    };
    let items: Vec<_> = e
        .paths
        .iter()
        .filter_map(|p| find(p))
        .filter(|i| i.lock.is_none() && data.torrent_ownership != "unavailable")
        .map(Item::reference)
        .collect();
    if items.len() != e.paths.len() {
        return;
    }
    let name = e.name.text.trim();
    let (action, body) = match kind {
        Action::Create => {
            let Some(parent) = folder(&a.folder) else {
                s.management.editor.error =
                    "Folder no longer available. Go back to the library root.".into();
                return;
            };
            ("folders", json!({"parent":parent,"name":name}))
        }
        Action::Rename => ("rename", json!({"item":items[0],"name":name})),
        Action::Move => {
            let Some(target) = e.target.as_deref().and_then(folder) else {
                return;
            };
            ("move", json!({"items":items,"target":target}))
        }
        Action::Trash => ("trash", json!({"items":items})),
    };
    mutate(s, action, Some(body));
}

fn start(a: &mut Admin, kind: Action, path: Option<&str>) {
    let e = &mut a.editor;
    e.dialog = Some(kind);
    e.paths = match path {
        Some(path) => vec![path.into()],
        None if kind == Action::Create => vec![],
        None => e.selected.iter().cloned().collect(),
    };
    e.name = rune::TextEdit::new(path.map(name).unwrap_or_default());
    e.target = None;
    e.picker = Default::default();
    e.error.clear();
}

pub(crate) fn dismiss(s: &mut AppState) -> bool {
    let a = &mut s.management;
    let e = &mut a.editor;
    if e.picker.is_open() {
        e.picker = Default::default();
        return true;
    }
    if e.dialog.is_none() && !videos::active(a) {
        return false;
    }
    if !a.editor.busy {
        a.editor.dialog = None;
        a.editor.error.clear();
        videos::close(a);
    }
    true
}

pub(super) fn confirm(
    cx: &Cx<AppState>,
    k: &Kit,
    e: &Editor,
    title: &str,
    destructive: bool,
    disabled: bool,
    apply: fn(&mut AppState),
) -> El {
    if destructive && is_phone(cx) && !disabled {
        return slide_to_confirm(
            "file-confirm",
            &format!("Slide to {}", title.to_lowercase()),
            e.busy,
            cx.window_size().0 - 40.,
            k,
            cx,
            apply,
        );
    }
    let mut buttons = row().center_y().gap(8.);
    if !is_phone(cx) {
        buttons = buttons.child(
            Button::new("Cancel")
                .variant(ButtonVariant::GhostMuted)
                .disabled(e.busy)
                .on_press(|s: &mut AppState| {
                    dismiss(s);
                })
                .build(k),
        );
    }
    buttons.child(
        Button::new(if e.busy { "Working…" } else { title })
            .control_size(ControlSize::ExtraLarge)
            .variant(if destructive {
                ButtonVariant::Danger
            } else {
                ButtonVariant::Submit
            })
            .disabled(e.busy || disabled)
            .on_press(apply)
            .build(k),
    )
}

pub(super) fn paths<'a>(items: impl IntoIterator<Item = &'a String>) -> El {
    col()
        .w_full()
        .gap(7.)
        .children(items.into_iter().map(|p| note(p).wrap_anywhere().w_full()))
}

fn destination(a: &Admin, k: &Kit, popup: &mut Vec<El>) -> El {
    let e = &a.editor;
    let option = |path: &str, title: &str| {
        ComboboxOption::new(path, title).disabled(e.paths.iter().any(|p| parent(p) == path))
    };
    let mut options = vec![option("", "Library root")];
    if let Read::Ready(data) = &a.files {
        for item in &data.items {
            if item.kind == "folder"
                && !e.paths.iter().any(|p| {
                    item.path == *p
                        || item
                            .path
                            .strip_prefix(p)
                            .is_some_and(|tail| tail.starts_with('/'))
                })
            {
                options.push(option(&item.path, &item.path));
            }
        }
    }
    dropdown(
        k,
        "move-folder",
        "Destination",
        e.target.as_deref(),
        &e.picker,
        &options,
        |s: &mut AppState| &mut s.management.editor.picker,
    )
    .configure(|c| c.on_choose(|s, id, _| s.management.editor.target = Some(id.to_owned())))
    .build(k, popup)
}

fn dialog(
    a: &Admin,
    kind: Action,
    cx: &Cx<AppState>,
    k: &Kit,
    popup: &mut Vec<El>,
) -> Modal<AppState> {
    let e = &a.editor;
    let mut body = col().gap(12.).w_full();
    let (title, apply, disabled) = match kind {
        Action::Create | Action::Rename => {
            let creating = kind == Action::Create;
            let location = if creating {
                if a.folder.is_empty() {
                    "Library root"
                } else {
                    &a.folder
                }
            } else {
                &e.paths[0]
            };
            body = body.child(note(location).wrap_anywhere()).child(
                TextInput::new("file-name", &e.name)
                    .width(None)
                    .label("Name")
                    .placeholder("Name")
                    .disabled(e.busy)
                    .on_edit(|s: &mut AppState| &mut s.management.editor.name)
                    .build(k),
            );
            let draft = e.name.text.trim();
            let invalid = draft.is_empty() || (!creating && draft == name(location));
            if creating {
                ("New folder", "Create folder", invalid)
            } else {
                ("Rename", "Rename", invalid)
            }
        }
        Action::Move => {
            body = body
                .child(label("Destination"))
                .child(destination(a, k, popup))
                .child(paths(&e.paths));
            ("Move items", "Move", e.target.is_none())
        }
        Action::Trash => {
            body = body
                .child(note("These items and their contents will move to Nanime’s trash.").wrap())
                .child(paths(&e.paths));
            ("Move to trash?", "Trash", false)
        }
    };
    Modal::new("file-action", title).child(body).footer(confirm(
        cx,
        k,
        e,
        apply,
        kind == Action::Trash,
        disabled,
        submit,
    ))
}

pub(super) fn editor_kit(k: &Kit) -> Kit {
    let mut kit = k.clone();
    kit.c.layer_01 = Color::BLACK;
    kit.c.bg_accent = pink();
    kit.metrics.checkbox = Some(rune_kit::CheckboxColors {
        fill: pink(),
        border: pink(),
        mark: WHITE,
        unchecked_border: Some(muted()),
        radius: 4.,
        ..rune_kit::CheckboxColors::kit(k)
    });
    kit
}

pub(crate) fn overlay(s: &AppState, cx: &Cx<AppState>, page: El) -> El {
    let a = &s.management;
    if !s.user.as_ref().is_some_and(|u| u.is_admin)
        || (a.editor.dialog.is_none() && !videos::active(a))
    {
        return page;
    }
    let mut layer = vec![];
    let mut popup = vec![];
    let kit = editor_kit(&cx.kit());
    let mut modal = if let Some(kind) = a.editor.dialog {
        dialog(a, kind, cx, &kit, &mut popup)
    } else {
        videos::dialog(a, cx, &kit)
    };
    if !a.editor.error.is_empty() {
        modal = modal.child(note(&a.editor.error).pt(10.).wrap_anywhere().color(amber()));
    }
    modal
        .close_button(!a.editor.busy)
        .on_close(|s| {
            dismiss(s);
        })
        .build(&kit, cx, &mut layer);
    el().w_full()
        .h_full()
        .child(page.inert())
        .children(layer)
        .children(popup)
}

pub(super) fn status(a: &Admin, k: &Kit) -> El {
    let e = &a.editor;
    let mut box_ = col().w_full().gap(6.);
    if !e.status.is_empty() {
        let mut line = row()
            .w_full()
            .center_y()
            .gap(8.)
            .child(icon(&icons::CHECK, 16.).color(pink()))
            .child(note(&e.status).color(WHITE).grow(1.).shrink().wrap());
        if let Some(id) = e.undo.clone() {
            line = line.child(
                Button::new("Undo")
                    .disabled(e.busy)
                    .on_press(move |s: &mut AppState| {
                        mutate(s, &format!("operations/{id}/revert"), None)
                    })
                    .build(k),
            );
        }
        box_ = box_.child(line);
    }
    if !e.error.is_empty() && e.dialog.is_none() && !videos::active(a) {
        box_ = box_.child(note(&e.error).color(amber()).wrap_anywhere());
    }
    box_
}

fn command(k: &Kit, kind: Action, item: Option<&Item>, disabled: bool, compact: bool) -> El {
    let (title, symbol) = match kind {
        Action::Create => ("New folder", &icons::PLUS),
        Action::Rename => ("Rename", &icons::PENCIL),
        Action::Move => ("Move", &icons::FOLDER_FRONT),
        Action::Trash => ("Trash", &icons::TRASH),
    };
    let path = item.map(|i| i.path.clone());
    let press = move |s: &mut AppState| start(&mut s.management, kind, path.as_deref());
    if compact {
        return button(
            el().size(36., 38.)
                .center()
                .child(icon(symbol, 16.).color(muted())),
            title,
        )
        .on_press(press);
    }
    action(title, symbol)
        .disabled(disabled)
        .on_press(press)
        .build(k)
}

fn file(a: &Admin, k: &Kit, item: &Item, full: bool, compact: bool, unavailable: bool) -> El {
    let folder = item.kind == "folder";
    let editable = !unavailable && item.lock.is_none() && !a.editor.busy;
    let mut lines = col()
        .grow(1.)
        .shrink()
        .gap(3.)
        .child(label(&item.name).wrap_anywhere());
    if full && !parent(&item.path).is_empty() {
        lines = lines.child(small(parent(&item.path)).wrap_anywhere());
    }
    if let Some(bytes) = item.size {
        lines =
            lines.child(small(format!("{} · {}", size(bytes), timestamp(item.modified_at))).wrap());
    }
    if let Some(lock) = &item.lock
        && !unavailable
    {
        let why = match lock.source.as_str() {
            "transcode" | "offline" => "File in use. Try again later.",
            _ => &lock.reason,
        };
        lines = lines.child(small(why).color(amber()).wrap_anywhere());
    }
    let icon_name = if folder {
        &icons::FOLDER
    } else if item.media.as_deref() == Some("video") {
        &icons::MONITOR
    } else {
        &icons::FILE_TEXT
    };
    let mut info = row().grow(1.).shrink().gap(9.).py(8.).center_y();
    if !compact || folder {
        info = info.child(icon(icon_name, 17.).color(muted()));
    }
    info = info.child(lines);
    if folder {
        let path = item.path.clone();
        info = button(
            info.child(icon(&icons::CHEVRON_RIGHT, 14.).color(muted())),
            &item.name,
        )
        .on_press(move |s: &mut AppState, tx: &mut rune::Tx| open(s, &path, tx));
    } else if !editable {
        info = reading_row(info);
    }
    let mut line = row().w_full().py(5.).center_y().gap(5.);
    if !editable {
        return line
            .child(
                el().w(30.)
                    .center()
                    .child(icon(&icons::LOCK, 15.).color(muted())),
            )
            .child(info);
    }
    let path = item.path.clone();
    let checked = a.editor.selected.contains(&path);
    let check = Checkbox::new(checked)
        .label(format!("Select {}", item.name))
        .hide_label()
        .on_toggle(move |s: &mut AppState| {
            let selected = &mut s.management.editor.selected;
            if !selected.remove(&path) {
                selected.insert(path.clone());
            }
        })
        .build(k)
        .padding(8.);
    line = line.child(check).child(info);
    let mut actions = row().center_y();
    for kind in [Action::Rename, Action::Move, Action::Trash] {
        actions = actions.child(command(k, kind, Some(item), false, compact));
    }
    line.child(actions)
}

fn toolbar(a: &Admin, k: &Kit, items: &[&Item], unavailable: bool) -> El {
    let e = &a.editor;
    let mut bar = col().w_full().gap(6.);
    if unavailable {
        let warning = "Can’t check torrent ownership. Until qBittorrent reconnects, you can browse and create folders but can’t rename, move or trash items.";
        bar = bar.child(note(warning).wrap().color(amber()));
    }
    let mut tools = row()
        .w_full()
        .center_y()
        .child(command(k, Action::Create, None, e.busy, false))
        .child(el().grow(1.));
    if !unavailable {
        let paths: Vec<_> = items
            .iter()
            .filter(|i| i.lock.is_none())
            .map(|i| i.path.clone())
            .collect();
        if e.selected.is_empty() {
            tools = tools.child(
                Button::new("Select all")
                    .variant(ButtonVariant::GhostMuted)
                    .disabled(paths.is_empty() || e.busy)
                    .on_press(move |s: &mut AppState| {
                        s.management.editor.selected.extend(paths.iter().cloned())
                    })
                    .build(k),
            );
        } else {
            tools = tools.child(
                Button::new("Clear selection")
                    .variant(ButtonVariant::GhostMuted)
                    .on_press(|s: &mut AppState| s.management.editor.selected.clear())
                    .build(k),
            );
        }
    }
    bar = bar.child(tools);
    if !e.selected.is_empty() && !unavailable {
        let count = e.selected.len();
        let disabled = e.busy || count > 500;
        bar = bar.child(
            row()
                .w_full()
                .center_y()
                .child(note(format!("{count} selected")).color(pink()))
                .child(el().grow(1.))
                .child(command(k, Action::Move, None, disabled, false))
                .child(command(k, Action::Trash, None, disabled, false)),
        );
        if count > 500 {
            bar = bar.child(note("Choose up to 500 items at once.").color(amber()));
        }
    }
    bar
}

pub(super) fn view(a: &Admin, k: &Kit, compact: bool) -> El {
    let k = &editor_kit(k);
    let mut body = col()
        .w_full()
        .gap(10.)
        .child(search(a, k, "Search all files"));
    let query = a.query.text.trim().to_lowercase();
    let full = !query.is_empty();
    if !full && !a.folder.is_empty() {
        let path = parent(&a.folder).to_owned();
        body = body.child(
            button(
                row()
                    .w_full()
                    .h(38.)
                    .center_y()
                    .gap(8.)
                    .child(icon(&icons::ARROW_UP, 16.).color(WHITE))
                    .child(note(&a.folder).truncate_head().shrink()),
                "Parent folder",
            )
            .on_press(move |s: &mut AppState, tx: &mut rune::Tx| open(s, &path, tx)),
        );
    }
    body.child(status(a, k)).child(a.files.show(|data| {
        let mut items: Vec<_> = data
            .items
            .iter()
            .filter(|i| {
                if full {
                    i.path.to_lowercase().contains(&query)
                } else {
                    parent(&i.path) == a.folder
                }
            })
            .collect();
        items.sort_by_key(|i| i.kind != "folder");
        let empty = if full {
            "No matches."
        } else {
            "This folder is empty."
        };
        let unavailable = data.torrent_ownership == "unavailable";
        col()
            .w_full()
            .child(toolbar(a, k, &items, unavailable))
            .child(rule())
            .child(list(a, k, &items, empty, |item| {
                file(a, k, item, full, compact, unavailable)
            }))
    }))
}
