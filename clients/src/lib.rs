mod admin;
#[cfg(target_os = "android")]
mod android;
mod anilist;
mod auth;
mod library;
mod model;
mod party;
mod party_ui;
mod platform;
mod player;
mod profile;
mod route;
#[cfg(target_arch = "wasm32")]
mod web;

use auth::sign_out;
use model::*;
use nako_rune_ui::{ThemePref, nako_theme, theme::rgb};
#[cfg(target_os = "android")]
use platform::response;
use platform::{request, send, surface, update};
use rune::{AppSpec, Cx, El, Key, KeyEvent, TextStyle, Tx, row, text};
use rune_kit::KitCx;

impl nako_rune_ui::modal::ModalHost for AppState {
    fn close_modal(&mut self) {
        if !anilist::back(self) && !admin::dismiss(self) && !admin::files::dismiss(self) {
            admin::dismiss_media(self);
        }
    }
}

fn brand() -> El {
    let font = TextStyle::new(26., 900.).family(rune::Family::Named("Noto Sans JP Black"));
    row()
        .h(32.)
        .center_y()
        .child(text("ナ").font(font.clone()).color(rgb(0xec4899)))
        .child(text("ニメ").font(font).color(rgb(0xfafafa)))
}

#[cfg(any(target_os = "android", target_arch = "wasm32"))]
fn event(json: &str) {
    #[cfg(target_arch = "wasm32")]
    if route::event(json) {
        return;
    }
    let json = json.to_owned();
    if let Ok(value) = serde_json::from_str::<serde_json::Value>(&json) {
        if let Some(hidden) = value["hidden"].as_bool() {
            update(move |s| library::visibility(s, hidden));
            return;
        }
        #[cfg(target_os = "android")]
        if let Some(init) = value.get("androidInit") {
            let origin = init["origin"].as_str().map(str::to_owned);
            let has_session = init["hasSession"].as_bool().unwrap_or(false);
            let device_code = init["deviceCode"].as_str().map(str::to_owned);
            let television = init["television"].as_bool().unwrap_or(false);
            update(move |s| auth::init(s, origin, has_session, device_code, television));
            return;
        }
        #[cfg(target_os = "android")]
        if let Some(code) = value["deviceLink"].as_str() {
            let code = code.to_owned();
            update(move |s| auth::device_link(s, code));
            return;
        }
        #[cfg(target_os = "android")]
        if let Some(url) = value["pairingReady"]["url"].as_str() {
            let url = url.to_owned();
            update(move |s| auth::pairing_ready(s, url));
            return;
        }
        #[cfg(target_os = "android")]
        if let Some(complete) = value.get("pairingComplete")
            && let (Some(origin), Some(device_code), Some(user_code)) = (
                complete["origin"].as_str(),
                complete["deviceCode"].as_str(),
                complete["userCode"].as_str(),
            )
        {
            let origin = origin.to_owned();
            let device_code = device_code.to_owned();
            let user_code = user_code.to_owned();
            let interval = complete["interval"].as_f64().unwrap_or(2.);
            update(move |s| auth::pairing_complete(s, origin, device_code, user_code, interval));
            return;
        }
        #[cfg(target_os = "android")]
        if let Some(message) = value["pairingError"].as_str() {
            let message = message.to_owned();
            update(move |s| auth::pairing_error(s, message));
            return;
        }
        #[cfg(target_arch = "wasm32")]
        if value["uploadEvent"]["kind"] == "subtitle" {
            update(move |s| admin::videos::handle_upload_event(s, &value["uploadEvent"]));
            return;
        }
    }
    if let Ok(reply) = serde_json::from_str::<party_ui::CopyResult>(&json) {
        update(move |s| party_ui::copied(s, reply));
    } else if let Ok(reply) = serde_json::from_str::<admin::accounts::CopyResult>(&json) {
        update(move |s| admin::accounts::copied(s, reply));
    } else {
        #[cfg(target_arch = "wasm32")]
        if let Ok(event) = serde_json::from_str::<admin::UploadEvent>(&json) {
            update(move |s| admin::handle_upload_event(s, event));
            return;
        }
        update(move |s| player::event(s, &json));
    }
}
#[cfg(target_arch = "wasm32")]
fn back() {
    update(|s| {
        navigate_back(s);
    });
}
fn open_profile(s: &mut AppState) {
    anilist::invalidate(s);
    s.profile = true;
    if s.demo {
        profile::scene(s);
    } else {
        profile::load(s);
    }
}
fn open_admin(s: &mut AppState) {
    if s.user.as_ref().is_some_and(|u| u.is_admin) {
        s.admin = true;
        admin::load(s);
    }
}
fn navigate_back(s: &mut AppState) -> bool {
    if anilist::back(s) || admin::dismiss(s) || admin::files::dismiss(s) {
        return true;
    }
    if s.party.open {
        party_ui::dismiss(s);
    } else if s.player.is_some() {
        player::back(s);
    } else if s.route.forbidden {
        s.route.forbidden = false;
    } else if s.route.device.is_some() && s.user.is_some() {
        profile::Profile::close_tv(s);
    } else if s.profile {
        profile::back(s);
    } else if s.admin {
        admin::back(s);
    } else if s.user.is_some() {
        return library::back(s);
    } else {
        return auth::back(s);
    }
    true
}
fn remote_key(s: &mut AppState, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if !s.television || !ev.mods.is_empty() {
        return false;
    }
    let forward = match ev.key {
        Key::Down | Key::Right => true,
        Key::Up | Key::Left => false,
        _ => return false,
    };
    let horizontal = matches!(ev.key, Key::Left | Key::Right);
    let input = tx.focused() == Some("input");
    // Search owns its result navigation. Leave caret motion and the score grid
    // to their controls, including the grid's exits into the header and footer.
    if tx.focus_within("search") || (horizontal && input) || tx.focus_within("score-grid") {
        return false;
    }
    // Rune isolates {key}-dialog panels from the page's directional focus.
    // Scoped tab stops reveal each target and clamp at the ends without wrapping.
    let field = !horizontal && (input || tx.focus_within("audio-language"));
    let Some(scope) = tx.focused_path().and_then(|path| {
        path.rsplit('/').find(|key| {
            key.ends_with("-dialog")
                || (field && matches!(*key, "auth" | "show" | "profile" | "admin" | "party-list"))
        })
    }) else {
        return false;
    };
    if forward {
        tx.focus_next_in(scope.to_owned(), true);
    } else {
        tx.focus_previous_in(scope.to_owned(), true);
    }
    true
}
fn key(s: &mut AppState, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if matches!(ev.key, Key::Escape | Key::BrowserBack) {
        return navigate_back(s);
    }
    !anilist::prompt_open(s) && !s.party.open && s.player.is_some() && player::key(s, ev, tx)
}
fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    if s.television {
        cx.press_on_return();
    }
    thread_local! { static KIT:rune_kit::KitTheme=nako_theme(ThemePref::Dark); }
    KIT.with(|kit| {
        cx.with_kit(kit, |cx| {
            let page = if s.user.is_none() {
                auth::view(s, cx)
            } else if s.route.forbidden {
                auth::forbidden(cx)
            } else if s.route.device.is_some() {
                profile::Profile::tv_page(s, cx)
            } else if s.player.is_some() {
                player::view(s, cx)
            } else if s.profile {
                profile::view(s, cx)
            } else if s.admin && s.user.as_ref().is_some_and(|u| u.is_admin) {
                admin::view(s, cx)
            } else {
                library::view(s, cx)
            };
            let page = admin::files::overlay(s, cx, page);
            if anilist::prompt_open(s) {
                anilist::prompt(s, cx, page)
            } else if s.party.open && s.user.is_some() {
                rune::el()
                    .w_full()
                    .h_full()
                    .child(page.inert())
                    .child(party_ui::view(s, cx))
            } else {
                admin::overlays(s, cx, page)
            }
        })
    })
}
fn demo(s: &mut AppState, show: bool) {
    s.demo = true;
    s.user = Some(User {
        id: 1,
        username: "Mika".into(),
        is_admin: true,
        ..Default::default()
    });
    library::scene(s, show);
}
fn sample(s: &mut AppState) {
    if s.auth.pending {
        return;
    }
    *s = AppState {
        sample: true,
        television: s.television,
        next_id: s.next_id,
        ..Default::default()
    };
    demo(s, false);
    for progress in s.progress.values_mut() {
        progress.duration = 60.;
        progress.position = if progress.completed { 60. } else { 32. };
    }
}
#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen(start))]
pub fn start() {
    #[cfg(target_arch = "wasm32")]
    let initial = route::initial();
    rune::text::add_font(&include_bytes!("../assets/geist.ttf")[..]);
    rune::text::add_font(&include_bytes!("../assets/bricolage-grotesque.ttf")[..]);
    rune::text::add_font(&include_bytes!("../assets/noto-nanime.ttf")[..]);
    rune::text::choose_families("Geist", "ui-monospace");
    let spec = AppSpec::<AppState> {
        scenes: &[
            ("login", |s| s.demo = true),
            ("login-qr", |s| auth::qr_scene(s, false)),
            ("login-pair", |s| auth::qr_scene(s, true)),
            ("setup-invite", |s| auth::setup_scene(s, false)),
            ("setup-reset", |s| auth::setup_scene(s, true)),
            ("link-device", |s| {
                demo(s, false);
                profile::Profile::open_tv(s, "ACDEFGHJ");
            }),
            ("library", |s| demo(s, false)),
            ("watching", |s| {
                demo(s, false);
                library::watching_scene(s);
            }),
            ("show", |s| demo(s, true)),
            ("show-anilist", |s| anilist::scene(s, false)),
            ("completion-prompt", |s| anilist::scene(s, true)),
            ("season-two", |s| {
                demo(s, true);
                library::season_two(s);
            }),
            ("profile", |s| {
                demo(s, false);
                open_profile(s);
            }),
            ("playback", |s| {
                demo(s, false);
                profile::playback_scene(s);
            }),
            ("admin-users", admin::users_scene),
            ("admin-invite", admin::invite_scene),
            ("admin-agents", admin::agents_scene),
            ("admin-match", admin::match_scene),
            ("admin-notifications", admin::notifications_scene),
            ("admin", |s| {
                demo(s, false);
                open_admin(s);
            }),
            ("admin-find", |s| admin::find_scene(s, false, false)),
            ("admin-find-detail", |s| admin::find_scene(s, true, false)),
            ("admin-source-settings", |s| {
                admin::find_scene(s, false, true)
            }),
            ("admin-downloads", |s| admin::download_scene(s, false)),
            ("admin-download-remove", |s| admin::download_scene(s, true)),
            ("admin-files", |s| admin::editing_scene(s, "admin-files")),
            ("admin-videos", |s| admin::editing_scene(s, "admin-videos")),
            ("admin-prune", |s| admin::editing_scene(s, "admin-prune")),
            ("admin-delete-video", |s| {
                admin::editing_scene(s, "admin-delete-video")
            }),
            ("party-start", |s| {
                demo(s, false);
                s.party.open = true;
            }),
            ("party", |s| {
                demo(s, true);
                player::scene(s);
                party::scene(s);
            }),
            ("party-guest", |s| {
                demo(s, true);
                player::scene(s);
                party::guest_scene(s);
            }),
            ("party-leave", |s| {
                demo(s, true);
                player::scene(s);
                party::scene(s);
                s.party.confirm = true;
            }),
            ("episodes", |s| {
                demo(s, true);
                player::episodes_scene(s);
            }),
            ("paused", |s| {
                demo(s, true);
                player::paused_scene(s);
            }),
            ("player", |s| {
                demo(s, true);
                player::scene(s);
            }),
        ],
        on_key: Some(key),
        poll: Some(|s, now, tx| {
            library::poll(s, now, tx);
            admin::poll(s, now, tx);
            player::progress::poll(s, tx);
            let changed = party::poll(s, tx);
            let redraw = if s.player.is_some() {
                player::poll(s, now, tx)
            } else {
                auth::poll(s, now, tx)
            };
            #[cfg(target_arch = "wasm32")]
            let changed = route::poll(s) || changed;
            changed || redraw
        }),
        ..AppSpec::new("Nanime", (1280., 800.), AppState::default, view)
    };
    let app = nako_rune_ui::input_app(spec)
        .on_key_capture(remote_key)
        .media_keys()
        .window_options(
            rune::WindowOptions::default()
                .transparent(cfg!(any(target_arch = "wasm32", target_os = "android"))),
        );
    #[cfg(any(target_arch = "wasm32", target_os = "android"))]
    let app = {
        let mut starting = true;
        app.on_frame_drawn(move |rt| {
            if starting && !rt.state.auth.pending && !library::loading(&rt.state) {
                starting = false;
                #[cfg(target_os = "android")]
                send(serde_json::json!({"op": "ready"}));
                #[cfg(target_arch = "wasm32")]
                if let Some(status) = web_sys::window()
                    .and_then(|w| w.document())
                    .and_then(|doc| doc.get_element_by_id("status"))
                {
                    let _ = status.set_attribute("data-ready", "");
                }
            }
        })
    };
    #[cfg(target_arch = "wasm32")]
    player::progress::listen();
    platform::clear();
    *platform::HANDLE.lock().unwrap() = Some(app.handle());
    #[cfg(target_arch = "wasm32")]
    update(move |s| route::start(s, initial));
    app.run();
}
rune::android_main!(start);
