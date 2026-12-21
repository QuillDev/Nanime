pub(crate) mod accounts;
mod activity;
pub(crate) mod files;
mod find;
pub(crate) mod metadata;
pub(crate) mod notifications;
mod preview;
mod system;
pub(crate) mod videos;

use crate::{AppState, profile::timestamp, request};
#[cfg(target_arch = "wasm32")]
pub(crate) use activity::{UploadEvent, handle_upload_event};
use nako_rune_ui::{icons, theme::rgb};
pub(crate) use preview::{
    agents_scene, download_scene, editing_scene, find_scene, invite_scene, match_scene,
    notifications_scene, scene, users_scene,
};
use rune::{Color, Cursor, Cx, El, Family, ScrollSpec, TextStyle, col, el, icon, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit, KitCx};
use serde::{Deserialize, de::DeserializeOwned};
use std::sync::atomic::{AtomicU32, Ordering};

#[derive(Default)]
enum Read<T> {
    #[default]
    Loading,
    Failed(&'static str),
    Ready(T),
}

impl<T> Read<T> {
    fn show(&self, render: impl FnOnce(&T) -> El) -> El {
        match self {
            Self::Loading => note("Loading…"),
            Self::Failed(reason) => note(*reason).color(amber()),
            Self::Ready(value) => render(value),
        }
    }
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tab {
    #[default]
    System,
    Users,
    Agents,
    Find,
    Downloads,
    History,
    Files,
    Videos,
}

impl Tab {
    #[cfg(target_arch = "wasm32")]
    pub(crate) fn from_query(tab: Option<&str>) -> Self {
        match tab {
            Some("system") => Self::System,
            Some("users") => Self::Users,
            Some("agents") => Self::Agents,
            Some("find") => Self::Find,
            Some("history") => Self::History,
            Some("files") => Self::Files,
            Some("videos") => Self::Videos,
            _ => Self::Downloads,
        }
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Users => "Users",
            Self::Agents => "Agents",
            Self::Find => "Find",
            Self::Downloads => "Downloads",
            Self::History => "History",
            Self::Files => "Files",
            Self::Videos => "Videos",
        }
    }
    fn icon(self) -> &'static rune::Icon {
        match self {
            Self::System => &icons::GAUGE,
            Self::Users => &icons::USER,
            Self::Agents => &icons::KEY_ROUND,
            Self::Find => &icons::SEARCH,
            Self::Downloads => &icons::ARROW_DOWN_TO_LINE,
            Self::History => &icons::CLOCK,
            Self::Files => &icons::FOLDER,
            Self::Videos => &icons::MONITOR,
        }
    }
}

#[derive(Default)]
pub(crate) struct Admin {
    generation: u32,
    pub(crate) tab: Tab,
    folder: String,
    query: rune::TextEdit,
    page: usize,
    account_editor: accounts::Editor,
    matcher: metadata::Matcher,
    notifications: notifications::Notifications,
    maintenance: system::Maintenance,
    users: Read<Vec<accounts::User>>,
    agents: Read<accounts::Agents>,
    find: find::Find,
    media: activity::Media,
    downloads: Read<activity::Downloads>,
    history: Read<Vec<activity::Event>>,
    files: Read<files::Snapshot>,
    editor: files::Editor,
    videos: videos::Videos,
    storage: Read<system::Storage>,
    scan: Read<system::Scan>,
    metadata: Read<system::Metadata>,
}

fn get<T: DeserializeOwned + 'static>(
    generation: u32,
    path: &str,
    field: fn(&mut Admin) -> &mut Read<T>,
) {
    request("GET", path, None, move |s, status, bytes| {
        if !s.admin || s.management.generation != generation {
            return;
        }
        *field(&mut s.management) = match status {
            200 => serde_json::from_slice(&bytes)
                .map(Read::Ready)
                .unwrap_or(Read::Failed("Unexpected server response.")),
            401 => Read::Failed("Session expired. Sign in again."),
            403 => Read::Failed("Admin access required."),
            _ => Read::Failed("Could not load data. Try reloading."),
        };
    });
}

pub(crate) fn load(s: &mut AppState) {
    select(s, Tab::System);
}

