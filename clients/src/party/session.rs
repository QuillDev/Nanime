use crate::AppState;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::{Deserialize, Serialize};
use url::Url;

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Credentials {
    member_token: String,
    pub connection_id: String,
    incarnation: u64,
}

#[derive(Serialize, Deserialize)]
pub(super) struct Membership {
    pub id: String,
    #[serde(flatten)]
    pub credentials: Credentials,
}

impl Membership {
    pub fn path(&self, action: &str) -> String {
        format!("/api/watch-together/{}/{action}", self.id)
    }
}

fn connection() -> Option<String> {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).ok()?;
    Some(
        uuid::Builder::from_random_bytes(bytes)
            .into_uuid()
            .to_string(),
    )
}

pub(super) fn credentials(s: &mut AppState) -> Option<Credentials> {
    let mut bytes = [0; 32];
    if getrandom::fill(&mut bytes).is_ok()
        && let Some(connection_id) = connection()
    {
        return Some(Credentials {
            member_token: URL_SAFE_NO_PAD.encode(bytes),
            connection_id,
            incarnation: 1,
        });
    }
    s.party.message = "Could not generate a secure party connection.".into();
    None
}

fn valid_token(id: &str, len: usize) -> bool {
    id.len() == len
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

pub(super) fn valid_id(id: &str) -> bool {
    valid_token(id, 32)
}

pub(super) fn invite_id(origin: &str, invite: &str) -> Option<String> {
    let base = Url::parse(origin).ok()?;
    let url = base.join(invite.trim()).ok()?;
    if !matches!(url.scheme(), "http" | "https")
        || url.origin() != base.origin()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return None;
    }
    let (_, id) = url.query_pairs().find(|(key, _)| key == "watch")?;
    valid_id(&id).then(|| id.into_owned())
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn enter(_: &mut AppState) {}
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn save(_: &AppState) {}

#[cfg(target_arch = "wasm32")]
fn storage(s: &AppState) -> Option<(web_sys::Storage, String)> {
    let user = s.user.as_ref()?;
    let store = web_sys::window()?.session_storage().ok()??;
    Some((store, format!("nanime-party:{}", user.id)))
}

#[cfg(target_arch = "wasm32")]
pub(super) fn save(s: &AppState) {
    let Some((store, key)) = storage(s) else {
        return;
    };
    if let Some(member) = &s.party.member {
        if let Ok(value) = serde_json::to_string(member) {
            let _ = store.set_item(&key, &value);
        }
    } else {
        let _ = store.remove_item(&key);
    }
}

#[cfg(target_arch = "wasm32")]
fn restore(s: &AppState) -> Option<Membership> {
    let (store, key) = storage(s)?;
    let value = store.get_item(&key).ok()??;
    let mut member: Membership = serde_json::from_str(&value).ok()?;
    let c = &mut member.credentials;
    if !valid_id(&member.id)
        || !valid_token(&c.member_token, 43)
        || !(1..9_007_199_254_740_991).contains(&c.incarnation)
    {
        return None;
    }
    c.incarnation += 1;
    c.connection_id = connection()?;
    Some(member)
}

// Consume the invite before the player pushes a history entry. Reload should
// restore this tab's credentials, not rejoin as a new guest after leaving.
#[cfg(target_arch = "wasm32")]
fn take_invite() -> Option<String> {
    let window = web_sys::window()?;
    let href = window.location().href().ok()?;
    let mut url = Url::parse(&href).ok()?;
    if !url.query_pairs().any(|(key, _)| key == "watch") {
        return None;
    }
    let keep: Vec<_> = url
        .query_pairs()
        .into_owned()
        .filter(|(key, _)| key != "watch")
        .collect();
    url.set_query(None);
    if !keep.is_empty() {
        url.query_pairs_mut().extend_pairs(keep);
    }
    if let Ok(history) = window.history()
        && let Ok(state) = history.state()
    {
        let _ = history.replace_state_with_url(&state, "", Some(url.as_str()));
    }
    Some(href)
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn enter(s: &mut AppState) {
    if s.demo {
        return;
    }
    let saved = restore(s);
    if let Some(link) = take_invite() {
        s.party.open = true;
        let id = invite_id(&s.origin, &link);
        if saved
            .as_ref()
            .is_none_or(|member| Some(&member.id) != id.as_ref())
        {
            return super::join(s, &link);
        }
    }
    if let Some(member) = saved {
        super::connect(s, member);
    }
}
