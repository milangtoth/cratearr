//! Gives the files to Lidarr: its own scan of our folder first, then a manual
//! import with our album and track ids. Without Lidarr the music goes to the
//! library folder ("standalone"). Every step can be repeated after a restart:
//! the track files that Lidarr had before and the last command we gave it are
//! kept in the job.

use std::{collections::HashSet, path::Path};

use cratearr_fallback::{CancellationToken, join_inside};
use cratearr_lidarr::{AlbumTrack, Command, Error as LidarrError, Lidarr, ManualItem, TrackFile};
use serde_json::{Value, json};

use super::{
    note,
    worker::{
        FileRef, Job, cancel_job, clean_all, fail, finish_standalone, finished, move_file,
        set_state,
    },
};
use crate::{AppState, auth::now, media::Media, requests::Request, settings::LidarrInstance, sync};

/// What `wait` says when Lidarr does not finish in time.
const SLOW: &str = "the import took too long";
/// What `import` says when every track already has a file in Lidarr.
const HAVE: &str = "lidarr has this music";
/// Tries (two minutes apart) before a Lidarr that does not answer is given up on.
const GIVE_UP: i64 = 10;

fn ids(text: Option<&str>) -> HashSet<i64> {
    let parsed: Option<Vec<i64>> = text.and_then(|text| serde_json::from_str(text).ok());
    parsed.unwrap_or_default().into_iter().collect()
}

/// Lidarr being busy or away is worth waiting for. Anything else is an answer.
fn is_temporary(error: &LidarrError) -> bool {
    matches!(error, LidarrError::Unreachable(_) | LidarrError::Status(_))
}

/// How many audio files are still in the folder.
async fn files_left(dir: std::path::PathBuf) -> usize {
    tokio::task::spawn_blocking(move || {
        let mut count = 0;
        let mut todo = vec![dir];
        while let Some(dir) = todo.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let Ok(kind) = entry.file_type() else {
                    continue;
                };
                if kind.is_dir() {
                    todo.push(entry.path());
                } else if kind.is_file() {
                    count += 1;
                }
            }
        }
        count
    })
    .await
    .unwrap_or(0)
}