pub(crate) fn open_activity(s: &mut AppState) {
    if s.user.as_ref().is_some_and(|u| u.is_admin) {
        s.profile = false;
        s.admin = true;
        select(s, Tab::History);
    }
}

pub(crate) fn select(s: &mut AppState, tab: Tab) {
    if s.demo {
        if !matches!(s.management.storage, Read::Ready(_)) {
            scene(s);
        }
        s.management.folder.clear();
        s.management.editor.selected.clear();
        s.management.query.clear();
        s.management.page = 0;
        s.management.tab = tab;
        return;
    }
    if !s.admin || !s.user.as_ref().is_some_and(|u| u.is_admin) {
        return;
    }
    // Both views inspect the same full library snapshot. Don't re-walk the disk to filter it.
    if matches!(
        (s.management.tab, tab),
        (Tab::Files, Tab::Videos) | (Tab::Videos, Tab::Files)
    ) && matches!(s.management.files, Read::Ready(_))
    {
        s.management.folder.clear();
        s.management.editor.selected.clear();
        s.management.query.clear();
        s.management.page = 0;
        s.management.tab = tab;
        if tab == Tab::Videos {
            videos::load(&mut s.management);
        }
        return;
    }
    // Only the current view's responses may populate this visit, including after sign-out.
    static GENERATION: AtomicU32 = AtomicU32::new(1);
    let generation = GENERATION.fetch_add(1, Ordering::Relaxed);
    s.management = Admin {
        generation,
        tab,
        ..Default::default()
    };
    get(generation, "/api/storage", |a| &mut a.storage);
    activity::refresh(s);
    match tab {
        Tab::System => {
            get(generation, "/api/library/status", |a| &mut a.scan);
            get(generation, "/api/metadata/refresh", |a| &mut a.metadata);
        }
        Tab::Users => get(generation, "/api/users", |a| &mut a.users),
        Tab::Agents => get(generation, "/api/agent-keys", |a| &mut a.agents),
        Tab::Find => find::load(s, false),
        Tab::Downloads => {}
        Tab::History => get(generation, "/api/library/activity?limit=100", |a| {
            &mut a.history
        }),
        Tab::Files | Tab::Videos => {
            get(generation, "/api/library/files", |a| &mut a.files);
            if tab == Tab::Videos {
                videos::load(&mut s.management);
            }
        }
    }
}

fn leave(s: &mut AppState) {
    s.admin = false;
    s.management = Admin::default();
}

pub(crate) fn dismiss_media(s: &mut AppState) -> bool {
    activity::dismiss(s) || find::dismiss(s)
}

pub(crate) fn back(s: &mut AppState) {
    if !dismiss_media(s) && !find::back(s) && !files::up(&mut s.management) {
        leave(s);
    }
}

fn is_admin(s: &AppState) -> bool {
    s.user.as_ref().is_some_and(|u| u.is_admin)
}

pub(crate) fn poll(s: &mut AppState, now: f64, tx: &mut rune::Tx) {
    if is_admin(s) && !s.demo && s.player.is_none() {
        activity::poll(s, now, tx);
        videos::poll(s, now, tx);
        system::poll(s, now, tx);
        notifications::poll(s, now, tx);
    }
}

pub(crate) fn dismiss(s: &mut AppState) -> bool {
    metadata::close(s) || accounts::close(s) || std::mem::take(&mut s.management.notifications.open)
}

fn dialog_kit(cx: &Cx<AppState>) -> Kit {
    let mut k = (*cx.kit()).clone();
    k.c.layer_01 = Color::BLACK;
    k.c.bg_base = Color::BLACK;
    k.c.text_muted = muted();
    k.c.bg_accent = pink();
    k.c.bg_icon_button_contrast = pink();
    k.c.submit_fg = Color::BLACK;
    k.c.submit_icon = Color::BLACK;
    k
}

