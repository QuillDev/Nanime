#[derive(Default)]
pub(crate) struct Route {
    pub device: Option<String>,
    pub sample: bool,
    pub forbidden: bool,
    #[cfg(target_arch = "wasm32")]
    pub intent: Option<String>,
    #[cfg(target_arch = "wasm32")]
    web: web::Navigation,
}

#[cfg(target_arch = "wasm32")]
pub(crate) use web::{event, initial, login, poll, remember, start};

#[cfg(target_arch = "wasm32")]
mod web {
    use super::Route;
    use crate::{AppState, admin, auth, library, party, platform, player, profile::Profile};
    use serde::Deserialize;
    use serde_json::json;
    use url::form_urlencoded;

    #[derive(Default)]
    pub(super) struct Navigation {
        pending: Option<Page>,
        current: Page,
        watch: Option<String>,
    }

    #[derive(Default, PartialEq)]
    enum Page {
        #[default]
        Home,
        Login,
        Search(String),
        Show(String),
        Episode(String),
        Profile,
        Admin(admin::Tab),
        Link(String),
    }

    #[derive(Deserialize)]
    pub(crate) struct Location {
        pathname: String,
        search: String,
        hash: String,
    }

    fn param(query: &str, name: &str) -> Option<String> {
        form_urlencoded::parse(query.trim_start_matches(['?', '#']).as_bytes())
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.into_owned())
    }

    fn encode(value: &str) -> String {
        js_sys::encode_uri_component(value).into()
    }

    impl Page {
        fn parse(path: &str, search: &str) -> Self {
            match path {
                "/profile" => Self::Profile,
                "/admin" => Self::Admin(admin::Tab::from_query(param(search, "tab").as_deref())),
                "/link" => Self::Link(param(search, "code").unwrap_or_default()),
                "/login" => Self::Login,
                _ => {
                    if let Some(rel) = param(search, "episode") {
                        Self::Episode(rel)
                    } else if let Some(encoded) = path.strip_prefix("/shows/")
                        && let Ok(show) = js_sys::decode_uri_component(encoded)
                    {
                        Self::Show(show.into())
                    } else if let Some(q) = param(search, "q") {
                        Self::Search(q)
                    } else {
                        Self::Home
                    }
                }
            }
        }

        fn path(&self) -> String {
            match self {
                Self::Home => "/".into(),
                Self::Login => "/login".into(),
                Self::Search(q) => format!("/?q={}", encode(q)),
                Self::Show(name) => format!("/shows/{}", encode(name)),
                Self::Episode(rel) => format!("/?episode={}", encode(rel)),
                Self::Profile => "/profile".into(),
                Self::Admin(admin::Tab::Downloads) => "/admin".into(),
                Self::Admin(tab) => format!("/admin?tab={}", tab.name().to_ascii_lowercase()),
                Self::Link(code) if code.is_empty() => "/link".into(),
                Self::Link(code) => format!("/link?code={}", encode(code)),
            }
        }

        fn visible(s: &AppState) -> Self {
            if let Some(code) = &s.route.device {
                Self::Link(code.clone())
            } else if s.route.forbidden {
                Self::Admin(admin::Tab::Downloads)
            } else if s.player.is_some() {
                Self::Episode(player::playback(s).rel.unwrap())
            } else if s.profile {
                Self::Profile
            } else if s.admin {
                Self::Admin(s.management.tab)
            } else {
                let (show, query) = library::location(s);
                if let Some(name) = show {
                    Self::Show(name.into())
                } else if !query.is_empty() {
                    Self::Search(query.into())
                } else {
                    Self::Home
                }
            }
        }

        fn apply(&self, s: &mut AppState) {
            if s.player.is_some() {
                if s.party.following() {
                    s.route.device = None;
                    s.party.open = true;
                    return;
                }
                // Back first dismisses any open player sheet.
                player::back(s);
                if s.player.is_some() {
                    player::back(s);
                }
            }
            s.profile = false;
            s.admin = false;
            match self {
                Self::Link(code) => {
                    library::navigate(s, None, "");
                    Profile::open_tv(s, code);
                }
                Self::Profile => crate::open_profile(s),
                Self::Admin(tab) if s.user.as_ref().is_some_and(|u| u.is_admin) => {
                    s.admin = true;
                    admin::select(s, *tab);
                }
                Self::Admin(_) => {
                    library::navigate(s, None, "");
                    s.route.forbidden = true;
                }
                Self::Episode(rel) => player::open(s, rel),
                Self::Show(name) => library::navigate(s, Some(name), ""),
                Self::Search(q) => library::navigate(s, None, q),
                _ => library::navigate(s, None, ""),
            }
        }
    }

    fn oauth_error(code: &str) -> &'static str {
        match code {
            "invalid-state" => {
                "The AniList sign-in response could not be verified. Please try again."
            }
            "expired-state" => "The AniList sign-in request expired. Please try again.",
            "not-linked" => "That AniList account is not linked to a provisioned Nanime user.",
            "already-linked" => "That AniList account is already linked to another user.",
            "failed" => "AniList sign-in failed. Please try again.",
            _ => "",
        }
    }

    fn replace(path: &str) {
        let Some(window) = web_sys::window() else {
            return;
        };
        if window
            .history()
            .and_then(|history| {
                history.replace_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some(path))
            })
            .is_err()
        {
            let _ = window.location().replace(path);
        }
    }

    // Called synchronously before Rune starts or any session request is scheduled.
    pub(crate) fn initial() -> Location {
        let location = web_sys::window().unwrap().location();
        let mut page = Location {
            pathname: location.pathname().unwrap_or_default(),
            search: location.search().unwrap_or_default(),
            hash: location.hash().unwrap_or_default(),
        };
        if page.hash.starts_with("#setup=") {
            replace("/login");
            page.search.clear();
        } else if let Some(storage) = storage()
            && let Ok(Some(saved)) = storage.get_item(RETURN_TO)
        {
            let _ = storage.remove_item(RETURN_TO);
            // The OAuth server redirects to /, not to the original deep link.
            if page.pathname == "/"
                && (page.search.is_empty() || param(&page.search, "anilist").is_some())
            {
                let (path, query) = saved.split_once('?').unwrap_or((&saved, ""));
                let target = Page::parse(path, query);
                let url = destination(&target, param(query, "watch").as_deref());
                replace(&url);
                page.pathname = path.into();
                page.search = [query, page.search.trim_start_matches('?')]
                    .into_iter()
                    .filter(|p| !p.is_empty())
                    .collect::<Vec<_>>()
                    .join("&");
            }
        }
        page
    }

    const RETURN_TO: &str = "nanime-login-return";
    fn storage() -> Option<web_sys::Storage> {
        web_sys::window()?.session_storage().ok()?
    }

    fn destination(page: &Page, watch: Option<&str>) -> String {
        let mut path = page.path();
        if let Some(id) = watch {
            path.push(if path.contains('?') { '&' } else { '?' });
            path.push_str(&format!("watch={}", encode(id)));
        }
        path
    }

    pub(crate) fn remember(s: &AppState) {
        let web = &s.route.web;
        if let Some(storage) = storage()
            && let Some(page) = &web.pending
        {
            let _ = storage.set_item(RETURN_TO, &destination(page, web.watch.as_deref()));
        }
    }

    fn app_link(code: &str) -> Option<String> {
        let window = web_sys::window()?;
        let agent = window.navigator().user_agent().ok()?;
        if code.is_empty() || !agent.contains("Android") || agent.contains("NanimeAndroid/") {
            return None;
        }
        let fallback = encode(&window.location().href().ok()?);
        Some(format!(
            "intent://link?code={}#Intent;scheme=nanime;package=dev.nanime.android;S.browser_fallback_url={fallback};end",
            encode(code)
        ))
    }

    pub(crate) fn login(s: &mut AppState) {
        s.route.web.pending = Some(Page::Login);
        send(&Page::Login, true);
    }

    pub(crate) fn start(s: &mut AppState, location: Location) {
        if location.pathname == "/" && location.search == "?sample" {
            return crate::sample(s);
        }
        receive(s, location);
        auth::restore(s);
    }

    fn receive(s: &mut AppState, location: Location) {
        let Location {
            pathname,
            search,
            hash,
        } = location;
        let page = Page::parse(&pathname, &search);
        let watch = param(&search, "watch");
        if let Some(code) = param(&search, "anilist") {
            s.auth.error = oauth_error(&code).into();
            replace(&destination(&page, watch.as_deref()));
        }
        if page == Page::Login
            && hash.starts_with("#setup=")
            && let (Some(user), Some(token)) = (param(&hash, "user"), param(&hash, "setup"))
            && !user.is_empty()
            && !token.is_empty()
        {
            s.auth
                .invite(&user, &token, param(&hash, "reset").as_deref() == Some("1"));
        }
        s.route = Route {
            sample: param(&search, "sample").is_some(),
            ..Default::default()
        };
        if let Page::Link(code) = &page {
            s.route.intent = app_link(code);
            s.route.device = Some(code.clone());
        }
        s.route.web.pending = Some(page);
        s.route.web.watch = watch;
    }

    pub(crate) fn event(json: &str) -> bool {
        #[derive(Deserialize)]
        struct Change {
            #[serde(rename = "routeChange")]
            location: Location,
        }
        let Ok(Change { mut location }) = serde_json::from_str(json) else {
            return false;
        };
        let setup = location.hash.starts_with("#setup=");
        if setup {
            replace("/login");
            location.search.clear();
        }
        platform::update(move |s| {
            if setup || s.user.is_none() || s.demo {
                if s.player.is_some() {
                    let mut playback = player::playback(s);
                    playback.rel = None;
                    player::follow(s, &playback);
                }
                platform::clear();
                *s = AppState {
                    next_id: s.next_id,
                    ..Default::default()
                };
                return start(s, location);
            }
            Profile::close_tv(s);
            crate::party_ui::dismiss(s);
            receive(s, location);
            if s.route.web.watch.is_some() {
                if s.party.active() {
                    s.party.open = true;
                    send(&Page::Home, true);
                } else {
                    party::enter(s);
                }
            }
        });
        true
    }

    fn send(page: &Page, replace: bool) {
        platform::send(json!({"op":"route", "path":page.path(), "replace":replace}));
    }

    pub(crate) fn poll(s: &mut AppState) -> bool {
        if s.user.is_none() || s.demo {
            return false;
        }
        if let Some(page) = &s.route.web.pending {
            if matches!(page, Page::Show(_) | Page::Episode(_)) && library::loading(s) {
                return false;
            }
            let page = s.route.web.pending.take().unwrap();
            // party::enter consumes ?watch once and restores or joins the room.
            s.route.web.watch = None;
            page.apply(s);
            let visible = Page::visible(s);
            if visible != page {
                send(&visible, true);
            }
            s.route.web.current = visible;
            return true;
        }
        let page = Page::visible(s);
        let previous = &s.route.web.current;
        if page != *previous {
            let replace = matches!(previous, Page::Episode(_) | Page::Link(_))
                || matches!(
                    (previous, &page),
                    (Page::Search(_) | Page::Home, Page::Search(_) | Page::Home)
                );
            send(&page, replace);
            s.route.web.current = page;
        }
        false
    }
}
