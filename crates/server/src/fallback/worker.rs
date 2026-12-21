//! The queue's worker: one album at a time, from matching to the hand-off.
//! A restart runs a job again from its state. Nothing here holds the sync lock
//! or a database transaction while a download runs.

use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};

use cratearr_fallback::{
    Candidate, Downloaded, Error as FallbackError, Link, Tags, Verdict, WantedAlbum, WantedTrack,
    join_inside, tag, track_path,
};
use cratearr_metadata::MusicId;
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use tokio::{sync::Semaphore, task::JoinSet};

use super::{ACTIVE, handoff, note, pause, safe_message};
use crate::{
    AppState,
    auth::now,
    media::Media,
    notify::{self, Message},
    sync,
};

#[derive(Debug, Clone, FromRow)]
pub struct Job {
    pub id: i64,
    pub request_id: Option<i64>,
    pub album_media_id: i64,
    pub state: String,
    pub trigger: String,
    pub wanted: Option<String>,
    pub meta: Option<String>,
    pub candidates: Option<String>,
    pub link: Option<String>,
    pub chosen: Option<i64>,
    pub match_score: Option<f64>,
    pub codec: Option<String>,
    pub bitrate_kbps: Option<i64>,
    pub placement: Option<String>,
    pub progress: f64,
    pub tracks_total: i64,
    pub tracks_done: i64,
    pub last_error: Option<String>,
    pub trackfiles_before: Option<String>,
    pub import_command: Option<i64>,
    pub attempts: i64,
    pub created_at: String,
    pub updated_at: String,
}

impl Job {
    pub async fn find(state: &AppState, id: i64) -> sqlx::Result<Option<Self>> {
        sqlx::query_as("SELECT * FROM download_job WHERE id = ?")
            .bind(id)
            .fetch_optional(&state.db)
            .await
    }

    pub fn wanted(&self) -> Vec<Wanted> {
        let parsed = self.wanted.as_deref().map(serde_json::from_str);
        parsed.and_then(Result::ok).unwrap_or_default()
    }

    pub fn meta(&self) -> Meta {
        let parsed = self.meta.as_deref().map(serde_json::from_str);
        parsed.and_then(Result::ok).unwrap_or_default()
    }

    pub fn candidates(&self) -> Vec<Candidate> {
        let parsed = self.candidates.as_deref().map(serde_json::from_str);
        parsed.and_then(Result::ok).unwrap_or_default()
    }
}

/// A track of the provider's list.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Wanted {
    pub disc: u32,
    pub position: u32,
    pub title: String,
    pub artist: String,
    pub duration_s: Option<u32>,
    pub isrc: Option<String>,
}

/// Where a file went, relative to the folder of the placement.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileRef {
    pub path: String,
    pub disc: u32,
    pub position: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Meta {
    pub genre: Option<String>,
    pub label: Option<String>,
    pub cover: Option<String>,
    #[serde(default)]
    pub files: Vec<FileRef>,
}

/// The loop of the server process. Tests call `process_next` themselves.
pub async fn work(state: AppState) {
    loop {
        match process_next(&state).await {
            Ok(true) => continue,
            Ok(false) => {}
            Err(error) => tracing::error!(error = format!("{error:#}"), "fallback worker failed"),
        }
        tokio::select! {
            () = tokio::time::sleep(Duration::from_secs(5)) => {}
            () = state.fallback.wake.notified() => {}
        }
    }
}

/// Runs the next job that can run. Returns whether there was one.
pub async fn process_next(state: &AppState) -> anyhow::Result<bool> {
    if !super::active(state).await || state.fallback.paused_until() > now() {
        return Ok(false);
    }
    // One album at a time. Also keeps two callers from importing twice.
    let _turn = state.fallback.busy.lock().await;
    let id: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM download_job
         WHERE state IN ('importing', 'queued', 'matching') AND coalesce(retry_at, 0) <= ?
         ORDER BY CASE state WHEN 'importing' THEN 0 WHEN 'queued' THEN 1 ELSE 2 END, id LIMIT 1",
    )
    .bind(now())
    .fetch_optional(&state.db)
    .await?;
    let Some(id) = id else {
        return Ok(false);
    };
    if let Err(error) = run(state, id).await {
        tracing::error!(
            job = id,
            error = format!("{error:#}"),
            "a fallback job broke"
        );
        fail(state, id, "Something went wrong. See the server log.").await;
    }
    state.fallback.forget(id);
    Ok(true)
}

