//! Scores a YouTube Music album (or a set of single tracks) against what we want.
//!
//! score = 0.5 title + 0.3 duration + 0.1 track count + 0.1 channel trust
//! (docs/02 §5.2), then capped: anything that makes us unsure can reach review
//! (at most 0.84) but never an automatic download, and a wrong album or artist
//! fails.

use crate::{
    Candidate, SourceTrack, WantedAlbum, WantedTrack,
    titles::{normalize, similarity, variant_diff},
};

pub const DOWNLOAD: f64 = 0.85;
pub const REVIEW: f64 = 0.6;
/// Highest score of anything a person must look at.
const REVIEW_CAP: f64 = 0.84;
/// Highest score of a wrong album or artist.
const FAIL_CAP: f64 = 0.5;

/// One track as YouTube lists it.
#[derive(Debug, Clone)]
pub struct Found {
    pub url: String,
    pub title: String,
    pub duration_s: Option<u32>,
    pub channel: Option<String>,
}

/// "Daft Punk - Topic" is the artist's auto-generated channel.
pub fn clean_channel(channel: &str) -> String {
    let channel = channel.trim();
    channel
        .strip_suffix(" - Topic")
        .or_else(|| channel.strip_suffix("VEVO"))
        .unwrap_or(channel)
        .trim()
        .to_string()
}

fn various(artist: &str) -> bool {
    matches!(
        normalize(artist).as_str(),
        "various artists" | "various" | "va"
    )
}

fn same_artist(wanted: &str, found: &str) -> bool {
    if similarity(wanted, found) >= 0.8 {
        return true;
    }
    // "Daft Punk" in "Daft Punk, Pharrell Williams".
    let (a, b) = (normalize(wanted), normalize(found));
    !a.is_empty()
        && !b.is_empty()
        && (padded(&b).contains(&padded(&a)) || padded(&a).contains(&padded(&b)))
}

fn padded(text: &str) -> String {
    format!(" {text} ")
}

/// 1 official channel, 0.5 unknown, 0 somebody else.
fn trust(artist: &str, channel: Option<&str>) -> f64 {
    let Some(channel) = channel.filter(|c| !c.trim().is_empty()) else {
        return 0.5;
    };
    if various(artist) {
        return 0.5;
    }
    if channel.trim().ends_with(" - Topic") || same_artist(artist, &clean_channel(channel)) {
        1.0
    } else {
        0.0
    }
}

/// Allowed difference in seconds: 3, or 1 % for tracks over 10 minutes.
fn tolerance(wanted_s: u32) -> f64 {
    if wanted_s > 600 {
        (f64::from(wanted_s) * 0.01).max(3.0)
    } else {
        3.0
    }
}

/// 1 inside the tolerance, falling to 0 at three times the tolerance plus a second.
fn duration_score(wanted: u32, found: u32) -> f64 {
    let diff = f64::from(wanted.abs_diff(found));
    let tol = tolerance(wanted);
    if diff <= tol {
        1.0
    } else {
        (1.0 - (diff - tol) / (2.0 * tol + 1.0)).max(0.0)
    }
}

struct Pair {
    title: f64,
    duration: Option<f64>,
    trust: f64,
}

fn pair(artist: &str, wanted: &WantedTrack, found: &Found) -> Pair {
    let duration = match (wanted.duration_s, found.duration_s) {
        (Some(w), Some(f)) => Some(duration_score(w, f)),
        _ => None,
    };
    Pair {
        title: similarity(&wanted.title, &found.title),
        duration,
        trust: trust(artist, found.channel.as_deref()),
    }
}

