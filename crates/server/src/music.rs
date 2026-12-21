//! Search, artist and album endpoints.

use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::StatusCode,
    routing::get,
};
use cratearr_metadata::{Album, AlbumSummary, Artist, ArtistSummary, Error, MusicId, SearchPage};
use serde::Deserialize;

use crate::{
    AppState,
    auth::SignedIn,
    error::{ApiError, ApiResult},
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
    _: SignedIn,
    Query(params): Query<SearchParams>,
) -> ApiResult<Json<SearchPage>> {
    // Spelling variants of the same question share one cache entry.
    let words: Vec<_> = params.query.split_whitespace().collect();
    let query = words.join(" ").to_lowercase();
    if query.is_empty() || query.chars().count() > MAX_QUERY_CHARS {
        return Err(ApiError::bad_request("Enter 1 to 200 characters."));
    }
    let page = params.page.unwrap_or(1).clamp(1, 500);
    Ok(Json(state.catalog.search(&query, page).await?))
}

fn parse(id: &str) -> ApiResult<MusicId> {
    id.parse().map_err(|_| ApiError::not_found("Not found."))
}

async fn artist(
    State(state): State<AppState>,
    _: SignedIn,
    Path(id): Path<String>,
) -> ApiResult<Json<Artist>> {
    Ok(Json(state.catalog.artist(&parse(&id)?).await?))
}

async fn artist_albums(
    State(state): State<AppState>,
    _: SignedIn,
    Path(id): Path<String>,
) -> ApiResult<Json<Vec<AlbumSummary>>> {
    Ok(Json(state.catalog.artist_albums(&parse(&id)?).await?))
}

async fn related(
    State(state): State<AppState>,
    _: SignedIn,
    Path(id): Path<String>,
) -> ApiResult<Json<Vec<ArtistSummary>>> {
    Ok(Json(state.catalog.related(&parse(&id)?).await?))
}

async fn album(
    State(state): State<AppState>,
    _: SignedIn,
    Path(id): Path<String>,
) -> ApiResult<Json<Album>> {
    Ok(Json(state.catalog.album(&parse(&id)?).await?))
}
