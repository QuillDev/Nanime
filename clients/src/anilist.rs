use crate::{AppState, library::SeasonGroup, request};
use nako_rune_ui::{Modal, TextInput, dropdown, theme::rgb};
use rune::{Color, Cx, El, InputMode, TextEdit, TextStyle, col, el, row, text};
use rune_kit::{Button, ButtonVariant, ComboboxOption, ComboboxState, ControlSize, Kit, KitCx};
use serde::Deserialize;
use serde_json::{Value, json};

const OPTIONS: [(&str, &str); 7] = [
    ("NONE", "None"),
    ("CURRENT", "Watching"),
    ("PLANNING", "Planning"),
    ("COMPLETED", "Completed"),
    ("PAUSED", "Paused"),
    ("DROPPED", "Dropped"),
    ("REPEATING", "Rewatching"),
];

#[derive(Default)]
pub(crate) struct AniList {
    pub(crate) connected: Option<bool>,
    checking: bool,
    account_error: bool,
    selected: Option<i64>,
    revision: u32,
    form: Form,
    completion: Option<Completion>,
    prompt: Option<Completion>,
}

#[derive(Default)]
struct Form {
    loaded: bool,
    picker: ComboboxState,
    status: String,
    progress: TextEdit,
    score: TextEdit,
    saving: bool,
    saved: bool,
    error: Option<&'static str>,
}

#[derive(Deserialize)]
struct Entry {
    status: String,
    progress: i64,
    score: Option<f64>,
}

impl Form {
    fn load(&mut self, entry: Option<Entry>) {
        let entry = entry.unwrap_or_else(|| Entry {
            status: "NONE".into(),
            progress: 0,
            score: None,
        });
        *self = Form {
            loaded: true,
            status: entry.status,
            progress: TextEdit::new(entry.progress.to_string()),
            score: TextEdit::new(entry.score.unwrap_or_default().to_string()),
            ..Default::default()
        };
    }
    fn edited(&mut self) {
        self.saved = false;
        self.error = None;
    }
}

struct Completion {
    id: i64,
    total: i64,
    title: String,
    score: Option<u8>,
    saving: bool,
    error: bool,
}

pub(crate) fn enter(s: &mut AppState) {
    s.anilist = AniList::default();
    check_account(s);
}

// Account settings can disconnect or change the link. Recheck on returning to a show.
pub(crate) fn invalidate(s: &mut AppState) {
    s.anilist.connected = None;
    s.anilist.selected = None;
}

fn check_account(s: &mut AppState) {
    if s.demo || s.anilist.checking || s.user.is_none() {
        return;
    }
    s.anilist.checking = true;
    s.anilist.account_error = false;
    let owner = s.user.as_ref().map(|u| u.id);
    request(
        "GET",
        "/api/anilist/account",
        None,
        move |s, status, bytes| {
            if owner != s.user.as_ref().map(|u| u.id) {
                return;
            }
            let a = &mut s.anilist;
            a.checking = false;
            a.connected = serde_json::from_slice::<Value>(&bytes)
                .ok()
                .filter(|_| status == 200)
                .and_then(|v| v["connected"].as_bool());
            a.account_error = a.connected.is_none();
            if a.connected == Some(true) {
                if let Some(target) = a.completion.take() {
                    let selected = a.selected == Some(target.id);
                    load_entry(s, target.id, Some(target));
                    if selected {
                        return;
                    }
                }
                refresh(s);
            } else if a.connected == Some(false) {
                a.completion = None;
            }
        },
    );
}

fn select(s: &mut AppState, id: i64) {
    if s.demo {
        return;
    }
    s.anilist.selected = Some(id);
    s.anilist.form = Form::default();
    if s.anilist.connected.is_none() {
        check_account(s);
    } else {
        refresh(s);
    }
}

pub(crate) fn refresh(s: &mut AppState) {
    if let Some(id) = s.anilist.selected
        && !s.anilist.form.saving
    {
        load_entry(s, id, None);
    }
}

