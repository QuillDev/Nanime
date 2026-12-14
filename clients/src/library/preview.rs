use super::*;
use serde_json::json;

// Deliberately use only the checked-in fictional preview artwork, never snapshot/.
pub(crate) fn scene(s: &mut AppState, show: bool) {
    s.demo = true;
    s.library = Library::default();
    s.entries.clear();
    s.progress.clear();
    macro_rules! assets {
        ($($file:literal),*)=>{$(s.library.art.fixture($file,&include_bytes!(concat!("../../assets/preview/",$file,".jpg"))[..]);)*};
    }
    assets!(
        "banner", "cover1", "cover2", "cover3", "cover4", "cover5", "cover6", "cover7", "cover8",
        "cover9", "ep01", "ep02", "ep03", "ep04", "ep05", "ep06", "ep07", "ep08", "ep09", "ep10",
        "ep11", "ep12"
    );
    let names = [
        "The Case of the Paper Moon",
        "A Ledger in the Rain",
        "Midnight at the Ferry",
        "Two Keys, One Lock",
        "The Quiet Apprentice",
        "Smoke over the Canal",
        "Lanterns Out",
        "The Clockmaker's Alibi",
        "Night Market Nocturne",
        "A Map Without Names",
        "The Last Tram",
        "Lantern Street",
    ];
    let complete = crate::anilist::prompt_open(s);
    let mut metadata = Metadata::new();
    for (i, title) in [
        "Lantern Street Detectives",
        "Paper Kites over Harbor Nine",
        "The Quiet Engine",
        "Moth & Lantern",
        "Saltwind Academy",
        "Glass Orbit",
        "A Thousand Red Doors",
        "Fernhollow Delivery Co.",
        "Velvet Static",
    ]
    .into_iter()
    .enumerate()
    {
        let movie = i == 6;
        let mut episodes = vec![];
        for n in 1..=if movie { 1 } else { 12 } {
            let (season, episode) = if i == 0 && n > 6 { (2, n - 6) } else { (1, n) };
            let folder = if i == 0 {
                format!("{title}/{title} (2026) Season {season}")
            } else {
                title.to_owned()
            };
            let name = format!("{title} - S{season:02}E{episode:02}.mkv");
            let rel = format!("{folder}/{name}");
            s.entries.push(Entry {
                rel: rel.clone(),
                name,
                folder,
                added_at: Some(100 - i as i64),
                ..Default::default()
            });
            if i == 0 && (n <= 5 || complete && n == 6) || i == 2 && n == 1 || movie {
                let completed = complete || n != 5;
                s.progress.insert(
                    rel.clone(),
                    Progress {
                        rel,
                        position: if completed { 1440. } else { 760. },
                        duration: 1440.,
                        completed,
                        updated_at: n as i64,
                        dismissed_at: None,
                    },
                );
            }
            episodes.push(json!({"title":format!("Episode {episode} - {}",names[n-1]),"season":season,"thumbnail":format!("ep{n:02}")}));
        }
        if i == 0 && s.anilist.connected == Some(true) {
            for n in 1..=2 {
                let key = format!("season:{title} / {title} (2026) Season {n}");
                metadata.insert(key,serde_json::from_value(json!({
                    "id":100+n,"anilistId":100+n,"provider":"anilist","siteUrl":"https://anilist.co/",
                    "title":{"english":title,"romaji":title},"genres":[],"coverImage":{"large":"cover9"},
                    "episodes":6,"streamingEpisodes":&episodes[(n-1)*6..n*6]
                })).unwrap());
            }
        }
        metadata.insert(format!("show:{title}"),serde_json::from_value(json!({
            "siteUrl":if i==0 {"https://www.tvmaze.com/"} else {"https://anilist.co/"},"id":i+1,"provider":if i==0 {"tvmaze"} else {"anilist"},"title":{"english":title,"romaji":title},"seasonYear":2026-i/2,
            "description":"A trio of night-shift detectives solves small mysteries in a canal city where every street lamp keeps a secret.",
            "genres":["Mystery","Slice of Life","Comedy"],"format":if movie{"MOVIE"}else{"TV"},"averageScore":81,
            "coverImage":{"large":format!("cover{}",if i==0{9}else{i})},"bannerImage":"banner",
            "episodes":episodes.len(),"streamingEpisodes":episodes
        })).unwrap());
    }
    s.library.shows = catalog::index(&s.entries, &metadata);
    if complete {
        s.library.picked_season = Some(0);
    } else if s.anilist.connected == Some(true) {
        s.library.watched.open = Some("season-actions-0".into());
    }
    if show {
        s.library.selected = s
            .library
            .shows
            .iter()
            .position(|show| show.media.name() == "Lantern Street Detectives");
    }
}

pub(crate) fn season_two(s: &mut AppState) {
    s.library.picked_season = Some(1);
}

pub(crate) fn watching_scene(s: &mut AppState) {
    s.library.filter = browse::Filter::Watching;
}
