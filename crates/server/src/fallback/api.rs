//! Endpoints of the fallback: settings, health, starting a job, the review queue.

use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::StatusCode,
    routing::{get, post},
};
use cratearr_core::Permission;
use cratearr_fallback::Link;
use serde::Deserialize;
use serde_json::{Value, json};

use super::{
    ACTIVE, active, check_health, health_view, record_attempt,
    view::job_view,
    worker::{self, Job, cancel_job},
};
use crate::{
    AppState,
    auth::{Admin, SignedIn},
    error::{ApiError, ApiResult},
    media::Media,
    requests::Request,
    users::User,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/settings/fallback", get(settings).post(save_settings))
        .route("/settings/fallback/health", get(health).post(check))
        .route("/request/{id}/fallback", post(start))
        .route("/fallback", get(list))
        .route("/fallback/count", get(count))
        .route("/fallback/{id}", get(show))
        .route("/fallback/{id}/accept", post(accept))
        .route("/fallback/{id}/cancel", post(cancel))
        .route("/fallback/{id}/retry", post(retry))
        .route("/fallback/{id}/link", post(use_link))
}

fn conflict(message: &str) -> ApiError {
    ApiError::new(StatusCode::CONFLICT, message)
}

fn manager(user: &User) -> ApiResult<()> {
    if user.can(Permission::ManageRequests) {
        return Ok(());
    }
    Err(ApiError::forbidden(
        "You do not have permission to do this.",
    ))
}

/// Not while it is off or broken: nothing may start then.
async fn require_active(state: &AppState) -> ApiResult<()> {
    if active(state).await {
        return Ok(());
    }
    Err(conflict("The fallback is switched off or not available."))
}

// Settings ------------------------------------------------------------------

async fn settings_view(state: &AppState) -> Value {
    let settings = state.settings.fallback().await;
    json!({
        "enabled": settings.enabled,
        "triggers": {
            "unmapped": settings.triggers.unmapped,
            "unreachable": settings.triggers.unreachable,
            "notGrabbed": settings.triggers.not_grabbed,
        },
        "lidarrStagingPath": settings.lidarr_staging_path,
        "rateLimitKbps": settings.rate_limit_kbps,
    })
}

async fn settings(State(state): State<AppState>, _: Admin) -> Json<Value> {
    Json(settings_view(&state).await)
}

async fn save_settings(
    State(state): State<AppState>,
    _: Admin,
    Json(new): Json<crate::settings::FallbackSettings>,
) -> ApiResult<Json<Value>> {
    let was_on = state.settings.fallback().await.enabled;
    state.settings.update_fallback(new).await?;
    let now_on = state.settings.fallback().await.enabled;
    if now_on {
        check_health(&state).await;
        state.fallback.wake.notify_one();
    } else if was_on {
        worker::stop_all(&state).await;
    }
    Ok(Json(settings_view(&state).await))
}

async fn health(State(state): State<AppState>, _: Admin) -> Json<Value> {
    Json(health_view(&state).await)
}

/// Looks again. While the fallback is off no program is started.
async fn check(State(state): State<AppState>, _: Admin) -> Json<Value> {
    if state.settings.fallback().await.enabled {
        check_health(&state).await;
    }
    Json(health_view(&state).await)
}

// Starting ------------------------------------------------------------------