fn load_entry(s: &mut AppState, id: i64, completion: Option<Completion>) {
    let a = &mut s.anilist;
    if a.connected != Some(true) || s.demo {
        return;
    }
    let owner = s.user.as_ref().map(|u| u.id);
    if a.selected == Some(id) && !a.form.saving {
        a.revision = a.revision.wrapping_add(1);
    }
    let rev = a.revision;
    request(
        "GET",
        &format!("/api/anilist/list/{id}"),
        None,
        move |s, status, bytes| {
            let a = &mut s.anilist;
            if a.connected != Some(true) || owner != s.user.as_ref().map(|u| u.id) {
                return;
            }
            let current = a.selected == Some(id) && !a.form.saving && a.revision == rev;
            if status == 200
                && let Ok(entry) = serde_json::from_slice::<Option<Entry>>(&bytes)
            {
                if let Some(target) = completion
                    && entry.as_ref().and_then(|e| e.score).unwrap_or_default() == 0.
                {
                    a.prompt = Some(target);
                }
                if current {
                    a.form.load(entry);
                }
            } else if current {
                a.form.error = Some("Could not load your AniList status.");
            }
        },
    );
}

pub(crate) fn completed(s: &mut AppState, body: &Value, title: String) -> bool {
    let (Some(id), Some(episode), Some(total)) = (
        body["anilistMediaId"].as_i64(),
        body["episode"].as_i64(),
        body["totalEpisodes"].as_i64(),
    ) else {
        return false;
    };
    if episode < total || total < 1 {
        return false;
    }
    let target = Completion {
        id,
        total,
        title,
        score: None,
        saving: false,
        error: false,
    };
    match s.anilist.connected {
        Some(true) if s.demo => s.anilist.prompt = Some(target),
        Some(true) => load_entry(s, id, Some(target)),
        None => {
            s.anilist.completion = Some(target);
            check_account(s);
        }
        _ => {}
    }
    true
}

fn save(s: &mut AppState, id: i64, total: Option<i64>) {
    let a = &mut s.anilist;
    let form = &mut a.form;
    if form.saving || a.selected != Some(id) || !form.loaded {
        return;
    }
    let Some(progress) = form
        .progress
        .text
        .trim()
        .parse::<i64>()
        .ok()
        .filter(|n| *n >= 0 && total.is_none_or(|max| *n <= max))
    else {
        form.error = Some("Enter a whole episode number within the series.");
        return;
    };
    let Some(score) = form
        .score
        .text
        .trim()
        .replace(',', ".")
        .parse::<f64>()
        .ok()
        .filter(|n| (0.0..=10.0).contains(n) && (n * 2.).fract() == 0.)
    else {
        form.error = Some("Enter a score from 0 to 10 in steps of 0.5.");
        return;
    };
    form.edited();
    if s.demo {
        form.saved = true;
        return;
    }
    form.saving = true;
    a.revision = a.revision.wrapping_add(1);
    let rev = a.revision;
    let body = json!({"status":form.status,"progress":progress,"score":score});
    request(
        "PUT",
        &format!("/api/anilist/list/{id}"),
        Some(body),
        move |s, status, bytes| {
            let a = &mut s.anilist;
            if a.revision != rev || a.selected != Some(id) {
                return;
            }
            a.form.saving = false;
            if status == 200
                && let Ok(entry) = serde_json::from_slice::<Option<Entry>>(&bytes)
            {
                a.form.load(entry);
                a.form.saved = true;
            } else {
                a.form.error = Some("Could not save to AniList. Try again.");
            }
        },
    );
}

fn label(value: &str) -> El {
    text(value)
        .font(TextStyle::new(13., 550.))
        .color(rgb(0xadadb7))
}