/// Best order-preserving assignment of wanted tracks to found tracks, so extra
/// tracks of a deluxe edition and discs in one list do not shift the others.
fn align(wanted: &WantedAlbum, found: &[Found]) -> Vec<Option<usize>> {
    let (n, m) = (wanted.tracks.len(), found.len());
    let weight = |i: usize, j: usize| -> Option<f64> {
        let p = pair(&wanted.artist, &wanted.tracks[i], &found[j]);
        (p.title >= 0.6).then(|| p.title + 0.3 * p.duration.unwrap_or(0.5))
    };
    // best[i][j]: best total using the first i wanted and first j found tracks.
    let mut best = vec![vec![0.0_f64; m + 1]; n + 1];
    for i in 1..=n {
        for j in 1..=m {
            let skip = best[i - 1][j].max(best[i][j - 1]);
            best[i][j] = match weight(i - 1, j - 1) {
                Some(w) => skip.max(best[i - 1][j - 1] + w),
                None => skip,
            };
        }
    }
    let mut result = vec![None; n];
    let (mut i, mut j) = (n, m);
    while i > 0 && j > 0 {
        let paired =
            weight(i - 1, j - 1).filter(|w| (best[i][j] - (best[i - 1][j - 1] + w)).abs() < 1e-9);
        if paired.is_some() {
            result[i - 1] = Some(j - 1);
            i -= 1;
            j -= 1;
        } else if (best[i][j] - best[i - 1][j]).abs() < 1e-9 {
            i -= 1;
        } else {
            j -= 1;
        }
    }
    result
}

/// Scores one album playlist. `album_title` is what YouTube says.
pub fn score_album(
    wanted: &WantedAlbum,
    album_title: &str,
    url: String,
    found: &[Found],
) -> Candidate {
    finish_album(wanted, Some(album_title), url, found, &align(wanted, found))
}

/// Scores a link a person chose. Pairing is more forgiving than for a search,
/// because a person checks the result: the strict alignment first, then leftover
/// tracks that fit by title and length in any order, then, when the counts are
/// equal, the rest by position. The score only informs; the job always goes to
/// review.
pub fn score_link(
    wanted: &WantedAlbum,
    album_title: Option<&str>,
    url: String,
    found: &[Found],
) -> Candidate {
    let mut aligned = align(wanted, found);
    let mut free: Vec<usize> = (0..found.len())
        .filter(|j| !aligned.contains(&Some(*j)))
        .collect();
    for (i, slot) in aligned.iter_mut().enumerate() {
        if slot.is_some() {
            continue;
        }
        let best = free
            .iter()
            .filter_map(|&j| {
                let p = pair(&wanted.artist, &wanted.tracks[i], &found[j]);
                let fits = match p.duration {
                    Some(d) => d >= 1.0 && p.title >= 0.6,
                    None => p.title >= 0.8,
                };
                fits.then_some((j, p.title))
            })
            .max_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((j, _)) = best {
            *slot = Some(j);
            free.retain(|&f| f != j);
        }
    }
    let mut by_position = vec![false; aligned.len()];
    if found.len() == wanted.tracks.len() {
        let open: Vec<usize> = (0..aligned.len())
            .filter(|&i| aligned[i].is_none())
            .collect();
        for (&i, &j) in open.iter().zip(&free) {
            aligned[i] = Some(j);
            by_position[i] = true;
        }
    }
    let mut candidate = finish_album(wanted, album_title, url, found, &aligned);
    candidate.from_link = true;
    for (i, _) in by_position.iter().enumerate().filter(|(_, b)| **b) {
        if let Some(track) = candidate.tracks[i].as_mut() {
            track.by_position = true;
            track.score = track.score.min(0.2);
            candidate.notes.push(format!(
                "track {} was paired by position: \"{}\"",
                i + 1,
                track.title
            ));
        }
    }
    candidate
}

fn finish_album(
    wanted: &WantedAlbum,
    album_title: Option<&str>,
    url: String,
    found: &[Found],
    aligned: &[Option<usize>],
) -> Candidate {
    let picks: Vec<Option<&Found>> = aligned.iter().map(|i| i.map(|i| &found[i])).collect();
    // Reject words in tracks that matched nothing (an album of remixes).
    let stray: Vec<&'static str> = found
        .iter()
        .enumerate()
        .filter(|(i, _)| !aligned.contains(&Some(*i)))
        .flat_map(|(_, f)| {
            wanted
                .tracks
                .iter()
                .map(|w| variant_diff(&w.title, &f.title))
                .min_by_key(Vec::len)
                .unwrap_or_default()
        })
        .collect();
    let mut candidate = assemble(wanted, &picks, found.len(), album_title, false, stray);
    candidate.url = url;
    candidate
}