/// Makes a job, unless the album has an active one. `None`: there was one.
pub async fn create_job(
    state: &AppState,
    request: Option<i64>,
    album: i64,
    trigger: &str,
    by: Option<i64>,
) -> sqlx::Result<Option<i64>> {
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let id: Option<i64> = sqlx::query_scalar(
        "INSERT OR IGNORE INTO download_job (request_id, album_media_id, state, trigger, reviewed_by)
         VALUES (?, ?, 'matching', ?, ?) RETURNING id",
    )
    .bind(request)
    .bind(album)
    .bind(trigger)
    .bind(by)
    .fetch_optional(&mut *tx)
    .await?;
    tx.commit().await?;
    if let (Some(id), Some(request)) = (id, request) {
        let mut conn = state.db.acquire().await?;
        let name = if trigger == "notGrabbed" {
            "not_grabbed"
        } else {
            trigger
        };
        record_attempt(
            &mut conn,
            request,
            Some(album),
            Some(id),
            "youtube_music",
            name,
            "pending",
            None,
        )
        .await;
    }
    state.fallback.wake.notify_one();
    Ok(id)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Start {
    album_ids: Vec<i64>,
}

async fn start(
    State(state): State<AppState>,
    SignedIn(actor): SignedIn,
    Path(id): Path<i64>,
    Json(body): Json<Start>,
) -> ApiResult<Json<Value>> {
    let request = Request::find(&state.db, id)
        .await?
        .ok_or_else(|| ApiError::not_found("Request not found."))?;
    let own = request.requested_by == actor.id;
    if !(actor.can(Permission::ManageRequests) || (actor.can(Permission::RequestFallback) && own)) {
        return Err(ApiError::forbidden(
            "You do not have permission to do this.",
        ));
    }
    require_active(&state).await?;
    if request.status != 2 {
        return Err(conflict("Only approved requests can use the fallback."));
    }
    if request.monitor.is_some() || body.album_ids.is_empty() {
        return Err(ApiError::bad_request(
            "The fallback works on chosen albums, not on all or future ones.",
        ));
    }
    let mut conn = state.db.acquire().await?;
    let albums: Vec<Media> = request.albums(&mut conn).await?;
    drop(conn);
    let mut chosen = Vec::new();
    for album_id in &body.album_ids {
        let album = albums.iter().find(|album| album.id == *album_id);
        let album = album.ok_or_else(|| ApiError::not_found("Album not found in this request."))?;
        if matches!(album.status, 4..=6) {
            return Err(conflict("This music is already there."));
        }
        let busy: bool = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT EXISTS (SELECT 1 FROM download_job WHERE album_media_id = ? AND state IN ({ACTIVE}))"
        )))
        .bind(album.id)
        .fetch_one(&state.db)
        .await?;
        if busy {
            return Err(conflict(
                "A fallback job for this album is already under way.",
            ));
        }
        chosen.push(album.id);
    }
    for album in chosen {
        let made = create_job(&state, Some(id), album, "manual", Some(actor.id)).await?;
        if made.is_none() {
            return Err(conflict(
                "A fallback job for this album is already under way.",
            ));
        }
    }
    tracing::info!(request = id, by = actor.id, "fallback started by hand");
    Ok(Json(request.to_view(&state, &actor).await?))
}

// Review queue --------------------------------------------------------------

#[derive(Deserialize)]
#[serde(default)]
struct ListQuery {
    take: i64,
    skip: i64,
    filter: String,
}

impl Default for ListQuery {
    fn default() -> Self {
        Self {
            take: 10,
            skip: 0,
            filter: "all".into(),
        }
    }
}

async fn list(
    State(state): State<AppState>,
    SignedIn(actor): SignedIn,
    Query(query): Query<ListQuery>,
) -> ApiResult<Json<Value>> {
    manager(&actor)?;
    // Fixed strings only
    let filter = match query.filter.as_str() {
        "active" => "state IN ('matching', 'queued', 'downloading', 'tagging', 'importing')",
        "review" => "state = 'review'",
        "done" => "state = 'done'",
        "failed" => "state IN ('failed', 'cancelled')",
        _ => "TRUE",
    };
    let take = query.take.clamp(1, 100);
    let skip = query.skip.max(0);
    let total: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT count(*) FROM download_job WHERE {filter}"
    )))
    .fetch_one(&state.db)
    .await?;
    let jobs: Vec<Job> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT * FROM download_job WHERE {filter} ORDER BY id DESC LIMIT ? OFFSET ?"
    )))
    .bind(take)
    .bind(skip)
    .fetch_all(&state.db)
    .await?;
    let mut results = Vec::new();
    for job in &jobs {
        results.push(job_view(&state, job, false).await?);
    }
    Ok(Json(json!({
        "pageInfo": {
            "pages": (total + take - 1) / take,
            "pageSize": take,
            "results": total,
            "page": skip / take + 1,
        },
        "results": results,
    })))
}