async fn run(state: &AppState, id: i64) -> anyhow::Result<()> {
    loop {
        let Some(job) = Job::find(state, id).await? else {
            clean_all(state, id).await;
            return Ok(());
        };
        match job.state.as_str() {
            "matching" => matching(state, &job).await?,
            "queued" => download(state, &job).await?,
            "importing" => handoff::run(state, &job).await?,
            _ => return Ok(()),
        }
        let Some(next) = Job::find(state, id).await? else {
            clean_all(state, id).await;
            return Ok(());
        };
        // A step that changed nothing has paused the queue.
        if next.state == job.state {
            return Ok(());
        }
    }
}

// Helpers -------------------------------------------------------------------

/// Moves the state, if the job is still in `from`. `false`: it changed or is gone.
pub async fn set_state(state: &AppState, id: i64, from: &str, to: &str) -> sqlx::Result<bool> {
    let changed = sqlx::query(
        "UPDATE download_job SET state = ?, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ')
         WHERE id = ? AND state = ?",
    )
    .bind(to)
    .bind(id)
    .bind(from)
    .execute(&state.db)
    .await?;
    Ok(changed.rows_affected() == 1)
}

/// What to tell a person about an error of the crate.
fn describe(error: &FallbackError) -> String {
    match error {
        FallbackError::Missing(name) => format!("{name} is not installed."),
        FallbackError::Blocked { .. } => "YouTube is blocking requests.".into(),
        FallbackError::Unavailable(reason) => format!("Not available: {}", safe_message(reason)),
        FallbackError::Cancelled => "Cancelled.".into(),
        FallbackError::TimedOut => "YouTube took too long to answer.".into(),
        FallbackError::Link(reason) | FallbackError::Failed(reason) => safe_message(reason),
        FallbackError::Io(_) => "A file could not be written.".into(),
    }
}

/// What to tell a person when their link did not work.
fn describe_link(error: &FallbackError) -> String {
    match error {
        FallbackError::Unavailable(reason) => {
            format!("The link is not available: {}", safe_message(reason))
        }
        FallbackError::Failed(reason) => {
            format!("The link could not be read: {}", safe_message(reason))
        }
        other => describe(other),
    }
}

/// A link that gave nothing: back to the earlier matches with the reason, or
/// failed when there are none. The link is not kept.
async fn link_error(state: &AppState, job: &Job, message: &str) -> anyhow::Result<()> {
    if job.candidates().is_empty() {
        fail(state, job.id, message).await;
        return Ok(());
    }
    let message = safe_message(message);
    let changed = sqlx::query(
        "UPDATE download_job SET state = 'review', last_error = ?, link = NULL,
           updated_at = strftime('%Y-%m-%dT%H:%M:%fZ')
         WHERE id = ? AND state = 'matching'",
    )
    .bind(&message)
    .bind(job.id)
    .execute(&state.db)
    .await?;
    if changed.rows_affected() == 1 {
        tracing::warn!(job = job.id, message, "a link did not work");
        finished(state, job.id, "error", &message).await;
        state.wake.all();
    }
    Ok(())
}

/// Ends a job with an error, unless a person already ended it.
pub async fn fail(state: &AppState, id: i64, message: &str) {
    let message = safe_message(message);
    let changed = sqlx::query(sqlx::AssertSqlSafe(format!(
        "UPDATE download_job SET state = 'failed', last_error = ?,
           updated_at = strftime('%Y-%m-%dT%H:%M:%fZ')
         WHERE id = ? AND state IN ({ACTIVE})"
    )))
    .bind(&message)
    .bind(id)
    .execute(&state.db)
    .await;
    if !changed.is_ok_and(|done| done.rows_affected() == 1) {
        return;
    }
    tracing::warn!(job = id, message, "a fallback job failed");
    finished(state, id, "error", &message).await;
    clean_all(state, id).await;
    note(state, None, Some(&message)).await;
}