/// Scores tracks found one by one (`picks` is in the order of `wanted`).
pub fn score_tracks(wanted: &WantedAlbum, picks: &[Option<Found>]) -> Candidate {
    let refs: Vec<Option<&Found>> = picks.iter().map(Option::as_ref).collect();
    let mut candidate = assemble(
        wanted,
        &refs,
        picks.iter().flatten().count(),
        None,
        true,
        vec![],
    );
    candidate.by_track = true;
    candidate
}

fn assemble(
    wanted: &WantedAlbum,
    picks: &[Option<&Found>],
    found_total: usize,
    album_title: Option<&str>,
    by_track: bool,
    stray_reject: Vec<&'static str>,
) -> Candidate {
    let n = wanted.tracks.len().max(1);
    let mut notes = Vec::new();
    let mut cap = f64::INFINITY;
    let mut reject: Vec<&'static str> = stray_reject;

    let (mut title_sum, mut dur_sum, mut trust_sum) = (0.0, 0.0, 0.0);
    let (mut aligned, mut unverified, mut missing) = (0_usize, 0_usize, 0_usize);
    let mut tracks = Vec::with_capacity(picks.len());
    let mut channels: Vec<String> = Vec::new();

    for (index, (w, pick)) in wanted.tracks.iter().zip(picks).enumerate() {
        let Some(f) = pick else {
            missing += 1;
            notes.push(format!("no match for track {} \"{}\"", index + 1, w.title));
            tracks.push(None);
            continue;
        };
        let p = pair(&wanted.artist, w, f);
        aligned += 1;
        title_sum += p.title;
        trust_sum += p.trust;
        match p.duration {
            Some(d) => {
                dur_sum += d;
                if d == 0.0 {
                    cap = cap.min(REVIEW_CAP);
                    notes.push(format!("track {} has a very different length", index + 1));
                }
            }
            None => {
                unverified += 1;
                dur_sum += 0.5;
            }
        }
        if p.title < 0.8 {
            cap = cap.min(REVIEW_CAP);
            notes.push(format!(
                "track {} title differs: \"{}\"",
                index + 1,
                f.title
            ));
        }
        reject.extend(variant_diff(&w.title, &f.title));
        if by_track && p.trust < 1.0 {
            cap = cap.min(REVIEW_CAP);
            notes.push(format!(
                "track {} is not from the artist's channel",
                index + 1
            ));
        }
        if let Some(c) = &f.channel {
            channels.push(clean_channel(c));
        }
        let d = p.duration.unwrap_or(0.5);
        tracks.push(Some(SourceTrack {
            url: f.url.clone(),
            title: f.title.clone(),
            duration_s: f.duration_s,
            channel: f.channel.clone(),
            score: round((5.0 * p.title + 3.0 * d + p.trust) / 9.0),
            by_position: false,
        }));
    }

    let artist = most_common(&channels).unwrap_or_default();
    let title = title_sum / n as f64;
    let duration = if aligned == 0 {
        0.0
    } else {
        dur_sum / aligned as f64
    };
    let trust_c = if aligned == 0 {
        0.0
    } else {
        trust_sum / aligned as f64
    };
    let count = {
        let (m, w) = (found_total as f64, wanted.tracks.len() as f64);
        if found_total == wanted.tracks.len() {
            1.0
        } else if m > w {
            (1.0 - (m - w) / w).max(0.5)
        } else {
            (m / w).powi(2)
        }
    };
    let mut score = 0.5 * title + 0.3 * duration + 0.1 * count + 0.1 * trust_c;

    if missing > 0 {
        cap = cap.min(REVIEW_CAP);
    }
    if unverified as f64 > 0.25 * n as f64 {
        cap = cap.min(REVIEW_CAP);
        notes.push(format!(
            "{unverified} tracks without a length, cannot check them"
        ));
    }
    if found_total > wanted.tracks.len() && !by_track {
        notes.push(format!(
            "{} extra tracks (other edition), they are skipped",
            found_total - wanted.tracks.len()
        ));
    }

    let mut album = String::new();
    if let Some(title) = album_title {
        album = clean_album_title(title);
        let sim = similarity(&wanted.title, &album);
        reject.extend(variant_diff(&wanted.title, &album));
        if sim < 0.7 {
            cap = cap.min(FAIL_CAP);
            notes.push(format!("album title differs: \"{album}\""));
        } else if sim < 0.95 {
            cap = cap.min(REVIEW_CAP);
            notes.push(format!("album title is close but not equal: \"{album}\""));
        }
    }
    if !various(&wanted.artist) && aligned > 0 {
        if artist.is_empty() {
            cap = cap.min(REVIEW_CAP);
            notes.push("artist unknown".into());
        } else if !same_artist(&wanted.artist, &artist) {
            cap = cap.min(FAIL_CAP);
            notes.push(format!("other artist: \"{artist}\""));
        }
    }
    reject.sort_unstable();
    reject.dedup();

    if !reject.is_empty() {
        cap = cap.min(REVIEW_CAP);
        notes.push(format!("reject words: {}", reject.join(", ")));
    }
    score = score.min(cap);

    Candidate {
        title: if album.is_empty() {
            wanted.title.clone()
        } else {
            album
        },
        artist,
        url: String::new(),
        by_track: false,
        score: round(score),
        tracks,
        notes,
        from_link: false,
    }
}

