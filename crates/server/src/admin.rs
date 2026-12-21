//! Admin pages for the scheduler, the caches and the Lidarr webhook.

use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
    routing::{get, post},
};
use serde_json::{Value, json};

use crate::{
    AppState,
    auth::Admin,
    error::{ApiError, ApiResult},
    images,
    sync::iso,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/settings/jobs", get(jobs))
        .route("/settings/jobs/{id}/run", post(run_job))
        .route("/settings/cache", get(cache))
        .route("/settings/cache/{id}/flush", post(flush))
        .route("/settings/lidarr/webhook", get(webhook))
}

async fn jobs(State(state): State<AppState>, _: Admin) -> Json<Vec<Value>> {
    Json(state.schedule.views())
}

async fn run_job(
    State(state): State<AppState>,
    _: Admin,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    if state.schedule.view(&id).is_none() {
        return Err(ApiError::not_found("Job not found."));
    }
    state.schedule.start(&state, &id, true);
    let view = state.schedule.view(&id);
    view.map(Json)
        .ok_or_else(|| ApiError::not_found("Job not found."))
}

const PROVIDERS: [(&str, &str); 5] = [
    ("lidarr", "Lidarr"),
    ("deezer", "Deezer"),
    ("apple", "Apple Music"),
    ("lastfm", "Last.fm"),
    ("catalog", "Artists and albums"),
];

/// Which provider a cache key belongs to. Keys are `version|rest`.
const PROVIDER_OF: &str = "CASE
  WHEN substr(key, instr(key, '|') + 1) LIKE 'lidarr|%' THEN 'lidarr'
  WHEN substr(key, instr(key, '|') + 1) LIKE 'deezer|%' THEN 'deezer'
  WHEN substr(key, instr(key, '|') + 1) LIKE 'apple|%' THEN 'apple'
  WHEN substr(key, instr(key, '|') + 1) LIKE 'lastfm|%' THEN 'lastfm'
  ELSE 'catalog' END";

async fn cache(State(state): State<AppState>, _: Admin) -> ApiResult<Json<Value>> {
    let sql = format!(
        "SELECT {PROVIDER_OF}, count(*), coalesce(sum(length(value)), 0)
         FROM provider_cache GROUP BY 1"
    );
    let rows: Vec<(String, i64, i64)> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .fetch_all(&state.db)
        .await?;
    let providers: Vec<Value> = PROVIDERS
        .iter()
        .map(|(id, name)| {
            let row = rows.iter().find(|row| row.0 == *id);
            json!({
                "id": id,
                "name": name,
                "entries": row.map_or(0, |row| row.1),
                "bytes": row.map_or(0, |row| row.2),
            })
        })
        .collect();
    let dir = state.image_dir.clone();
    let (files, bytes) = tokio::task::spawn_blocking(move || images::stats(&dir))
        .await
        .map_err(|error| anyhow::anyhow!(error))?;
    Ok(Json(json!({
        "providers": providers,
        "images": {"files": files, "bytes": bytes},
    })))
}

async fn flush(
    State(state): State<AppState>,
    _: Admin,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    if id == "images" {
        let dir = state.image_dir.clone();
        let flushed = tokio::task::spawn_blocking(move || images::flush(&dir)).await;
        flushed
            .map_err(|error| anyhow::anyhow!(error))?
            .map_err(|error| anyhow::anyhow!(error))?;
    } else if PROVIDERS.iter().any(|(known, _)| *known == id) {
        let sql = format!("DELETE FROM provider_cache WHERE {PROVIDER_OF} = ?");
        sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(&id)
            .execute(&state.db)
            .await?;
    } else {
        return Err(ApiError::not_found("Cache not found."));
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn webhook(State(state): State<AppState>, _: Admin) -> ApiResult<Json<Value>> {
    let token = state.settings.webhook_token().await;
    let last: Option<i64> =
        sqlx::query_scalar("SELECT last_run_at FROM job_state WHERE id = 'webhook'")
            .fetch_optional(&state.db)
            .await?
            .flatten();
    Ok(Json(json!({
        "path": format!("/api/v1/webhook/lidarr?token={token}"),
        "lastReceivedAt": last.map(iso),
    })))
}
