use super::*;
use nako_rune_ui::{Modal, TextArea, TextInput, is_phone, slide_to_confirm};
use rune::{Autofill, TextEdit};
use rune_kit::Switch;
use serde_json::json;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct User {
    pub id: u64,
    pub username: String,
    pub is_admin: bool,
    pub password_set: bool,
    pub deactivated: bool,
}

#[derive(Deserialize)]
pub(super) struct Agents {
    pub keys: Vec<Agent>,
    pub mcp: Mcp,
}

#[derive(Clone, Deserialize)]
pub(super) struct Mcp {
    pub command: String,
    pub args: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Agent {
    pub id: u64,
    pub name: String,
    pub created_by: String,
    pub last_used_at: Option<i64>,
}

#[derive(Clone, Copy, PartialEq)]
enum Action {
    Invite,
    Replace,
    Cancel,
    Manage,
    Password,
    Reset,
    Deactivate,
    Reactivate,
    Delete,
    NewKey,
    Revoke,
    Link,
    Prompt,
}
use Action::*;

impl Action {
    fn title(self) -> &'static str {
        match self {
            Invite => "Invite user",
            Replace => "Replace link",
            Cancel => "Cancel invite",
            Manage => "Manage account",
            Password => "Change password",
            Reset => "Password reset link",
            Deactivate => "Deactivate account",
            Reactivate => "Reactivate account",
            Delete => "Delete account",
            NewKey => "New agent key",
            Revoke => "Revoke key",
            Link => "Setup link",
            Prompt => "Agent setup",
        }
    }
    fn description(self) -> &'static str {
        match self {
            Invite => "Create a one-time link so they can set their password.",
            Replace => "The previous setup link or code will stop working immediately.",
            Cancel => "This removes the pending account and invalidates the setup link or code.",
            Password => "This signs them out on all devices and cancels any reset link.",
            Reset => {
                "The new link replaces any previous reset link. Their password stays the same until they use it."
            }
            Deactivate => {
                "This signs them out and blocks access. You can reactivate them without losing history or settings."
            }
            Reactivate => {
                "They can sign in again with their existing password, history and settings."
            }
            Delete => {
                "This permanently deletes their account, watch history and settings. Shared media stays in the library. This can’t be undone."
            }
            NewKey => "An agent with this key can search sources and manage downloads as you.",
            Revoke => "The agent using this key loses access right away.",
            Link => "Share this link privately. It works once and won’t be shown again.",
            Prompt => {
                "Paste this prompt into your agent. You won’t see the key again after closing this window."
            }
            Manage => "",
        }
    }
}

#[derive(Default)]
pub(super) struct Editor {
    action: Option<Action>,
    id: u64,
    name: String,
    deactivated: bool,
    input: TextEdit,
    admin: bool,
    busy: bool,
    error: Option<String>,
    reset: bool,
    prompt: Option<PromptData>,
    copied: Option<bool>,
}

fn open(s: &mut AppState, action: Action, id: u64, name: &str) {
    s.management.account_editor = Editor {
        action: Some(action),
        id,
        name: name.into(),
        ..Default::default()
    };
}

pub(super) fn close(s: &mut AppState) -> bool {
    let e = &mut s.management.account_editor;
    if e.action.is_none() {
        return false;
    }
    if !e.busy {
        *e = Editor::default();
    }
    true
}

pub(super) fn primary(a: &Admin, k: &Kit) -> El {
    let (title, op) = if a.tab == Tab::Users {
        ("Invite user", Invite)
    } else {
        ("New key", NewKey)
    };
    Button::new(title)
        .variant(ButtonVariant::Submit)
        .control_size(ControlSize::ExtraLarge)
        .icon(&icons::PLUS)
        .disabled(if op == NewKey {
            !matches!(a.agents, Read::Ready(_))
        } else {
            matches!(a.users, Read::Loading)
        })
        .on_press(move |s: &mut AppState| open(s, op, 0, ""))
        .build(k)
}

