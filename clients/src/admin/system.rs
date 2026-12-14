use super::*;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Storage {
    pub total_bytes: u64,
    pub available_bytes: u64,
}

impl Storage {
    pub fn view(&self, compact: bool) -> El {
        if self.total_bytes == 0 {
            return note("Storage capacity unavailable.");
        }
        let used = self.total_bytes.saturating_sub(self.available_bytes);
        let fraction = used as f32 / self.total_bytes as f32;
        let color = if fraction > 0.9 { amber() } else { WHITE };
        let free = size(self.available_bytes);
        let total = size(self.total_bytes);
        let mut box_ = col().w_full().max_w(672.).gap(9.);
        if compact {
            return box_
                .child(small("Storage"))
                .child(meter(fraction, color, 4.))
                .child(small(format!("{free} free of {total}")));
        }
        box_ = box_.child(heading("Storage", 20.));
        box_.child(
            row()
                .center_y()
                .gap(9.)
                .child(heading(&free, 31.).color(color))
                .child(note(format!("free of {total}"))),
        )
        .child(meter(fraction, color, 6.))
        .child(small(format!("{} used", size(used))))
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Scan {
    pub entry_count: u64,
    pub scanning: bool,
    pub last_scanned_at: Option<i64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Metadata {
    pub state: String,
    pub total: u64,
    pub completed: u64,
    pub failed: u64,
    pub completed_at: Option<i64>,
    pub error: Option<String>,
}

fn metadata(job: &Metadata) -> El {
    let mut block = col().w_full().gap(8.);
    let status = match job.state.as_str() {
        "running" => format!("Refreshing {} of {} shows", job.completed, job.total),
        "complete" => {
            let mut detail = job.completed_at.map_or_else(
                || "Complete".into(),
                |time| format!("Refreshed {}", timestamp(time)),
            );
            if job.failed > 0 {
                detail.push_str(&format!(" · {} failed", job.failed));
            }
            detail
        }
        _ => "Never refreshed".into(),
    };
    block = block.child(note(status).wrap());
    if job.state == "running" && job.total > 0 {
        block = block.child(meter(job.completed as f32 / job.total as f32, pink(), 3.));
    }
    if let Some(error) = &job.error {
        block = block.child(note(error).wrap_anywhere().color(amber()));
    }
    block
}

#[derive(Default)]
pub(super) struct Maintenance {
    scan: Task,
    metadata: Task,
}

#[derive(Default)]
struct Task {
    pending: bool,
    next: f64,
    error: Option<String>,
}

#[derive(Clone, Copy)]
enum Job {
    Scan,
    Metadata,
}
impl Job {
    fn task(self, a: &mut Admin) -> &mut Task {
        match self {
            Self::Scan => &mut a.maintenance.scan,
            Self::Metadata => &mut a.maintenance.metadata,
        }
    }
    fn running(self, a: &Admin) -> bool {
        match self {
            Self::Scan => matches!(&a.scan,Read::Ready(job) if job.scanning),
            Self::Metadata => matches!(&a.metadata,Read::Ready(job) if job.state == "running"),
        }
    }
    fn refresh(self, s: &mut AppState, start: bool) {
        if s.demo || !s.admin || !is_admin(s) || s.management.tab != Tab::System {
            return;
        }
        let a = &mut s.management;
        let generation = a.generation;
        if self.task(a).pending || (start && self.running(a)) {
            return;
        }
        let task = self.task(a);
        task.pending = true;
        task.error = None;
        let path = match self {
            Self::Scan if start => "/api/library/refresh",
            Self::Scan => "/api/library/status",
            Self::Metadata => "/api/metadata/refresh",
        };
        request(
            if start { "POST" } else { "GET" },
            path,
            None,
            move |s, status, bytes| {
                if !s.admin || !is_admin(s) || s.management.generation != generation {
                    return;
                }
                let a = &mut s.management;
                self.task(a).pending = false;
                // A second admin may already have started a refresh. The 409 body is its status.
                if !(200..300).contains(&status)
                    && !(matches!(self, Self::Metadata) && status == 409)
                {
                    self.task(a).error = Some(request_error(status, &bytes));
                    return;
                }
                let parsed = match self {
                    Self::Scan => serde_json::from_slice(&bytes).map(|v| a.scan = Read::Ready(v)),
                    Self::Metadata => {
                        serde_json::from_slice(&bytes).map(|v| a.metadata = Read::Ready(v))
                    }
                };
                if parsed.is_err() {
                    self.task(a).error = Some("Unexpected server response.".into());
                } else if !self.running(a) {
                    crate::library::load(s);
                }
            },
        );
    }
}

pub(super) fn poll(s: &mut AppState, now: f64, tx: &mut rune::Tx) {
    if !s.admin || s.management.tab != Tab::System {
        return;
    }
    for job in [Job::Scan, Job::Metadata] {
        if !job.running(&s.management) {
            continue;
        }
        let task = job.task(&mut s.management);
        if task.pending {
            continue;
        }
        if task.next == 0. {
            task.next = now + 2.;
        }
        if now < task.next {
            tx.wake_at_key(rune::WakeKey::new(0x73797300 + job as u64), task.next);
        } else {
            task.next = now + 2.;
            job.refresh(s, false);
        }
    }
}

fn maintenance(a: &Admin, k: &Kit, job: Job, status: El) -> El {
    let running = job.running(a);
    let (name, action, busy, task, loading) = match job {
        Job::Scan => (
            "Library scan",
            "Rescan",
            "Scanning…",
            &a.maintenance.scan,
            matches!(a.scan, Read::Loading),
        ),
        Job::Metadata => (
            "Show metadata",
            "Refresh all",
            "Refreshing…",
            &a.maintenance.metadata,
            matches!(a.metadata, Read::Loading),
        ),
    };
    let busy_now = running || task.pending;
    let mut body = col()
        .shrink()
        .grow(1.)
        .gap(5.)
        .child(label(name))
        .child(status);
    if let Some(error) = &task.error {
        body = body.child(note(error).wrap_anywhere().color(amber()));
    }
    row()
        .w_full()
        .center_y()
        .py(16.)
        .gap(12.)
        .child(body)
        .child(
            Button::new(if busy_now { busy } else { action })
                .icon(&icons::REFRESH)
                .control_size(ControlSize::ExtraLarge)
                .disabled(loading || busy_now)
                .on_press(move |s: &mut AppState| job.refresh(s, true))
                .build(k),
        )
}

pub(super) fn view(a: &Admin, k: &Kit) -> El {
    let scan = a.scan.show(|job| {
        let state = job.last_scanned_at.map_or_else(
            || "Never scanned".into(),
            |time| format!("Last scan: {}", timestamp(time)),
        );
        note(
            format!("{} episodes · {state}", job.entry_count)
                .replace(" AM", "\u{a0}AM")
                .replace(" PM", "\u{a0}PM"),
        )
        .wrap()
    });
    col()
        .w_full()
        .child(a.storage.show(|s| s.view(false)))
        .child(heading("Library", 20.).pt(36.))
        .child(maintenance(a, k, Job::Scan, scan))
        .child(rule())
        .child(maintenance(a, k, Job::Metadata, a.metadata.show(metadata)))
}