/// "Album - Discovery" is how YouTube Music names the playlist of an album.
pub fn clean_album_title(title: &str) -> String {
    let title = title.trim();
    for prefix in ["Album - ", "EP - ", "Single - "] {
        if let Some(rest) = title.strip_prefix(prefix) {
            return rest.trim().to_string();
        }
    }
    title.to_string()
}

fn most_common(values: &[String]) -> Option<String> {
    let mut best: Option<(&String, usize)> = None;
    for v in values.iter().filter(|v| !v.is_empty()) {
        let count = values.iter().filter(|o| *o == v).count();
        if best.is_none_or(|(_, c)| count > c) {
            best = Some((v, count));
        }
    }
    best.map(|(v, _)| v.clone())
}

fn round(value: f64) -> f64 {
    (value * 1000.0).round() / 1000.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Verdict;

    const DISCOVERY: [(&str, u32); 14] = [
        ("One More Time", 321),
        ("Aerodynamic", 213),
        ("Digital Love", 302),
        ("Harder, Better, Faster, Stronger", 227),
        ("Crescendolls", 212),
        ("Nightvision", 105),
        ("Superheroes", 238),
        ("High Life", 202),
        ("Something About Us", 233),
        ("Voyager", 228),
        ("Veridis Quo", 346),
        ("Short Circuit", 207),
        ("Face to Face", 241),
        ("Too Long", 601),
    ];

    fn wanted(tracks: &[(&str, u32)]) -> WantedAlbum {
        WantedAlbum {
            artist: "Daft Punk".into(),
            title: "Discovery".into(),
            release_date: Some("2001-03-12".into()),
            album_type: "Album".into(),
            tracks: tracks
                .iter()
                .enumerate()
                .map(|(i, (title, secs))| WantedTrack {
                    disc: 1,
                    position: i as u32 + 1,
                    title: (*title).into(),
                    duration_s: Some(*secs),
                    isrc: None,
                })
                .collect(),
        }
    }

    fn found(tracks: &[(&str, u32)], channel: &str) -> Vec<Found> {
        tracks
            .iter()
            .enumerate()
            .map(|(i, (title, secs))| Found {
                url: format!("https://music.youtube.com/watch?v=aaaaaaaaa{i:02}"),
                title: (*title).into(),
                duration_s: Some(*secs),
                channel: Some(channel.into()),
            })
            .collect()
    }

    fn score(w: &WantedAlbum, album: &str, f: &[Found]) -> Candidate {
        score_album(
            w,
            album,
            "https://music.youtube.com/playlist?list=OLAK5uy_x".into(),
            f,
        )
    }

    fn discovery() -> (WantedAlbum, Vec<Found>) {
        (wanted(&DISCOVERY), found(&DISCOVERY, "Daft Punk"))
    }

    #[test]
    fn the_right_album_downloads() {
        let (w, f) = discovery();
        let c = score(&w, "Album - Discovery", &f);
        assert_eq!(c.verdict(), Verdict::Download, "{c:?}");
        assert!(c.score > 0.99);
        assert_eq!(c.artist, "Daft Punk");
        assert_eq!(c.title, "Discovery");
        assert!(c.tracks.iter().all(Option::is_some));
        assert!(!c.by_track);
    }

    #[test]
    fn small_differences_in_titles_and_lengths_are_fine() {
        let (w, _) = discovery();
        let mut titles: Vec<(String, u32)> = DISCOVERY
            .iter()
            .map(|(t, s)| (t.to_string(), s + 1))
            .collect();
        titles[0].0 = "One More Time (Remastered 2011)".into();
        titles[1].0 = "Aerodynamic - 2021 Remaster".into();
        titles[3].0 = "Harder Better Faster Stronger (feat. Nobody)".into();
        let list: Vec<(&str, u32)> = titles.iter().map(|(t, s)| (t.as_str(), *s)).collect();
        let c = score(
            &w,
            "Album - Discovery (Deluxe Edition)",
            &found(&list, "Daft Punk - Topic"),
        );
        assert_eq!(c.verdict(), Verdict::Download, "{c:?}");
        // 601 against 602 on the long track: also inside 1 %.
    }

    #[test]
    fn deluxe_editions_with_extra_tracks_keep_our_order() {
        let (w, _) = discovery();
        let mut list = DISCOVERY.to_vec();
        list.insert(3, ("Bonus Interlude", 99));
        list.push(("Hidden Bonus", 150));
        list.push(("Another Bonus", 151));
        let c = score(&w, "Album - Discovery", &found(&list, "Daft Punk"));
        assert_eq!(c.verdict(), Verdict::Download, "{c:?}");
        assert_eq!(c.tracks.len(), 14);
        assert_eq!(
            c.tracks[3].as_ref().unwrap().title,
            "Harder, Better, Faster, Stronger"
        );
        assert!(c.notes.iter().any(|n| n.contains("3 extra tracks")));
    }

    #[test]
    fn multi_disc_albums_in_one_list() {
        let mut w = wanted(&DISCOVERY);
        for (i, t) in w.tracks.iter_mut().enumerate() {
            t.disc = if i < 7 { 1 } else { 2 };
            t.position = (i as u32 % 7) + 1;
        }
        let c = score(&w, "Album - Discovery", &found(&DISCOVERY, "Daft Punk"));
        assert_eq!(c.verdict(), Verdict::Download, "{c:?}");
    }

    #[test]
    fn a_wrong_album_by_the_right_artist_never_reaches_download() {
        let (w, _) = discovery();
        let alive = [
            ("Intro / Radio Station", 63),
            ("Robot Rock / Oh Yeah", 470),
            ("Touch It / Technologic", 305),
            ("Television Rules the Nation / Crescendolls", 248),
            ("Too Long / Steam Machine", 250),
            ("Around the World / Harder, Better, Faster, Stronger", 449),
            ("Burnin' / Too Long", 435),
            ("Face to Face / Short Circuit", 280),
            ("Prime Time of Your Life / Brainwasher", 280),
            ("Rollin' & Scratchin'", 280),
            ("Alive", 350),
            ("Superheroes / Human After All", 440),
            ("One More Time / Aerodynamic", 250),
            ("Encore", 260),
        ];
        let c = score(&w, "Album - Alive 2007", &found(&alive, "Daft Punk"));
        assert_eq!(c.verdict(), Verdict::Fail, "{c:?}");

        // A compilation with some of the same songs under another title.
        let hits: Vec<(&str, u32)> = DISCOVERY[..8].to_vec();
        let c = score(&w, "Album - Greatest Hits", &found(&hits, "Daft Punk"));
        assert_ne!(c.verdict(), Verdict::Download, "{c:?}");

        // The same songs, another title, same count: still no automatic download.
        let c = score(
            &w,
            "Album - Discovery Sessions",
            &found(&DISCOVERY, "Daft Punk"),
        );
        assert_ne!(c.verdict(), Verdict::Download, "{c:?}");
        let c = score(&w, "Album - Nothing Alike", &found(&DISCOVERY, "Daft Punk"));
        assert_eq!(c.verdict(), Verdict::Fail, "{c:?}");

        // Same titles, other recordings (live album with the studio titles).
        let other: Vec<(&str, u32)> = DISCOVERY.iter().map(|(t, s)| (*t, s + 40)).collect();
        let c = score(&w, "Album - Discovery", &found(&other, "Daft Punk"));
        assert_ne!(c.verdict(), Verdict::Download, "{c:?}");

        // Another year of the same album name.
        let mut w97 = w.clone();
        w97.title = "Alive 1997".into();
        let c = score(&w97, "Album - Alive 2007", &found(&DISCOVERY, "Daft Punk"));
        assert_ne!(c.verdict(), Verdict::Download, "{c:?}");
    }

    #[test]
    fn another_artist_fails() {
        let (w, _) = discovery();
        let c = score(
            &w,
            "Album - Discovery",
            &found(&DISCOVERY, "Karaoke Planet"),
        );
        assert_eq!(c.verdict(), Verdict::Fail, "{c:?}");
        assert!(c.notes.iter().any(|n| n.contains("other artist")));
    }

    #[test]
    fn remixes_covers_and_karaoke_never_download() {
        let (w, _) = discovery();
        for (suffix, album, channel) in [
            (" (Remix)", "Album - Discovery (Remixes)", "Daft Punk"),
            (
                " (Karaoke Version)",
                "Album - Discovery (Karaoke Version)",
                "Daft Punk",
            ),
            (" (Cover)", "Album - Discovery (Tribute)", "Daft Punk"),
            (" (Sped Up)", "Album - Discovery", "Daft Punk"),
            (" - Live", "Album - Discovery Live", "Daft Punk"),
            (" (Instrumental)", "Album - Discovery", "Daft Punk - Topic"),
            (" (Nightcore)", "Album - Discovery", "Nightcore Fan"),
        ] {
            let list: Vec<(String, u32)> = DISCOVERY
                .iter()
                .map(|(t, s)| (format!("{t}{suffix}"), *s))
                .collect();
            let list: Vec<(&str, u32)> = list.iter().map(|(t, s)| (t.as_str(), *s)).collect();
            let c = score(&w, album, &found(&list, channel));
            assert_ne!(c.verdict(), Verdict::Download, "{suffix}: {c:?}");
            assert!(c.score <= REVIEW_CAP, "{suffix}: {c:?}");
        }
    }

    #[test]
    fn a_single_live_track_caps_the_album_at_review() {
        let (w, _) = discovery();
        let mut list = DISCOVERY.to_vec();
        list[1].0 = "Aerodynamic (Live)";
        let c = score(&w, "Album - Discovery", &found(&list, "Daft Punk"));
        assert_eq!(c.verdict(), Verdict::Review, "{c:?}");
        assert!(c.notes.iter().any(|n| n.contains("reject words: live")));
    }

    #[test]
    fn a_live_album_we_asked_for_is_fine() {
        let mut w = wanted(&DISCOVERY[..3]);
        w.title = "Alive 2007".into();
        for t in &mut w.tracks {
            t.title = format!("{} (Live)", t.title);
        }
        let list: Vec<(String, u32)> = DISCOVERY[..3]
            .iter()
            .map(|(t, s)| (format!("{t} - Live"), *s))
            .collect();
        let list: Vec<(&str, u32)> = list.iter().map(|(t, s)| (t.as_str(), *s)).collect();
        let c = score(&w, "Album - Alive 2007", &found(&list, "Daft Punk"));
        assert_eq!(c.verdict(), Verdict::Download, "{c:?}");
    }

    #[test]
    fn extra_live_or_remix_tracks_in_a_deluxe_edition_need_a_person() {
        // Every wanted track matches, but the edition carries reject words.
        let (w, _) = discovery();
        let mut list = DISCOVERY.to_vec();
        list.push(("One More Time (Live)", 330));
        list.push(("Aerodynamic (Remix)", 300));
        let c = score(
            &w,
            "Album - Discovery (Deluxe Edition)",
            &found(&list, "Daft Punk"),
        );
        assert_eq!(c.verdict(), Verdict::Review, "{c:?}");
        assert!(c.notes.iter().any(|n| n.contains("reject words")));
    }

    #[test]
    fn serializes_as_the_api_contract_wants() {
        let (w, f) = discovery();
        let c = score(&w, "Album - Discovery", &f);
        let json = serde_json::to_value(&c).unwrap();
        assert_eq!(json["byTrack"], false);
        assert_eq!(json["tracks"][0]["durationS"], 321);
        let back: Candidate = serde_json::from_value(json).unwrap();
        assert_eq!(back, c);
    }

    #[test]
    fn a_missing_track_needs_a_person() {
        let (w, _) = discovery();
        let mut list = DISCOVERY.to_vec();
        list.remove(5);
        let c = score(&w, "Album - Discovery", &found(&list, "Daft Punk"));
        assert_eq!(c.verdict(), Verdict::Review, "{c:?}");
        assert!(c.tracks[5].is_none());
        assert_eq!(c.tracks.iter().flatten().count(), 13);
    }

    #[test]
    fn a_very_different_length_needs_a_person() {
        let (w, _) = discovery();
        let mut list = DISCOVERY.to_vec();
        list[2].1 += 25;
        let c = score(&w, "Album - Discovery", &found(&list, "Daft Punk"));
        assert_eq!(c.verdict(), Verdict::Review, "{c:?}");
    }

    #[test]
    fn long_tracks_get_one_percent() {
        let (mut w, f) = discovery();
        w.tracks[13].duration_s = Some(607);
        assert_eq!(score(&w, "Discovery", &f).verdict(), Verdict::Download);
        w.tracks[13].duration_s = Some(640);
        assert_eq!(score(&w, "Discovery", &f).verdict(), Verdict::Review);
    }

    #[test]
    fn tracks_without_a_length() {
        let (w, mut f) = discovery();
        // One of 14 on the YouTube side: still fine.
        f[4].duration_s = None;
        let c = score(&w, "Discovery", &f);
        assert_eq!(c.verdict(), Verdict::Download, "{c:?}");
        assert_eq!(c.tracks[4].as_ref().unwrap().duration_s, None);
        // Five of 14: cannot check, so a person looks.
        for t in &mut f[..5] {
            t.duration_s = None;
        }
        let c = score(&w, "Discovery", &f);
        assert_eq!(c.verdict(), Verdict::Review, "{c:?}");
        // No length on our side at all.
        let (mut w, f) = discovery();
        for t in &mut w.tracks {
            t.duration_s = None;
        }
        let c = score(&w, "Discovery", &f);
        assert_eq!(c.verdict(), Verdict::Review, "{c:?}");
        // Zero length from YouTube is no length.
        assert!(c.score.is_finite());
    }

    #[test]
    fn empty_or_odd_input_does_not_panic() {
        let (w, _) = discovery();
        let c = score(&w, "", &[]);
        assert_eq!(c.verdict(), Verdict::Fail);
        let mut empty = w.clone();
        empty.tracks.clear();
        let c = score(&empty, "Discovery", &found(&DISCOVERY, "Daft Punk"));
        assert!(c.score.is_finite());
        let c = score_tracks(&w, &vec![None; 14]);
        assert_eq!(c.verdict(), Verdict::Fail);
    }

    #[test]
    fn non_latin_and_emoji_albums() {
        let tracks = [
            ("夜に駆ける", 261),
            ("群青", 270),
            ("🎵", 100),
            ("Привет, мир!", 200),
        ];
        let mut w = wanted(&tracks);
        w.artist = "YOASOBI".into();
        w.title = "THE BOOK".into();
        let c = score(&w, "Album - THE BOOK", &found(&tracks, "YOASOBI"));
        assert_eq!(c.verdict(), Verdict::Download, "{c:?}");
        let other = [("怪物", 261), ("勇者", 270), ("🔥", 100), ("Пока", 200)];
        let c = score(&w, "Album - THE BOOK", &found(&other, "YOASOBI"));
        assert_eq!(c.verdict(), Verdict::Fail, "{c:?}");
    }

    #[test]
    fn single_tracks_from_the_artists_channel() {
        let (w, f) = discovery();
        let picks: Vec<Option<Found>> = f.into_iter().map(Some).collect();
        let c = score_tracks(&w, &picks);
        assert!(c.by_track);
        assert_eq!(c.verdict(), Verdict::Download, "{c:?}");
        let mut picks = picks;
        picks[2] = None;
        assert_eq!(score_tracks(&w, &picks).verdict(), Verdict::Review);
        picks[2] = Some(Found {
            url: "https://music.youtube.com/watch?v=bbbbbbbbbbb".into(),
            title: "Digital Love".into(),
            duration_s: Some(302),
            channel: Some("Some Uploader".into()),
        });
        let c = score_tracks(&w, &picks);
        assert_ne!(c.verdict(), Verdict::Download, "{c:?}");
    }

    #[test]
    fn various_artists_albums_skip_the_artist_check() {
        let (mut w, f) = discovery();
        w.artist = "Various Artists".into();
        let mut f = f;
        for (i, t) in f.iter_mut().enumerate() {
            t.channel = Some(format!("Artist {i}"));
        }
        let c = score(&w, "Album - Discovery", &f);
        assert_eq!(c.verdict(), Verdict::Download, "{c:?}");
    }

    #[test]
    fn a_link_pairs_more_forgivingly_than_a_search() {
        let album = wanted(&DISCOVERY);
        // Another order
        let mut shuffled = DISCOVERY.to_vec();
        shuffled.reverse();
        let reversed = score_link(
            &album,
            Some("Discovery"),
            "u".into(),
            &found(&shuffled, "Daft Punk"),
        );
        assert!(reversed.from_link);
        assert!(reversed.tracks.iter().all(Option::is_some));
        assert!(reversed.tracks.iter().flatten().all(|t| !t.by_position));
        // Other script, equal counts: paired by position, with a note
        let other: Vec<(&str, u32)> = DISCOVERY.iter().map(|(_, s)| ("ワン", *s)).collect();
        let by_position = score_link(&album, None, "u".into(), &found(&other, "Daft Punk"));
        assert!(
            by_position
                .tracks
                .iter()
                .flatten()
                .all(|t| t.by_position && t.score <= 0.2)
        );
        assert!(
            by_position
                .notes
                .iter()
                .any(|n| n.contains("paired by position"))
        );
        // Other script, one track too many: nothing is guessed
        let mut more = other.clone();
        more.push(("ボーナス", 100));
        let unequal = score_link(&album, None, "u".into(), &found(&more, "Daft Punk"));
        assert!(unequal.tracks.iter().all(Option::is_none));
        // A search keeps its strict scoring
        let strict = score_album(&album, "Discovery", "u".into(), &found(&other, "Daft Punk"));
        assert!(strict.tracks.iter().all(Option::is_none));
        assert!(!strict.from_link);
    }
}
