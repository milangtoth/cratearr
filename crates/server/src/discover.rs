//! The lists behind the Discover page. They have the shape of `/search`.

use axum::{
    Json, Router,
    extract::{Path, Query, State},
    routing::get,
};
use cratearr_metadata::{AlbumSummary, ArtistRef, ArtistSummary, SearchItem, regions};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    AppState,
    auth::SignedIn,
    error::{ApiError, ApiResult},
    media::Media,
    music::with_status,
    users::User,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/discover/albums/popular", get(popular_albums))
        .route("/discover/artists/popular", get(popular_artists))
        .route("/discover/albums/new", get(new_albums))
        .route("/discover/albums/recent", get(recent_albums))
        .route("/discover/artists/similar", get(similar_artists))
        .route("/discover/lastfm/artists", get(lastfm_artists))
        .route("/discover/lastfm/tags", get(lastfm_tags))
        .route("/discover/tag/{tag}/artists", get(tag_artists))
        .route("/discover/genres", get(genres))
        .route("/discover/regions", get(country_list))
}

/// The chart country of a user: their own choice, `all` for worldwide, else
/// the main setting. Values that are not a country (from older versions) are
/// as good as none.
pub fn user_region(own: &str, main: &str) -> String {
    let own = own.trim();
    if own.eq_ignore_ascii_case("all") {
        return String::new();
    }
    let code = |text: &str| regions::code(text.trim());
    code(own).or_else(|| code(main)).unwrap_or_default()
}

const PER_PAGE: usize = 20;

#[derive(Deserialize)]
struct Params {
    page: Option<u32>,
    genre: Option<String>,
    region: Option<String>,
}

impl Params {
    /// The country to show charts of: the one asked for, else the user's, else
    /// the main setting, else none (worldwide). `all` is worldwide, also for a
    /// user whose main setting is a country.
    async fn region(&self, state: &AppState, viewer: &User) -> ApiResult<String> {
        if let Some(text) = self.region.as_deref().filter(|text| !text.is_empty()) {
            if text.eq_ignore_ascii_case("all") {
                return Ok(String::new());
            }
            return regions::code(text).ok_or_else(|| {
                ApiError::bad_request("Enter a country as two letters, such as NL.")
            });
        }
        let main = state.settings.main().await.discover_region;
        Ok(user_region(&viewer.discover_region, &main))
    }

    fn genre(&self) -> ApiResult<Option<u64>> {
        let Some(text) = &self.genre else {
            return Ok(None);
        };
        match text.parse::<u64>() {
            Ok(id) if id > 0 => Ok(Some(id)),
            _ => Err(ApiError::bad_request("Enter the number of a genre.")),
        }
    }

    fn page(&self) -> usize {
        self.page.unwrap_or(1).clamp(1, 500) as usize
    }
}

/// One page of a list, with what the viewer has requested.
async fn paged(
    state: &AppState,
    viewer: &User,
    page: usize,
    items: Vec<SearchItem>,
) -> ApiResult<Value> {
    let total = items.len();
    let shown: Vec<_> = items
        .into_iter()
        .skip((page - 1) * PER_PAGE)
        .take(PER_PAGE)
        .collect();
    Ok(json!({
        "page": page,
        "totalPages": total.div_ceil(PER_PAGE),
        "totalResults": total,
        "results": with_status(state, viewer, shown).await?,
    }))
}

fn albums(albums: Vec<AlbumSummary>) -> Vec<SearchItem> {
    albums.into_iter().map(SearchItem::Album).collect()
}

fn artists(artists: Vec<ArtistSummary>) -> Vec<SearchItem> {
    artists.into_iter().map(SearchItem::Artist).collect()
}

async fn popular_albums(
    State(state): State<AppState>,
    SignedIn(viewer): SignedIn,
    Query(params): Query<Params>,
) -> ApiResult<Json<Value>> {
    let region = params.region(&state, &viewer).await?;
    let found = state
        .catalog
        .popular_albums(&region, params.genre()?)
        .await?;
    Ok(Json(
        paged(&state, &viewer, params.page(), albums(found)).await?,
    ))
}

async fn popular_artists(
    State(state): State<AppState>,
    SignedIn(viewer): SignedIn,
    Query(params): Query<Params>,
) -> ApiResult<Json<Value>> {
    let region = params.region(&state, &viewer).await?;
    let found = state
        .catalog
        .popular_artists(&region, params.genre()?)
        .await?;
    Ok(Json(
        paged(&state, &viewer, params.page(), artists(found)).await?,
    ))
}

async fn new_albums(
    State(state): State<AppState>,
    SignedIn(viewer): SignedIn,
    Query(params): Query<Params>,
) -> ApiResult<Json<Value>> {
    let region = params.region(&state, &viewer).await?;
    let found = state.catalog.new_releases(&region).await?;
    Ok(Json(
        paged(&state, &viewer, params.page(), albums(found)).await?,
    ))
}