pub(crate) fn controls(
    s: &AppState,
    season: &SeasonGroup,
    k: &Kit,
    layer: &mut Vec<El>,
) -> Option<El> {
    let id = season.anilist_id?;
    let total = season.total_episodes;
    let a = &s.anilist;
    let form = &a.form;
    let mut bar = col()
        .w_full()
        .gap(8.)
        .key(format!("anilist-{id}"))
        .on_mount(move |s: &mut AppState, _| select(s, id));
    if a.connected == Some(false) || s.demo && a.connected.is_none() {
        return None;
    }
    if a.account_error || !form.loaded && form.error.is_some() {
        return Some(
            bar.child(
                row()
                    .center_y()
                    .gap(10.)
                    .child(label("Could not load AniList."))
                    .child(
                        Button::new("Retry")
                            .on_press(move |s: &mut AppState| select(s, id))
                            .build(k),
                    ),
            ),
        );
    }
    if a.selected != Some(id) || !form.loaded || a.connected.is_none() {
        return Some(bar.child(label("Loading your AniList status…")));
    }
    let options = OPTIONS.map(|(value, title)| ComboboxOption::new(value, title));
    let status = dropdown(
        k,
        "list-status",
        "AniList status",
        Some(&form.status),
        &form.picker,
        &options,
        |s: &mut AppState| &mut s.anilist.form.picker,
    )
    .configure(|picker| {
        picker
            .disabled(form.saving)
            .menu_width(210.)
            .on_choose(|s, value, _| {
                s.anilist.form.status = value.to_owned();
                s.anilist.form.edited();
            })
    })
    .build(k, layer);
    let mut line = row().w_full().center_y().gap(14.).flex_wrap().child(
        row()
            .center_y()
            .gap(10.)
            .child(label("AniList").color(Color::WHITE))
            .child(label("Status"))
            .child(status),
    );
    let mut numbers = row().center_y().gap(8.);
    for (score, name, edit) in [
        (false, "Episode", &form.progress),
        (true, "Score", &form.score),
    ] {
        let input = TextInput::new(format!("anilist-{name}"), edit)
            .label(name)
            .input_mode(if score {
                InputMode::Decimal
            } else {
                InputMode::Numeric
            })
            .width(Some(if score { 58. } else { 66. }))
            .height(34.)
            .disabled(form.saving)
            .on_edit(move |s: &mut AppState| {
                if score {
                    &mut s.anilist.form.score
                } else {
                    &mut s.anilist.form.progress
                }
            })
            .on_change(|s: &mut AppState, _| s.anilist.form.edited())
            .on_submit(move |s: &mut AppState, _| save(s, id, total))
            .build(k);
        numbers = numbers.child(label(name)).child(input);
    }
    let button = Button::new(if form.saving {
        "Saving…"
    } else if form.saved {
        "Saved"
    } else {
        "Save"
    })
    .variant(ButtonVariant::Submit)
    .disabled(form.saving)
    .on_press(move |s: &mut AppState| save(s, id, total))
    .build(k);
    line = line.child(numbers).child(button);
    bar = bar.child(line);
    if let Some(msg) = form.error {
        bar = bar.child(label(msg).color(rgb(0xfbbf24)).wrap());
    }
    Some(bar)
}

pub(crate) fn prompt_open(s: &AppState) -> bool {
    s.anilist.prompt.is_some() && s.user.is_some()
}

pub(crate) fn back(s: &mut AppState) -> bool {
    if let Some(p) = &s.anilist.prompt {
        if !p.saving {
            s.anilist.prompt = None;
        }
        return true;
    }
    false
}

fn save_score(s: &mut AppState) {
    let Some(p) = s.anilist.prompt.as_mut().filter(|p| !p.saving) else {
        return;
    };
    let Some(score) = p.score else {
        return;
    };
    let id = p.id;
    if s.demo {
        s.anilist.prompt = None;
        return;
    }
    p.saving = true;
    p.error = false;
    let body = json!({"status":"COMPLETED", "progress":p.total, "score":score});
    request(
        "PUT",
        &format!("/api/anilist/list/{id}"),
        Some(body),
        move |s, status, bytes| {
            let a = &mut s.anilist;
            let Some(p) = a.prompt.as_mut().filter(|p| p.id == id) else {
                return;
            };
            if status == 200 {
                a.prompt = None;
                if a.selected == Some(id)
                    && let Ok(entry) = serde_json::from_slice::<Entry>(&bytes)
                {
                    a.revision = a.revision.wrapping_add(1);
                    a.form.load(Some(entry));
                }
            } else {
                p.saving = false;
                p.error = true;
            }
        },
    );
}

