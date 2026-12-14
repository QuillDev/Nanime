use super::*;
use accounts::{Agent, Agents, User};
use activity::{Change, Download, Downloads, Event, Movement};
use files::{Item, Lock, Snapshot};

pub(crate) fn scene(s: &mut AppState) {
    s.admin = true;
    let now = chrono::Local::now().timestamp_millis();
    let mut items = vec![];
    for (i, entry) in s.entries.iter().enumerate() {
        if i == 0 || entry.folder != s.entries[i - 1].folder {
            items.push(Item {
                id: format!("folder{i}"),
                name: files::name(&entry.folder).into(),
                path: entry.folder.clone(),
                kind: "folder".into(),
                size: None,
                media: None,
                modified_at: now,
                lock: None,
            });
        }
        items.push(Item {
            id: format!("file{i}"),
            name: entry.name.clone(),
            path: entry.rel.clone(),
            kind: "file".into(),
            size: Some(492_000_000 + i as u64 * 800_000),
            media: Some("video".into()),
            modified_at: now - 3_600_000 * (i as i64 + 1),
            lock: (i == 0).then(|| Lock {
                source: "torrent".into(),
                reason: "In use by a torrent.".into(),
            }),
        });
    }
    s.management = Admin {
        storage: Read::Ready(system::Storage {
            total_bytes: 2 << 40,
            available_bytes: 728 << 30,
        }),
        scan: Read::Ready(system::Scan {
            entry_count: s.entries.len() as u64,
            scanning: false,
            last_scanned_at: Some(now - 720_000),
        }),
        metadata: Read::Ready(system::Metadata {
            state: "running".into(),
            total: 9,
            completed: 6,
            failed: 0,
            error: None,
            completed_at: None,
        }),
        downloads: Read::Ready(Downloads {
            torrent_error: None,
            downloads: vec![
                Download {
                    id: "job-0".into(),
                    kind: "torrent".into(),
                    name: "Season 2 · Episode 1".into(),
                    show_folder: Some("Lantern Street Detectives".into()),
                    state: "downloading".into(),
                    progress: 0.65,
                    size: 800 << 20,
                    completed: 520 << 20,
                    download_speed: 4_194_304.,
                    eta: 70,
                    error: None,
                },
                Download {
                    id: "job-1".into(),
                    kind: "file".into(),
                    name: "Season 2 · Episode 2".into(),
                    show_folder: Some("Lantern Street Detectives".into()),
                    state: "paused".into(),
                    progress: 0.,
                    size: 540 << 20,
                    completed: 0,
                    download_speed: 0.,
                    eta: 0,
                    error: None,
                },
                Download {
                    id: "job-2".into(),
                    kind: "file".into(),
                    name: "Glass Orbit · Special".into(),
                    show_folder: None,
                    state: "stalled".into(),
                    progress: 0.4,
                    size: 500 << 20,
                    completed: 200 << 20,
                    download_speed: 0.,
                    eta: 0,
                    error: None,
                },
            ],
        }),
        history: Read::Ready(vec![
            Event {
                actor_username: "Mika".into(),
                action: "mapping-updated".into(),
                subject: "show:Glass Orbit".into(),
                next: Change::Mapping {
                    title: "Glass Orbit".into(),
                },
                created_at: now - 1_800_000,
            },
            Event {
                actor_username: "Mika".into(),
                action: "files-renamed".into(),
                subject: "Harbor Nine".into(),
                next: Change::Files {
                    entries: vec![Movement {
                        to: "Paper Kites over Harbor Nine".into(),
                    }],
                },
                created_at: now - 7_200_000,
            },
            Event {
                actor_username: "Ren".into(),
                action: "media-uploaded".into(),
                subject: "Lantern Street Detectives/S01E12.mkv".into(),
                next: Change::Upload { size: 650 << 20 },
                created_at: now - 86_400_000,
            },
        ]),
        files: Read::Ready(Snapshot {
            items,
            torrent_ownership: "available".into(),
        }),
        users: Read::Ready(
            ["Mika", "Ren", "Jun", "Aya", "Kai"]
                .into_iter()
                .enumerate()
                .map(|(i, name)| User {
                    id: i as u64 + 1,
                    username: name.into(),
                    is_admin: i < 2,
                    password_set: i < 4,
                    deactivated: i == 3,
                })
                .collect(),
        ),
        agents: Read::Ready(Agents {
            mcp: accounts::Mcp {
                command: "bun".into(),
                args: vec!["run".into(), "/example/server/mcp.ts".into()],
            },
            keys: vec![
                Agent {
                    id: 1,
                    name: "Library assistant".into(),
                    created_by: "Mika".into(),
                    last_used_at: Some(now - 1_800_000),
                },
                Agent {
                    id: 2,
                    name: "Media organizer".into(),
                    created_by: "Ren".into(),
                    last_used_at: None,
                },
            ],
        }),
        ..Default::default()
    };
}

pub(crate) fn find_scene(s: &mut AppState, detail: bool, settings: bool) {
    crate::demo(s, false);
    scene(s);
    s.management.tab = Tab::Find;
    s.management.find = find::preview(detail, settings);
}
pub(crate) fn download_scene(s: &mut AppState, remove: bool) {
    crate::demo(s, false);
    scene(s);
    s.management.tab = Tab::Downloads;
    if remove {
        activity::open_remove(s, "job-0");
    }
}
pub(crate) fn editing_scene(s: &mut AppState, which: &str) {
    crate::demo(s, false);
    scene(s);
    if which == "admin-files" {
        let a = &mut s.management;
        a.tab = Tab::Files;
        a.folder = s.entries[0].folder.clone();
        a.editor.selected.insert(s.entries[1].rel.clone());
        a.editor.selected.insert(s.entries[2].rel.clone());
        a.editor.status = "Moved 2 items to trash.".into();
        a.editor.undo = Some("sample".into());
    } else {
        videos::preview(s, which);
    }
}
pub(crate) fn users_scene(s: &mut AppState) {
    crate::demo(s, false);
    scene(s);
    s.management.tab = Tab::Users;
}
pub(crate) fn invite_scene(s: &mut AppState) {
    users_scene(s);
    accounts::preview(s, false);
}
pub(crate) fn agents_scene(s: &mut AppState) {
    users_scene(s);
    s.management.tab = Tab::Agents;
    accounts::preview(s, true);
}
pub(crate) fn notifications_scene(s: &mut AppState) {
    crate::demo(s, false);
    scene(s);
    s.admin = false;
    for title in ["Letters from the Dusk Line", "Echoes of Summer Glass"] {
        s.entries.push(crate::Entry {
            folder: title.into(),
            rel: format!("{title}/E01.mkv"),
            ..Default::default()
        });
    }
    crate::library::index_unmatched(s);
    s.management.notifications.open = true;
}
pub(crate) fn match_scene(s: &mut AppState) {
    notifications_scene(s);
    s.management.notifications.open = false;
    metadata::open(
        s,
        "show:Letters from the Dusk Line".into(),
        "Dusk Line".into(),
    );
    s.management.matcher.manual = true;
}
