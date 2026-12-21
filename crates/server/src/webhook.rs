//! Lidarr's webhook. The payload is only a hint that something changed: what
//! is true is asked from Lidarr, and in the background, so Lidarr gets its
//! answer at once.

use axum::{
    Json, Router,
    body::Bytes,
    extract::{Query, State},
    routing::post,
};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    AppState,
    auth::now,
    error::{ApiError, ApiResult},
    sync,
};

pub fn router() -> Router<AppState> {
    Router::new().route("/webhook/lidarr", post(receive))
}

#[derive(Deserialize)]
struct Params {
    #[serde(default)]
    token: String,
}

/// Takes as long for every token of the same length.
fn same(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let mut difference = a.len() ^ b.len();
    for (index, byte) in a.iter().enumerate() {
        difference |= usize::from(byte ^ b.get(index).copied().unwrap_or(0));
    }
    difference == 0
}

async fn receive(
    State(state): State<AppState>,
    Query(params): Query<Params>,
    body: Bytes,
) -> ApiResult<Json<Value>> {
    let token = state.settings.webhook_token().await;
    if params.token.is_empty() || !same(&params.token, &token) {
        return Err(ApiError::unauthorized("Wrong webhook token."));
    }
    let payload: Value = serde_json::from_slice(&body)
        .map_err(|_| ApiError::bad_request("The payload is not JSON."))?;
    let saved = sqlx::query(
        "INSERT INTO job_state (id, last_run_at) VALUES ('webhook', ?)
         ON CONFLICT (id) DO UPDATE SET last_run_at = excluded.last_run_at",
    )
    .bind(now())
    .execute(&state.db)
    .await;
    if let Err(error) = saved {
        tracing::warn!(%error, "saving the time of a webhook failed");
    }
    let event = payload["eventType"]
        .as_str()
        .unwrap_or("unknown")
        .to_owned();
    tracing::info!(event, "Lidarr webhook");
    tokio::spawn(work(state, payload, event));
    Ok(Json(json!({"status": "ok"})))
}

/// Events about the library or its downloads. Others, such as `Test` and
/// `Health`, change nothing.
fn matters(event: &str) -> bool {
    !matches!(
        event,
        "Test" | "Health" | "HealthRestored" | "ApplicationUpdate"
    )
}

async fn work(state: AppState, payload: Value, event: String) {
    if !matters(&event) {
        return;
    }
    let Some(server) = state.settings.lidarr_server(None).await else {
        return;
    };
    // The queue first: it is quick, and a card may show it already.
    if let Err(error) = sync::download_sync(&state).await {
        tracing::warn!(%error, "reading Lidarr's queue failed");
    }
    let artist = &payload["artist"];
    let id = match artist["id"].as_i64() {
        Some(id) => Some(id),
        None => match artist["mbId"].as_str() {
            Some(mbid) => lidarr_id(&state, &server, mbid).await,
            None => None,
        },
    };
    let Some(id) = id else {
        return;
    };
    if let Err(error) = sync::sync_artist(&state, &server, id).await {
        tracing::warn!(%error, event, "syncing after a webhook failed");
    }
}

async fn lidarr_id(
    state: &AppState,
    server: &crate::settings::LidarrInstance,
    mbid: &str,
) -> Option<i64> {
    let client = sync::client(state, server).ok()?;
    let found = client.artist_by_mbid(mbid).await.ok()??;
    Some(found.id)
}