/// Writes the outcome of the job to its attempt.
pub async fn finished(state: &AppState, id: i64, outcome: &str, detail: &str) {
    let saved = sqlx::query(
        "UPDATE fulfillment_attempt SET outcome = ?, detail = ? WHERE job_id = ? AND outcome = 'pending'",
    )
    .bind(outcome)
    .bind(detail)
    .bind(id)
    .execute(&state.db)
    .await;
    if let Err(error) = saved {
        tracing::warn!(%error, "saving the outcome of a fallback job failed");
    }
}

fn partial_dir(state: &AppState, id: i64) -> Option<PathBuf> {
    Some(
        state
            .fallback
            .staging()?
            .join(".partial")
            .join(id.to_string()),
    )
}

fn staged_dir(state: &AppState, id: i64) -> Option<PathBuf> {
    Some(state.fallback.staging()?.join(id.to_string()))
}

/// Removes a folder of ours. Only ever called with `.partial/<job>` or
/// `<job>` below the staging folder, whose last part is a number.
pub async fn remove_ours(path: Option<PathBuf>) {
    let Some(path) = path else { return };
    match tokio::fs::symlink_metadata(&path).await {
        Ok(meta) if meta.is_dir() => {
            if let Err(error) = tokio::fs::remove_dir_all(&path).await {
                tracing::warn!(%error, "removing a job folder failed");
            }
        }
        Ok(_) => {
            let _ = tokio::fs::remove_file(&path).await;
        }
        Err(_) => {}
    }
}

pub async fn clean_partial(state: &AppState, id: i64) {
    remove_ours(partial_dir(state, id)).await;
}

pub async fn clean_all(state: &AppState, id: i64) {
    clean_partial(state, id).await;
    remove_ours(staged_dir(state, id)).await;
}

async fn artist_of(state: &AppState, album: i64) -> sqlx::Result<Media> {
    let mut conn = state.db.acquire().await?;
    let artist: i64 = sqlx::query_scalar("SELECT artist_id FROM media WHERE id = ?")
        .bind(album)
        .fetch_one(&mut *conn)
        .await?;
    Media::find(&mut conn, artist).await
}

fn year(date: Option<&str>) -> Option<&str> {
    date.and_then(|date| date.get(..4))
        .filter(|year| year.bytes().all(|b| b.is_ascii_digit()))
}

// Matching ------------------------------------------------------------------