pub(crate) fn overlays(s: &AppState, cx: &Cx<AppState>, page: El) -> El {
    if !is_admin(s) || s.player.is_some() {
        return page;
    }
    if !s.management.notifications.open
        && !s.management.matcher.is_open()
        && !s.management.account_editor.is_open()
    {
        return page;
    }
    let k = dialog_kit(cx);
    let modal = metadata::modal(s, cx, &k)
        .or_else(|| accounts::modal(s, cx, &k))
        .or_else(|| notifications::modal(s));
    let Some(modal) = modal else { return page };
    let mut layer = Vec::new();
    modal
        .on_close(|s| {
            dismiss(s);
        })
        .build(&k, cx, &mut layer);
    rune_kit::root(page.inert(), layer)
}

fn request_error(status: u16, bytes: &[u8]) -> String {
    match status {
        0 => "Could not reach the server. Try again.".into(),
        401 => "Session expired. Sign in again.".into(),
        403 => "Admin access required.".into(),
        _ => std::str::from_utf8(bytes)
            .ok()
            .map(str::trim)
            .filter(|msg| !msg.is_empty() && msg.len() <= 300 && !msg.starts_with(['<', '{', '[']))
            .map(str::to_owned)
            .unwrap_or_else(|| format!("Request failed ({status}). Try again.")),
    }
}

fn tab_button(title: &str, active: bool) -> El {
    button(
        col()
            .gap(9.)
            .pt(8.)
            .child(note(title).color(if active { WHITE } else { muted() }))
            .child(
                el().w_full()
                    .h(2.)
                    .fill(if active { pink() } else { rgb(0x27272a) }),
            ),
        title,
    )
    .focus_selected(active)
}

const WHITE: Color = Color::WHITE;
fn pink() -> Color {
    rgb(0xec4899)
}
fn amber() -> Color {
    rgb(0xfbbf24)
}
fn muted() -> Color {
    rgb(0xa1a1aa)
}
fn rule() -> El {
    el().w_full().h(1.).fill(rgb(0x27272a))
}
fn heading(title: &str, size: f32) -> El {
    text(title).color(WHITE).font(
        TextStyle::new(size, 800.)
            .family(Family::Named("Bricolage Grotesque 96pt ExtraBold"))
            .tracking(-size * 0.03),
    )
}
fn label(title: impl Into<String>) -> El {
    text(title.into())
        .color(WHITE)
        .font(TextStyle::new(15., 600.))
}
fn note(title: impl Into<String>) -> El {
    text(title.into())
        .color(muted())
        .font(TextStyle::new(14., 450.))
}
fn small(title: impl Into<String>) -> El {
    text(title.into())
        .color(muted())
        .font(TextStyle::new(12., 500.))
}
fn button(content: El, name: &str) -> El {
    content
        .role("button")
        .label(name)
        .cursor(Cursor::Pointer)
        .focusable(true)
        .press_on_return()
        .focus_ring(2., 2., pink())
        .radius(8.)
        .hover_fill(rgb(0x202024))
}
fn meter(fraction: f32, color: Color, height: f32) -> El {
    row()
        .w_full()
        .h(height)
        .radius(height)
        .fill(rgb(0x27272a))
        .child(
            el().w_frac(fraction.clamp(0., 1.))
                .h(height)
                .radius(height)
                .fill(color),
        )
}
fn size(bytes: u64) -> String {
    let mut value = bytes as f64;
    for unit in ["B", "KB", "MB", "GB", "TB"] {
        if value < 1024. || unit == "TB" {
            return if unit == "B" {
                format!("{bytes} B")
            } else {
                format!("{value:.1} {unit}")
            };
        }
        value /= 1024.;
    }
    unreachable!()
}

fn action(title: &str, symbol: &'static rune::Icon) -> Button {
    Button::new(title)
        .variant(ButtonVariant::GhostMuted)
        .control_size(ControlSize::ExtraLarge)
        .icon(symbol)
}

// Static rows need focus targets too, so a remote can scroll past the first screen.
fn reading_row(content: El) -> El {
    content
        .role("listitem")
        .focusable(true)
        .focus_fill(rgb(0x202024))
}

