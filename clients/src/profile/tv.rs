use super::*;
use nako_rune_ui::TextInput;
use rune::TextEdit;
use serde::Deserialize;
use serde_json::json;

#[derive(Default)]
pub(super) struct Tv {
    code: TextEdit,
    pending: bool,
    request_id: u32,
    device: Option<Device>,
    approved: bool,
    error: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Device {
    user_code: String,
    device: String,
}

fn failure(status: u16) -> &'static str {
    match status {
        404 => "This code expired or was already used. Check the code on your other device.",
        429 => "Too many attempts. Try again later.",
        401 | 403 => "Sign in again to approve this device.",
        _ => "Could not check the sign-in request. Try again.",
    }
}

fn lookup(s: &mut AppState) {
    let tv = &mut s.account.tv;
    if s.auth.pending || tv.pending || tv.device.is_some() || tv.approved {
        return;
    }
    let code: String = tv
        .code
        .text
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .map(|c| c.to_ascii_uppercase())
        .collect();
    if code.len() != 8
        || !code
            .chars()
            .all(|c| "ACDEFGHJKMNPQRTUVWXY34679".contains(c))
    {
        tv.error = Some("Enter the eight characters shown on your other device.".into());
        return;
    }
    tv.error = None;
    if let Some(current) = &mut s.route.device {
        *current = code.clone();
    }
    if s.demo {
        tv.device = Some(Device {
            user_code: code,
            device: "Sample TV".into(),
        });
        return;
    }
    tv.pending = true;
    s.next_id = s.next_id.wrapping_add(1);
    let id = s.next_id;
    tv.request_id = id;
    request(
        "GET",
        &format!("/api/auth/device/{code}"),
        None,
        move |s, status, bytes| {
            let tv = &mut s.account.tv;
            if tv.request_id != id {
                return;
            }
            tv.pending = false;
            if status == 200
                && let Ok(device) = serde_json::from_slice::<Device>(&bytes)
                && device.user_code == code
            {
                tv.device = Some(device);
            } else {
                tv.error = Some(failure(status).into());
            }
        },
    );
}

fn approve(s: &mut AppState) {
    let tv = &mut s.account.tv;
    let Some(device) = &tv.device else {
        return;
    };
    if s.auth.pending || tv.pending {
        return;
    }
    if s.demo {
        *tv = Tv {
            approved: true,
            ..Default::default()
        };
        return;
    }
    tv.pending = true;
    s.next_id = s.next_id.wrapping_add(1);
    let id = s.next_id;
    tv.request_id = id;
    request(
        "POST",
        "/api/auth/device/approve",
        Some(json!({"userCode":device.user_code})),
        move |s, status, _| {
            let tv = &mut s.account.tv;
            if tv.request_id != id {
                return;
            }
            *tv = if status == 204 {
                Tv {
                    approved: true,
                    ..Default::default()
                }
            } else {
                Tv {
                    error: Some(failure(status).into()),
                    ..Default::default()
                }
            };
        },
    );
}

pub(super) fn clear(s: &mut AppState) {
    if !s.account.tv.pending {
        s.account.tv = Tv::default();
    }
}

impl Profile {
    pub(crate) fn open_tv(s: &mut AppState, code: &str) {
        s.route.device = Some(code.into());
        s.account.tv = Tv {
            code: TextEdit::new(code),
            ..Default::default()
        };
        if !code.is_empty() {
            lookup(s);
        }
    }

    #[cfg(target_os = "android")]
    pub(crate) fn open_tv_error(s: &mut AppState, message: String) {
        s.route.device = Some(String::new());
        s.account.tv = Tv {
            error: Some(message),
            ..Default::default()
        };
    }

    pub(crate) fn close_tv(s: &mut AppState) {
        s.route.device = None;
        s.account.tv = Tv::default();
    }

    pub(crate) fn tv_page(s: &AppState, cx: &mut Cx<AppState>) -> El {
        let k = &cx.kit();
        let tv = &s.account.tv;
        let title = if tv.approved {
            "Your device is signed in"
        } else if tv.device.is_some() {
            "Sign in this device?"
        } else {
            "Sign in a device"
        };
        let mut form = col()
            .w_full()
            .max_w(344.)
            .gap(20.)
            .child(crate::brand())
            .child(heading(title, 28.).wrap())
            .child(controls(s, k));
        if tv.device.is_none() {
            form = form.child(
                Button::new("Return to library")
                    .control_size(ControlSize::ExtraLarge)
                    .variant(if tv.approved {
                        ButtonVariant::Submit
                    } else {
                        ButtonVariant::GhostMuted
                    })
                    .on_press(Self::close_tv)
                    .build(k)
                    .w_full(),
            );
        }
        crate::auth::screen(form, cx)
    }
}

pub(super) fn view(s: &AppState, k: &Kit) -> El {
    section(s, Section::Tv, "Sign in a device", "", controls(s, k))
}

fn controls(s: &AppState, k: &Kit) -> El {
    let tv = &s.account.tv;
    let mut body = col().w_full().max_w(410.).gap(12.);
    if tv.approved {
        body = body.child(
            muted(if s.demo {
                "Sample approval complete. No device was signed in."
            } else {
                "Device approved. You can return to it now."
            })
            .wrap(),
        );
        if s.route.device.is_none() {
            body = body.child(Button::new("Enter another code").on_press(clear).build(k));
        }
    } else if let Some(device) = &tv.device {
        let code = &device.user_code;
        let user = &s.user.as_ref().unwrap().username;
        body = body
            .child(
                muted(&format!(
                    "{} will use your account, {user}. Only approve if this code matches your other device.",
                    device.device
                ))
                .wrap(),
            )
            .child(heading(&format!("{}-{}", &code[..4], &code[4..]), 26.).color(rgb(0xec4899)))
            .child(
                row()
                    .gap(8.)
                    .child(
                        Button::new(if tv.pending {
                            "Signing in…"
                        } else {
                            "Sign in device"
                        })
                        .control_size(ControlSize::ExtraLarge)
                        .variant(ButtonVariant::Submit)
                        .disabled(tv.pending)
                        .on_press(approve)
                        .build(k),
                    )
                    .child(
                        Button::new("Cancel")
                            .control_size(ControlSize::ExtraLarge)
                            .variant(ButtonVariant::Ghost)
                            .disabled(tv.pending)
                            .on_press(|s: &mut AppState| {
                                if s.route.device.is_some() {
                                    Profile::close_tv(s);
                                } else {
                                    clear(s);
                                }
                            })
                            .build(k),
                    ),
            );
    } else {
        body = body.child(muted("Code on your other device")).child(
            row()
                .w_full()
                .center_y()
                .gap(10.)
                .child(
                    el().grow(1.).min_w(0.).shrink().child(
                        TextInput::new("tv-code", &tv.code)
                            .label("Code on your other device")
                            .placeholder("ACDE-FGHJ")
                            .width(None)
                            .height(38.)
                            .disabled(tv.pending)
                            .on_edit(|s: &mut AppState| &mut s.account.tv.code)
                            .on_submit(|s: &mut AppState, _| lookup(s))
                            .build(k),
                    ),
                )
                .child(
                    Button::new(if tv.pending {
                        "Checking…"
                    } else {
                        "Continue"
                    })
                    .control_size(ControlSize::ExtraLarge)
                    .disabled(tv.pending)
                    .on_press(lookup)
                    .build(k),
                ),
        );
    }
    if let Some(msg) = &tv.error {
        body = body.child(error(msg).wrap());
    }
    body
}