async fn matching(state: &AppState, job: &Job) -> anyhow::Result<()> {
    if super::there_now(state, job).await {
        return Ok(());
    }
    let token = state.fallback.token(job.id);
    let mut conn = state.db.acquire().await?;
    let album = Media::find(&mut conn, job.album_media_id).await?;
    drop(conn);
    let artist = artist_of(state, album.id).await?;
    // Fail before YouTube is asked when the files would have nowhere to go
    if let Err(message) = placement_for(state, &album, &artist).await {
        fail(state, job.id, message).await;
        return Ok(());
    }
    // The provider's own id first: Lidarr has no track list for an MBID, and
    // a title match on Deezer is only for showing.
    let ids = [album.source_id(), album.mbid.clone().map(MusicId::Mbid)];
    let mut info = None;
    for id in ids.iter().flatten() {
        if let Ok(found) = state.catalog.album(id).await
            && !found.tracks.is_empty()
        {
            info = Some(found);
            break;
        }
    }
    let Some(info) = info else {
        fail(state, job.id, "The track list could not be loaded.").await;
        return Ok(());
    };
    let mut tracks: Vec<Wanted> = info
        .tracks
        .iter()
        .map(|track| Wanted {
            disc: track.disc.max(1),
            position: track.position,
            title: track.title.clone(),
            artist: if track.artist.is_empty() {
                artist.title.clone()
            } else {
                track.artist.clone()
            },
            duration_s: (track.duration > 0).then_some(track.duration),
            isrc: None,
        })
        .collect();
    tracks.sort_by_key(|track| (track.disc, track.position));
    if tracks.is_empty() {
        fail(state, job.id, "The track list could not be loaded.").await;
        return Ok(());
    }
    // Without lengths nothing can be checked, so a person has to look.
    let lengths_known = tracks.iter().all(|track| track.duration_s.is_some());
    let wanted = WantedAlbum {
        artist: artist.title.clone(),
        title: album.title.clone(),
        release_date: album.release_date.clone(),
        album_type: album.album_type.clone().unwrap_or_default(),
        tracks: tracks
            .iter()
            .map(|track| WantedTrack {
                disc: track.disc,
                position: track.position,
                title: track.title.clone(),
                duration_s: track.duration_s,
                isrc: track.isrc.clone(),
            })
            .collect(),
    };
    let handle = state.fallback.handle(state).await;
    let link = match job.link.as_deref().map(Link::parse) {
        Some(Ok(link)) => Some(link),
        Some(Err(_)) => {
            fail(state, job.id, "The stored link is not valid.").await;
            return Ok(());
        }
        None => None,
    };
    let found = match &link {
        Some(link) => handle
            .load_link(link, &wanted, &token)
            .await
            .map(|found| vec![found]),
        None => handle.find_cancellable(&wanted, &token).await,
    };
    let mut candidates = match found {
        Ok(candidates) => candidates,
        Err(FallbackError::Blocked { reason, .. }) => {
            pause(state, &safe_message(&reason)).await;
            return Ok(());
        }
        Err(FallbackError::Cancelled) => return Ok(()),
        Err(error) if link.is_some() => {
            link_error(state, job, &describe_link(&error)).await?;
            return Ok(());
        }
        Err(error) => {
            fail(state, job.id, &describe(&error)).await;
            return Ok(());
        }
    };
    if link.is_some() {
        // The link's match is first; earlier ones stay below, without it twice.
        let url = candidates[0].url.clone();
        candidates.extend(
            job.candidates()
                .into_iter()
                .filter(|earlier| !earlier.from_link && earlier.url != url),
        );
    }
    let meta = Meta {
        genre: info.genres.first().cloned(),
        label: Some(info.label.clone()).filter(|label| !label.is_empty()),
        cover: info.summary.image.clone(),
        files: vec![],
    };
    let best = candidates.first();
    let verdict = best.map_or(Verdict::Fail, Candidate::verdict);
    let (next, chosen) = match verdict {
        // A person chose the link and looks at what it gave, whatever the score
        _ if link.is_some() => ("review", None),
        // A match that lacks a track is never downloaded without a person
        Verdict::Download
            if lengths_known
                && best.is_some_and(|best| best.tracks.iter().all(Option::is_some)) =>
        {
            ("queued", Some(0))
        }
        Verdict::Download | Verdict::Review => ("review", None),
        Verdict::Fail => ("failed", None),
    };
    let error = (next == "failed").then_some("No match was good enough to download.");
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let saved = sqlx::query(
        "UPDATE download_job SET wanted = ?, meta = ?, candidates = ?, chosen = ?,
           match_score = ?, tracks_total = ?, state = ?, last_error = ?,
           updated_at = strftime('%Y-%m-%dT%H:%M:%fZ')
         WHERE id = ? AND state = 'matching'",
    )
    .bind(serde_json::to_string(&tracks)?)
    .bind(serde_json::to_string(&meta)?)
    .bind(serde_json::to_string(&candidates)?)
    .bind(chosen)
    .bind(best.map(|best| best.score))
    .bind(i64::try_from(tracks.len())?)
    .bind(next)
    .bind(error)
    .bind(job.id)
    .execute(&mut *tx)
    .await?;
    if saved.rows_affected() == 0 {
        return Ok(());
    }
    if next == "review" && link.is_none() {
        let message = Message {
            title: format!("Needs review: {}", artist.title),
            text: format!("The match for {} needs a person to check it.", album.title),
            page: "/fallback".into(),
        };
        notify::queue(state, &mut tx, &message)
            .await
            .map_err(|error| anyhow::anyhow!(error.message))?;
    }
    tx.commit().await?;
    state.wake.all();
    if next == "failed" {
        finished(state, job.id, "error", error.unwrap_or_default()).await;
        note(state, None, error).await;
    }
    Ok(())
}

