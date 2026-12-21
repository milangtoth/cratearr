//! What the API shows of jobs, and the flags that albums carry.

use std::collections::HashMap;

use cratearr_core::Permission;
use serde_json::{Value, json};
use sqlx::SqlitePool;

use super::{ACTIVE, active, worker::Job};
use crate::{AppState, media::Media, requests::Request, users::User};

/// The job as the list and the page show it. `detail` adds the track list and
/// the candidates.
pub async fn job_view(state: &AppState, job: &Job, detail: bool) -> sqlx::Result<Value> {
    let mut conn = state.db.acquire().await?;
    let album = Media::find(&mut conn, job.album_media_id).await?;
    let artist: i64 = sqlx::query_scalar("SELECT artist_id FROM media WHERE id = ?")
        .bind(album.id)
        .fetch_one(&mut *conn)
        .await?;
    let artist = Media::find(&mut conn, artist).await?;
    drop(conn);
    let mut view = json!({
        "id": job.id,
        "state": job.state,
        "trigger": job.trigger,
        "requestId": job.request_id,
        "artist": {"musicId": artist.music_id(), "title": artist.title},
        "album": {
            "musicId": album.music_id(),
            "title": album.title,
            "image": album.image,
            "releaseDate": album.release_date,
        },
        "placement": job.placement,
        "score": job.match_score,
        "progress": job.progress,
        "tracksTotal": job.tracks_total,
        "tracksDone": job.tracks_done,
        "error": job.last_error,
        "candidateCount": job.candidates().len(),
        "codec": job.codec,
        "bitrateKbps": job.bitrate_kbps,
        "createdAt": job.created_at,
        "updatedAt": job.updated_at,
    });
    if detail {
        view["wanted"] = job
            .wanted()
            .iter()
            .map(|track| {
                json!({
                    "disc": track.disc,
                    "position": track.position,
                    "title": track.title,
                    "durationS": track.duration_s,
                })
            })
            .collect();
        view["candidates"] = json!(job.candidates());
        view["link"] = json!(job.link);
    }
    Ok(view)
}

/// For every album of the request: whether this viewer can start a fallback
/// now, and its latest job. Nothing at all while the fallback is off.
pub async fn album_state(
    state: &AppState,
    viewer: &User,
    request: &Request,
    albums: &[Media],
) -> HashMap<i64, (bool, Value)> {
    let mut states = HashMap::new();
    if !active(state).await {
        return states;
    }
    let may = viewer.can(Permission::ManageRequests)
        || (viewer.can(Permission::RequestFallback) && request.requested_by == viewer.id);
    let approved = request.status == 2 && request.monitor.is_none();
    for album in albums {
        let latest: Option<(i64, String, Option<String>)> = sqlx::query_as(
            "SELECT id, state, last_error FROM download_job
             WHERE album_media_id = ? ORDER BY id DESC LIMIT 1",
        )
        .bind(album.id)
        .fetch_optional(&state.db)
        .await
        .ok()
        .flatten();
        let busy = latest
            .as_ref()
            .is_some_and(|(_, job, _)| !matches!(job.as_str(), "done" | "failed" | "cancelled"));
        let there = matches!(album.status, 4..=6);
        let can = may && approved && !busy && !there;
        let job = latest.map_or(
            Value::Null,
            |(id, job, error)| json!({"id": id, "state": job, "error": error}),
        );
        states.insert(album.id, (can, job));
    }
    states
}

/// Progress of a job under way, in the shape of Lidarr's `download`.
pub async fn fallback_download(state: &AppState, album: i64, with_message: bool) -> Option<Value> {
    if !active(state).await {
        return None;
    }
    let row: Option<(String, f64, Option<String>)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT state, progress, last_error FROM download_job
         WHERE album_media_id = ? AND state IN ({ACTIVE})"
    )))
    .bind(album)
    .fetch_optional(&state.db)
    .await
    .ok()
    .flatten();
    let (job, progress, error) = row?;
    Some(json!({
        "progress": progress,
        "timeLeft": null,
        "state": job,
        "message": if with_message { error } else { None },
    }))
}

/// The badge of music that the fallback fetched and that Lidarr has not replaced.
pub async fn lossy_of(db: &SqlitePool, album: i64) -> Value {
    let row: Option<(Option<String>, Option<i64>)> = sqlx::query_as(
        "SELECT codec, bitrate_kbps FROM download_job
         WHERE album_media_id = ? AND state = 'done' AND lossy = 1 ORDER BY id DESC LIMIT 1",
    )
    .bind(album)
    .fetch_optional(db)
    .await
    .ok()
    .flatten();
    match row {
        Some((Some(codec), bitrate)) => json!({"codec": codec, "bitrateKbps": bitrate}),
        _ => Value::Null,
    }
}