async fn count(State(state): State<AppState>, SignedIn(actor): SignedIn) -> ApiResult<Json<Value>> {
    manager(&actor)?;
    let of = async |sql: &'static str| -> sqlx::Result<i64> {
        sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
            .fetch_one(&state.db)
            .await
    };
    Ok(Json(json!({
        "review": of("SELECT count(*) FROM download_job WHERE state = 'review'").await?,
        "active": of("SELECT count(*) FROM download_job
            WHERE state IN ('matching', 'queued', 'downloading', 'tagging', 'importing')").await?,
        "failed": of("SELECT count(*) FROM download_job WHERE state = 'failed'").await?,
    })))
}

async fn find(state: &AppState, id: i64) -> ApiResult<Job> {
    Job::find(state, id)
        .await?
        .ok_or_else(|| ApiError::not_found("Job not found."))
}

async fn show(
    State(state): State<AppState>,
    SignedIn(actor): SignedIn,
    Path(id): Path<i64>,
) -> ApiResult<Json<Value>> {
    manager(&actor)?;
    let job = find(&state, id).await?;
    Ok(Json(job_view(&state, &job, true).await?))
}

#[derive(Deserialize)]
struct Accept {
    candidate: usize,
}

async fn accept(
    State(state): State<AppState>,
    SignedIn(actor): SignedIn,
    Path(id): Path<i64>,
    Json(body): Json<Accept>,
) -> ApiResult<Json<Value>> {
    manager(&actor)?;
    require_active(&state).await?;
    let job = find(&state, id).await?;
    if body.candidate >= job.candidates().len() {
        return Err(ApiError::bad_request("There is no such match."));
    }
    // A failed or cancelled job may take one of its matches, like a retry.
    let over = matches!(job.state.as_str(), "failed" | "cancelled");
    let request = if over {
        let checked = check_reopen(&state, &job).await?;
        // Before it is queued: the worker may start at once
        worker::clean_all(&state, id).await;
        Some(checked)
    } else {
        None
    };
    let changed = sqlx::query(sqlx::AssertSqlSafe(format!(
        "UPDATE download_job SET state = 'queued', chosen = ?, reviewed_by = ?, last_error = NULL,
           {RESET}, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ')
         WHERE id = ? AND state IN ('review', 'failed', 'cancelled')"
    )))
    .bind(i64::try_from(body.candidate).unwrap_or(0))
    .bind(actor.id)
    .bind(id)
    .execute(&state.db)
    .await;
    match changed {
        Ok(done) if done.rows_affected() == 1 => {}
        Ok(_) => return Err(conflict("The job is not waiting for a review.")),
        Err(sqlx::Error::Database(_)) => return Err(conflict(BUSY)),
        Err(error) => return Err(error.into()),
    }
    if let Some((request, album)) = request {
        let mut conn = state.db.acquire().await?;
        record_attempt(
            &mut conn,
            request,
            Some(album),
            Some(id),
            "youtube_music",
            "manual",
            "pending",
            None,
        )
        .await;
    }
    state.fallback.wake.notify_one();
    let job = find(&state, id).await?;
    Ok(Json(job_view(&state, &job, true).await?))
}

async fn cancel(
    State(state): State<AppState>,
    SignedIn(actor): SignedIn,
    Path(id): Path<i64>,
) -> ApiResult<Json<Value>> {
    manager(&actor)?;
    find(&state, id).await?;
    if !cancel_job(&state, id, None).await? {
        return Err(conflict("The job is over already."));
    }
    let job = find(&state, id).await?;
    Ok(Json(job_view(&state, &job, true).await?))
}

const BUSY: &str = "A fallback job for this album is already under way.";

/// The columns of a job that is started over (download, hand-off and retry state).
const RESET: &str = "progress = 0, tracks_done = 0, placement = NULL, codec = NULL,
           bitrate_kbps = NULL, trackfiles_before = NULL, trackfile_ids = NULL,
           import_command = NULL, retry_at = NULL, attempts = 0, lossy = 0";