pub async fn run(state: &AppState, job: &Job) -> anyhow::Result<()> {
    let token = state.fallback.token(job.id);
    let mut conn = state.db.acquire().await?;
    let album = Media::find(&mut conn, job.album_media_id).await?;
    let artist_id: i64 = sqlx::query_scalar("SELECT artist_id FROM media WHERE id = ?")
        .bind(album.id)
        .fetch_one(&mut *conn)
        .await?;
    let artist = Media::find(&mut conn, artist_id).await?;
    drop(conn);
    if job.placement.as_deref() == Some("standalone") {
        return to_standalone(state, job, &album, None).await;
    }
    let request = match job.request_id {
        Some(id) => Request::find(&state.db, id).await?,
        None => None,
    };
    let server = state
        .settings
        .lidarr_server(request.as_ref().and_then(|request| request.server_id))
        .await;
    let (Some(server), Some(album_mbid), Some(artist_mbid)) =
        (server, album.mbid.as_deref(), artist.mbid.as_deref())
    else {
        let why = "Lidarr is not set up for this music";
        return to_standalone(state, job, &album, Some(why)).await;
    };
    // Nothing is handed over yet: music that arrived meanwhile ends the job
    if job.trackfiles_before.is_none()
        && job.import_command.is_none()
        && super::there_now(state, job).await
    {
        return Ok(());
    }
    let client = sync::client(state, &server)?;
    let found = match find_in_lidarr(&client, artist_mbid, album_mbid).await {
        Ok(Some(found)) => found,
        Ok(None) => {
            let why = "Lidarr does not have this album";
            return to_standalone(state, job, &album, Some(why)).await;
        }
        Err(error) => return lidarr_failed(state, job, &album, &error).await,
    };
    let (lidarr_artist, lidarr_album) = found;

    // What Lidarr has now. Written once, so a restart knows what is new.
    let current = match client.track_files(lidarr_album).await {
        Ok(files) => files,
        Err(error) => return lidarr_failed(state, job, &album, &error).await,
    };
    if job.trackfiles_before.is_none() {
        let before: Vec<i64> = current.iter().map(|file| file.id).collect();
        sqlx::query(
            "UPDATE download_job SET trackfiles_before = ? WHERE id = ? AND trackfiles_before IS NULL",
        )
        .bind(serde_json::to_string(&before)?)
        .bind(job.id)
        .execute(&state.db)
        .await?;
    }
    let Some(fresh) = Job::find(state, job.id).await? else {
        return Ok(());
    };
    let before = ids(fresh.trackfiles_before.as_deref());
    let new_files = |files: &[TrackFile]| -> Vec<i64> {
        let fresh = files.iter().map(|file| file.id);
        fresh.filter(|id| !before.contains(id)).collect()
    };
    let expected = fresh.meta().files.len();
    let folder = state
        .fallback
        .staging()
        .map(|dir| dir.join(job.id.to_string()));
    let left = match folder.clone() {
        Some(folder) => files_left(folder).await,
        None => 0,
    };
    let mut imported = new_files(&current);
    // Lidarr may take only part of an album: the rest is still in our folder.
    if left > 0 {
        let path = lidarr_path(state, job.id).await;
        let outcome = import(
            state,
            &fresh,
            &client,
            &path,
            (lidarr_artist, lidarr_album),
            expected,
            &token,
        )
        .await;
        match outcome {
            Ok(()) => {}
            Err(LidarrError::Rejected(text)) if text == HAVE => {
                // Every track has a file that is not ours: leave them alone
                if let Err(error) =
                    cancel_job(state, job.id, Some("Lidarr has this music now.")).await
                {
                    tracing::warn!(%error, "cancelling a fallback job failed");
                }
                clean_all(state, job.id).await;
                return Ok(());
            }
            Err(LidarrError::Rejected(text)) if text == SLOW => {
                // Lidarr may still be working on our files: leave them alone.
                let message = "Lidarr is taking very long to import the files.";
                sqlx::query(
                    "UPDATE download_job SET state = 'failed', last_error = ?
                     WHERE id = ? AND state = 'importing'",
                )
                .bind(message)
                .bind(job.id)
                .execute(&state.db)
                .await?;
                finished(state, job.id, "error", message).await;
                return Ok(());
            }
            Err(error) => return lidarr_failed(state, job, &album, &error).await,
        }
        if token.is_cancelled() {
            return Ok(());
        }
        // The import may have found more files that are not ours
        let Some(now) = Job::find(state, job.id).await? else {
            return Ok(());
        };
        let theirs = ids(now.trackfiles_before.as_deref());
        match client.track_files(lidarr_album).await {
            Ok(files) => {
                let all = files.iter().map(|file| file.id);
                imported = all.filter(|id| !theirs.contains(id)).collect();
            }
            Err(error) => return lidarr_failed(state, job, &album, &error).await,
        }
    }
    if imported.is_empty() {
        fail(
            state,
            job.id,
            "Lidarr did not import the files. Look at its activity and logs.",
        )
        .await;
        return Ok(());
    }
    let saved = sqlx::query(
        "UPDATE download_job SET state = 'done', trackfile_ids = ?, lossy = 1, progress = 1,
           tracks_done = ?, last_error = NULL, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ')
         WHERE id = ? AND state = 'importing'",
    )
    .bind(serde_json::to_string(&imported)?)
    .bind(i64::try_from(imported.len())?)
    .bind(job.id)
    .execute(&state.db)
    .await?;
    if saved.rows_affected() == 0 {
        return Ok(());
    }
    // What is left in our folder, Lidarr did not want.
    clean_all(state, job.id).await;
    finished(
        state,
        job.id,
        "ok",
        &format!("Lidarr imported {} of {expected} tracks.", imported.len()),
    )
    .await;
    note(state, Some(now()), None).await;
    tracing::info!(
        job = job.id,
        tracks = imported.len(),
        "Lidarr imported fallback music"
    );
    if let Err(error) = sync::sync_artist(state, &server, lidarr_artist).await {
        tracing::warn!(%error, "syncing after a fallback import failed");
    }
    Ok(())
}

