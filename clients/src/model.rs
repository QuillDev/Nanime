use crate::{auth, library, player};
use serde::Deserialize;
use std::collections::HashMap;

#[derive(Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct User {
    pub id: u64,
    pub username: String,
    pub is_admin: bool,
    pub preferred_audio_language: Option<String>,
}
#[derive(Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub rel: String,
    pub name: String,
    pub folder: String,
    pub direct: bool,
    pub media_identity: Option<String>,
    pub added_at: Option<i64>,
}
#[derive(Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub rel: String,
    pub position: f64,
    pub duration: f64,
    pub completed: bool,
    pub updated_at: i64,
    pub dismissed_at: Option<i64>,
}
#[derive(Default)]
pub struct AppState {
    pub user: Option<User>,
    pub party: crate::party::Party,
    pub origin: String,
    pub auth: auth::Auth,
    pub route: crate::route::Route,
    pub hidden: bool,
    pub library: library::Library,
    pub entries: Vec<Entry>,
    pub progress: HashMap<String, Progress>,
    pub player: Option<player::Player>,
    pub saves: player::Saves,
    pub anilist: crate::anilist::AniList,
    pub next_id: u32,
    pub profile: bool,
    pub admin: bool,
    pub account: crate::profile::Profile,
    pub management: crate::admin::Admin,
    pub demo: bool,
    pub sample: bool,
    pub television: bool,
}