// Downloading, tagging ------------------------------------------------------

fn stem(track: &Wanted) -> String {
    format!("d{:02}-t{:03}", track.disc, track.position)
}

#[derive(Serialize, Deserialize)]
struct Marker {
    file: String,
    codec: String,
    bitrate_kbps: Option<u32>,
}

/// A track that an earlier run finished.
async fn finished_track(dir: &Path, stem: &str) -> Option<Downloaded> {
    let text = tokio::fs::read_to_string(dir.join(format!("{stem}.done.json")))
        .await
        .ok()?;
    let marker: Marker = serde_json::from_str(&text).ok()?;
    let path = dir.join(Path::new(&marker.file).file_name()?);
    path.is_file().then_some(Downloaded {
        path,
        codec: marker.codec,
        bitrate_kbps: marker.bitrate_kbps,
    })
}

async fn mark_finished(dir: &Path, stem: &str, done: &Downloaded) {
    let file = done
        .path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned());
    let marker = Marker {
        file: file.unwrap_or_default(),
        codec: done.codec.clone(),
        bitrate_kbps: done.bitrate_kbps,
    };
    if let Ok(text) = serde_json::to_string(&marker) {
        let _ = tokio::fs::write(dir.join(format!("{stem}.done.json")), text).await;
    }
}

async fn download(state: &AppState, job: &Job) -> anyhow::Result<()> {
    if !set_state(state, job.id, "queued", "downloading").await? {
        return Ok(());
    }
    if super::there_now(state, job).await {
        return Ok(());
    }
    let candidates = job.candidates();
    let wanted = job.wanted();
    let Some(candidate) = candidates.get(usize::try_from(job.chosen.unwrap_or(0))?) else {
        fail(state, job.id, "The chosen match is gone.").await;
        return Ok(());
    };
    let Some(partial) = partial_dir(state, job.id) else {
        fail(state, job.id, "There is no staging folder.").await;
        return Ok(());
    };
    tokio::fs::create_dir_all(&partial).await?;
    let token = state.fallback.token(job.id);
    let stop = token.child_token();
    let handle = state.fallback.handle(state).await;
    let slots: Arc<Mutex<Vec<f32>>> = Arc::new(Mutex::new(vec![0.0; wanted.len()]));
    let permits = Arc::new(Semaphore::new(2));
    let mut done: Vec<Option<Downloaded>> = vec![None; wanted.len()];
    let mut running = JoinSet::new();
    for (index, track) in wanted.iter().enumerate() {
        let Some(Some(source)) = candidate.tracks.get(index) else {
            continue;
        };
        let name = stem(track);
        if let Some(earlier) = finished_track(&partial, &name).await {
            done[index] = Some(earlier);
            slots
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)[index] = 1.0;
            continue;
        }
        let (handle, source, dir) = (Arc::clone(&handle), source.clone(), partial.clone());
        let (slots, permits, stop) = (Arc::clone(&slots), Arc::clone(&permits), stop.clone());
        running.spawn(async move {
            let _turn = permits.acquire_owned().await;
            let report = |progress: cratearr_fallback::Progress| {
                let mut slots = slots
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                slots[index] = progress.fraction;
            };
            let result = handle.download(&source, &dir, &name, report, stop).await;
            (index, name, result)
        });
    }

    let mut blocked = None;
    let mut failures: Vec<String> = Vec::new();
    let mut gone = false;
    let mut ticker = tokio::time::interval(Duration::from_millis(500));
    loop {
        tokio::select! {
            finished = running.join_next() => {
                let Some(finished) = finished else { break };
                match finished {
                    Ok((index, name, Ok(track))) => {
                        mark_finished(&partial, &name, &track).await;
                        done[index] = Some(track);
                    }
                    Ok((_, _, Err(FallbackError::Blocked { reason, .. }))) => {
                        blocked = Some(safe_message(&reason));
                        stop.cancel();
                    }
                    Ok((_, _, Err(FallbackError::Cancelled))) => {}
                    Ok((_, _, Err(error))) => failures.push(describe(&error)),
                    Err(_) => failures.push("A download stopped unexpectedly.".into()),
                }
            }
            _ = ticker.tick() => {
                let sum: f32 = slots.lock().unwrap_or_else(std::sync::PoisonError::into_inner).iter().sum();
                let progress = f64::from(sum) / wanted.len().max(1) as f64;
                let count = done.iter().flatten().count() as i64;
                let saved = sqlx::query(
                    "UPDATE download_job SET progress = ?, tracks_done = ? WHERE id = ? AND state = 'downloading'",
                )
                .bind(progress)
                .bind(count)
                .bind(job.id)
                .execute(&state.db)
                .await?;
                if saved.rows_affected() == 0 {
                    gone = true;
                    stop.cancel();
                }
            }
        }
    }
    if gone || token.is_cancelled() {
        // A person cancelled it, or the album or the feature went away.
        clean_all(state, job.id).await;
        return Ok(());
    }
    if let Some(reason) = blocked {
        let paused = sqlx::query(
            "UPDATE download_job SET state = 'queued', last_error = ? WHERE id = ? AND state = 'downloading'",
        )
        .bind("YouTube is blocking requests. The queue rests for a while.")
        .bind(job.id)
        .execute(&state.db)
        .await?;
        if paused.rows_affected() == 1 {
            pause(state, &reason).await;
        }
        return Ok(());
    }
    // Every track that the match has must arrive: a half album is never handed over
    let available = candidate.tracks.iter().flatten().count();
    let got = done.iter().flatten().count();
    if got < available {
        let reason = failures
            .first()
            .map_or("a download stopped", String::as_str);
        let message = format!(
            "{} of {available} tracks could not be downloaded: {reason}",
            available - got
        );
        fail(state, job.id, &message).await;
        return Ok(());
    }
    if got == 0 {
        fail(state, job.id, "Nothing could be downloaded.").await;
        return Ok(());
    }
    tag_and_place(state, job, &wanted, &done).await
}

