use super::*;
use crate::{Progress, library};

pub(super) struct Recent<'a> {
    saved: &'a Progress,
    title: &'a str,
    code: &'a str,
    still: Option<&'a str>,
    banner: Option<&'a str>,
}

pub(super) fn recent(s: &AppState) -> Vec<Recent<'_>> {
    let mut saved: Vec<_> = s
        .progress
        .values()
        .filter(|p| p.completed || p.position > 30.)
        .collect();
    saved.sort_unstable_by_key(|p| (std::cmp::Reverse(p.updated_at), &p.rel));
    let mut seen = std::collections::HashSet::new();
    saved
        .into_iter()
        .filter_map(|saved| {
            let (title, code, still, banner) = library::episode(s, &saved.rel)?;
            seen.insert(title).then_some(Recent {
                saved,
                title,
                code,
                still,
                banner,
            })
        })
        .take(4)
        .collect()
}

pub(super) fn banner(s: &AppState, items: &[Recent], height: f32) -> El {
    let mut background = el().absolute(0., 0.).w_full().h(height);
    if let Some(src) = items.iter().find_map(|item| item.banner) {
        background = background
            .child(
                library::picture(s, Some(src), 1280, "profile-banner")
                    .w_full()
                    .h_full(),
            )
            .child(el().absolute(0., 0.).w_full().h_full().linear_gradient(
                std::f32::consts::PI,
                [
                    (0., Color::BLACK.alpha(0.55)),
                    (0.42, Color::BLACK.alpha(0.28)),
                    (0.96, Color::BLACK),
                ],
            ));
    }
    background
}

pub(super) fn duration(seconds: f64) -> String {
    let seconds = seconds.max(0.) as u64;
    let minutes = seconds / 60;
    if minutes >= 60 {
        format!("{}:{:02}:{:02}", minutes / 60, minutes % 60, seconds % 60)
    } else {
        format!("{}:{:02}", minutes, seconds % 60)
    }
}

pub(super) fn episode_code(code: &str) -> &str {
    code.find('E').map_or(code, |pos| &code[pos..])
}

fn tile(s: &AppState, item: &Recent, width: f32) -> El {
    let p = item.saved;
    let height = width * 9. / 16.;
    let mut art = library::picture(s, item.still, 480, &p.rel)
        .size(width, height)
        .radius(8.);
    if !p.completed && p.duration > 0. {
        let progress = (p.position / p.duration).clamp(0., 1.) as f32;
        art = art.child(
            el().absolute(0., height - 4.)
                .size(width * progress, 4.)
                .fill(rgb(0xec4899)),
        );
    }
    let status = if p.completed {
        "Watched".into()
    } else {
        format!("{} left", duration(p.duration - p.position))
    };
    let detail = if item.code.is_empty() {
        status
    } else {
        format!("{} · {status}", episode_code(item.code))
    };
    let content = col()
        .w(width)
        .radius(8.)
        .child(art)
        .child(
            text(item.title)
                .font(TextStyle::new(14., 560.))
                .color(Color::WHITE)
                .pt(8.)
                .w_full()
                .truncate(),
        )
        .child(
            muted(&detail)
                .font(TextStyle::new(13., 450.))
                .w_full()
                .truncate(),
        );
    let rel = p.rel.clone();
    pressable(content, &format!("Play {} {detail}", item.title))
        .key(format!("recent:{rel}"))
        .on_press(move |s: &mut AppState| {
            if !s.auth.pending {
                s.account.open = None;
                crate::player::open(s, &rel);
            }
        })
}

pub(super) fn tiles(s: &AppState, items: &[Recent], width: f32) -> El {
    let columns = if width < 620. { 2 } else { 4 };
    let size = (width - 16. * (columns - 1) as f32) / columns as f32;
    let mut grid = col()
        .w_full()
        .gap(16.)
        .pb(38.)
        .child(heading("Recently watched", 21.));
    for group in items.chunks(columns) {
        let mut line = row().w_full().gap(16.);
        for item in group {
            line = line.child(tile(s, item, size));
        }
        grid = grid.child(line);
    }
    grid
}