/// Lidarr does not answer: try again later, and after a while use our own folder.
async fn lidarr_failed(
    state: &AppState,
    job: &Job,
    album: &Media,
    error: &LidarrError,
) -> anyhow::Result<()> {
    if !is_temporary(error) || job.attempts + 1 >= GIVE_UP {
        return to_standalone(state, job, album, Some(&error.to_string())).await;
    }
    let wait = state.fallback.tuning().retry_wait;
    sqlx::query(
        "UPDATE download_job SET retry_at = ?, attempts = attempts + 1,
           last_error = 'Lidarr is not answering. Trying again later.'
         WHERE id = ? AND state = 'importing'",
    )
    .bind(now() + wait)
    .bind(job.id)
    .execute(&state.db)
    .await?;
    Ok(())
}

/// The artist's and the album's id in Lidarr.
async fn find_in_lidarr(
    client: &Lidarr,
    artist_mbid: &str,
    album_mbid: &str,
) -> Result<Option<(i64, i64)>, LidarrError> {
    let Some(artist) = client.artist_by_mbid(artist_mbid).await? else {
        return Ok(None);
    };
    let albums = client.albums(artist.id).await?;
    let album = albums
        .iter()
        .find(|album| album.foreign_album_id == album_mbid);
    Ok(album.map(|album| (artist.id, album.id)))
}

/// Our job folder as Lidarr sees it.
async fn lidarr_path(state: &AppState, id: i64) -> String {
    let setting = state.settings.fallback().await.lidarr_staging_path;
    let base = if setting.is_empty() {
        state
            .fallback
            .staging()
            .map(|path| path.display().to_string())
            .unwrap_or_default()
    } else {
        setting
    };
    format!("{}/{id}", base.trim_end_matches('/'))
}

async fn remember(state: &AppState, job: i64, command: &Command) -> sqlx::Result<()> {
    sqlx::query("UPDATE download_job SET import_command = ? WHERE id = ?")
        .bind(command.id)
        .bind(job)
        .execute(&state.db)
        .await?;
    Ok(())
}

/// The track files that are Lidarr's own, not from this job.
async fn remember_theirs(state: &AppState, job: i64, ids: &[i64]) -> anyhow::Result<()> {
    sqlx::query("UPDATE download_job SET trackfiles_before = ? WHERE id = ?")
        .bind(serde_json::to_string(ids)?)
        .bind(job)
        .execute(&state.db)
        .await?;
    Ok(())
}