/// Where the files go, and why it can't be.
pub async fn placement_for(
    state: &AppState,
    album: &Media,
    artist: &Media,
) -> Result<&'static str, &'static str> {
    if album.mbid.is_some()
        && artist.mbid.is_some()
        && state.settings.lidarr_server(None).await.is_some()
    {
        return Ok("lidarr");
    }
    if state.fallback.env.library_dir.is_some() {
        return Ok("standalone");
    }
    Err(
        "Lidarr can't take this music yet and no library folder is set. Set CRATEARR_FALLBACK_LIBRARY_DIR.",
    )
}

/// Takes a file to its place. A rename, or a copy when it is another file system.
pub async fn move_file(from: &Path, to: &Path) -> std::io::Result<()> {
    if let Some(parent) = to.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    if tokio::fs::symlink_metadata(to).await.is_ok() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            "a file is already there",
        ));
    }
    match tokio::fs::rename(from, to).await {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::CrossesDevices => {
            tokio::fs::copy(from, to).await?;
            tokio::fs::remove_file(from).await
        }
        Err(error) => Err(error),
    }
}

async fn tag_and_place(
    state: &AppState,
    job: &Job,
    wanted: &[Wanted],
    done: &[Option<Downloaded>],
) -> anyhow::Result<()> {
    if !set_state(state, job.id, "downloading", "tagging").await? {
        clean_all(state, job.id).await;
        return Ok(());
    }
    let mut conn = state.db.acquire().await?;
    let album = Media::find(&mut conn, job.album_media_id).await?;
    drop(conn);
    let artist = artist_of(state, album.id).await?;
    let placement = match placement_for(state, &album, &artist).await {
        Ok(placement) => placement,
        Err(message) => {
            fail(state, job.id, message).await;
            return Ok(());
        }
    };
    // Both placements start in our job folder; the hand-off takes it from there.
    let Some(base) = staged_dir(state, job.id) else {
        fail(state, job.id, "There is no folder to put the files in.").await;
        return Ok(());
    };
    let mut meta = job.meta();
    let cover = match meta.cover.as_deref() {
        Some(address) => crate::images::cover(state, address).await,
        None => None,
    };
    let discs = wanted.iter().map(|track| track.disc).max().unwrap_or(1);
    let year = year(album.release_date.as_deref());
    let mut files = Vec::new();
    for (track, found) in wanted.iter().zip(done) {
        let Some(found) = found else { continue };
        let tags = Tags {
            artist: track.artist.clone(),
            album_artist: artist.title.clone(),
            album: album.title.clone(),
            title: track.title.clone(),
            track: track.position,
            track_total: wanted
                .iter()
                .filter(|other| other.disc == track.disc)
                .count() as u32,
            disc: track.disc,
            disc_total: discs,
            date: album.release_date.clone(),
            genre: meta.genre.clone(),
            isrc: track.isrc.clone(),
            label: meta.label.clone(),
            artist_mbid: artist.mbid.clone(),
            release_group_mbid: album.mbid.clone(),
            release_mbid: None,
            cover: cover.clone(),
        };
        let ext = found
            .path
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or("opus");
        let relative = track_path(
            &artist.title,
            &album.title,
            year,
            discs,
            track.disc,
            track.position,
            &track.title,
            ext,
        );
        let step = async {
            let target = join_inside(&base, &relative)?;
            let from = found.path.clone();
            let tags = tags.clone();
            tokio::task::spawn_blocking(move || tag(&from, &tags))
                .await
                .map_err(|error| FallbackError::Failed(error.to_string()))??;
            move_file(&found.path, &target).await?;
            Ok::<_, FallbackError>(target)
        };
        match step.await {
            Ok(_) => {
                files.push(FileRef {
                    path: relative.to_string_lossy().into_owned(),
                    disc: track.disc,
                    position: track.position,
                });
            }
            Err(error) => {
                fail(state, job.id, &describe(&error)).await;
                return Ok(());
            }
        }
    }
    meta.files = files;
    let count = meta.files.len() as i64;
    let first = done.iter().flatten().next();
    let saved = sqlx::query(
        "UPDATE download_job SET placement = ?, meta = ?, codec = ?, bitrate_kbps = ?,
           tracks_done = ?, progress = 1, last_error = NULL
         WHERE id = ? AND state = 'tagging'",
    )
    .bind(placement)
    .bind(serde_json::to_string(&meta)?)
    .bind(first.map(|found| found.codec.clone()))
    .bind(first.and_then(|found| found.bitrate_kbps))
    .bind(count)
    .bind(job.id)
    .execute(&state.db)
    .await?;
    if saved.rows_affected() == 0 {
        // Cancelled or deleted meanwhile
        clean_all(state, job.id).await;
        return Ok(());
    }
    clean_partial(state, job.id).await;
    set_state(state, job.id, "tagging", "importing").await?;
    Ok(())
}

