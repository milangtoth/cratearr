//! Finding the source: YouTube Music album search, then track by track.

use std::ffi::OsString;

use serde_json::Value;
use tokio::time::{Instant, sleep_until};
use tokio_util::sync::CancellationToken;

use crate::{
    Candidate, Error, Fallback, WantedAlbum, WantedTrack,
    runner::{self, Output, Spec},
    score::{self, Found, clean_album_title, clean_channel, score_album, score_link, score_tracks},
    titles::{similarity, variants},
    urls::{self, AlbumRef, Link},
};

/// Album pages looked at per search, and candidates returned.
const MAX_ALBUMS: usize = 5;
/// Search results looked at per track when searching track by track.
const MAX_SONGS: usize = 3;
/// A candidate this good ends the search early (saves YouTube calls).
const GOOD_ENOUGH: f64 = 0.95;
/// Most tracks read from a link's playlist.
const MAX_LINK_TRACKS: usize = 200;
/// Titles skipped in playlists.
const GONE: &[&str] = &["[private video]", "[deleted video]"];

impl Fallback {
    /// Best first, at most 5. Tracks are searched one by one only when no album reaches 0.6.
    pub async fn find(&self, album: &WantedAlbum) -> Result<Vec<Candidate>, Error> {
        self.find_cancellable(album, &CancellationToken::new())
            .await
    }

    pub async fn find_cancellable(
        &self,
        album: &WantedAlbum,
        cancel: &CancellationToken,
    ) -> Result<Vec<Candidate>, Error> {
        if album.tracks.is_empty() {
            return Err(Error::Failed("the album has no tracks".into()));
        }
        let mut candidates = Vec::new();
        let query = format!("{} {}", album.artist, album.title);
        let search = self
            .lookup(
                &urls::search_url(&query, "albums"),
                true,
                MAX_ALBUMS,
                cancel,
            )
            .await?;
        let mut seen = Vec::new();
        for entry in entries(&search) {
            let Some(reference) = entry.url().and_then(|url| AlbumRef::parse(&url)) else {
                continue;
            };
            if seen.contains(&reference) {
                continue;
            }
            seen.push(reference.clone());
            let json = match self.lookup(&reference.url(), true, 0, cancel).await {
                Ok(json) => json,
                // One gone album page should not end the search.
                Err(Error::Unavailable(_) | Error::Failed(_)) => continue,
                Err(error) => return Err(error),
            };
            let Some(candidate) = album_candidate(album, &json) else {
                continue;
            };
            let done = candidate.score >= GOOD_ENOUGH;
            candidates.push(candidate);
            if done {
                break;
            }
        }

        if !candidates.iter().any(|c| c.score >= score::REVIEW)
            && let Some(tracks) = self.find_tracks(album, cancel).await?
        {
            candidates.push(tracks);
        }
        candidates.sort_by(|a, b| b.score.total_cmp(&a.score));
        candidates.truncate(MAX_ALBUMS);
        Ok(candidates)
    }

    /// Reads the tracks behind a link a person chose and pairs them with the
    /// wanted ones. The result is always for a person to look at.
    pub async fn load_link(
        &self,
        link: &Link,
        album: &WantedAlbum,
        cancel: &CancellationToken,
    ) -> Result<Candidate, Error> {
        // Which address to read: a song opened from a list means the list,
        // unless the album has one track.
        let single = album.tracks.len() == 1;
        let (url, video) = match link {
            Link::Video { id, list } => match list {
                Some(list) if !single => (urls::list_url(list), None),
                _ => (urls::watch_url(id), Some(id)),
            },
            other => (other.canonical(), None),
        };
        if video.is_some() && !single {
            return Err(Error::Link(format!(
                "This link is a single video, but the album has {} tracks.",
                album.tracks.len()
            )));
        }
        if album.tracks.is_empty() {
            return Err(Error::Failed("the album has no tracks".into()));
        }
        if video.is_some() {
            let json = self.lookup(&url, false, 0, cancel).await?;
            let found = Found {
                url: url.clone(),
                title: Entry(&json)
                    .str("track")
                    .or_else(|| Entry(&json).str("title"))
                    .ok_or_else(|| Error::Link("The link has no readable title.".into()))?,
                duration_s: Entry(&json).seconds(),
                channel: Entry(&json).channel(),
            };
            return Ok(score_link(album, None, url, &[found]));
        }
        let json = self.lookup(&url, true, MAX_LINK_TRACKS, cancel).await?;
        let found = found_tracks(&json);
        if found.is_empty() {
            return Err(Error::Link("The link has no tracks we can read.".into()));
        }
        let page = Entry(&json);
        let title = page.str("title").map(|t| clean_album_title(&t));
        // The same address as a search result gives, so duplicates can be dropped.
        let url = page
            .str("id")
            .and_then(|id| AlbumRef::from_playlist_id(&id))
            .map_or(url, |reference| reference.url());
        Ok(score_link(album, title.as_deref(), url, &found))
    }