/// Lidarr's own scan first, then the import by hand.
#[allow(clippy::too_many_arguments)]
async fn import(
    state: &AppState,
    job: &Job,
    client: &Lidarr,
    path: &str,
    (artist, album): (i64, i64),
    expected: usize,
    token: &CancellationToken,
) -> Result<(), LidarrError> {
    let dir = state
        .fallback
        .staging()
        .map(|dir| dir.join(job.id.to_string()));
    // Done when our files are gone from the folder. How many files Lidarr has
    // says nothing: they can be its own.
    let left = async || match dir.clone() {
        Some(dir) => files_left(dir).await,
        None => 0,
    };
    // A command from before a restart may still be running: never start another.
    if let Some(id) = job.import_command
        && let Ok(command) = client.command(id).await
        && !command.is_finished()
    {
        wait(state, client, id, token).await?;
    }
    if token.is_cancelled() || left().await == 0 {
        return Ok(());
    }
    if job.import_command.is_none() {
        // Never import a track that has a file in Lidarr already
        let tracks = client.album_tracks(album).await?;
        if open_tracks(&job.meta().files, &tracks).is_empty() {
            return Err(LidarrError::Rejected(HAVE.to_owned()));
        }
        let command = client.scan_downloaded(path).await?;
        remember(state, job.id, &command).await.ok();
        wait(state, client, command.id, token).await?;
        if token.is_cancelled() || left().await == 0 {
            return Ok(());
        }
    }

    // The scan took none of our files, so every file Lidarr has by now is its
    // own, also one that came in during the scan.
    let untouched = left().await >= expected;
    if untouched {
        let theirs = client.track_files(album).await?;
        let theirs: Vec<i64> = theirs.iter().map(|file| file.id).collect();
        remember_theirs(state, job.id, &theirs).await.ok();
    }

    // Lidarr did not take (all of) the files: say which album and tracks they are.
    let items: Vec<ManualItem> = client.manual_items(path, artist).await?;
    // Asked again right now: a file may have come in since the scan. A manual
    // import replaces files, so tracks that have one are left out.
    let tracks = client.album_tracks(album).await?;
    let mut updates = Vec::new();
    let mut imports = Vec::new();
    let ours = job.meta().files;
    let open = open_tracks(&ours, &tracks);
    if open.is_empty() && untouched {
        return Err(LidarrError::Rejected(HAVE.to_owned()));
    }
    for (file, track) in open {
        let name = Path::new(&file.path).file_name();
        let item = items
            .iter()
            .find(|item| Path::new(&item.path).file_name() == name);
        let Some(item) = item else {
            continue;
        };
        updates.push(json!({
            "id": item.id, "path": item.path, "artistId": artist, "albumId": album,
            "albumReleaseId": item.album_release_id, "trackIds": [track.id],
            "quality": item.quality, "releaseGroup": "", "indexerFlags": 0, "downloadId": "",
            "additionalFile": false, "replaceExistingFiles": false, "disableReleaseSwitching": false,
        }));
        imports.push(json!({
            "path": item.path, "artistId": artist, "albumId": album,
            "albumReleaseId": item.album_release_id, "trackIds": [track.id],
            "quality": item.quality, "releaseGroup": "", "indexerFlags": 0, "downloadId": "",
            "disableReleaseSwitching": false,
        }));
    }
    if imports.is_empty() {
        return Ok(());
    }
    client.update_manual(&Value::Array(updates)).await?;
    let command = client.import_manual(&imports).await?;
    remember(state, job.id, &command).await.ok();
    wait(state, client, command.id, token).await?;
    Ok(())
}

/// Our files whose track has no file in Lidarr, whoever it came from.
fn open_tracks<'a>(
    files: &'a [FileRef],
    tracks: &'a [AlbumTrack],
) -> Vec<(&'a FileRef, &'a AlbumTrack)> {
    files
        .iter()
        .filter_map(|file| {
            let track = tracks.iter().find(|track| {
                let number = track.track_number.trim().parse::<u32>().ok();
                track.medium_number == i64::from(file.disc) && number == Some(file.position)
            })?;
            let taken = track.has_file || track.track_file_id > 0;
            (!taken).then_some((file, track))
        })
        .collect()
}

/// `DownloadedAlbumsScan` answers at once and works later, so ask until it is
/// finished, for a limited time.
async fn wait(
    state: &AppState,
    client: &Lidarr,
    id: i64,
    token: &CancellationToken,
) -> Result<Command, LidarrError> {
    let tuning = state.fallback.tuning();
    let deadline = tokio::time::Instant::now() + tuning.import_wait;
    loop {
        tokio::select! {
            () = token.cancelled() => return Ok(Command::default()),
            () = tokio::time::sleep(tuning.poll) => {}
        }
        match client.command(id).await {
            Ok(command) if command.is_finished() => return Ok(command),
            Ok(_) => {}
            // Lidarr may be busy for a moment
            Err(error) if is_temporary(&error) => {}
            Err(error) => return Err(error),
        }
        if tokio::time::Instant::now() >= deadline {
            return Err(LidarrError::Rejected(SLOW.to_owned()));
        }
    }
}