fn user_row(user: &User, current: u64, k: &Kit, phone: bool) -> El {
    let colors = [0xf472b6, 0xa78bfa, 0x38bdf8, 0x34d399, 0xfcd34d, 0xfda4af];
    let (tone, ink) = if user.password_set {
        (rgb(colors[user.id as usize % colors.len()]), Color::BLACK)
    } else {
        (rgb(0x27272a), muted())
    };
    let status = if user.deactivated {
        "Deactivated"
    } else if user.password_set {
        "Active"
    } else {
        "Invite pending"
    };
    let initial = user
        .username
        .chars()
        .take(1)
        .collect::<String>()
        .to_uppercase();
    let mut name = row()
        .w_full()
        .gap(8.)
        .center_y()
        .child(label(&user.username).truncate().shrink());
    if user.is_admin {
        name = name.child(small("Admin"));
    }
    let item = row()
        .w_full()
        .py(12.)
        .gap(12.)
        .center_y()
        .child(
            el().size(36., 36.)
                .radius(18.)
                .center()
                .fill(tone)
                .child(heading(&initial, 15.).color(ink)),
        )
        .child(
            col()
                .shrink()
                .grow(1.)
                .gap(3.)
                .child(name)
                .child(note(status)),
        );
    let (id, inactive) = (user.id, user.deactivated);
    let start = |op| {
        let name = user.username.clone();
        move |s: &mut AppState| {
            open(s, op, id, &name);
            s.management.account_editor.deactivated = inactive;
        }
    };
    if !user.password_set {
        let actions = if phone { col() } else { row() };
        item.child(
            actions
                .child(
                    Button::new("New link")
                        .variant(ButtonVariant::Ghost)
                        .on_press(start(Replace))
                        .build(k),
                )
                .child(
                    Button::new("Cancel")
                        .variant(ButtonVariant::GhostMuted)
                        .on_press(start(Cancel))
                        .build(k),
                ),
        )
    } else if id != current && !user.username.eq_ignore_ascii_case("admin") {
        item.child(
            button(
                el().size(40., 40.)
                    .center()
                    .child(icon(&icons::MORE, 20.).color(muted())),
                &format!("Manage {}", user.username),
            )
            .on_press(start(Manage)),
        )
    } else {
        reading_row(item)
    }
}

pub(super) fn users(s: &AppState, k: &Kit, phone: bool) -> El {
    let a = &s.management;
    let Some(current) = s.user.as_ref().filter(|u| u.is_admin) else {
        return el();
    };
    a.users.show(|users| {
        let mut ordered: Vec<_> = users.iter().collect();
        ordered.sort_by_cached_key(|u| (!u.password_set, !u.is_admin, u.username.to_lowercase()));
        list(a, k, &ordered, "No users.", |user| {
            user_row(user, current.id, k, phone)
        })
    })
}

pub(super) fn agents(a: &Admin, k: &Kit) -> El {
    a.agents.show(|data| {
        list(a, k, &data.keys, "No agent keys yet.", |agent| {
            let used = agent.last_used_at.map_or_else(
                || "Never used".into(),
                |time| format!("Last used {}", timestamp(time)),
            );
            let (id, name) = (agent.id, agent.name.clone());
            row()
                .w_full()
                .py(14.)
                .gap(10.)
                .center_y()
                .child(
                    col()
                        .shrink()
                        .grow(1.)
                        .gap(4.)
                        .child(label(&agent.name).wrap_anywhere())
                        .child(
                            note(format!("{used} · acts as {}", agent.created_by)).wrap_anywhere(),
                        ),
                )
                .child(
                    Button::new("Revoke")
                        .variant(ButtonVariant::GhostMuted)
                        .on_press(move |s: &mut AppState| open(s, Revoke, id, &name))
                        .build(k),
                )
        })
    })
}

impl Editor {
    pub(super) fn is_open(&self) -> bool {
        self.action.is_some()
    }
    fn valid(&self) -> bool {
        let name = self.input.text.trim();
        match self.action {
            Some(Invite) => {
                (2..=32).contains(&name.chars().count())
                    && name
                        .chars()
                        .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-'))
            }
            Some(NewKey) => (1..=60).contains(&name.encode_utf16().count()),
            Some(Password) => (15..=256).contains(&self.input.text.encode_utf16().count()),
            _ => true,
        }
    }
    fn link(&mut self, origin: &str, token: &str, reset: bool) {
        let mut params = url::form_urlencoded::Serializer::new(String::new());
        params
            .append_pair("setup", token)
            .append_pair("user", &self.name);
        if reset {
            params.append_pair("reset", "1");
        }
        self.action = Some(Link);
        self.reset = reset;
        self.input = TextEdit::new(format!("{origin}/login#{}", params.finish()));
    }
    fn created(&mut self, origin: &str, key: String, mcp: Mcp) {
        self.action = Some(Prompt);
        self.prompt = Some(PromptData {
            key,
            mcp,
            agent: "Nako",
        });
        self.choose(origin, "Nako");
    }
    fn choose(&mut self, origin: &str, agent: &'static str) {
        if let Some(data) = self.prompt.as_mut() {
            data.agent = agent;
            self.input = TextEdit::new(data.text(origin));
            self.copied = None;
            self.error = None;
        }
    }
}

