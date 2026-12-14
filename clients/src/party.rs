mod session;
mod sync;

pub(crate) use session::enter;
pub(crate) use sync::poll;

use crate::{AppState, player, request};
use rune::TextEdit;
use serde::{Deserialize, Serialize};
use serde_json::json;
use session::Membership;

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct Playback {
    pub rel: Option<String>,
    pub position: f64,
    pub paused: bool,
    pub rate: f32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Member {
    pub id: String,
    pub name: String,
    pub is_host: bool,
    pub is_self: bool,
}

#[derive(Default)]
pub(crate) struct Party {
    pub open: bool,
    pub confirm: bool,
    pub input: TextEdit,
    pub message: String,
    pub busy: bool,
    pub copied: Option<bool>,
    pub members: Vec<Member>,
    member: Option<Membership>,
    generation: u64,
    leading: bool,
    sync: sync::Sync,
}

impl Party {
    pub fn active(&self) -> bool {
        self.member.is_some() || !self.members.is_empty()
    }

    pub fn leading(&self) -> bool {
        self.leading
    }

    pub fn following(&self) -> bool {
        self.active() && !self.leading
    }

    pub fn invite(&self, origin: &str) -> Option<String> {
        let member = self.member.as_ref()?;
        Some(format!("{origin}/?watch={}", member.id))
    }

    fn connected(&self, connection: &str) -> bool {
        self.member
            .as_ref()
            .is_some_and(|m| m.credentials.connection_id == connection)
    }
}

fn connect(s: &mut AppState, member: Membership) {
    s.party = Party {
        member: Some(member),
        open: s.party.open,
        ..Party::default()
    };
    session::save(s);
    sync::presence(s);
}

pub(crate) fn create(s: &mut AppState) {
    if s.auth.pending || s.party.active() || s.party.busy {
        return;
    }
    if s.demo {
        return scene(s);
    }
    let Some(credentials) = session::credentials(s) else {
        return;
    };
    let mut body = json!(player::playback(s));
    body["member"] = json!(credentials);
    s.party.message.clear();
    s.party.busy = true;
    #[derive(Deserialize)]
    struct Created {
        id: String,
    }
    request(
        "POST",
        "/api/watch-together",
        Some(body),
        move |s, status, bytes| {
            s.party.busy = false;
            if status == 200
                && let Ok(Created { id }) = serde_json::from_slice(&bytes)
                && session::valid_id(&id)
            {
                let member = Membership { id, credentials };
                if s.auth.pending {
                    return depart(member);
                }
                connect(s, member);
                // The creator supplied the room's initial clock. Don't rewind if
                // local playback changes before the first presence reply.
                s.party.leading = true;
                s.party.generation = 1;
            } else {
                s.party.message = "Could not start a party. Try again.".into();
            }
        },
    );
}

pub(crate) fn join(s: &mut AppState, invite: &str) {
    if s.demo || s.auth.pending || s.party.active() || s.party.busy {
        return;
    }
    let Some(id) = session::invite_id(&s.origin, invite) else {
        s.party.message = "Paste a party invite link from this server.".into();
        return;
    };
    if let Some(credentials) = session::credentials(s) {
        connect(s, Membership { id, credentials });
    }
}

fn clear(s: &mut AppState) {
    s.party = Party::default();
    if !s.demo {
        session::save(s);
    }
}

fn depart(member: Membership) {
    request(
        "POST",
        &member.path("leave"),
        Some(json!(member.credentials)),
        |_, _, _| {},
    );
}

pub(crate) fn leave(s: &mut AppState) {
    if !s.demo
        && let Some(member) = s.party.member.take()
    {
        depart(member);
    }
    clear(s);
}

pub(crate) fn end(s: &mut AppState) {
    if s.party.leading() && !s.party.busy {
        if s.demo {
            return clear(s);
        }
        manage(s, None);
    }
}

pub(crate) fn remove(s: &mut AppState, id: &str) {
    if !s.party.leading()
        || s.party.busy
        || !s.party.members.iter().any(|m| m.id == id && !m.is_self)
    {
        return;
    }
    if s.demo {
        s.party.members.retain(|m| m.id != id);
    } else {
        manage(s, Some(id));
    }
}

fn manage(s: &mut AppState, target: Option<&str>) {
    let Some(member) = &s.party.member else {
        return;
    };
    let connection = member.credentials.connection_id.clone();
    let mut body = json!(member.credentials);
    body["generation"] = json!(s.party.generation);
    let action = if let Some(id) = target {
        body["memberId"] = json!(id);
        "remove"
    } else {
        "end"
    };
    s.party.busy = true;
    s.party.message.clear();
    request(
        "POST",
        &member.path(action),
        Some(body),
        move |s, status, _| {
            if !s.party.connected(&connection) {
                return;
            }
            s.party.busy = false;
            if status != 200 {
                s.party.message = if status == 403 {
                    "Only the current host can do that."
                } else {
                    "Could not update the party. Try again."
                }
                .into();
            } else if action == "end" {
                clear(s);
            }
        },
    );
}

pub(crate) fn scene(s: &mut AppState) {
    s.demo = true;
    let me = s.user.as_ref().map_or("Mika", |u| u.username.as_str());
    s.party = Party {
        open: true,
        leading: true,
        members: [me, "Ren", "Yuki", "Sora"]
            .into_iter()
            .enumerate()
            .map(|(i, name)| Member {
                id: i.to_string(),
                name: name.into(),
                is_self: i == 0,
                is_host: i == 0,
            })
            .collect(),
        ..Party::default()
    };
}

pub(crate) fn guest_scene(s: &mut AppState) {
    scene(s);
    s.party.leading = false;
    s.party.members[0].is_host = false;
    s.party.members[1].is_host = true;
    s.party.members.swap(0, 1);
}
