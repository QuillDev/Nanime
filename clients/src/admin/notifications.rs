use super::*;
use activity::Download;
use nako_rune_ui::Modal;

#[derive(Default)]
pub(super) struct Notifications {
    pub open: bool,
    next: f64,
    pending: bool,
    error: Option<String>,
}

pub(super) fn poll(s: &mut AppState, now: f64, tx: &mut rune::Tx) {
    // The Downloads tab and running jobs already get faster updates in admin.
    if s.admin
        && (s.management.tab == Tab::Downloads
            || active(s)
                .iter()
                .any(|job| !matches!(job.state.as_str(), "paused" | "failed")))
    {
        return;
    }
    let a = &mut s.management;
    let n = &mut a.notifications;
    if n.pending {
        return;
    }
    if now < n.next {
        tx.wake_at_key(rune::WakeKey::new(0x62656c6c), n.next);
        return;
    }
    n.next = now + 10.;
    // The admin page already requested a snapshot on entry.
    if s.admin && matches!(a.downloads, Read::Loading) {
        tx.wake_at(n.next);
        return;
    }
    n.pending = true;
    let generation = a.generation;
    request("GET", "/api/downloads", None, move |s, status, bytes| {
        if !is_admin(s) || s.management.generation != generation {
            return;
        }
        let a = &mut s.management;
        a.notifications.pending = false;
        if status == 200
            && let Ok(data) = serde_json::from_slice(&bytes)
        {
            a.downloads = Read::Ready(data);
            a.notifications.error = None;
        } else {
            a.notifications.error = Some("Could not update downloads.".into());
        }
    });
}

fn active(s: &AppState) -> &[Download] {
    if let Read::Ready(data) = &s.management.downloads {
        &data.downloads
    } else {
        &[]
    }
}

fn dot(tone: Color) -> El {
    el().size(8., 8.).radius(4.).fill(tone)
}

pub(crate) fn bell(s: &AppState) -> El {
    if !is_admin(s) {
        return el();
    }
    let mut bell = el()
        .size(40., 40.)
        .center()
        .child(icon(&icons::BELL, 20.).color(WHITE));
    if !crate::library::unmatched(s).is_empty()
        || active(s)
            .iter()
            .any(|job| matches!(job.state.as_str(), "failed" | "stalled"))
    {
        bell = bell.child(dot(amber()).absolute(26., 5.));
    } else if !active(s).is_empty() {
        bell = bell.child(dot(pink()).absolute(26., 5.));
    }
    button(bell, "Notifications")
        .key("notifications-bell")
        .on_press(|s: &mut AppState| s.management.notifications.open = true)
}

fn entry(content: El, title: &str) -> El {
    button(
        row()
            .w_full()
            .center_y()
            .gap(12.)
            .px(6.)
            .py(12.)
            .child(content.grow(1.).shrink())
            .child(icon(&icons::CHEVRON_RIGHT, 16.).color(muted())),
        title,
    )
    .focus_ring(2., -2., pink())
}

fn download(job: &Download) -> El {
    let name = match job.show_folder.as_deref() {
        Some(folder) if !folder.is_empty() && job.name.starts_with("Season ") => {
            format!("{folder} · {}", job.name)
        }
        Some(folder) if !folder.is_empty() => folder.into(),
        _ => job.name.clone(),
    };
    let (state, color) = match job.state.as_str() {
        "failed" => ("Failed", amber()),
        "stalled" => ("Stalled", amber()),
        "paused" => ("Paused", muted()),
        "downloading" => ("Downloading", pink()),
        _ => ("Queued", muted()),
    };
    let content = col()
        .gap(5.)
        .child(label(&name).wrap_anywhere())
        .child(note(format!("{state} · {:.0}%", job.progress * 100.)))
        .child(meter(job.progress, color, 3.));
    entry(content, &format!("Downloads: {name}")).on_press(|s: &mut AppState, tx: &mut rune::Tx| {
        if !is_admin(s) {
            return;
        }
        s.management.notifications.open = false;
        s.profile = false;
        s.admin = true;
        select(s, Tab::Downloads);
        tx.scroll_to_instant("admin-page", 0., 0.);
        tx.scroll_into_view(Tab::Downloads.name());
    })
}

pub(super) fn modal(s: &AppState) -> Option<Modal<AppState>> {
    let n = &s.management.notifications;
    if !n.open {
        return None;
    }
    let shows = crate::library::unmatched(s);
    let jobs = active(s);
    let mut body = col().w_full();
    if !shows.is_empty() {
        body = body.child(heading("Needs a match", 19.));
        for (title, count) in shows {
            let name = title.clone();
            let detail = if *count == 1 {
                "1 episode".into()
            } else {
                format!("{count} episodes")
            };
            let content = row().center_y().gap(12.).child(dot(amber())).child(
                col()
                    .shrink()
                    .gap(3.)
                    .child(label(title).wrap_anywhere())
                    .child(small(detail)),
            );
            body = body
                .child(entry(content, &format!("Match {title}")).on_press(
                    move |s: &mut AppState| {
                        s.management.notifications.open = false;
                        metadata::open(s, format!("show:{name}"), name.clone());
                    },
                ))
                .child(rule());
        }
    }
    if !jobs.is_empty() {
        body = body.child(heading("Downloads", 19.).pt(if shows.is_empty() { 0. } else { 18. }));
        for job in jobs {
            body = body.child(download(job));
        }
    }
    if let Some(error) = &n.error {
        body = body.child(note(error).color(amber()));
    } else if shows.is_empty() && jobs.is_empty() {
        body = body.child(note("All caught up."));
    }
    Some(
        Modal::new("admin-notifications", "Notifications")
            .width(440.)
            .child(body),
    )
}