fn submit(s: &mut AppState) {
    if !s.admin || !is_admin(s) {
        return;
    }
    let a = &mut s.management;
    let e = &mut a.account_editor;
    let Some(op) = e.action else { return };
    if e.busy || !e.valid() {
        return;
    }
    if s.demo {
        e.error = Some("Changes are unavailable in the preview.".into());
        return;
    }
    let id = e.id;
    let user = format!("/api/users/{id}");
    let (method, path, body) = match op {
        Invite | NewKey => {
            e.name = e.input.text.trim().into();
            if op == Invite {
                (
                    "POST",
                    "/api/users".into(),
                    Some(json!({"username": e.name, "isAdmin": e.admin})),
                )
            } else {
                (
                    "POST",
                    "/api/agent-keys".into(),
                    Some(json!({"name": e.name})),
                )
            }
        }
        Revoke => ("DELETE", format!("/api/agent-keys/{id}"), None),
        Replace => ("POST", user, None),
        Cancel => ("DELETE", user, None),
        Password => {
            let password = std::mem::take(&mut e.input);
            (
                "PUT",
                user,
                Some(json!({"action":"password", "password":password.text})),
            )
        }
        Reset | Deactivate | Reactivate | Delete => {
            let action = match op {
                Reset => "reset",
                Deactivate => "deactivate",
                Reactivate => "reactivate",
                _ => "delete",
            };
            ("PUT", user, Some(json!({"action":action})))
        }
        _ => return,
    };
    e.busy = true;
    e.error = None;
    let generation = a.generation;
    request(method, &path, body, move |s, status, bytes| {
        if !s.admin || !is_admin(s) || s.management.generation != generation {
            return;
        }
        let a = &mut s.management;
        let e = &mut a.account_editor;
        e.busy = false;
        if !(200..300).contains(&status) {
            e.error = Some(request_error(status, &bytes));
            return;
        }
        let reply = serde_json::from_slice::<serde_json::Value>(&bytes).unwrap_or_default();
        match op {
            Invite | Replace | Reset => {
                if let Some(token) = reply["setupToken"].as_str().filter(|t| !t.is_empty()) {
                    e.link(&s.origin, token, op == Reset);
                } else {
                    e.error = Some("Link unavailable. Close and request a new link.".into());
                }
            }
            NewKey => {
                if let (Some(key), Read::Ready(agents)) = (reply["key"].as_str(), &a.agents) {
                    e.created(&s.origin, key.into(), agents.mcp.clone());
                } else {
                    e.error = Some("Key unavailable. Revoke it and try again.".into());
                }
            }
            _ => *e = Editor::default(),
        }
        if matches!(op, NewKey | Revoke) {
            a.agents = Read::Loading;
            get(generation, "/api/agent-keys", |a| &mut a.agents);
        } else {
            a.users = Read::Loading;
            get(generation, "/api/users", |a| &mut a.users);
        }
    });
}

struct PromptData {
    key: String,
    mcp: Mcp,
    agent: &'static str,
}

fn word(value: &str) -> String {
    if !value.is_empty()
        && value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_./:=@-".contains(&c))
    {
        value.into()
    } else {
        format!("'{}'", value.replace('\'', "'\\''"))
    }
}