/// The files go to the library folder, or the job fails without one. Files in
/// the library are never deleted by us.
async fn to_standalone(
    state: &AppState,
    job: &Job,
    album: &Media,
    reason: Option<&str>,
) -> anyhow::Result<()> {
    if let Some(reason) = reason {
        tracing::warn!(job = job.id, reason, "Lidarr can't take the fallback files");
    }
    let Some(library) = state.fallback.env.library_dir.clone() else {
        let why = reason.unwrap_or("Lidarr is not set up");
        let message =
            format!("Lidarr could not take the files ({why}) and no library folder is set.");
        fail(state, job.id, &message).await;
        return Ok(());
    };
    let Some(staging) = state.fallback.staging() else {
        return Ok(());
    };
    let from_dir = staging.join(job.id.to_string());
    let files: Vec<FileRef> = job.meta().files;
    let mut count = 0;
    for file in &files {
        let relative = Path::new(&file.path);
        let (Ok(source), Ok(target)) = (
            join_inside(&from_dir, relative),
            join_inside(&library, relative),
        ) else {
            fail(state, job.id, "A file name was not allowed.").await;
            return Ok(());
        };
        // A restart may have moved it already
        if tokio::fs::symlink_metadata(&target).await.is_ok()
            && tokio::fs::symlink_metadata(&source).await.is_err()
        {
            count += 1;
            continue;
        }
        match move_file(&source, &target).await {
            Ok(()) => count += 1,
            Err(error) => {
                let message = if error.kind() == std::io::ErrorKind::AlreadyExists {
                    "A file with this name is already in the library folder.".to_owned()
                } else {
                    format!(
                        "The files could not be moved to the library folder: {}.",
                        error.kind()
                    )
                };
                fail(state, job.id, &message).await;
                return Ok(());
            }
        }
    }
    if !set_state(state, job.id, "importing", "importing").await? {
        return Ok(());
    }
    let total = i64::try_from(job.wanted().len())?;
    finish_standalone(state, job.id, album.id, count, total).await
}

/// After a sync: an album whose files are no longer ours has been upgraded, so
/// the lossy badge goes. An empty or failed answer changes nothing.
pub async fn clear_upgraded(state: &AppState, server: &LidarrInstance, artist: Option<i64>) {
    let rows: Vec<(i64, Option<String>, i64)> = sqlx::query_as(
        "SELECT j.id, j.trackfile_ids, m.lidarr_id FROM download_job j
         JOIN media m ON m.id = j.album_media_id
         WHERE j.state = 'done' AND j.lossy = 1 AND j.placement = 'lidarr'
           AND m.server_id = ?1 AND m.lidarr_id IS NOT NULL
           AND (?2 IS NULL OR m.artist_id IN
                (SELECT id FROM media WHERE media_type = 'artist' AND server_id = ?1 AND lidarr_id = ?2))",
    )
    .bind(server.id)
    .bind(artist)
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();
    if rows.is_empty() {
        return;
    }
    let Ok(client) = sync::client(state, server) else {
        return;
    };
    for (job, ours, album) in rows {
        let Ok(files) = client.track_files(album).await else {
            continue;
        };
        let ours = ids(ours.as_deref());
        if files.is_empty() || files.iter().any(|file| ours.contains(&file.id)) {
            continue;
        }
        let cleared = sqlx::query("UPDATE download_job SET lossy = 0 WHERE id = ?")
            .bind(job)
            .execute(&state.db)
            .await;
        if cleared.is_ok() {
            tracing::info!(
                job,
                "Lidarr upgraded fallback music, the lossy badge is gone"
            );
        }
    }
}
