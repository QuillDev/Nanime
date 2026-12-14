use super::{Player, allocate};
use crate::{AppState, request, send};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Track {
    pub index: i32,
    pub label: String,
    language: String,
    #[serde(default)]
    is_default: bool,
}

#[derive(Default)]
pub(super) struct Tracks {
    pub voices: Vec<Track>,
    pub captions: Vec<Track>,
    pub audio: Option<i32>,
    pub subtitle: Option<i32>,
    pub failed: bool,
    preference: Value,
    audio_loaded: bool,
    subtitles_loaded: bool,
    preference_loaded: bool,
}

fn lang(value: &str) -> String {
    let code = value
        .trim()
        .split(['-', '_'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    match code.as_str() {
        "eng" => "en".into(),
        "jpn" => "ja".into(),
        _ => code,
    }
}

fn score(t: &Track) -> i32 {
    let label = t.label.trim().to_lowercase();
    let mut points = if lang(&t.language) == "en" { 100 } else { 0 };
    if label.contains("sign") || label.contains("song") {
        points -= 50;
    }
    if label
        .split(|c: char| !c.is_alphanumeric())
        .any(|w| w == "cc")
    {
        points -= 10;
    }
    if label == "english" {
        points += 20;
    }
    points
}

fn preferred<'a>(tracks: &'a [Track], saved: &Value, subtitle: bool) -> Option<&'a Track> {
    let language = lang(saved["language"].as_str()?);
    let label = saved["label"].as_str()?.trim().to_lowercase();
    let mut same = tracks.iter().filter(|t| lang(&t.language) == language);
    if let Some(exact) = same
        .clone()
        .find(|t| t.label.trim().to_lowercase() == label)
    {
        return Some(exact);
    }
    if language.is_empty() || language == "und" {
        return None;
    }
    if subtitle {
        same.rev().max_by_key(|t| score(t))
    } else {
        same.next()
    }
}

impl Tracks {
    pub fn default_voice(&self) -> Option<i32> {
        self.voices
            .iter()
            .find(|t| t.is_default)
            .or(self.voices.first())
            .map(|t| t.index)
    }

    fn choose_voice(&mut self, language: Option<&str>) {
        // A show override must win over the account language even for the default track.
        self.audio = preferred(&self.voices, &self.preference["audio"], false)
            .map(|t| t.index)
            .or_else(|| {
                let language = lang(language?);
                self.voices
                    .iter()
                    .find(|t| lang(&t.language) == language)
                    .map(|t| t.index)
                    .filter(|i| Some(*i) != self.default_voice())
            });
    }

    fn choose_subtitle(&mut self) {
        let saved = &self.preference["subtitle"];
        if saved["mode"] == "off" {
            return;
        }
        self.subtitle = preferred(&self.captions, saved, true)
            .or_else(|| self.captions.iter().rev().max_by_key(|t| score(t)))
            .map(|t| t.index);
    }
}

pub(super) fn load(s: &AppState) {
    let Some(p) = &s.player else {
        return;
    };
    let id = p.episode_id;
    let query = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("path", &p.entry.rel)
        .finish();
    // An in-progress HLS playlist can report a duration shorter than the episode.
    // ExoPlayer's host already probes for this on Android.
    #[cfg(target_arch = "wasm32")]
    request(
        "GET",
        &format!("/api/media-info?{query}"),
        None,
        move |s, status, bytes| {
            if status == 200
                && let Some(p) = s.player.as_mut().filter(|p| p.episode_id == id)
                && let Ok(info) = serde_json::from_slice::<Value>(&bytes)
                && let Some(duration) = info["duration"].as_f64()
            {
                p.duration = p.duration.max(duration);
            }
        },
    );
    for endpoint in ["audio-tracks", "subtitles", "show-preferences"] {
        let path = if endpoint == "show-preferences" {
            format!("/api/{endpoint}")
        } else {
            format!("/api/{endpoint}?{query}")
        };
        request("GET", &path, None, move |s, status, bytes| {
            let Some(p) = s.player.as_mut().filter(|p| p.episode_id == id) else {
                return;
            };
            let show = p.episode().show.clone();
            let tracks = &mut p.tracks;
            tracks.failed |= status != 200;
            match endpoint {
                "audio-tracks" => {
                    tracks.voices = serde_json::from_slice(&bytes).unwrap_or_default();
                    tracks.audio_loaded = true;
                }
                "subtitles" => {
                    tracks.captions = serde_json::from_slice(&bytes).unwrap_or_default();
                    tracks.subtitles_loaded = true;
                }
                _ => {
                    let mut saved: Value = serde_json::from_slice(&bytes).unwrap_or_default();
                    tracks.preference = saved.get_mut(&show).map(Value::take).unwrap_or_default();
                    tracks.preference_loaded = true;
                }
            }
            if !tracks.preference_loaded {
                return;
            }
            if tracks.subtitles_loaded
                && (endpoint == "subtitles" || endpoint == "show-preferences")
            {
                tracks.choose_subtitle();
                if p.opened {
                    subtitle_command(p);
                }
            }
            if p.tracks.audio_loaded && !p.opened {
                p.tracks.choose_voice(
                    s.user
                        .as_ref()
                        .and_then(|u| u.preferred_audio_language.as_deref()),
                );
                p.launch(!s.party.following() || p.follow_play);
            }
        });
    }
}

fn subtitle_command(p: &Player) {
    if !p.demo && !p.sample {
        send(json!({"op":"subtitle", "id":p.id,"subtitle":p.tracks.subtitle}));
    }
}

fn persist(p: &Player, kind: &str, preference: Value) {
    if p.demo || p.sample || p.episode().show.is_empty() {
        return;
    }
    let mut data = json!({"show":p.episode().show});
    data[kind] = preference;
    let id = p.episode_id;
    request(
        "PUT",
        "/api/show-preferences",
        Some(data),
        move |s, status, _| {
            if let Some(p) = s.player.as_mut().filter(|p| p.episode_id == id) {
                p.tracks.failed |= status != 200;
            }
        },
    );
}

pub(super) fn subtitle(s: &mut AppState, index: Option<i32>) {
    let Some(p) = &mut s.player else {
        return;
    };
    p.tracks.subtitle = index;
    p.caption.clear();
    p.dismiss();
    subtitle_command(p);
    let choice = match p.tracks.captions.iter().find(|t| Some(t.index) == index) {
        Some(t) => json!({"mode":"track","label":t.label,"language":t.language}),
        None => json!({"mode":"off"}),
    };
    persist(p, "subtitle", choice);
}

pub(super) fn audio(s: &mut AppState, index: i32) {
    let Some(p) = &mut s.player else {
        return;
    };
    let Some(t) = p.tracks.voices.iter().find(|t| t.index == index) else {
        return;
    };
    persist(p, "audio", json!({"label":t.label,"language":t.language}));
    p.dismiss();
    if p.tracks.audio.or_else(|| p.tracks.default_voice()) != Some(index) {
        p.tracks.audio = Some(index);
        p.id = allocate(&mut s.next_id);
        p.launch(p.playing);
    }
}

pub(super) fn preview() -> Tracks {
    let track = |index, label: &str| Track {
        index,
        label: label.into(),
        ..Track::default()
    };
    Tracks {
        voices: vec![track(1, "Japanese"), track(2, "English")],
        captions: vec![track(3, "English"), track(4, "English (Signs & Songs)")],
        subtitle: Some(3),
        ..Tracks::default()
    }
}