impl PromptData {
    fn text(&self, origin: &str) -> String {
        let cmd = std::iter::once(&self.mcp.command)
            .chain(&self.mcp.args)
            .map(|s| word(s))
            .collect::<Vec<_>>()
            .join(" ");
        let url = word(&format!("NANIME_URL={origin}"));
        let key = word(&format!("NANIME_KEY={}", self.key));
        let instructions = match self.agent {
            "Codex" => format!(
                "Add it with:\n\ncodex mcp add nanime --env {url} --env {key} -- {cmd}\n\nThen run `codex mcp list`"
            ),
            "Claude Code" => format!(
                "Add it with:\n\nclaude mcp add nanime --scope user -e {url} -e {key} -- {cmd}\n\nThen run `claude mcp get nanime`"
            ),
            _ => {
                let config = json!({"command": self.mcp.command, "args": self.mcp.args, "env":{"NANIME_URL":origin, "NANIME_KEY":"${NANIME_KEY}"}});
                format!(
                    "Save NANIME_KEY={} privately in the active Nako profile’s environment. Add this server to the same profile:\n\nnako config set mcp_servers.nanime {}\n\nCheck the connection",
                    self.key,
                    word(&config.to_string())
                )
            }
        };
        format!(
            "Set up Nanime's MCP server so you can search Nanime's sources (like Nyaa) and queue and manage its downloads.\n\n{instructions} and tell me whether it connected and which tools it has. The tools show up in a new session.\nNANIME_KEY is a secret: don't repeat it back, log it or commit it anywhere."
        )
    }
}

fn tag(e: &Editor) -> &'static str {
    if e.action == Some(Prompt) {
        "agent-prompt"
    } else {
        "setup-link"
    }
}
fn copy(s: &mut AppState) {
    let e = &mut s.management.account_editor;
    if !matches!(e.action, Some(Link | Prompt)) {
        return;
    }
    e.copied = None;
    crate::send(json!({"op":"copyText", "tag":tag(e), "text":e.input.text}));
}
#[cfg(any(target_os = "android", target_arch = "wasm32"))]
#[derive(Deserialize)]
pub(crate) struct CopyResult {
    #[serde(rename = "copiedText")]
    tag: String,
    ok: bool,
}
#[cfg(any(target_os = "android", target_arch = "wasm32"))]
pub(crate) fn copied(s: &mut AppState, reply: CopyResult) {
    let e = &mut s.management.account_editor;
    if matches!(e.action, Some(Link | Prompt)) && reply.tag == tag(e) {
        e.copied = Some(reply.ok);
    }
}

fn output(e: &Editor, k: &Kit) -> Modal<AppState> {
    let mut body = col()
        .w_full()
        .gap(12.)
        .child(label(&e.name).wrap_anywhere());
    let mut title = "Setup link";
    let mut description = Link.description();
    let mut caption = "Copy link";
    if let Some(prompt) = &e.prompt {
        title = "Agent setup";
        description = Prompt.description();
        caption = "Copy prompt";
        let mut agents = row().gap(22.);
        for agent in ["Nako", "Codex", "Claude Code"] {
            agents = agents.child(tab_button(agent, prompt.agent == agent).on_press(
                move |s: &mut AppState| s.management.account_editor.choose(&s.origin, agent),
            ));
        }
        body = body.child(agents);
    } else if e.reset {
        title = "Password reset link";
        description = "Share this link privately. It works once and expires in an hour.";
    }
    let rows = if e.prompt.is_some() { 13 } else { 3 };
    body = body.child(
        TextArea::new(tag(e), &e.input)
            .label(title)
            .width(None)
            .auto_grow(2, rows)
            .scroll_bar(true)
            .read_only(true)
            .on_edit(|s: &mut AppState| &mut s.management.account_editor.input)
            .build(k),
    );
    if e.copied == Some(false) {
        body = body.child(
            note("Copy failed. Select the text and copy it manually.")
                .color(amber())
                .wrap(),
        );
    }
    if e.copied == Some(true) {
        caption = "Copied";
    }
    Modal::new(tag(e), title)
        .width(570.)
        .description(description)
        .child(body)
        .footer(
            row()
                .gap(10.)
                .child(
                    Button::new("Done")
                        .variant(ButtonVariant::Ghost)
                        .control_size(ControlSize::ExtraLarge)
                        .on_press(|s: &mut AppState| {
                            close(s);
                        })
                        .build(k),
                )
                .child(
                    Button::new(caption)
                        .icon(&icons::COPY)
                        .variant(ButtonVariant::Submit)
                        .control_size(ControlSize::ExtraLarge)
                        .on_press(copy)
                        .build(k),
                ),
        )
}

