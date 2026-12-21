use crate::{AppState, User, brand, library, platform, request};
use nako_rune_ui::TextInput;
use nako_rune_ui::theme::rgb;
use rune::{
    Autofill, Cx, El, Family, Pixels, ScrollSpec, TextEdit, TextStyle, Tx, col, el, row, text,
};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit, KitCx};
use serde::Deserialize;
use serde_json::json;

#[derive(Default)]
pub(crate) struct Auth {
    origin: TextEdit,
    username: TextEdit,
    password: TextEdit,
    confirmation: TextEdit,
    code: TextEdit,
    mode: Mode,
    anilist: bool,
    pub(crate) pending: bool,
    pub(crate) error: String,
    link: Option<Link>,
    pairing: Option<Pairing>,
}
#[derive(Default, PartialEq)]
enum Mode {
    #[default]
    Login,
    Manual,
    Retry,
    Invite,
    Reset,
}

impl Auth {
    fn clear_secrets(&mut self) {
        self.password = TextEdit::default().secure();
        self.confirmation = TextEdit::default().secure();
        self.code = TextEdit::default().secure();
    }

    pub(crate) fn invite(&mut self, username: &str, token: &str, reset: bool) {
        self.mode = if reset { Mode::Reset } else { Mode::Invite };
        self.username = TextEdit::new(username);
        self.code = TextEdit::new(token).secure();
    }

    fn linked(&self) -> bool {
        matches!(self.mode, Mode::Invite | Mode::Reset)
    }
}

pub(crate) fn setup_scene(s: &mut AppState, reset: bool) {
    s.demo = true;
    s.auth.invite("Mika", "", reset);
}

