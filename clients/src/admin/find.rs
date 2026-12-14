use super::*;
use activity::{Destination, api, enabled, feedback};
use nako_rune_ui::{Modal, TextInput, dropdown};
use rune::TextEdit;
use rune_kit::{Checkbox, ComboboxOption, ComboboxState};
use serde_json::{Value, json};
use url::form_urlencoded::Serializer;

#[derive(Default)]
pub(super) struct Find {
    overview: Overview,
    managing: bool,
    manager_error: Option<String>,
    repo: TextEdit,
    source: String,
    picker: ComboboxState,
    query: TextEdit,
    search: Search,
    settings: Settings,
}

#[derive(Deserialize, Default)]
struct Overview {
    sources: Vec<Source>,
    repos: Vec<Repo>,
}
#[derive(Deserialize)]
struct Repo {
    url: String,
    sources: Vec<Source>,
    error: Option<String>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Source {
    id: String,
    name: String,
    lang: String,
    version: String,
    installed_version: Option<String>,
    nsfw: bool,
}

#[derive(Default)]
struct Search {
    query: String,
    page: usize,
    results: Vec<Hit>,
    has_next_page: bool,
    busy: bool,
    error: Option<String>,
    show: Option<Show>,
    destination: Destination,
    queued: Option<Result<String, String>>,
}
#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct Page {
    results: Vec<Hit>,
    has_next_page: bool,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Hit {
    name: String,
    link: String,
    description: Option<String>,
    image_url: Option<String>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Show {
    name: String,
    description: Option<String>,
    image_url: Option<String>,
    genres: Vec<String>,
    episodes: Vec<Episode>,
}
#[derive(Deserialize)]
struct Episode {
    name: String,
    number: f64,
    url: String,
    #[serde(skip)]
    skipped: bool,
}

pub(super) fn load(s: &mut AppState, refresh: bool) {
    let f = &mut s.management.find;
    f.managing = true;
    f.manager_error = None;
    let path = if refresh {
        "/api/sources?refresh=1"
    } else {
        "/api/sources"
    };
    api::<Overview>(s, path, None, |s, result| {
        let f = &mut s.management.find;
        f.managing = false;
        match result {
            Ok(data) => {
                if !data.sources.iter().any(|v| v.id == f.source) {
                    f.source = data
                        .sources
                        .first()
                        .map(|v| v.id.clone())
                        .unwrap_or_default();
                    f.search = Search::default();
                }
                f.overview = data;
            }
            Err(error) => f.manager_error = Some(error),
        }
    });
}

fn change(s: &mut AppState, route: &str, body: Value) {
    if !enabled(s) {
        return;
    }
    let f = &mut s.management.find;
    if f.managing || f.search.busy {
        return;
    }
    f.managing = true;
    f.manager_error = None;
    let adding = route == "repos";
    api::<Value>(
        s,
        &format!("/api/sources/{route}"),
        Some(body.clone()),
        move |s, result| {
            let f = &mut s.management.find;
            f.managing = false;
            if let Err(error) = result {
                f.manager_error = Some(error);
                return;
            }
            if adding && body["url"] == f.repo.text.trim() {
                f.repo.clear();
            }
            load(s, false);
        },
    );
}

fn add_repo(s: &mut AppState) {
    let url = s.management.find.repo.text.trim();
    if enabled(s) && !url.is_empty() {
        change(s, "repos", json!({"url":url}));
    }
}

fn search(s: &mut AppState, page: usize) {
    let f = &mut s.management.find;
    if f.search.busy || f.managing || f.source.is_empty() {
        return;
    }
    if page == 1 {
        let q = f.query.text.trim();
        if q.is_empty() {
            return;
        }
        f.search = Search {
            query: q.into(),
            ..Default::default()
        };
    }
    f.search.busy = true;
    f.search.error = None;
    let query = Serializer::new(String::new())
        .append_pair("id", &f.source)
        .append_pair("q", &f.search.query)
        .append_pair("page", &page.to_string())
        .finish();
    let path = format!("/api/sources/search?{query}");
    api::<Page>(s, &path, None, move |s, result| {
        let search = &mut s.management.find.search;
        search.busy = false;
        match result {
            Ok(data) => {
                search.page = page;
                search.results.extend(data.results);
                search.has_next_page = data.has_next_page && page < 1000;
            }
            Err(error) => search.error = Some(error),
        }
    });
}

fn detail(s: &mut AppState, index: usize) {
    let f = &mut s.management.find;
    if f.search.busy || f.managing {
        return;
    }
    let Some(hit) = f.search.results.get(index) else {
        return;
    };
    f.search.busy = true;
    f.search.error = None;
    let query = Serializer::new(String::new())
        .append_pair("id", &f.source)
        .append_pair("url", &hit.link)
        .finish();
    let path = format!("/api/sources/detail?{query}");
    api::<Show>(s, &path, None, move |s, result| {
        let search = &mut s.management.find.search;
        search.busy = false;
        match result {
            Ok(mut show) => {
                let Some(hit) = search.results.get(index) else {
                    return;
                };
                if show.name.trim().is_empty() {
                    show.name = hit.name.clone();
                }
                if show.image_url.is_none() {
                    show.image_url = hit.image_url.clone();
                }
                let title = show.name.trim().to_lowercase();
                let folder = s
                    .entries
                    .iter()
                    .filter_map(|e| e.folder.split('/').next())
                    .find(|name| name.to_lowercase() == title)
                    .unwrap_or_default();
                search.destination = Destination {
                    folder: folder.into(),
                    ..Default::default()
                };
                search.queued = None;
                search.show = Some(show);
            }
            Err(error) => search.error = Some(error),
        }
    });
}

#[derive(Deserialize)]
struct Queued {
    added: usize,
}
fn queue(s: &mut AppState) {
    let f = &mut s.management.find;
    let search = &mut f.search;
    let Some(show) = &search.show else {
        return;
    };
    if search.busy || f.managing {
        return;
    }
    let episodes: Vec<_> = show
        .episodes
        .iter()
        .filter(|e| !e.skipped)
        .map(|e| json!({"url":e.url,"number":e.number}))
        .collect();
    if !(1..=500).contains(&episodes.len()) {
        return;
    }
    // Source episodes need a concrete folder even when the picker is set to New show.
    let folder = if search.destination.folder.is_empty() {
        show.name.trim()
    } else {
        &search.destination.folder
    };
    let body = json!({"id":f.source,"showFolder":folder,"episodes":episodes});
    search.busy = true;
    search.queued = None;
    api::<Queued>(s, "/api/sources/download", Some(body), |s, result| {
        let search = &mut s.management.find.search;
        search.busy = false;
        if result.is_ok()
            && let Some(show) = &mut search.show
        {
            for ep in &mut show.episodes {
                ep.skipped = true;
            }
        }
        search.queued = Some(result.map(|q| {
            format!(
                "Queued {} episode{}.",
                q.added,
                if q.added == 1 { "" } else { "s" }
            )
        }));
        activity::refresh(s);
    });
}

fn primary(title: impl Into<String>) -> Button {
    Button::new(title)
        .control_size(ControlSize::Large)
        .variant(ButtonVariant::Contrast)
        .press_on_return(true)
}
fn quiet(title: &str) -> Button {
    Button::new(title)
        .control_size(ControlSize::Large)
        .variant(ButtonVariant::GhostMuted)
        .press_on_return(true)
}
fn fields(compact: bool) -> El {
    (if compact { col() } else { row().center_y() })
        .w_full()
        .gap(10.)
}
fn input_line(input: El, submit: El) -> El {
    row()
        .grow(1.)
        .min_w(0.)
        .shrink()
        .center_y()
        .gap(8.)
        .child(el().grow(1.).min_w(0.).shrink().child(input))
        .child(submit)
}
fn search_bar(f: &Find, compact: bool, k: &Kit, layer: &mut Vec<El>) -> El {
    let options: Vec<_> = f
        .overview
        .sources
        .iter()
        .map(|v| ComboboxOption::new(&v.id, &v.name).detail(&v.lang))
        .collect();
    let busy = f.search.busy || f.managing;
    let picker = dropdown(
        k,
        "find-source",
        "Source",
        Some(&f.source),
        &f.picker,
        &options,
        |s: &mut AppState| &mut s.management.find.picker,
    )
    .configure(|c| {
        c.disabled(busy).on_choose(|s, id, _| {
            let f = &mut s.management.find;
            if f.source != id {
                f.source = id.into();
                f.search = Search::default();
            }
        })
    })
    .build(k, layer);
    let start = |s: &mut AppState| {
        if enabled(s) {
            search(s, 1)
        }
    };
    let input = TextInput::new("find-title", &f.query)
        .label("Show title")
        .placeholder("Search for a show")
        .leading_icon(&icons::SEARCH)
        .width(None)
        .on_edit(|s: &mut AppState| &mut s.management.find.query)
        .on_submit(move |s, _| start(s))
        .build(k);
    let submit = primary("Search")
        .disabled(busy || f.query.text.trim().is_empty())
        .on_press(start)
        .build(k);
    fields(compact)
        .child(picker)
        .child(input_line(input, submit))
}

fn results(s: &AppState, k: &Kit) -> El {
    let search = &s.management.find.search;
    let mut body = col().w_full();
    if search.busy {
        body = body.child(note("Loading…"));
    }
    if let Some(error) = &search.error {
        body = body.child(note(error).color(amber()).wrap_anywhere());
    } else if search.page > 0 && search.results.is_empty() {
        body = body.child(note("No matches."));
    }
    for (i, hit) in search.results.iter().enumerate() {
        let mut info = col()
            .grow(1.)
            .min_w(0.)
            .shrink()
            .gap(4.)
            .child(label(&hit.name).wrap_anywhere());
        if let Some(description) = &hit.description {
            info = info.child(note(description).wrap_anywhere());
        }
        let mut line = row().w_full().center_y().gap(14.).py(12.).pr(6.);
        if let Some(image) = &hit.image_url {
            line = line.child(
                crate::library::picture(s, Some(image), 160, &hit.link)
                    .size(44., 66.)
                    .radius(6.),
            );
        }
        let line = line
            .child(info)
            .child(icon(&icons::CHEVRON_RIGHT, 16.).color(muted()));
        body = body
            .child(button(line, &hit.name).key(format!("result-{i}")).on_press(
                move |s: &mut AppState, tx: &mut rune::Tx| {
                    if enabled(s) {
                        detail(s, i);
                        tx.scroll_to_instant("admin-page", 0., 0.);
                    }
                },
            ))
            .child(rule());
    }
    if search.has_next_page {
        body = body.child(
            quiet("Load more")
                .disabled(search.busy)
                .on_press(|s: &mut AppState| {
                    if enabled(s) {
                        self::search(s, s.management.find.search.page + 1)
                    }
                })
                .build(k)
                .mt(10.),
        );
    }
    body
}

pub(super) fn back(s: &mut AppState) -> bool {
    let search = &mut s.management.find.search;
    if search.show.is_none() {
        return false;
    }
    if !search.busy {
        search.show = None;
    }
    true
}

fn show_panel(s: &AppState, show: &Show, compact: bool, k: &Kit, layer: &mut Vec<El>) -> El {
    let f = &s.management.find;
    let search = &f.search;
    let mut body = col().w_full().gap(14.).child(
        quiet("Back to results")
            .icon(&icons::ARROW_LEFT)
            .disabled(search.busy)
            .on_press(|s: &mut AppState| {
                back(s);
            })
            .build(k)
            .self_start(),
    );
    let mut header = row().w_full().gap(16.).center_y();
    if let Some(image) = &show.image_url {
        header = header.child(
            crate::library::picture(s, Some(image), 160, &show.name)
                .size(76., 114.)
                .radius(6.),
        );
    }
    let mut info = col()
        .shrink()
        .min_w(0.)
        .grow(1.)
        .gap(6.)
        .child(heading(&show.name, 24.).wrap_anywhere());
    if !show.genres.is_empty() {
        info = info.child(note(show.genres.join(" · ")).wrap_anywhere());
    }
    if let Some(desc) = &show.description {
        info = info.child(note(desc).wrap_anywhere());
    }
    body = body.child(header.child(info));
    if show.episodes.is_empty() {
        return body.child(note("This source lists no episodes for the show.").wrap());
    }
    let count = show.episodes.iter().filter(|e| !e.skipped).count();
    let all = count == show.episodes.len();
    let destination = search
        .destination
        .view(s, k, layer, |s| &mut s.management.find.search.destination);
    let submit = primary(if search.busy {
        "Queueing…".into()
    } else {
        format!("Queue selected ({count})")
    })
    .skin_with(|skin| {
        skin.fill(pink())
            .ink(Color::BLACK)
            .icon(Color::BLACK)
            .sheen(None)
    })
    .icon(&icons::ARROW_DOWN_TO_LINE)
    .disabled(search.busy || f.managing || !(1..=500).contains(&count))
    .on_press(|s: &mut AppState| {
        if enabled(s) {
            queue(s)
        }
    })
    .build(k);
    body = body.child(fields(compact).child(destination).child(submit));
    if count > 500 {
        body = body.child(note("Choose up to 500 episodes at a time.").color(amber()));
    }
    if let Some(status) = &search.queued {
        body = body.child(feedback(status));
    }
    let toggle = quiet(if all { "Unselect all" } else { "Select all" })
        .disabled(search.busy)
        .on_press(move |s: &mut AppState| {
            if let Some(show) = &mut s.management.find.search.show {
                for e in &mut show.episodes {
                    e.skipped = all;
                }
            }
        })
        .build(k);
    let mut list = col()
        .w_full()
        .child(
            row()
                .w_full()
                .center_y()
                .child(heading("Episodes", 20.))
                .child(el().grow(1.))
                .child(toggle),
        )
        .child(rule());
    for (i, e) in show.episodes.iter().enumerate() {
        let title = format!("E{}   {}", e.number, e.name);
        let check = Checkbox::new(!e.skipped)
            .label(&title)
            .hide_label()
            .build(k)
            .inert();
        let line = row()
            .w_full()
            .center_y()
            .gap(12.)
            .py(12.)
            .child(check)
            .child(note(format!("E{}", e.number)).w(45.))
            .child(label(&e.name).shrink().wrap_anywhere());
        let line = rune_kit::headless::Checkbox::new(!e.skipped, line)
            .label(title)
            .disabled(search.busy)
            .on_toggle(move |s: &mut AppState| {
                if let Some(e) = s
                    .management
                    .find
                    .search
                    .show
                    .as_mut()
                    .and_then(|show| show.episodes.get_mut(i))
                {
                    e.skipped = !e.skipped;
                }
            })
            .build()
            .key(format!("episode-{i}"))
            .focus_ring(2., 2., pink())
            .cursor(Cursor::Pointer)
            .hover_fill(rgb(0x202024));
        list = list.child(line).child(rule());
    }
    body.child(list)
}

fn manager(s: &AppState, compact: bool, k: &Kit) -> El {
    let f = &s.management.find;
    let busy = f.managing || f.search.busy;
    let refresh = quiet(if f.managing { "Loading…" } else { "Refresh" })
        .icon(&icons::REFRESH)
        .disabled(busy)
        .on_press(|s: &mut AppState| {
            if enabled(s) {
                load(s, true)
            }
        })
        .build(k);
    let input = TextInput::new("source-url", &f.repo)
        .width(None)
        .label("Repository URL")
        .placeholder("Repository index URL")
        .on_edit(|s: &mut AppState| &mut s.management.find.repo)
        .on_submit(|s, _| add_repo(s))
        .build(k);
    let submit = primary("Add")
        .disabled(busy || f.repo.text.trim().is_empty())
        .on_press(add_repo)
        .build(k);
    let mut body = col()
        .w_full()
        .gap(12.)
        .child(
            row()
                .w_full()
                .center_y()
                .child(heading("Sources", 24.))
                .child(el().grow(1.))
                .child(refresh),
        )
        .child(input_line(input, submit).w_full());
    if let Some(error) = &f.manager_error {
        body = body.child(note(error).color(amber()).wrap_anywhere());
    }
    let mut available = std::collections::HashSet::new();
    for repo in &f.overview.repos {
        let url = repo.url.clone();
        let remove = quiet("Remove repo")
            .disabled(busy)
            .on_press(move |s: &mut AppState| change(s, "repos/remove", json!({"url":url})))
            .build(k);
        let mut section = col()
            .w_full()
            .child(
                row()
                    .w_full()
                    .center_y()
                    .gap(8.)
                    .child(small(&repo.url).grow(1.).shrink().wrap_anywhere())
                    .child(remove),
            )
            .child(rule());
        if let Some(error) = &repo.error {
            section = section.child(note(error).py(10.).color(amber()).wrap_anywhere());
        } else if repo.sources.is_empty() {
            section = section.child(note("No supported sources.").py(10.));
        }
        for source in &repo.sources {
            available.insert(&source.id);
            section = section
                .child(source_row(
                    source,
                    source.installed_version.as_deref(),
                    compact,
                    busy,
                    k,
                ))
                .child(rule());
        }
        body = body.child(section);
    }
    // Keep installed sources manageable even if their repo is offline or removed.
    for source in &f.overview.sources {
        if !available.contains(&source.id) {
            body = body
                .child(source_row(source, Some(&source.version), compact, busy, k))
                .child(rule());
        }
    }
    body
}

fn source_row(source: &Source, installed: Option<&str>, compact: bool, busy: bool, k: &Kit) -> El {
    let version = installed.unwrap_or(&source.version);
    let mut meta = format!("{} · {version}", source.lang);
    if version != source.version {
        meta.push_str(&format!(" → {}", source.version));
    }
    if source.nsfw {
        meta.push_str(" · 18+");
    }
    let info = col()
        .grow(1.)
        .shrink()
        .min_w(0.)
        .gap(3.)
        .child(label(&source.name).wrap_anywhere())
        .child(small(meta).wrap_anywhere());
    let mut actions = row().center_y().gap(2.);
    if installed != Some(&source.version) {
        let id = source.id.clone();
        actions = actions.child(
            primary(if installed.is_some() {
                "Update"
            } else {
                "Install"
            })
            .disabled(busy)
            .on_press(move |s: &mut AppState| change(s, "install", json!({"id":id})))
            .build(k),
        );
    }
    if installed.is_some() {
        let id = source.id.clone();
        let remove = id.clone();
        let name = source.name.clone();
        actions = actions
            .child(
                quiet("Settings")
                    .disabled(busy)
                    .on_press(move |s: &mut AppState| open_settings(s, &id, &name))
                    .build(k),
            )
            .child(
                quiet("Uninstall")
                    .disabled(busy)
                    .on_press(move |s: &mut AppState| change(s, "uninstall", json!({"id":remove})))
                    .build(k),
            );
    }
    fields(compact && installed.is_some())
        .py(12.)
        .child(info)
        .child(actions)
}

#[derive(Default)]
struct Settings {
    id: String,
    name: String,
    busy: bool,
    fields: Vec<Setting>,
    status: Option<Result<String, String>>,
}
#[derive(Deserialize)]
struct Setting {
    key: String,
    title: String,
    summary: String,
    kind: String,
    value: Value,
    options: Vec<Choice>,
    #[serde(skip)]
    edit: TextEdit,
    #[serde(skip)]
    picker: ComboboxState,
}
#[derive(Deserialize)]
struct Choice {
    label: String,
    value: String,
}

impl Settings {
    fn populate(&mut self, mut fields: Vec<Setting>) {
        for field in &mut fields {
            if field.kind == "text" {
                field.edit.insert(field.value.as_str().unwrap_or_default());
            }
        }
        self.fields = fields;
    }
}

fn open_settings(s: &mut AppState, id: &str, name: &str) {
    if !enabled(s) {
        return;
    }
    s.management.find.settings = Settings {
        id: id.into(),
        name: name.into(),
        busy: true,
        ..Default::default()
    };
    let query = Serializer::new(String::new())
        .append_pair("id", id)
        .finish();
    let path = format!("/api/sources/settings?{query}");
    api(s, &path, None, |s, result| {
        let settings = &mut s.management.find.settings;
        settings.busy = false;
        match result {
            Ok(fields) => settings.populate(fields),
            Err(e) => settings.status = Some(Err(e)),
        }
    });
}

pub(super) fn dismiss(s: &mut AppState) -> bool {
    let f = &mut s.management.find;
    for picker in [&mut f.picker, &mut f.search.destination.picker] {
        if picker.is_open() {
            picker.close();
            return true;
        }
    }
    if f.settings.id.is_empty() {
        return false;
    }
    for field in &mut f.settings.fields {
        if field.picker.is_open() {
            field.picker.close();
            return true;
        }
    }
    if !f.settings.busy {
        f.settings = Settings::default();
    }
    true
}

fn save(s: &mut AppState, index: usize, value: Value) {
    if !enabled(s) {
        return;
    }
    let settings = &mut s.management.find.settings;
    let Some(field) = settings.fields.get(index) else {
        return;
    };
    if settings.busy || field.value == value {
        return;
    }
    settings.busy = true;
    settings.status = None;
    let body = json!({"id":settings.id,"key":field.key,"value":value});
    api::<Value>(s, "/api/sources/settings", Some(body), move |s, result| {
        let settings = &mut s.management.find.settings;
        settings.busy = false;
        settings.status = Some(result.map(|_| {
            settings.fields[index].value = value;
            "Saved.".into()
        }));
    });
}

fn setting(field: &Setting, i: usize, busy: bool, k: &Kit, popups: &mut Vec<El>) -> El {
    let mut body = col().w_full().gap(6.).py(10.);
    if field.kind != "toggle" {
        body = body.child(label(&field.title).wrap_anywhere());
    }
    let key = format!("setting-{i}");
    match field.kind.as_str() {
        "toggle" => {
            let on = field.value == true;
            body = body.child(
                Checkbox::new(on)
                    .label(&field.title)
                    .disabled(busy)
                    .on_toggle(move |s: &mut AppState| save(s, i, json!(!on)))
                    .build(k),
            );
        }
        "multi" => {
            let selected = field
                .value
                .as_array()
                .map(Vec::as_slice)
                .unwrap_or_default();
            for option in &field.options {
                let value = json!(option.value);
                let on = selected.contains(&value);
                body = body.child(
                    Checkbox::new(on)
                        .label(&option.label)
                        .disabled(busy)
                        .on_toggle(move |s: &mut AppState| {
                            let mut next = s.management.find.settings.fields[i]
                                .value
                                .as_array()
                                .cloned()
                                .unwrap_or_default();
                            if on {
                                next.retain(|v| v != &value);
                            } else {
                                next.push(value.clone());
                            }
                            save(s, i, Value::Array(next));
                        })
                        .build(k)
                        .py(3.),
                );
            }
        }
        "list" => {
            let options: Vec<_> = field
                .options
                .iter()
                .map(|v| ComboboxOption::new(&v.value, &v.label))
                .collect();
            let menu = dropdown(
                k,
                &key,
                &field.title,
                field.value.as_str(),
                &field.picker,
                &options,
                move |s: &mut AppState| &mut s.management.find.settings.fields[i].picker,
            )
            .configure(|c| {
                c.disabled(busy)
                    .on_choose(move |s, id, _| save(s, i, json!(id)))
            })
            .build(k, popups);
            body = body.child(menu);
        }
        _ => {
            let submit = move |s: &mut AppState| {
                save(s, i, json!(s.management.find.settings.fields[i].edit.text))
            };
            let input = TextInput::new(key, &field.edit)
                .width(None)
                .label(&field.title)
                .on_edit(move |s: &mut AppState| &mut s.management.find.settings.fields[i].edit)
                .on_submit(move |s, _| submit(s))
                .build(k);
            body = body.child(
                input_line(
                    input,
                    primary("Save")
                        .disabled(busy || field.value == field.edit.text)
                        .on_press(submit)
                        .build(k),
                )
                .w_full(),
            );
        }
    }
    if !field.summary.is_empty() {
        body = body.child(small(&field.summary).wrap_anywhere());
    }
    body
}

fn settings_modal(settings: &Settings, cx: &Cx<AppState>, k: &Kit, layer: &mut Vec<El>) {
    let mut body = col().w_full();
    let mut popups = vec![];
    for (i, field) in settings.fields.iter().enumerate() {
        if i > 0 {
            body = body.child(rule());
        }
        body =
            body.child(setting(field, i, settings.busy, k, &mut popups).key(format!("option-{i}")));
    }
    let mut modal = Modal::new("source-settings", "Source settings")
        .description(&settings.name)
        .width(480.)
        .on_close(|s| {
            dismiss(s);
        });
    if let Some(status) = &settings.status {
        modal = modal.footer(feedback(status));
    } else if settings.busy {
        modal = modal.footer(note(if settings.fields.is_empty() {
            "Loading…"
        } else {
            "Saving…"
        }));
    } else if settings.fields.is_empty() {
        body = body.child(note("This source has no settings."));
    }
    modal.child(body).build(k, cx, layer);
    layer.extend(popups);
}

pub(super) fn view(s: &AppState, cx: &Cx<AppState>, k: &Kit, layer: &mut Vec<El>) -> El {
    let f = &s.management.find;
    let k = &activity::media_kit(k);
    let compact = cx.window_size().0 < 640.;
    let mut body = col().w_full().gap(20.);
    if let Some(show) = &f.search.show {
        body = body.child(show_panel(s, show, compact, k, layer));
    } else if f.overview.sources.is_empty() {
        if !f.managing {
            body = body
                .child(note("Add a repository and install a source to search for shows.").wrap());
        }
    } else {
        body = body
            .child(search_bar(f, compact, k, layer))
            .child(results(s, k));
    }
    if !f.settings.id.is_empty() {
        settings_modal(&f.settings, cx, k, layer);
    }
    body.child(manager(s, compact, k))
}

pub(super) fn preview(detail: bool, settings: bool) -> Find {
    let source = json!({
        "id":"shelf", "name":"Skyline Shelf", "version":"1.5", "installedVersion":"1.4",
        "lang":"English", "nsfw":false
    });
    let overview = serde_json::from_value(json!({
        "sources":[source],
        "repos":[{
            "url":"https://shelf.example.test/index.json",
            "sources":[source,{
                "id":"kite", "name":"Kitebox", "version":"1.0", "lang":"English", "nsfw":false
            }]
        }]
    }))
    .unwrap();
    let mut f = Find {
        source: "shelf".into(),
        overview,
        ..Default::default()
    };
    f.query.insert("Lantern");
    f.search.page = 1;
    f.search.query = f.query.text.clone();
    f.search.results = vec![
        Hit {
            name: "Lantern Street Detectives".into(),
            description: Some("Mystery · 12 episodes".into()),
            image_url: None,
            link: "lantern".into(),
        },
        Hit {
            name: "Moth & Lantern".into(),
            description: Some("Adventure · 6 episodes".into()),
            image_url: None,
            link: "moth".into(),
        },
    ];
    if detail {
        f.search.destination.folder = "Lantern Street Detectives".into();
        f.search.show = Some(Show {
            name: "Lantern Street Detectives".into(),
            description: Some(
                "Two apprentices follow a trail of missing keys through the night market.".into(),
            ),
            image_url: None,
            genres: vec!["Mystery".into(), "Drama".into()],
            episodes: [
                "The Case of the Paper Moon",
                "A Ledger in the Rain",
                "Midnight at the Ferry",
                "Two Keys, One Lock",
                "The Quiet Apprentice",
                "Smoke over the Canal",
            ]
            .iter()
            .enumerate()
            .map(|(i, name)| Episode {
                name: name.to_string(),
                number: (i + 1) as f64,
                url: format!("ep-{i}"),
                skipped: i < 2,
            })
            .collect(),
        });
    }
    if settings {
        f.settings.id = "shelf".into();
        f.settings.name = "Skyline Shelf".into();
        f.settings.populate(serde_json::from_value(json!([
            {"kind":"list","title":"Quality","key":"quality","value":"auto","options":[{"label":"Automatic","value":"auto"},{"label":"720p","value":"720"}],"summary":""},
            {"kind":"multi","title":"Audio","key":"audio","value":["ja"],"options":[{"label":"Japanese","value":"ja"},{"label":"English","value":"en"}],"summary":""},
            {"kind":"toggle","title":"Include specials","key":"specials","value":true,"options":[],"summary":""},
            {"kind":"text","title":"Preferred server","key":"server","value":"East","options":[],"summary":""}
        ])).unwrap());
    }
    f
}