pub(super) fn modal(s: &AppState, cx: &Cx<AppState>, k: &Kit) -> Option<Modal<AppState>> {
    let e = &s.management.account_editor;
    let op = e.action?;
    if matches!(op, Link | Prompt) {
        return Some(output(e, k));
    }
    let mut modal = Modal::new("account-editor", op.title()).description(op.description());
    let mut body = col().w_full().gap(12.);
    if !matches!(op, Invite | NewKey) {
        body = body.child(label(&e.name).wrap_anywhere());
    }
    if op == Manage {
        let actions = if e.deactivated {
            &[Reactivate, Delete][..]
        } else {
            &[Password, Reset, Deactivate, Delete]
        };
        for &item in actions {
            let color = if item == Delete { rgb(0xf87171) } else { WHITE };
            body = body.child(
                button(
                    row()
                        .w_full()
                        .h(42.)
                        .center_y()
                        .child(note(item.title()).color(color).grow(1.))
                        .child(icon(&icons::CHEVRON_RIGHT, 16.).color(color)),
                    item.title(),
                )
                .on_press(move |s: &mut AppState| s.management.account_editor.action = Some(item)),
            );
        }
        return Some(modal.child(body));
    }
    let mut title = op.title();
    if matches!(op, Invite | NewKey | Password) {
        let (field, hint) = match op {
            Invite => ("Username", "2–32 letters, numbers, _ or -"),
            NewKey => ("Name", "1–60 characters"),
            _ => ("New password", "15–256 characters"),
        };
        let input = TextInput::new(field, &e.input)
            .label(field)
            .placeholder(hint)
            .height(42.)
            .width(None)
            .read_only(e.busy)
            .on_edit(|s: &mut AppState| &mut s.management.account_editor.input)
            .on_submit(|s, _| submit(s));
        let input = if op == Password {
            input.secure().autofill(Autofill::NewPassword)
        } else {
            input
        };
        body = body.child(label(field)).child(input.build(k));
        if op == Invite {
            title = "Create link";
            body = body.child(
                row()
                    .w_full()
                    .center_y()
                    .child(note("Admin access").color(WHITE).grow(1.))
                    .child(
                        Switch::new(e.admin)
                            .disabled(e.busy)
                            .on_toggle(|s: &mut AppState| {
                                s.management.account_editor.admin =
                                    !s.management.account_editor.admin
                            })
                            .build(k),
                    ),
            );
        } else if op == NewKey {
            title = "Create key";
        }
    } else if op == Reset {
        title = "Create reset link";
    }
    if let Some(err) = &e.error {
        body = body.child(note(err).color(amber()).wrap_anywhere());
    }
    modal = modal.child(body);
    let destructive = matches!(op, Delete | Revoke | Cancel);
    if destructive && is_phone(cx) {
        let caption = match op {
            Delete => "Slide to delete account",
            Cancel => "Slide to cancel invite",
            _ => "Slide to revoke key",
        };
        return Some(modal.footer(slide_to_confirm(
            "account-confirm",
            caption,
            e.busy,
            cx.window_size().0 - 40.,
            k,
            cx,
            submit,
        )));
    }
    let confirm = Button::new(if e.busy { "Saving…" } else { title })
        .variant(ButtonVariant::Submit)
        .control_size(ControlSize::ExtraLarge)
        .disabled(e.busy || !e.valid())
        .on_press(submit);
    let confirm = if destructive {
        confirm.build(&nako_rune_ui::theme::danger_submit_kit(k))
    } else {
        confirm.build(k)
    };
    let cancel = if op == Cancel {
        "Keep invite"
    } else {
        "Cancel"
    };
    Some(
        modal.footer(
            row()
                .gap(8.)
                .child(
                    Button::new(cancel)
                        .variant(ButtonVariant::GhostMuted)
                        .control_size(ControlSize::ExtraLarge)
                        .disabled(e.busy)
                        .on_press(|s: &mut AppState| {
                            close(s);
                        })
                        .build(k),
                )
                .child(confirm),
        ),
    )
}

pub(super) fn preview(s: &mut AppState, key: bool) {
    let e = &mut s.management.account_editor;
    s.origin = "https://screen.example".into();
    let origin = &s.origin;
    if key {
        let Read::Ready(data) = &s.management.agents else {
            return;
        };
        e.name = data.keys[0].name.clone();
        e.created(origin, "fictional-preview-key".into(), data.mcp.clone());
    } else {
        e.name = "Kai".into();
        e.link(origin, "fictional-preview-code", false);
    }
}
