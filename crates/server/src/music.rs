//! Search, artist and album endpoints.

use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::StatusCode,
    routing::get,
};
use cratearr_core::Permission;
use cratearr_metadata::{Error, MusicId};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    AppState,
    auth::SignedIn,
    error::{ApiError, ApiResult},
    media::Viewer,
    users::User,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/search", get(search))
        .route("/artist/{id}", get(artist))
        .route("/artist/{id}/albums", get(artist_albums))
        .route("/artist/{id}/related", get(related))
        .route("/album/{id}", get(album))
}

const MAX_QUERY_CHARS: usize = 200;

impl From<Error> for ApiError {
    fn from(error: Error) -> Self {
        match error {
            Error::NotFound => Self::not_found("Not found."),
            Error::Unavailable(reason) => {
                tracing::warn!(reason, "no metadata provider answered");
                Self::new(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "The music database can't be reached right now. Try again later.",
                )
            }
        }
    }
}

#[derive(Deserialize)]
struct SearchParams {
    #[serde(default)]
    query: String,
    page: Option<u32>,
}

async fn search(
    State(state): State<AppState>,
    SignedIn(viewer): SignedIn,
    Query(params): Query<SearchParams>,
) -> ApiResult<Json<Value>> {
    // Spelling variants of the same question share one cache entry.
    let words: Vec<_> = params.query.split_whitespace().collect();
    let query = words.join(" ").to_lowercase();
    if query.is_empty() || query.chars().count() > MAX_QUERY_CHARS {
        return Err(ApiError::bad_request("Enter 1 to 200 characters."));
    }
    let page = params.page.unwrap_or(1).clamp(1, 500);
    let mut found = json!(state.catalog.search(&query, page).await?);
    let results = found["results"].take();
    found["results"] = with_status(&state, &viewer, results).await?;
    Ok(Json(found))
}

fn parse(id: &str) -> ApiResult<MusicId> {
    id.parse().map_err(|_| ApiError::not_found("Not found."))
}

/// Adds to one item or each of a list whether it was requested.
pub async fn with_status(
    state: &AppState,
    viewer: &User,
    music: impl Serialize,
) -> ApiResult<Value> {
    let mut music = json!(music);
    let manages = viewer.can(Permission::ManageRequests);
    let mut lookup = Viewer::new(&state.db, &state.downloads, manages);
    match &mut music {
        Value::Array(items) => {
            for item in items {
                lookup.add_status(item).await?;
            }
        }
        item => lookup.add_status(item).await?,
    }
    Ok(music)
}

async fn artist(
    State(state): State<AppState>,
    SignedIn(viewer): SignedIn,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    Ok(Json(
        with_status(&state, &viewer, state.catalog.artist(&parse(&id)?).await?).await?,
    ))
}

async fn artist_albums(
    State(state): State<AppState>,
    SignedIn(viewer): SignedIn,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    Ok(Json(
        with_status(
            &state,
            &viewer,
            state.catalog.artist_albums(&parse(&id)?).await?,
        )
        .await?,
    ))
}

async fn related(
    State(state): State<AppState>,
    SignedIn(viewer): SignedIn,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    Ok(Json(
        with_status(&state, &viewer, state.catalog.related(&parse(&id)?).await?).await?,
    ))
}

async fn album(
    State(state): State<AppState>,
    SignedIn(viewer): SignedIn,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    Ok(Json(
        with_status(&state, &viewer, state.catalog.album(&parse(&id)?).await?).await?,
    ))
}