pub(crate) fn prompt(s: &AppState, cx: &mut Cx<AppState>, page: El) -> El {
    let p = s.anilist.prompt.as_ref().unwrap();
    let k = &cx.kit();
    let mut layer = Vec::new();
    let mut grid = col().w_full().gap(8.);
    for start in [1, 6] {
        let mut line = row().w_full().gap(8.);
        for n in start..start + 5 {
            let active = p.score == Some(n);
            let score = el()
                .h(48.)
                .grow(1.)
                .flex_basis(0.)
                .center()
                .radius(10.)
                .fill(if active { rgb(0xec4899) } else { Color::BLACK })
                .border(1., if active { rgb(0xec4899) } else { rgb(0x27272a) })
                .key(format!("score-{n}"))
                .role("button")
                .label(format!("{n} out of 10"))
                .focusable(true)
                .press_on_return()
                .focus_ring(2., 2., rgb(0xec4899))
                .cursor(rune::Cursor::Pointer)
                .child(
                    text(n.to_string())
                        .font(TextStyle::new(16., 650.))
                        .color(if active { Color::BLACK } else { Color::WHITE }),
                )
                .on_press(move |s: &mut AppState| {
                    if let Some(p) = &mut s.anilist.prompt
                        && !p.saving
                    {
                        p.score = Some(n);
                    }
                });
            line = line.child(if active {
                score
            } else {
                score.hover_fill(rgb(0x27272a))
            });
        }
        grid = grid.child(line.on_key_preview(move |s: &mut AppState, ev, tx| {
            if !s.television || !ev.mods.is_empty() {
                return false;
            }
            match (start, &ev.key) {
                (1, rune::Key::Up) => tx.focus_in("complete-dialog", "close", true),
                (6, rune::Key::Down) => tx.focus_in("complete-dialog", "footer", true),
                _ => return false,
            }
            true
        }));
    }
    if p.error {
        grid = grid.child(label("Could not save that score. Try again.").color(rgb(0xfbbf24)));
    }
    let footer = row()
        .w_full()
        .justify_end()
        .gap(10.)
        .child(
            Button::new("Not now")
                .variant(ButtonVariant::GhostMuted)
                .control_size(ControlSize::ExtraLarge)
                .disabled(p.saving)
                .on_press(|s: &mut AppState| {
                    back(s);
                })
                .build(k),
        )
        .child(
            Button::new(if p.saving { "Saving…" } else { "Save score" })
                .variant(ButtonVariant::Submit)
                .control_size(ControlSize::ExtraLarge)
                .disabled(p.score.is_none() || p.saving)
                .on_press(save_score)
                .build(k),
        );
    Modal::new("complete", "Series complete")
        .width(440.)
        .description(format!(
            "You finished {}. What score would you give it?",
            p.title
        ))
        .child(grid.key("score-grid").directional_focus())
        .footer(footer)
        .on_close(|s: &mut AppState| {
            back(s);
        })
        .build(k, cx, &mut layer);
    el().w_full().h_full().child(page.inert()).children(layer)
}

pub(crate) fn scene(s: &mut AppState, complete: bool) {
    s.anilist.connected = Some(true);
    s.demo = true;
    s.anilist.selected = Some(101);
    s.anilist.form.load(Some(Entry {
        status: if complete { "COMPLETED" } else { "CURRENT" }.into(),
        progress: if complete { 6 } else { 4 },
        score: Some(0.),
    }));
    if complete {
        completed(
            s,
            &json!({"anilistMediaId":101,"episode":6,"totalEpisodes":6}),
            "Lantern Street Detectives".into(),
        );
        s.anilist.prompt.as_mut().unwrap().score = Some(8);
    }
    crate::demo(s, true);
}