    /// Searches `#songs` for every wanted track. Only results from the
    /// artist's own channel with a matching title and length count.
    async fn find_tracks(
        &self,
        album: &WantedAlbum,
        cancel: &CancellationToken,
    ) -> Result<Option<Candidate>, Error> {
        let mut picks: Vec<Option<Found>> = Vec::new();
        for wanted in &album.tracks {
            let query = format!("{} {}", album.artist, wanted.title);
            let search = match self
                .lookup(
                    &urls::search_url(&query, "songs"),
                    true,
                    MAX_SONGS * 2,
                    cancel,
                )
                .await
            {
                Ok(json) => json,
                Err(Error::Unavailable(_) | Error::Failed(_)) => {
                    picks.push(None);
                    continue;
                }
                Err(error) => return Err(error),
            };
            let mut pick = None;
            let mut looked = 0;
            for entry in entries(&search) {
                let Some(id) = entry.url().and_then(|url| urls::watch_id(&url)) else {
                    continue;
                };
                let title = entry.str("title").unwrap_or_default();
                // Cheap checks first: a live or remix result needs no lookup.
                if similarity(&wanted.title, &title) < 0.8
                    || variants(&title) != variants(&wanted.title)
                {
                    continue;
                }
                if looked == MAX_SONGS {
                    break;
                }
                looked += 1;
                let url = urls::watch_url(&id);
                let json = match self.lookup(&url, false, 0, cancel).await {
                    Ok(json) => json,
                    Err(Error::Unavailable(_) | Error::Failed(_)) => continue,
                    Err(error) => return Err(error),
                };
                let found = Found {
                    url,
                    title: Entry(&json).str("track").unwrap_or(title),
                    duration_s: Entry(&json).seconds(),
                    channel: Entry(&json).channel(),
                };
                if acceptable(album, wanted, &found) {
                    pick = Some(found);
                    break;
                }
            }
            picks.push(pick);
        }
        if picks.iter().all(Option::is_none) {
            return Ok(None);
        }
        let mut candidate = score_tracks(album, &picks);
        candidate.url = urls::search_url(&format!("{} {}", album.artist, album.title), "songs");
        Ok(Some(candidate))
    }

    /// One flat listing (`flat`), or the full data of one video.
    async fn lookup(
        &self,
        url: &str,
        flat: bool,
        take: usize,
        cancel: &CancellationToken,
    ) -> Result<Value, Error> {
        let mut args = self.base_args();
        args.push("-J".into());
        if flat {
            args.push("--flat-playlist".into());
        } else {
            args.extend(["--no-playlist".into(), "--skip-download".into()]);
        }
        if take > 0 {
            args.extend(["--playlist-items".into(), format!("1-{take}").into()]);
        }
        args.extend(["--".into(), OsString::from(url)]);
        self.pace(cancel).await?;
        let spec = Spec {
            name: "yt-dlp",
            program: self.options.programs.yt_dlp.clone(),
            args,
            envs: self.envs(),
            total: self.options.timing.lookup,
            stall: self.options.timing.stall,
            collect: true,
        };
        let output = runner::run(spec, cancel, |_| {}).await?;
        if !output.success {
            return Err(classify(&output));
        }
        serde_json::from_str(&output.stdout)
            .map_err(|_| Error::Failed("yt-dlp answered with something unexpected".into()))
    }

    /// At least `pace` between two lookups.
    async fn pace(&self, cancel: &CancellationToken) -> Result<(), Error> {
        let mut last = self.last_lookup.lock().await;
        let due = *last + self.options.timing.pace;
        tokio::select! {
            () = sleep_until(due) => {}
            () = cancel.cancelled() => return Err(Error::Cancelled),
        }
        *last = Instant::now();
        Ok(())
    }
}