/// The music is in our own library folder. It counts as there without Lidarr.
pub async fn finish_standalone(
    state: &AppState,
    id: i64,
    album: i64,
    count: i64,
    total: i64,
) -> anyhow::Result<()> {
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let done = sqlx::query(
        "UPDATE download_job SET state = 'done', lossy = 1, placement = 'standalone',
           tracks_done = ?, progress = 1, last_error = NULL,
           updated_at = strftime('%Y-%m-%dT%H:%M:%fZ')
         WHERE id = ? AND state IN ('tagging', 'importing')",
    )
    .bind(count)
    .bind(id)
    .execute(&mut *tx)
    .await?;
    if done.rows_affected() == 0 {
        return Ok(());
    }
    let status = if count >= total { 5 } else { 4 };
    sqlx::query("UPDATE media SET status = ? WHERE id = ? AND status <> 6")
        .bind(status)
        .bind(album)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    sync::finish(state, &sync::Changes::default()).await?;
    finished(state, id, "ok", "Placed in the library folder.").await;
    note(state, Some(now()), None).await;
    clean_all(state, id).await;
    tracing::info!(job = id, "fallback music is in the library folder");
    Ok(())
}

// Cancelling, starting, stopping --------------------------------------------

/// Cancels a job, also while it works. Files that Lidarr already owns stay.
pub async fn cancel_job(state: &AppState, id: i64, message: Option<&str>) -> sqlx::Result<bool> {
    let before: Option<String> = sqlx::query_scalar("SELECT state FROM download_job WHERE id = ?")
        .bind(id)
        .fetch_optional(&state.db)
        .await?;
    let changed = sqlx::query(sqlx::AssertSqlSafe(format!(
        "UPDATE download_job SET state = 'cancelled', last_error = ?,
           updated_at = strftime('%Y-%m-%dT%H:%M:%fZ')
         WHERE id = ? AND state IN ({ACTIVE})"
    )))
    .bind(message)
    .bind(id)
    .execute(&state.db)
    .await?;
    if changed.rows_affected() == 0 {
        return Ok(false);
    }
    state.fallback.cancel(id);
    // While importing, Lidarr may be moving files out of our folder. The sweep
    // removes what is left later.
    if before.as_deref() != Some("importing") {
        clean_all(state, id).await;
    }
    finished(state, id, "error", "Cancelled.").await;
    Ok(true)
}