const LIMIT: usize = 24;
fn list<T>(a: &Admin, k: &Kit, items: &[T], empty: &str, render: impl Fn(&T) -> El) -> El {
    if items.is_empty() {
        return note(empty);
    }
    let pages = items.len().div_ceil(LIMIT);
    let page = a.page.min(pages - 1);
    let mut body = col().w_full().role("list");
    for (i, item) in items.iter().skip(page * LIMIT).take(LIMIT).enumerate() {
        body = body
            .child(render(item).key(format!("admin-{}-{page}-{i}", a.tab.name())))
            .child(rule());
    }
    if pages > 1 {
        let page_button = |title: &str, symbol: &'static rune::Icon, target: usize| {
            action(title, symbol)
                .on_press(move |s: &mut AppState, tx: &mut rune::Tx| {
                    s.management.page = target;
                    tx.request_poll();
                    tx.scroll_to_instant("admin-page", 0., 0.);
                })
                .build(k)
        };
        let mut pager = row().w_full().pt(12.).center_y();
        if page > 0 {
            pager = pager.child(page_button("Previous", &icons::CHEVRON_LEFT, page - 1));
        }
        pager = pager
            .child(el().grow(1.))
            .child(small(format!("{} / {pages}", page + 1)))
            .child(el().grow(1.));
        if page + 1 < pages {
            pager = pager.child(page_button("Next", &icons::CHEVRON_RIGHT, page + 1));
        }
        body = body.child(pager);
    }
    body
}

fn link(a: &Admin, tab: Tab, wide: bool) -> El {
    let color = if a.tab == tab { WHITE } else { muted() };
    let mut line = row()
        .center_y()
        .gap(10.)
        .px(12.)
        .h(40.)
        .child(icon(tab.icon(), 16.).color(color))
        .child(note(tab.name()).color(color));
    let mut progress = None;
    if wide {
        line = line.w_full();
    }
    if tab == Tab::Downloads
        && let Read::Ready(data) = &a.downloads
        && !data.downloads.is_empty()
    {
        if wide {
            line = line.child(el().grow(1.));
            progress = data.progress();
        }
        line = line.child(small(data.downloads.len().to_string()).color(pink()));
    }
    if a.tab == tab {
        line = line.fill(rgb(0x202024));
    }
    let link = button(line, tab.name())
        .key(tab.name())
        .focus_selected(tab == a.tab)
        .on_press(move |s: &mut AppState, tx: &mut rune::Tx| {
            if s.management.tab != tab {
                select(s, tab);
                tx.scroll_to_instant("admin-page", 0., 0.);
            }
            tx.scroll_into_view(tab.name());
        });
    if let Some(fraction) = progress {
        col()
            .w_full()
            .child(link)
            .child(
                el().w_full()
                    .pl(38.)
                    .pr(12.)
                    .child(meter(fraction, pink(), 2.)),
            )
    } else {
        link
    }
}

fn navigation(a: &Admin, wide: bool, bottom: f32) -> El {
    if !wide {
        let mut links = row().px(10.).gap(4.).center_y();
        for tab in [
            Tab::System,
            Tab::Find,
            Tab::Downloads,
            Tab::History,
            Tab::Files,
            Tab::Videos,
            Tab::Users,
            Tab::Agents,
        ] {
            links = links.child(link(a, tab, false));
        }
        return row()
            .key("admin-tabs")
            .w_full()
            .h(54.)
            .scroll_x()
            .scroll_x_wheel(true)
            .scroll_margin(8.)
            .child(links);
    }
    let mut links = col().w_full().gap(12.).px(12.).pt(14.).pb(8.);
    for (title, tabs) in [
        ("Activity", &[Tab::Find, Tab::Downloads, Tab::History][..]),
        ("Library", &[Tab::Files, Tab::Videos]),
        ("Server", &[Tab::Users, Tab::Agents, Tab::System]),
    ] {
        let mut group = col().w_full().gap(2.).child(small(title).pl(12.).pb(2.));
        for tab in tabs {
            group = group.child(link(a, *tab, true));
        }
        links = links.child(group);
    }
    let mut nav = col().w(232.).h_full().pb(bottom + 12.).child(
        col()
            .grow(1.)
            .min_h(0.)
            .key("admin-rail")
            .scroll_margin(8.)
            .scroll(ScrollSpec::default())
            .child(links),
    );
    if let Read::Ready(storage) = &a.storage {
        nav = nav.child(el().w_full().pt(12.).px(24.).child(storage.view(true)));
    }
    nav
}