/// The albums that became available, newest first.
async fn recent_albums(
    State(state): State<AppState>,
    SignedIn(viewer): SignedIn,
    Query(params): Query<Params>,
) -> ApiResult<Json<Value>> {
    params.region(&state, &viewer).await?;
    let page = params.page();
    let rows: Vec<Media> = sqlx::query_as(
        "SELECT * FROM media WHERE media_type = 'album' AND status IN (4, 5)
           AND available_at IS NOT NULL AND artist_id IS NOT NULL
         ORDER BY available_at DESC, id DESC LIMIT ? OFFSET ?",
    )
    .bind(PER_PAGE as i64)
    .bind(((page - 1) * PER_PAGE) as i64)
    .fetch_all(&state.db)
    .await?;
    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM media WHERE media_type = 'album' AND status IN (4, 5)
           AND available_at IS NOT NULL AND artist_id IS NOT NULL",
    )
    .fetch_one(&state.db)
    .await?;
    let mut items = Vec::new();
    for album in rows {
        let mut conn = state.db.acquire().await?;
        let Some(artist) = album.artist_id else {
            continue;
        };
        let artist = Media::find(&mut conn, artist).await?;
        items.push(SearchItem::Album(AlbumSummary {
            id: album.music_id(),
            title: album.title.clone(),
            artist: ArtistRef {
                id: artist.music_id(),
                name: artist.title.clone(),
            },
            image: album.image.clone(),
            disambiguation: String::new(),
            release_date: album.release_date.clone(),
            album_type: album.album_type.clone().unwrap_or_else(|| "album".into()),
            secondary_types: vec![],
        }));
    }
    let total = usize::try_from(total).unwrap_or_default();
    let shown = with_status(&state, &viewer, items).await?;
    Ok(Json(json!({
        "page": page,
        "totalPages": total.div_ceil(PER_PAGE),
        "totalResults": total,
        "results": shown,
    })))
}

/// Artists like the one this user requested last.
async fn similar_artists(
    State(state): State<AppState>,
    SignedIn(viewer): SignedIn,
    Query(params): Query<Params>,
) -> ApiResult<Json<Value>> {
    params.region(&state, &viewer).await?;
    let last: Option<Media> = sqlx::query_as(
        "SELECT m.* FROM media_request r JOIN media m ON m.id = r.media_id
         WHERE r.requested_by = ? AND m.media_type = 'artist' ORDER BY r.id DESC LIMIT 1",
    )
    .bind(viewer.id)
    .fetch_optional(&state.db)
    .await?;
    let Some(last) = last else {
        let nothing = Vec::new();
        let mut page = paged(&state, &viewer, params.page(), nothing).await?;
        page["basedOn"] = Value::Null;
        return Ok(Json(page));
    };
    let id = last.music_id();
    // Deezer's page, when the row has one: it needs no Lidarr.
    let known = last.deezer_id.and_then(|id| u64::try_from(id).ok());
    let asked = known.map(cratearr_metadata::MusicId::Deezer);
    let asked = asked.or_else(|| id.parse().ok());
    let similar = match asked {
        Some(asked) => match state.catalog.related(&asked).await {
            Err(cratearr_metadata::Error::NotFound) => vec![],
            other => other?,
        },
        None => vec![],
    };
    let similar = similar
        .into_iter()
        .filter(|artist| artist.id != id)
        .collect();
    let mut page = paged(&state, &viewer, params.page(), artists(similar)).await?;
    page["basedOn"] = json!({"id": id, "name": last.title});
    Ok(Json(page))
}

async fn lastfm_artists(
    State(state): State<AppState>,
    SignedIn(viewer): SignedIn,
    Query(params): Query<Params>,
) -> ApiResult<Json<Value>> {
    params.region(&state, &viewer).await?;
    let found = state.catalog.lastfm_artists().await?;
    Ok(Json(
        paged(&state, &viewer, params.page(), artists(found)).await?,
    ))
}

async fn tag_artists(
    State(state): State<AppState>,
    SignedIn(viewer): SignedIn,
    Path(tag): Path<String>,
    Query(params): Query<Params>,
) -> ApiResult<Json<Value>> {
    params.region(&state, &viewer).await?;
    let tag = tag.trim();
    if tag.is_empty() || tag.chars().count() > 200 || tag.chars().any(char::is_control) {
        return Err(ApiError::bad_request("Enter a tag of 1 to 200 characters."));
    }
    let found = state.catalog.tag_artists(tag).await?;
    Ok(Json(
        paged(&state, &viewer, params.page(), artists(found)).await?,
    ))
}

async fn lastfm_tags(State(state): State<AppState>, _: SignedIn) -> ApiResult<Json<Value>> {
    let tags = state.catalog.lastfm_tags().await?;
    Ok(Json(
        tags.into_iter().map(|name| json!({"name": name})).collect(),
    ))
}

async fn genres(State(state): State<AppState>, _: SignedIn) -> ApiResult<Json<Value>> {
    Ok(Json(json!(state.catalog.genres().await?)))
}

async fn country_list(_: SignedIn) -> Json<Value> {
    let countries = regions::COUNTRIES.iter();
    Json(
        countries
            .map(|c| json!({"code": c.code, "name": c.name}))
            .collect(),
    )
}