pub(crate) fn qr_scene(s: &mut AppState, local: bool) {
    s.demo = true;
    s.television = true;
    if local {
        s.auth.pairing = Some(Pairing {
            qr: qr("http://192.168.1.50:43210/pair?token=sample-token-123456"),
        });
    } else {
        let origin = "https://anime.example.com";
        let code = "ACDEFGHJ";
        s.auth.origin = TextEdit::new(origin);
        s.auth.link = Some(Link {
            codes: Codes {
                device_code: String::new(),
                user_code: code.into(),
                interval: 2.,
            },
            qr: qr(&format!("{origin}/link?code={code}")),
            next: 0.,
        });
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Codes {
    device_code: String,
    user_code: String,
    interval: f64,
}
struct Link {
    codes: Codes,
    qr: Option<Pixels>,
    next: f64,
}
struct Pairing {
    qr: Option<Pixels>,
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn restore(s: &mut AppState) {
    s.auth.origin = TextEdit::new(
        web_sys::window()
            .unwrap()
            .location()
            .origin()
            .unwrap_or_default(),
    );
    // A setup link takes priority even when the browser has a live session.
    // Cancel checks that session again without signing the current user out.
    if s.auth.linked() || s.demo {
        return;
    }
    s.auth.pending = true;
    request("GET", "/api/auth/me", None, |s, status, bytes| {
        s.auth.pending = false;
        if status == 200
            && let Ok(user) = serde_json::from_slice::<User>(&bytes)
        {
            enter(s, user);
        } else {
            request(
                "GET",
                "/api/auth/anilist/config",
                None,
                |s, status, bytes| {
                    if status == 200 && s.user.is_none() && !s.demo {
                        s.auth.anilist = serde_json::from_slice::<serde_json::Value>(&bytes)
                            .is_ok_and(|v| v["enabled"] == true);
                    }
                },
            );
        }
    });
}
#[cfg(target_os = "android")]
pub(crate) fn init(
    s: &mut AppState,
    origin: Option<String>,
    has_session: bool,
    device_code: Option<String>,
    television: bool,
) {
    s.television = television;
    if let Some(origin) = origin {
        s.auth.origin = TextEdit::new(&origin);
    }
    if let Some(code) = device_code {
        s.route.device = Some(code);
    }
    if s.demo || s.user.is_some() || s.auth.pending {
        return;
    }
    if !has_session {
        if television && s.route.device.is_none() {
            device(s);
        }
        return;
    }
    s.auth.pending = true;
    request("GET", "/api/auth/me", None, |s, status, bytes| {
        s.auth.pending = false;
        if status == 200 {
            if let Ok(user) = serde_json::from_slice::<User>(&bytes) {
                enter(s, user);
            } else if serde_json::from_slice::<serde_json::Value>(&bytes)
                .is_ok_and(|value| value.is_null())
            {
                crate::send(json!({"op": "clearSession"}));
                if s.television && s.route.device.is_none() {
                    device(s);
                }
            }
        } else if status == 401 || status == 403 {
            crate::send(json!({"op": "clearSession"}));
            if s.television && s.route.device.is_none() {
                device(s);
            }
        } else {
            s.auth.error = "Could not reach your server. Check your connection.".into();
        }
    });
}
#[cfg(target_os = "android")]
pub(crate) fn device_link(s: &mut AppState, code: String) {
    if s.user.is_some() && !s.demo {
        crate::player::close(s);
        crate::profile::Profile::open_tv(s, &code);
    } else {
        s.route.device = Some(code);
    }
}
#[cfg(target_os = "android")]
pub(crate) fn pairing_ready(s: &mut AppState, url: String) {
    if s.user.is_some() || s.demo || s.auth.pairing.is_none() {
        return;
    }
    s.auth.pairing = Some(Pairing { qr: qr(&url) });
}
#[cfg(target_os = "android")]
pub(crate) fn pairing_complete(
    s: &mut AppState,
    origin: String,
    device_code: String,
    user_code: String,
    interval: f64,
) {
    if s.user.is_some() || s.demo {
        return;
    }
    s.auth.origin = TextEdit::new(&origin);
    s.auth.pairing = None;
    s.auth.pending = false;
    s.auth.error.clear();
    let url = format!("{origin}/link?code={user_code}");
    s.auth.link = Some(Link {
        codes: Codes {
            device_code,
            user_code,
            interval,
        },
        qr: qr(&url),
        next: 0.,
    });
}
#[cfg(target_os = "android")]
pub(crate) fn pairing_error(s: &mut AppState, message: String) {
    if s.user.is_some() && !s.demo {
        crate::player::close(s);
        crate::profile::Profile::open_tv_error(s, message);
    } else {
        s.auth.pairing = None;
        s.auth.error = message;
    }
}
fn stop_pairing(s: &mut AppState) {
    if s.auth.pairing.take().is_some() {
        #[cfg(target_os = "android")]
        crate::send(json!({"op": "stopPairing"}));
    }
}
fn enter(s: &mut AppState, user: User) {
    stop_pairing(s);
    s.origin = s.auth.origin.text.clone();
    s.auth = Auth::default();
    s.user = Some(user);
    library::load(s);
    crate::party::enter(s);
    #[cfg(target_os = "android")]
    if let Some(code) = s.route.device.clone() {
        crate::profile::Profile::open_tv(s, &code);
    }
}
pub(crate) fn sign_out(s: &mut AppState) {
    if s.auth.pending {
        return;
    }
    if s.demo {
        return logged_out(s);
    }
    if s.party.active() {
        crate::party::leave(s);
    }
    s.auth.pending = true;
    request("POST", "/api/auth/logout", None, |s, status, _| {
        if (200..300).contains(&status) || status == 401 {
            logged_out(s);
        } else {
            s.auth.pending = false;
            s.profile = true;
            s.auth.error = "Could not sign out. Try again.".into();
        }
    });
}
fn logged_out(s: &mut AppState) {
    stop_pairing(s);
    let television = s.television;
    #[cfg(target_os = "android")]
    let previous_origin = if s.origin.is_empty() {
        s.auth.origin.text.clone()
    } else {
        s.origin.clone()
    };
    platform::clear();
    *s = AppState {
        next_id: s.next_id,
        television,
        ..Default::default()
    };
    #[cfg(target_os = "android")]
    {
        if !previous_origin.is_empty() {
            s.auth.origin = TextEdit::new(&previous_origin);
        }
        crate::send(json!({"op": "clearSession"}));
        if s.television {
            device(s);
        }
    }
    #[cfg(target_arch = "wasm32")]
    {
        crate::route::login(s);
        restore(s);
    }
}

fn begin(s: &mut AppState) -> bool {
    let a = &mut s.auth;
    if a.pending || s.demo || a.link.is_some() || a.pairing.is_some() || s.user.is_some() {
        return false;
    }
    a.error.clear();
    #[cfg(target_os = "android")]
    {
        let raw = a.origin.text.trim().trim_end_matches('/');
        let with_scheme = if raw.is_empty() || raw.contains("://") {
            raw.to_owned()
        } else {
            format!("https://{raw}")
        };
        let Ok(url) = url::Url::parse(&with_scheme) else {
            a.error = "Enter a server address like https://anime.example.com".into();
            return false;
        };
        if !matches!(url.scheme(), "http" | "https")
            || url.host_str().is_none()
            || url.path() != "/"
            || url.query().is_some()
            || url.fragment().is_some()
            || url.password().is_some()
            || !url.username().is_empty()
        {
            a.error = "Enter a server address without a path.".into();
            return false;
        }
        let origin = url.origin().ascii_serialization();
        a.origin = TextEdit::new(&origin);
        crate::send(json!({"op":"origin","url":origin}));
    }
    a.pending = true;
    true
}
fn submit(s: &mut AppState) {
    let a = &mut s.auth;
    if a.pending || s.demo || a.link.is_some() || a.pairing.is_some() || s.user.is_some() {
        return;
    }
    let setup = a.mode != Mode::Login;
    let error = if a.username.text.trim().is_empty() {
        Some("Enter your username.")
    } else if setup && a.code.text.trim().is_empty() {
        Some("Enter your one-time setup code.")
    } else if setup && !(15..=256).contains(&a.password.text.encode_utf16().count()) {
        Some("Use 15 to 256 characters for your password.")
    } else if setup && a.password.text != a.confirmation.text {
        Some("Passwords do not match.")
    } else {
        None
    };
    if let Some(reason) = error {
        a.error = reason.into();
        return;
    }
    if !begin(s) {
        return;
    }
    let a = &mut s.auth;
    let mut credentials = json!({"username":a.username.text.trim(),"password":a.password.text});
    let path = if setup {
        credentials["setupToken"] = json!(a.code.text.trim());
        "/api/auth/setup"
    } else {
        "/api/auth/login"
    };
    a.clear_secrets();
    request("POST", path, Some(credentials), move |s, status, bytes| {
        s.auth.pending = false;
        if status == 200
            && let Ok(user) = serde_json::from_slice(&bytes)
        {
            return enter(s, user);
        }
        if s.auth.linked() {
            // The token has been discarded. Allow a new code to be entered.
            s.auth.mode = Mode::Retry;
        }
        s.auth.error = match status {
            401 | 409 if setup => {
                "This link is invalid or already used. Sign in or ask for a new link."
            }
            400 if setup => "Check your username, setup code and password.",
            401 | 400 => "Check your username and password.",
            429 => "Too many attempts. Try again later.",
            _ if setup => "Could not set your password. Reopen the link or enter the code again.",
            _ => "Could not sign in. Check your connection.",
        }
        .into();
    });
}

fn toggle_setup(s: &mut AppState) {
    let a = &mut s.auth;
    if a.pending {
        return;
    }
    a.clear_secrets();
    a.error.clear();
    if a.mode == Mode::Login {
        a.mode = Mode::Manual;
    } else {
        let linked = a.linked() || a.mode == Mode::Retry;
        a.mode = Mode::Login;
        if linked {
            a.username = TextEdit::default();
            #[cfg(target_arch = "wasm32")]
            restore(s);
        }
    }
}
fn qr(url: &str) -> Option<Pixels> {
    let code = qrcode::QrCode::new(url).ok()?;
    let width = code.width();
    let scale = 8;
    let side = (width + 8) * scale;
    let mut bytes = vec![255; side * side * 4];
    for (i, color) in code.to_colors().iter().enumerate() {
        if *color == qrcode::Color::Dark {
            let x = (4 + i % width) * scale;
            let y = (4 + i / width) * scale;
            for row in y..y + scale {
                for col in x..x + scale {
                    let offset = (row * side + col) * 4;
                    bytes[offset..offset + 3].fill(0);
                }
            }
        }
    }
    Some(Pixels::from_rgba(side as u32, side as u32, bytes))
}
fn format_code(code: &str) -> String {
    if code.len() == 8 && code.is_ascii() {
        format!("{}-{}", &code[..4], &code[4..])
    } else {
        code.to_owned()
    }
}
fn device(s: &mut AppState) {
    #[cfg(target_os = "android")]
    if s.auth.origin.text.trim().is_empty() {
        let a = &mut s.auth;
        if a.pending || s.demo || a.link.is_some() || a.pairing.is_some() || s.user.is_some() {
            return;
        }
        a.error.clear();
        a.password = TextEdit::default().secure();
        a.pairing = Some(Pairing { qr: None });
        crate::send(json!({"op": "startPairing"}));
        return;
    }
    if !begin(s) {
        return;
    }
    s.auth.password = TextEdit::default().secure();
    request("POST", "/api/auth/device", None, |s, status, bytes| {
        s.auth.pending = false;
        if status == 200
            && let Ok(codes) = serde_json::from_slice::<Codes>(&bytes)
        {
            let url = format!("{}/link?code={}", s.auth.origin.text, codes.user_code);
            s.auth.link = Some(Link {
                codes,
                qr: qr(&url),
                next: 0.,
            });
        } else {
            s.auth.error = "Could not get a sign-in code.".into();
        }
    });
}
pub(crate) fn poll(s: &mut AppState, now: f64, tx: &mut Tx) -> bool {
    let Some(link) = s.auth.link.as_mut() else {
        return false;
    };
    if s.demo || s.auth.pending {
        return false;
    }
    if now < link.next {
        tx.wake_at(link.next);
        return false;
    }
    link.next = now + link.codes.interval.max(2.);
    s.auth.pending = true;
    let body = json!({"deviceCode":link.codes.device_code});
    request(
        "POST",
        "/api/auth/device/poll",
        Some(body),
        |s, _, bytes| {
            s.auth.pending = false;
            if s.auth.link.is_none() {
                return;
            }
            let reply = serde_json::from_slice::<serde_json::Value>(&bytes).unwrap_or_default();
            match reply["status"].as_str() {
                Some("approved") => {
                    if let Ok(user) = serde_json::from_value(reply["user"].clone()) {
                        enter(s, user)
                    }
                }
                Some("expired") => {
                    s.auth.link = None;
                    s.auth.error = "Code expired. Get a new code.".into();
                }
                _ => {}
            }
        },
    );
    false
}
pub(crate) fn back(s: &mut AppState) -> bool {
    if s.auth.mode != Mode::Login {
        toggle_setup(s);
        return true;
    }
    if s.auth.pairing.is_some() {
        stop_pairing(s);
        return true;
    }
    if s.auth.link.is_none() {
        return false;
    }
    s.auth.link = None;
    true
}
fn field(
    label: &str,
    edit: &TextEdit,
    select: fn(&mut AppState) -> &mut TextEdit,
    autofill: Autofill,
    pending: bool,
    k: &Kit,
) -> El {
    let input = TextInput::new(label, edit)
        .height(42.)
        .read_only(pending)
        .width(None)
        .label(label)
        .placeholder(label)
        .autofill(autofill)
        .on_edit(select);
    match autofill {
        Autofill::CurrentPassword | Autofill::NewPassword => {
            input.secure().on_submit(|s: &mut AppState, _| submit(s))
        }
        Autofill::OneTimeCode => input.secure(),
        _ => input,
    }
    .build(k)
}
fn action(label: &str, primary: bool, press: fn(&mut AppState), k: &Kit) -> El {
    Button::new(label)
        .control_size(ControlSize::ExtraLarge)
        .variant(if primary {
            ButtonVariant::Submit
        } else {
            ButtonVariant::GhostMuted
        })
        .on_press(press)
        .build(k)
        .w_full()
}
pub(crate) fn screen(form: El, cx: &Cx<AppState>) -> El {
    let [top, _, bottom, _] = cx.safe_area();
    col()
        .key("auth")
        .scroll_margin(12.)
        .w_full()
        .h_full()
        .scroll(ScrollSpec::default())
        .fill(rgb(0))
        .directional_focus()
        .child(
            col()
                .w_full()
                .grow(1.)
                .px(24.)
                .pt(24. + top)
                .pb(24. + bottom.max(cx.keyboard_inset()))
                .center()
                .child(form),
        )
}
pub(crate) fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let k = &cx.kit();
    let a = &s.auth;
    let wide = cx.window_size().0 >= 600.;
    let use_password = Button::new("Use password")
        .control_size(ControlSize::ExtraLarge)
        .variant(ButtonVariant::GhostMuted)
        .on_press(|s: &mut AppState| {
            back(s);
        })
        .build(k);
    let use_password = if wide {
        row().child(use_password)
    } else {
        use_password.w_full()
    };
    if let Some(link) = &a.link {
        let host = a
            .origin
            .text
            .trim_start_matches("https://")
            .trim_start_matches("http://");
        let details = col()
            .gap(12.)
            .max_w(380.)
            .child(
                text("Sign in with QR code")
                    .font(
                        TextStyle::new(28., 800.)
                            .family(Family::Named("Bricolage Grotesque 96pt ExtraBold"))
                            .tracking(-0.8),
                    )
                    .color(rgb(0xfafafa))
                    .wrap(),
            )
            .child(
                text(format!(
                    "Scan with your phone, or go to {host}/link and enter"
                ))
                .color(rgb(0xadadb7))
                .wrap(),
            )
            .child(
                text(format_code(&link.codes.user_code))
                    .font(TextStyle::new(30., 700.).tracking(2.))
                    .color(rgb(0xec4899)),
            )
            .child(use_password);
        return qr_screen(link.qr.as_ref(), details, &a.error, cx);
    }
    if let Some(pairing) = &a.pairing {
        let details = col()
            .gap(12.)
            .max_w(380.)
            .child(
                text("Sign in with QR code")
                    .font(
                        TextStyle::new(28., 800.)
                            .family(Family::Named("Bricolage Grotesque 96pt ExtraBold"))
                            .tracking(-0.8),
                    )
                    .color(rgb(0xfafafa))
                    .wrap(),
            )
            .child(
                text(if pairing.qr.is_some() {
                    "Scan with a signed-in phone on the same Wi-Fi to send your server and sign in."
                } else {
                    "Preparing QR code…"
                })
                .color(rgb(0xadadb7))
                .wrap(),
            )
            .child(use_password);
        return qr_screen(pairing.qr.as_ref(), details, &a.error, cx);
    }
    let mut form = col().w_full().max_w(344.).gap(14.).child(brand());
    form = credentials(s, form, k);
    if !a.error.is_empty() {
        form = form.child(text(&a.error).color(rgb(0xfb7185)).wrap());
    }
    screen(form, cx)
}

fn qr_screen(qr: Option<&Pixels>, details: El, error: &str, cx: &Cx<AppState>) -> El {
    let wide = cx.window_size().0 >= 600.;
    let side = if wide { 208. } else { 196. };
    let code_box = match qr {
        Some(pixels) => el().pixels(pixels).w(side).h(side).radius(12.),
        None => el().w(side).h(side).radius(12.).fill(rgb(0x18181b)),
    };
    let mut form = col().gap(20.).child(brand());
    if wide {
        form = form
            .max_w(680.)
            .child(row().gap(32.).center_y().child(code_box).child(details));
    } else {
        form = form
            .w_full()
            .max_w(344.)
            .child(code_box.self_center())
            .child(details);
    }
    if !error.is_empty() {
        form = form.child(text(error).color(rgb(0xfb7185)).wrap());
    }
    screen(form, cx)
}

fn credentials(s: &AppState, mut form: El, k: &Kit) -> El {
    let a = &s.auth;
    let setup = a.mode != Mode::Login;
    let prompt = match a.mode {
        Mode::Login if s.route.device.is_some() => "Sign in to connect your device",
        Mode::Login => "Sign in to continue",
        Mode::Reset => "Choose a new password for your account.",
        _ => "Set a password to activate your account.",
    };
    form = form.child(text(prompt).color(rgb(0xadadb7)).wrap());
    #[cfg(target_arch = "wasm32")]
    if !setup && let Some(intent) = &s.route.intent {
        let intent = intent.clone();
        form = form.child(
            Button::new("Open in the Nanime app")
                .control_size(ControlSize::ExtraLarge)
                .variant(ButtonVariant::Submit)
                .on_press(move |_: &mut AppState| {
                    if let Some(window) = web_sys::window() {
                        let _ = window.location().assign(&intent);
                    }
                })
                .build(k)
                .w_full(),
        );
    }
    #[cfg(target_os = "android")]
    {
        form = form.child(field(
            "Server address",
            &a.origin,
            |s| &mut s.auth.origin,
            Autofill::Off,
            a.pending,
            k,
        ));
    }
    form = form.child(field(
        "Username",
        &a.username,
        |s| &mut s.auth.username,
        Autofill::Username,
        a.pending || a.linked(),
        k,
    ));
    if matches!(a.mode, Mode::Manual | Mode::Retry) {
        form = form.child(field(
            "One-time setup code",
            &a.code,
            |s| &mut s.auth.code,
            Autofill::OneTimeCode,
            a.pending,
            k,
        ));
    }
    form = form.child(field(
        if setup { "Create password" } else { "Password" },
        &a.password,
        |s| &mut s.auth.password,
        if setup {
            Autofill::NewPassword
        } else {
            Autofill::CurrentPassword
        },
        a.pending,
        k,
    ));
    if setup {
        form = form
            .child(
                text("Use at least 15 characters.")
                    .font(TextStyle::new(13., 450.))
                    .color(rgb(0xadadb7)),
            )
            .child(field(
                "Confirm password",
                &a.confirmation,
                |s| &mut s.auth.confirmation,
                Autofill::NewPassword,
                a.pending,
                k,
            ));
    }
    let label = match a.mode {
        _ if a.pending => "Please wait…",
        Mode::Login => "Sign in",
        Mode::Reset => "Reset password",
        _ => "Activate account",
    };
    form = form.child(action(label, true, submit, k));
    if setup {
        return form.child(action("Back to sign in", false, toggle_setup, k));
    }
    if a.anilist && !cfg!(target_os = "android") {
        form = form.child(
            Button::new("Sign in with AniList")
                .control_size(ControlSize::ExtraLarge)
                .disabled(a.pending)
                .on_press(|s: &mut AppState, tx: &mut Tx| {
                    if !s.demo && !s.auth.pending {
                        #[cfg(target_arch = "wasm32")]
                        crate::route::remember(s);
                        let _ = tx.open_url_same_tab("/api/auth/anilist/start");
                    }
                })
                .build(k)
                .w_full(),
        );
    }
    form = form
        .child(action("Sign in with QR code", false, device, k))
        .child(action(
            "Activate a provisioned account",
            false,
            toggle_setup,
            k,
        ));
    if cfg!(debug_assertions) || s.route.sample {
        form = form.child(action("Try the sample library", false, crate::sample, k));
    }
    form
}

pub(crate) fn forbidden(cx: &mut Cx<AppState>) -> El {
    let form = col()
        .w_full()
        .max_w(344.)
        .gap(20.)
        .child(brand())
        .child(
            text("Administrator access required")
                .color(rgb(0xfafafa))
                .wrap(),
        )
        .child(action(
            "Return to library",
            true,
            |s| s.route.forbidden = false,
            &cx.kit(),
        ));
    screen(form, cx)
}