/// A request that is deleted or declined takes its jobs with it.
pub async fn cancel_for_request(state: &AppState, request: i64) {
    let ids: Vec<i64> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT id FROM download_job WHERE request_id = ? AND state IN ({ACTIVE})"
    )))
    .bind(request)
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();
    for id in ids {
        if let Err(error) = cancel_job(state, id, Some("The request is gone.")).await {
            tracing::warn!(%error, "cancelling a fallback job failed");
        }
    }
}

/// The feature was switched off: running jobs stop and nothing starts.
pub async fn stop_all(state: &AppState) {
    state.fallback.cancel_all();
    let ids: Vec<i64> = sqlx::query_scalar(
        "SELECT id FROM download_job WHERE state IN ('matching', 'queued', 'downloading', 'tagging')",
    )
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();
    for id in ids {
        if let Err(error) = cancel_job(state, id, Some("The fallback was switched off.")).await {
            tracing::warn!(%error, "stopping a fallback job failed");
        }
    }
}

/// At startup. With the feature on, jobs start again from their state.
pub async fn startup(state: &AppState) {
    super::load_pause(state).await;
    if !state.settings.fallback().await.enabled {
        stop_all(state).await;
        return;
    }
    super::check_health(state).await;
    let reset = sqlx::query(
        "UPDATE download_job SET state = 'queued' WHERE state IN ('downloading', 'tagging')",
    )
    .execute(&state.db)
    .await;
    if let Err(error) = reset {
        tracing::warn!(%error, "resetting fallback jobs failed");
    }
    // A job that was tagging may have put files in its folder. Its markers
    // bring back what is still in `.partial`; the rest is downloaded again.
    let ids: Vec<i64> = sqlx::query_scalar("SELECT id FROM download_job WHERE state = 'queued'")
        .fetch_all(&state.db)
        .await
        .unwrap_or_default();
    for id in ids {
        remove_ours(staged_dir(state, id)).await;
    }
    sweep(state).await;
    state.fallback.wake.notify_one();
}

/// Removes folders of jobs that are over. Only names that are job numbers.
pub async fn sweep(state: &AppState) {
    let Some(staging) = state.fallback.staging().map(Path::to_path_buf) else {
        return;
    };
    let active: Vec<i64> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT id FROM download_job WHERE state IN ({ACTIVE})"
    )))
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();
    // What Lidarr may still be reading stays for an hour.
    let recent: Vec<i64> = sqlx::query_scalar(
        "SELECT id FROM download_job
         WHERE updated_at > strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '-1 hour')",
    )
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();
    for (dir, keep_recent) in [(staging.join(".partial"), false), (staging, true)] {
        let Ok(mut entries) = tokio::fs::read_dir(&dir).await else {
            continue;
        };
        while let Ok(Some(entry)) = entries.next_entry().await {
            let name = entry.file_name();
            let Some(id) = name.to_str().and_then(|name| name.parse::<i64>().ok()) else {
                continue;
            };
            if !active.contains(&id) && !(keep_recent && recent.contains(&id)) {
                remove_ours(Some(entry.path())).await;
            }
        }
    }
}