pub(crate) fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let (width, height) = cx.window_size();
    let [top, right, bottom, left] = cx.safe_area();
    let width = width - left - right;
    let edge = if width < 640. { 18. } else { 32. };
    let wide = width >= 900. && height - top - bottom >= 530.;
    let a = &s.management;
    let k = &cx.kit();
    let header = row().w_full().h(66.).px(edge).center_y().child(
        button(
            row()
                .h(44.)
                .gap(10.)
                .center_y()
                .child(icon(&icons::ARROW_LEFT, 20.).color(WHITE))
                .child(crate::brand()),
            "Back to library",
        )
        .on_press(leave),
    );
    let title_text = if a.tab == Tab::History {
        "Library activity"
    } else {
        a.tab.name()
    };
    let mut title = row()
        .w_full()
        .center_y()
        .pb(22.)
        .child(heading(title_text, if width < 640. { 30. } else { 36. }).shrink())
        .child(el().grow(1.));
    let account_tab = matches!(a.tab, Tab::Users | Tab::Agents);
    if !s.demo
        && (!account_tab
            || width >= 640.
            || matches!(
                (&a.users, &a.agents),
                (Read::Failed(_), _) | (_, Read::Failed(_))
            ))
    {
        title = title.child(
            action("Reload", &icons::REFRESH)
                .on_press(|s: &mut AppState, tx: &mut rune::Tx| {
                    let folder = std::mem::take(&mut s.management.folder);
                    let query = std::mem::take(&mut s.management.query);
                    select(s, s.management.tab);
                    s.management.folder = folder;
                    s.management.query = query;
                    tx.scroll_to_instant("admin-page", 0., 0.);
                })
                .build(k),
        );
    }
    let mut layer = vec![];
    if account_tab {
        title = title.child(accounts::primary(a, &dialog_kit(cx)));
    }
    let content = match a.tab {
        Tab::System => system::view(a, k),
        Tab::Users => accounts::users(s, k, width < 640.),
        Tab::Agents => accounts::agents(a, k),
        Tab::Find => find::view(s, cx, k, &mut layer),
        Tab::Downloads => activity::downloads(s, cx, k, &mut layer),
        Tab::History => activity::history(a, k),
        Tab::Files => files::view(a, k, width < 640.),
        Tab::Videos => videos::view(a, k),
    };
    let page = col()
        .key("admin-page")
        .grow(1.)
        .min_h(0.)
        .shrink()
        .scroll_margin(8.)
        .scroll(ScrollSpec::default())
        .child(
            col()
                .w_full()
                .max_w(1104.)
                .self_center()
                .px(if wide { 42. } else { edge })
                .pt(26.)
                .pb(40. + bottom.max(cx.keyboard_inset()))
                .child(title)
                .child(content),
        );
    let page = if a.tab == Tab::Videos
        && let Some(bar) = videos::bulk(a, k, width < 1080.)
    {
        col()
            .grow(1.)
            .min_h(0.)
            .shrink()
            .child(page.w_full())
            .child(rule())
            .child(
                bar.max_w(1104.)
                    .self_center()
                    .px(if wide { 42. } else { edge })
                    .pt(6.)
                    .pb(6. + bottom),
            )
    } else {
        page
    };
    let nav = navigation(a, wide, bottom);
    let root = col()
        .key("admin")
        .w_full()
        .h_full()
        .fill(Color::BLACK)
        .pt(top)
        .pl(left)
        .pr(right)
        .directional_focus()
        .child(
            header
                .child(rune::el().grow(1.))
                .child(notifications::bell(s))
                .child(crate::party_ui::trigger(s, false)),
        )
        .child(rule());
    let root = if wide {
        root.child(
            row()
                .w_full()
                .min_h(0.)
                .grow(1.)
                .child(nav)
                .child(el().w(1.).h_full().fill(rgb(0x27272a)))
                .child(page),
        )
    } else {
        root.child(nav).child(rule()).child(page.w_full())
    };
    root.children(layer)
}