/// Reads yt-dlp's complaint. 429, 403 and the bot check mean stop everything.
pub(crate) fn classify(output: &Output) -> Error {
    let text = output.stderr.join("\n").to_lowercase() + &output.stdout.to_lowercase();
    let line = output
        .stderr
        .iter()
        .rev()
        .find(|line| line.starts_with("ERROR:"))
        .map(|line| line.trim_start_matches("ERROR:").trim());
    let line = line.map(|l| clean_reason(l).chars().take(300).collect::<String>());
    let hard = ["http error 429", "not a bot", "too many requests"];
    let hit_hard = hard.iter().any(|needle| text.contains(needle));
    let hit_403 = text.contains("http error 403");
    if hit_hard || hit_403 {
        let reason = line.unwrap_or_else(|| {
            if hit_hard {
                "HTTP Error 429 or bot check"
            } else {
                "HTTP Error 403: Forbidden"
            }
            .to_owned()
        });
        tracing::warn!(reason, "YouTube blocked a request");
        return Error::Blocked {
            reason,
            forbidden: hit_403 && !hit_hard,
        };
    }
    if [
        "unavailable",
        "private video",
        "has been removed",
        "not available",
        "copyright",
        "members-only",
    ]
    .iter()
    .any(|needle| text.contains(needle))
    {
        return Error::Unavailable(line.unwrap_or_else(|| "video unavailable".into()));
    }
    Error::Failed(line.unwrap_or_else(|| "yt-dlp failed".into()))
}

/// Takes the query (signed media links), the fragment and file paths out of a
/// message, so it is safe to show and log.
fn clean_reason(text: &str) -> String {
    text.split_whitespace()
        .map(|word| {
            if word.starts_with("http://") || word.starts_with("https://") {
                word.split(['?', '#']).next().unwrap_or("").to_owned()
            } else if word.starts_with('/') || word.contains(":\\") {
                "<path>".to_owned()
            } else {
                word.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// A wrapper to read fields of one JSON object.
struct Entry<'a>(&'a Value);

impl Entry<'_> {
    fn str(&self, key: &str) -> Option<String> {
        self.0
            .get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    }

    fn url(&self) -> Option<String> {
        self.str("url").or_else(|| self.str("webpage_url"))
    }

    /// Whole seconds; `None` when YouTube gave no length (or 0).
    fn seconds(&self) -> Option<u32> {
        let value = self.0.get("duration")?.as_f64()?;
        (value.is_finite() && value >= 1.0 && value < f64::from(u32::MAX))
            .then(|| value.round() as u32)
    }

    fn channel(&self) -> Option<String> {
        self.str("channel")
            .or_else(|| self.str("uploader"))
            .or_else(|| {
                self.0
                    .get("artists")
                    .and_then(Value::as_array)
                    .and_then(|a| a.first())
                    .and_then(Value::as_str)
                    .map(str::to_string)
            })
    }
}

fn entries(json: &Value) -> Vec<Entry<'_>> {
    json.get("entries")
        .and_then(Value::as_array)
        .map(|list| list.iter().filter(|e| e.is_object()).map(Entry).collect())
        .unwrap_or_default()
}

/// The readable tracks of a playlist answer, with rebuilt addresses.
fn found_tracks(json: &Value) -> Vec<Found> {
    entries(json)
        .iter()
        .filter_map(|entry| {
            let id = urls::watch_id(&entry.url()?)?;
            let title = entry.str("title")?;
            if GONE.contains(&title.to_lowercase().as_str()) {
                return None;
            }
            Some(Found {
                url: urls::watch_url(&id),
                title,
                duration_s: entry.seconds(),
                channel: entry.channel(),
            })
        })
        .collect()
}

/// Scores an album playlist answer. `None` if it is not an album playlist.
fn album_candidate(wanted: &WantedAlbum, json: &Value) -> Option<Candidate> {
    let page = Entry(json);
    let id = page.str("id")?;
    let reference = AlbumRef::from_playlist_id(&id)?;
    let title = page.str("title")?;
    let found = found_tracks(json);
    if found.is_empty() {
        return None;
    }
    Some(score_album(wanted, &title, reference.url(), &found))
}

/// A single search result is only taken when everything we can check agrees.
fn acceptable(album: &WantedAlbum, wanted: &WantedTrack, found: &Found) -> bool {
    if similarity(&wanted.title, &found.title) < 0.85
        || variants(&wanted.title) != variants(&found.title)
    {
        return false;
    }
    if let (Some(w), Some(f)) = (wanted.duration_s, found.duration_s) {
        let tolerance = if w > 600 { (w / 100).max(3) } else { 3 };
        if w.abs_diff(f) > tolerance {
            return false;
        }
    }
    // The artist's "- Topic" channel or own channel.
    found.channel.as_deref().is_some_and(|channel| {
        channel.trim().ends_with(" - Topic")
            || similarity(&album.artist, &clean_channel(channel)) >= 0.8
    })
}