/// What a retry, a link and an accept of a finished job all need: the album is
/// not there yet, and the request still exists, is approved and names the album.
/// Returns the request and the album.
async fn check_reopen(state: &AppState, job: &Job) -> ApiResult<(i64, i64)> {
    let mut conn = state.db.acquire().await?;
    let album = Media::find(&mut conn, job.album_media_id).await?;
    drop(conn);
    if matches!(album.status, 4..=6) {
        return Err(conflict("This music is already there."));
    }
    let Some(request) = job.request_id else {
        return Err(conflict("The request is gone."));
    };
    // Like `start`: the request must still exist, be approved and name its albums
    let Some(found) = Request::find(&state.db, request).await? else {
        return Err(conflict("The request is gone."));
    };
    if found.status != 2 || found.monitor.is_some() {
        return Err(conflict(
            "Only approved requests with chosen albums can use the fallback.",
        ));
    }
    let mut conn = state.db.acquire().await?;
    let chosen = found.albums(&mut conn).await?;
    drop(conn);
    if !chosen.iter().any(|chosen| chosen.id == album.id) {
        return Err(conflict("The album is no longer part of the request."));
    }
    Ok((request, album.id))
}

async fn retry(
    State(state): State<AppState>,
    SignedIn(actor): SignedIn,
    Path(id): Path<i64>,
) -> ApiResult<Json<Value>> {
    manager(&actor)?;
    require_active(&state).await?;
    let job = find(&state, id).await?;
    let (request, album) = check_reopen(&state, &job).await?;
    let reset = sqlx::query(sqlx::AssertSqlSafe(format!(
        "UPDATE download_job SET state = 'matching', last_error = NULL, candidates = NULL,
           link = NULL, chosen = NULL, match_score = NULL, {RESET}, reviewed_by = ?,
           updated_at = strftime('%Y-%m-%dT%H:%M:%fZ')
         WHERE id = ? AND state IN ('failed', 'cancelled')"
    )))
    .bind(actor.id)
    .bind(id)
    .execute(&state.db)
    .await;
    match reset {
        Ok(done) if done.rows_affected() == 1 => worker::clean_all(&state, id).await,
        Ok(_) => {
            return Err(conflict(
                "Only a failed or cancelled job can be tried again.",
            ));
        }
        // Another job for the album runs
        Err(sqlx::Error::Database(_)) => return Err(conflict(BUSY)),
        Err(error) => return Err(error.into()),
    }
    let mut conn = state.db.acquire().await?;
    record_attempt(
        &mut conn,
        request,
        Some(album),
        Some(id),
        "youtube_music",
        "retry",
        "pending",
        None,
    )
    .await;
    state.fallback.wake.notify_one();
    let job = find(&state, id).await?;
    Ok(Json(job_view(&state, &job, true).await?))
}

#[derive(Deserialize)]
struct UseLink {
    url: String,
}

/// A person's link for the album. The worker reads it later, one at a time;
/// the earlier matches stay below the link's own.
async fn use_link(
    State(state): State<AppState>,
    SignedIn(actor): SignedIn,
    Path(id): Path<i64>,
    Json(body): Json<UseLink>,
) -> ApiResult<Json<Value>> {
    manager(&actor)?;
    require_active(&state).await?;
    let job = find(&state, id).await?;
    let link = Link::parse(&body.url).map_err(|error| ApiError::bad_request(error.to_string()))?;
    if !matches!(job.state.as_str(), "review" | "failed" | "cancelled") {
        return Err(conflict(
            "A link can be used while the job is in review, failed or cancelled.",
        ));
    }
    let (request, album) = check_reopen(&state, &job).await?;
    let reset = sqlx::query(sqlx::AssertSqlSafe(format!(
        "UPDATE download_job SET state = 'matching', last_error = NULL, link = ?,
           chosen = NULL, {RESET}, reviewed_by = ?, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ')
         WHERE id = ? AND state IN ('review', 'failed', 'cancelled')"
    )))
    .bind(link.canonical())
    .bind(actor.id)
    .bind(id)
    .execute(&state.db)
    .await;
    match reset {
        Ok(done) if done.rows_affected() == 1 => worker::clean_all(&state, id).await,
        Ok(_) => return Err(conflict("The job changed. Look at it again.")),
        Err(sqlx::Error::Database(_)) => return Err(conflict(BUSY)),
        Err(error) => return Err(error.into()),
    }
    let mut conn = state.db.acquire().await?;
    record_attempt(
        &mut conn,
        request,
        Some(album),
        Some(id),
        "youtube_music",
        "manual",
        "pending",
        None,
    )
    .await;
    state.fallback.wake.notify_one();
    let job = find(&state, id).await?;
    Ok(Json(job_view(&state, &job, true).await?))
}
