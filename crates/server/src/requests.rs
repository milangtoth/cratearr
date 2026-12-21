//! Requests: create, list, edit, approve, decline, retry, delete. Rules ported
//! from Seerr (https://github.com/seerr-team/seerr), server/entity/MediaRequest.ts
//! and server/routes/request.ts
//! Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.

use std::collections::{HashMap, HashSet};

use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use cratearr_core::{MediaRequestStatus, MediaStatus, MediaType, Permission};
use cratearr_metadata::{AlbumSummary, Artist, ArtistRef, Error as MetadataError, MusicId};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::{FromRow, SqliteConnection, SqlitePool};

use crate::{
    AppState,
    auth::{SignedIn, now},
    error::{ApiError, ApiResult},
    fallback, jobs,
    media::{Library, Media, Viewer, set_mbid, twin_of, update_statuses},
    notify::{self, Message},
    resolve::Candidate,
    users::User,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/request", get(list).post(create))
        .route("/request/count", get(count))
        .route("/request/{id}", get(show).put(edit).delete(remove))
        .route("/request/{id}/approve", post(approve))
        .route("/request/{id}/decline", post(decline))
        .route("/request/{id}/retry", post(retry))
        .route("/request/{id}/candidates/{media_id}", get(candidates))
        .route("/request/{id}/mapping", post(map))
        .route("/service/lidarr", get(servers))
        .route("/service/lidarr/{id}", get(server))
}

const PENDING: i64 = MediaRequestStatus::Pending as i64;
const APPROVED: i64 = MediaRequestStatus::Approved as i64;
const DECLINED: i64 = MediaRequestStatus::Declined as i64;
const FAILED: i64 = MediaRequestStatus::Failed as i64;
const MAX_ALBUMS: usize = 200;

#[derive(Debug, Clone, FromRow)]
pub struct Request {
    pub id: i64,
    /// The artist
    pub media_id: i64,
    /// `all` or `future`, or only the chosen albums
    pub monitor: Option<String>,
    pub status: i64,
    pub requested_by: i64,
    modified_by: Option<i64>,
    pub server_id: Option<i64>,
    pub quality_profile_id: Option<i64>,
    pub metadata_profile_id: Option<i64>,
    pub root_folder: Option<String>,
    tags: Option<String>,
    pub fulfillment_state: String,
    fulfillment_error: Option<String>,
    created_at: String,
    updated_at: String,
}

impl Request {
    pub async fn find(db: &SqlitePool, id: i64) -> sqlx::Result<Option<Self>> {
        sqlx::query_as("SELECT * FROM media_request WHERE id = ?")
            .bind(id)
            .fetch_optional(db)
            .await
    }

    pub async fn albums(&self, conn: &mut SqliteConnection) -> sqlx::Result<Vec<Media>> {
        sqlx::query_as(
            "SELECT m.* FROM media m JOIN request_album a ON a.media_id = m.id
             WHERE a.request_id = ? ORDER BY m.release_date, m.id",
        )
        .bind(self.id)
        .fetch_all(conn)
        .await
    }

    pub fn tags(&self) -> Option<Vec<i64>> {
        serde_json::from_str(self.tags.as_deref()?).ok()
    }

    pub async fn to_view(&self, state: &AppState, viewer: &User) -> ApiResult<Value> {
        let db = &state.db;
        let mut conn = db.acquire().await?;
        let artist = Media::find(&mut conn, self.media_id).await?;
        let albums = self.albums(&mut conn).await?;
        drop(conn);
        let lookup = Viewer::new(db, &state.downloads, manages(viewer));
        let mut artist_view = artist.to_view();
        lookup.add_download(MediaType::Artist, &artist, &mut artist_view);
        let flags = fallback::album_state(state, viewer, self, &albums).await;
        let mut views = Vec::new();
        for album in &albums {
            let mut view = album.to_view();
            lookup.add_download(MediaType::Album, album, &mut view);
            if let Some(download) =
                fallback::fallback_download(state, album.id, manages(viewer)).await
            {
                view["download"] = download;
            }
            view["lossy"] = fallback::lossy_of(db, album.id).await;
            if let Some((can, job)) = flags.get(&album.id) {
                view["canFallback"] = json!(can);
                view["fallbackJob"] = job.clone();
            } else {
                view["canFallback"] = json!(false);
                view["fallbackJob"] = Value::Null;
            }
            views.push(view);
        }
        let albums = views;
        let user = async |id: Option<i64>| -> ApiResult<Value> {
            let Some(id) = id else { return Ok(Value::Null) };
            let user = User::find(db, id).await?;
            Ok(user.map_or(Value::Null, |user| user.to_view(false)))
        };
        let mut view = json!({
            "id": self.id,
            "status": self.status,
            "monitor": self.monitor,
            "artist": artist_view,
            "albums": albums,
            "requestedBy": user(Some(self.requested_by)).await?,
            "modifiedBy": user(self.modified_by).await?,
            "fulfillmentState": self.fulfillment_state,
            "createdAt": self.created_at,
            "updatedAt": self.updated_at,
        });
        if manages(viewer) {
            view["fulfillmentError"] = json!(self.fulfillment_error);
        }
        if chooses_options(viewer) {
            view["options"] = json!({
                "serverId": self.server_id,
                "profileId": self.quality_profile_id,
                "metadataProfileId": self.metadata_profile_id,
                "rootFolder": self.root_folder,
                "tags": self.tags(),
            });
        }
        Ok(view)
    }

    fn message(&self, title: &str, artist: &Media, albums: &[Media], by: &User) -> Message {
        let titles: Vec<_> = albums.iter().map(|album| album.title.as_str()).collect();
        let what = match self.monitor.as_deref() {
            Some("all") => "all albums".to_owned(),
            Some(_) => "future albums".to_owned(),
            None => titles.join(", "),
        };
        Message {
            title: format!("{title}: {}", artist.title),
            text: format!("{} requested {what}.", by.display_name()),
            page: "/requests?filter=pending".into(),
        }
    }
}

fn manages(user: &User) -> bool {
    user.can(Permission::ManageRequests)
}

fn chooses_options(user: &User) -> bool {
    manages(user) || user.can(Permission::RequestAdvanced)
}

fn sees_all(user: &User) -> bool {
    manages(user) || user.can(Permission::RequestView)
}

fn require(allowed: bool) -> ApiResult<()> {
    if allowed {
        return Ok(());
    }
    Err(ApiError::forbidden(
        "You do not have permission to do this.",
    ))
}

fn conflict(message: &str) -> ApiError {
    ApiError::new(StatusCode::CONFLICT, message)
}

async fn find(state: &AppState, id: i64) -> ApiResult<Request> {
    let request = Request::find(&state.db, id).await?;
    request.ok_or_else(|| ApiError::not_found("Request not found."))
}

// Create and edit -----------------------------------------------------------

/// Where to put the music. Absent means the server's default.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Options {
    server_id: Option<i64>,
    profile_id: Option<i64>,
    metadata_profile_id: Option<i64>,
    root_folder: Option<String>,
    tags: Option<Vec<i64>>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Body {
    artist_id: String,
    /// `all` or `future`. Without it, `album_ids` says what to request.
    monitor: Option<String>,
    #[serde(default)]
    album_ids: Vec<String>,
    /// Request for somebody else
    user_id: Option<i64>,
    #[serde(flatten)]
    options: Options,
}

/// What somebody wants, checked against the catalog.
struct Wish {
    artist_id: MusicId,
    artist: Artist,
    monitor: Option<String>,
    albums: Vec<(MusicId, AlbumSummary)>,
}

async fn wish(state: &AppState, body: &Body) -> ApiResult<Wish> {
    let not_found = |_| ApiError::not_found("Not found.");
    match (body.monitor.as_deref(), body.album_ids.len()) {
        (Some("all" | "future"), 0) | (None, 1..=MAX_ALBUMS) => {}
        _ => return Err(ApiError::bad_request("Choose the artist or some albums.")),
    }
    let artist_id: MusicId = body.artist_id.parse().map_err(not_found)?;
    let artist = state.catalog.artist(&artist_id).await?;

    let mut albums = Vec::new();
    if !body.album_ids.is_empty() {
        // The discography has most of them in one answer.
        let discography = match state.catalog.artist_albums(&artist_id).await {
            Ok(albums) => albums,
            Err(MetadataError::NotFound) => vec![],
            Err(error) => return Err(error.into()),
        };
        let mut seen = HashSet::new();
        for text in &body.album_ids {
            let id: MusicId = text.parse().map_err(not_found)?;
            if !seen.insert(id.to_string()) {
                continue;
            }
            let known = discography.iter().find(|album| album.id == id.to_string());
            let album = match known {
                Some(album) => album.clone(),
                None => {
                    let album = state.catalog.album(&id).await?.summary;
                    let deezer = artist.deezer_id.map(|id| MusicId::Deezer(id).to_string());
                    if album.artist.id != artist.summary.id
                        && Some(&album.artist.id) != deezer.as_ref()
                    {
                        return Err(ApiError::bad_request("The albums must be by the artist."));
                    }
                    album
                }
            };
            albums.push((id, album));
        }
    }
    Ok(Wish {
        artist_id,
        artist,
        monitor: body.monitor.clone(),
        albums,
    })
}

/// Seerr's rule: a server that does not exist falls back to the default one,
/// and the options that were picked for it are dropped.
async fn checked_options(state: &AppState, options: &Options) -> ApiResult<Options> {
    let Some(instance) = state.settings.lidarr_server(options.server_id).await else {
        return Ok(Options::default());
    };
    if options.server_id.is_some_and(|id| id != instance.id) {
        return Ok(Options::default());
    }
    // Without an answer or a cached one, Lidarr decides when it gets the request.
    if let Ok(known) = state.catalog.lidarr_options(&instance).await {
        let unknown = |list: &[cratearr_lidarr::Profile], id: Option<i64>| {
            id.is_some_and(|id| !list.iter().any(|known| known.id == id))
        };
        let folder = options.root_folder.as_ref();
        let tags = options.tags.iter().flatten();
        if unknown(&known.profiles, options.profile_id)
            || unknown(&known.metadata_profiles, options.metadata_profile_id)
            || folder.is_some_and(|path| !known.root_folders.iter().any(|f| f.path == *path))
            || tags
                .into_iter()
                .any(|id| !known.tags.iter().any(|tag| tag.id == *id))
        {
            return Err(ApiError::bad_request("Lidarr does not have these options."));
        }
    }
    Ok(options.clone())
}

/// Stores the artist and the albums that can still be requested.
/// `except` is the request that is being edited.
async fn save_wish(
    conn: &mut SqliteConnection,
    wish: &Wish,
    except: Option<i64>,
) -> ApiResult<(Media, Vec<Media>)> {
    let except = except.unwrap_or(0);
    let artist = Media::save_artist(conn, &wish.artist_id, &wish.artist).await?;
    let open: Vec<String> = sqlx::query_scalar(
        "SELECT monitor FROM media_request
         WHERE media_id = ? AND monitor IS NOT NULL AND status IN (1, 2) AND id <> ?",
    )
    .bind(artist.id)
    .bind(except)
    .fetch_all(&mut *conn)
    .await?;
    let requested = || conflict("This was already requested.");
    if open.iter().any(|monitor| monitor == "all")
        || wish.monitor.as_ref().is_some_and(|new| open.contains(new))
    {
        return Err(requested());
    }
    let mut albums = Vec::new();
    let mut library = Library::new();
    let artist_key = wish.artist_id.to_string();
    for (id, album) in &wish.albums {
        let album = Media::save_album(conn, id, &artist, album).await?;
        // Music that the library has under its MusicBrainz id can't be requested.
        let twin = twin_of(&mut *conn, &mut library, &artist_key, &album).await?;
        if twin.is_some_and(|twin| {
            [MediaStatus::PartiallyAvailable, MediaStatus::Available]
                .iter()
                .any(|status| *status as i64 == twin.status)
        }) {
            continue;
        }
        let open: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM request_album a JOIN media_request r ON r.id = a.request_id
             WHERE a.media_id = ? AND r.status IN (1, 2) AND r.id <> ?)",
        )
        .bind(album.id)
        .bind(except)
        .fetch_one(&mut *conn)
        .await?;
        let has = [
            MediaStatus::PartiallyAvailable,
            MediaStatus::Available,
            MediaStatus::Blocklisted,
        ];
        if !open && !has.iter().any(|status| *status as i64 == album.status) {
            albums.push(album);
        }
    }
    if wish.monitor.is_none() && albums.is_empty() {
        return Err(requested());
    }
    Ok((artist, albums))
}

async fn save_albums(conn: &mut SqliteConnection, id: i64, albums: &[Media]) -> sqlx::Result<()> {
    for album in albums {
        sqlx::query("INSERT OR IGNORE INTO request_album VALUES (?, ?)")
            .bind(id)
            .bind(album.id)
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}

async fn create(
    State(state): State<AppState>,
    SignedIn(actor): SignedIn,
    Json(body): Json<Body>,
) -> ApiResult<Response> {
    let user = match body.user_id {
        Some(id) if id != actor.id => {
            require(manages(&actor) || actor.can(Permission::ManageUsers))?;
            let user = User::find(&state.db, id).await?;
            user.ok_or_else(|| ApiError::not_found("User not found."))?
        }
        _ => actor.clone(),
    };
    let (may_request, approves) = if body.monitor.is_some() {
        (Permission::RequestArtist, Permission::AutoApproveArtist)
    } else {
        (Permission::RequestAlbum, Permission::AutoApproveAlbum)
    };
    require(user.can(Permission::Request) || user.can(may_request))?;
    let approved = manages(&actor) || actor.can(Permission::AutoApprove) || actor.can(approves);

    let wish = wish(&state, &body).await?;
    let options = if chooses_options(&actor) {
        checked_options(&state, &body.options).await?
    } else {
        Options::default()
    };

    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let (artist, albums) = save_wish(&mut tx, &wish, None).await?;
    let request: Request = sqlx::query_as(
        "INSERT INTO media_request (media_id, monitor, status, requested_by, modified_by, server_id,
           quality_profile_id, metadata_profile_id, root_folder, tags, fulfillment_state,
           fulfillment_since)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) RETURNING *",
    )
    .bind(artist.id)
    .bind(&wish.monitor)
    .bind(if approved { APPROVED } else { PENDING })
    .bind(user.id)
    .bind(approved.then_some(actor.id))
    .bind(options.server_id)
    .bind(options.profile_id)
    .bind(options.metadata_profile_id)
    .bind(options.root_folder)
    .bind(options.tags.map(|tags| json!(tags).to_string()))
    .bind(if approved { "queued" } else { "none" })
    .bind(now())
    .fetch_one(&mut *tx)
    .await?;
    save_albums(&mut tx, request.id, &albums).await?;
    update_statuses(&mut tx).await?;
    if approved {
        jobs::queue_send(&mut tx, request.id).await?;
    } else {
        let message = request.message("New request", &artist, &albums, &user);
        notify::queue(&state, &mut tx, &message).await?;
    }
    tx.commit().await?;
    state.wake.all();
    tracing::info!(
        request = request.id,
        user = user.id,
        approved,
        "new request"
    );
    let view = request.to_view(&state, &actor).await?;
    Ok((StatusCode::CREATED, Json(view)).into_response())
}

/// Changes a request that nobody has decided on yet.
async fn edit(
    State(state): State<AppState>,
    SignedIn(actor): SignedIn,
    Path(id): Path<i64>,
    Json(body): Json<Body>,
) -> ApiResult<Json<Value>> {
    let request = find(&state, id).await?;
    require(manages(&actor) || request.requested_by == actor.id)?;
    let user = User::find(&state.db, request.requested_by).await?;
    let user = user.ok_or_else(|| ApiError::not_found("User not found."))?;
    let may_request = if body.monitor.is_some() {
        Permission::RequestArtist
    } else {
        Permission::RequestAlbum
    };
    require(user.can(Permission::Request) || user.can(may_request))?;
    let wish = wish(&state, &body).await?;
    let options = if chooses_options(&actor) {
        checked_options(&state, &body.options).await?
    } else {
        Options {
            server_id: request.server_id,
            profile_id: request.quality_profile_id,
            metadata_profile_id: request.metadata_profile_id,
            root_folder: request.root_folder.clone(),
            tags: request.tags(),
        }
    };

    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let (artist, albums) = save_wish(&mut tx, &wish, Some(id)).await?;
    if artist.id != request.media_id {
        return Err(ApiError::bad_request("The artist can't be changed."));
    }
    let request: Option<Request> = sqlx::query_as(
        "UPDATE media_request SET monitor = ?, server_id = ?, quality_profile_id = ?,
           metadata_profile_id = ?, root_folder = ?, tags = ?,
           updated_at = strftime('%Y-%m-%dT%H:%M:%fZ')
         WHERE id = ? AND status = ? RETURNING *",
    )
    .bind(&wish.monitor)
    .bind(options.server_id)
    .bind(options.profile_id)
    .bind(options.metadata_profile_id)
    .bind(options.root_folder)
    .bind(options.tags.map(|tags| json!(tags).to_string()))
    .bind(id)
    .bind(PENDING)
    .fetch_optional(&mut *tx)
    .await?;
    let request = request.ok_or_else(|| conflict("Only pending requests can be edited."))?;
    sqlx::query("DELETE FROM request_album WHERE request_id = ?")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    save_albums(&mut tx, id, &albums).await?;
    update_statuses(&mut tx).await?;
    tx.commit().await?;
    Ok(Json(request.to_view(&state, &actor).await?))
}

// Decide --------------------------------------------------------------------

/// Sets a new status, if `allowed` (SQL) still holds.
async fn decide(
    state: &AppState,
    actor: &User,
    id: i64,
    status: i64,
    allowed: &'static str,
) -> ApiResult<Json<Value>> {
    require(manages(actor))?;
    find(state, id).await?;
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let sql = format!(
        "UPDATE media_request SET status = ?, modified_by = ?, fulfillment_state = ?,
           fulfillment_error = NULL, fulfillment_since = {now},
           updated_at = strftime('%Y-%m-%dT%H:%M:%fZ')
         WHERE id = ? AND ({allowed}) RETURNING *",
        now = now()
    );
    let request: Option<Request> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(status)
        .bind(actor.id)
        .bind(if status == APPROVED { "queued" } else { "none" })
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?;
    let request = request.ok_or_else(|| conflict("The request has changed. Reload the page."))?;
    if status == APPROVED {
        jobs::queue_send(&mut tx, id).await?;
    } else {
        sqlx::query("DELETE FROM job WHERE request_id = ?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }
    update_statuses(&mut tx).await?;
    tx.commit().await?;
    if status != APPROVED {
        fallback::cancel_for_request(state, id).await;
    }
    state.wake.all();
    tracing::info!(request = id, by = actor.id, status, "changed a request");
    Ok(Json(request.to_view(state, actor).await?))
}

async fn approve(
    State(state): State<AppState>,
    SignedIn(actor): SignedIn,
    Path(id): Path<i64>,
) -> ApiResult<Json<Value>> {
    decide(&state, &actor, id, APPROVED, "status IN (1, 3)").await
}

/// Not after Lidarr has it: declining would not remove it there.
async fn decline(
    State(state): State<AppState>,
    SignedIn(actor): SignedIn,
    Path(id): Path<i64>,
) -> ApiResult<Json<Value>> {
    let allowed = "status IN (1, 4) OR (status = 2 AND fulfillment_state <> 'sent')";
    decide(&state, &actor, id, DECLINED, allowed).await
}

async fn retry(
    State(state): State<AppState>,
    SignedIn(actor): SignedIn,
    Path(id): Path<i64>,
) -> ApiResult<Json<Value>> {
    decide(&state, &actor, id, APPROVED, "status IN (2, 4)").await
}

async fn remove(
    State(state): State<AppState>,
    SignedIn(actor): SignedIn,
    Path(id): Path<i64>,
) -> ApiResult<StatusCode> {
    let request = find(&state, id).await?;
    let own = request.requested_by == actor.id && request.status == PENDING;
    require(manages(&actor) || own)?;
    // Before the request goes: the jobs are found by it
    fallback::cancel_for_request(&state, id).await;
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    sqlx::query("DELETE FROM media_request WHERE id = ?")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    update_statuses(&mut tx).await?;
    tx.commit().await?;
    tracing::info!(request = id, by = actor.id, "deleted a request");
    Ok(StatusCode::NO_CONTENT)
}

// Mapping -------------------------------------------------------------------

/// The request's artist, and the row to map: the artist or one of the albums.
async fn mappable(state: &AppState, id: i64, media_id: i64) -> ApiResult<(Media, Media)> {
    let request = find(state, id).await?;
    let mut conn = state.db.acquire().await?;
    let artist = Media::find(&mut conn, request.media_id).await?;
    let mut all = request.albums(&mut conn).await?;
    all.push(artist.clone());
    let media = all.into_iter().find(|media| media.id == media_id);
    let media = media.ok_or_else(|| ApiError::not_found("Not found."))?;
    Ok((artist, media))
}

async fn candidates(
    State(state): State<AppState>,
    SignedIn(actor): SignedIn,
    Path((id, media_id)): Path<(i64, i64)>,
) -> ApiResult<Json<Vec<Candidate>>> {
    require(manages(&actor))?;
    let (artist, media) = mappable(&state, id, media_id).await?;
    let found = if media.id == artist.id {
        let id = media.music_id().parse();
        let id = id.map_err(|_| ApiError::not_found("Not found."))?;
        state.catalog.artist_candidates(&id, &media.title).await?
    } else if let Some(mbid) = artist.mbid {
        let artist = ArtistRef {
            id: MusicId::Mbid(mbid).to_string(),
            name: artist.title,
        };
        state
            .catalog
            .album_candidates(&artist, &media.title)
            .await?
    } else {
        return Err(conflict("Choose the artist first."));
    };
    Ok(Json(found))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Mapping {
    media_id: i64,
    mbid: String,
}

/// An admin says which MusicBrainz artist or album it is.
async fn map(
    State(state): State<AppState>,
    SignedIn(actor): SignedIn,
    Path(id): Path<i64>,
    Json(body): Json<Mapping>,
) -> ApiResult<Json<Value>> {
    require(manages(&actor))?;
    let (artist, media) = mappable(&state, id, body.media_id).await?;
    if media.source_id().is_none() {
        return Err(conflict("This already has a MusicBrainz ID."));
    }
    let new: MusicId = format!("mbid:{}", body.mbid.trim())
        .parse()
        .map_err(|_| ApiError::bad_request("This is not a MusicBrainz ID."))?;
    let MusicId::Mbid(mbid) = &new else {
        unreachable!("the prefix says mbid");
    };
    // If Lidarr can't be asked now, sending the request will tell.
    if media.id == artist.id {
        if let Err(MetadataError::NotFound) = state.catalog.artist(&new).await {
            return Err(ApiError::bad_request(
                "Lidarr knows no artist with this ID.",
            ));
        }
    } else {
        match state.catalog.album(&new).await {
            Err(MetadataError::NotFound) => {
                return Err(ApiError::bad_request(
                    "Lidarr knows no album with this ID. Use the ID of the release group, not of a release.",
                ));
            }
            Ok(album)
                if artist
                    .mbid
                    .as_ref()
                    .is_some_and(|mbid| album.summary.artist.id != format!("mbid:{mbid}")) =>
            {
                return Err(ApiError::bad_request("This album is by another artist."));
            }
            _ => {}
        }
    }
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    sqlx::query("UPDATE media SET mbid = NULL WHERE id = ?")
        .bind(media.id)
        .execute(&mut *tx)
        .await?;
    set_mbid(&mut tx, media.id, mbid).await?;
    update_statuses(&mut tx).await?;
    tx.commit().await?;
    tracing::info!(request = id, by = actor.id, mbid, "mapped by hand");

    let request = find(&state, id).await?;
    // The other albums were tried already, unless the artist was the problem.
    let mut conn = state.db.acquire().await?;
    let albums = request.albums(&mut conn).await?;
    drop(conn);
    let is_ready = media.id == artist.id || albums.iter().all(|album| album.mbid.is_some());
    if is_ready && request.status == APPROVED && request.fulfillment_state != "sent" {
        return decide(&state, &actor, id, APPROVED, "status = 2").await;
    }
    Ok(Json(request.to_view(&state, &actor).await?))
}

// Read ----------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ListQuery {
    take: i64,
    skip: i64,
    filter: String,
    sort: String,
    sort_direction: String,
    pub requested_by: Option<i64>,
}

impl Default for ListQuery {
    fn default() -> Self {
        Self {
            take: 10,
            skip: 0,
            filter: "all".into(),
            sort: "added".into(),
            sort_direction: "desc".into(),
            requested_by: None,
        }
    }
}

async fn list(
    State(state): State<AppState>,
    SignedIn(actor): SignedIn,
    Query(query): Query<ListQuery>,
) -> ApiResult<Json<Value>> {
    Ok(Json(page(&state, &actor, query).await?))
}

/// Everybody's requests, or your own if you may not see others'.
pub async fn page(state: &AppState, actor: &User, query: ListQuery) -> ApiResult<Value> {
    let requested_by = match query.requested_by {
        Some(id) if id != actor.id => {
            require(sees_all(actor))?;
            Some(id)
        }
        None if sees_all(actor) => None,
        _ => Some(actor.id),
    };
    let take = query.take.clamp(1, 100);
    let skip = query.skip.max(0);
    // Fixed strings only: nothing from the request goes into the SQL.
    let filter = match query.filter.as_str() {
        "pending" => "status = 1",
        "approved" => "status = 2",
        "declined" => "status = 3",
        "failed" => "status = 4",
        "completed" => "status = 5",
        "mapping" => "status = 2 AND fulfillment_state = 'needs_mapping'",
        _ => "TRUE",
    };
    let sort = match query.sort.as_str() {
        "modified" => "updated_at",
        _ => "id",
    };
    let direction = match query.sort_direction.as_str() {
        "asc" => "ASC",
        _ => "DESC",
    };
    let filter = format!("({filter}) AND (?1 IS NULL OR requested_by = ?1)");
    let total: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT count(*) FROM media_request WHERE {filter}"
    )))
    .bind(requested_by)
    .fetch_one(&state.db)
    .await?;
    let requests: Vec<Request> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT * FROM media_request WHERE {filter} ORDER BY {sort} {direction} LIMIT ?2 OFFSET ?3"
    )))
    .bind(requested_by)
    .bind(take)
    .bind(skip)
    .fetch_all(&state.db)
    .await?;
    let mut results = Vec::with_capacity(requests.len());
    for request in requests {
        results.push(request.to_view(state, actor).await?);
    }
    Ok(json!({
        "pageInfo": {
            "pages": (total + take - 1) / take,
            "pageSize": take,
            "results": total,
            "page": skip / take + 1,
        },
        "results": results,
    }))
}

async fn show(
    State(state): State<AppState>,
    SignedIn(actor): SignedIn,
    Path(id): Path<i64>,
) -> ApiResult<Json<Value>> {
    let request = find(&state, id).await?;
    require(sees_all(&actor) || request.requested_by == actor.id)?;
    Ok(Json(request.to_view(&state, &actor).await?))
}

async fn count(State(state): State<AppState>, SignedIn(actor): SignedIn) -> ApiResult<Json<Value>> {
    let own = (!sees_all(&actor)).then_some(actor.id);
    let rows: Vec<(i64, bool, i64)> = sqlx::query_as(
        "SELECT status, fulfillment_state = 'needs_mapping', count(*) FROM media_request
         WHERE ?1 IS NULL OR requested_by = ?1 GROUP BY 1, 2",
    )
    .bind(own)
    .fetch_all(&state.db)
    .await?;
    let mut by_status = HashMap::<i64, i64>::new();
    let mut mapping = 0;
    for (status, needs_mapping, count) in rows {
        *by_status.entry(status).or_default() += count;
        if status == APPROVED && needs_mapping {
            mapping += count;
        }
    }
    let of = |status: i64| by_status.get(&status).copied().unwrap_or(0);
    Ok(Json(json!({
        "total": by_status.values().sum::<i64>(),
        "pending": of(PENDING),
        "approved": of(APPROVED),
        "declined": of(DECLINED),
        "failed": of(FAILED),
        "completed": of(MediaRequestStatus::Completed as i64),
        "mapping": mapping,
    })))
}

// Servers to choose from ----------------------------------------------------

async fn servers(
    State(state): State<AppState>,
    SignedIn(actor): SignedIn,
) -> ApiResult<Json<Vec<Value>>> {
    require(chooses_options(&actor))?;
    let servers = state.settings.lidarr().await;
    let servers = servers.iter().filter(|server| !server.is_secondary);
    let view = |server: &crate::settings::LidarrInstance| {
        json!({
            "id": server.id,
            "name": server.name,
            "isDefault": server.is_default,
            "activeProfileId": server.active_profile_id,
            "activeMetadataProfileId": server.active_metadata_profile_id,
            "activeDirectory": server.active_directory,
            "activeTags": server.tags,
        })
    };
    Ok(Json(servers.map(view).collect()))
}

/// Profiles, root folders and tags, also while Lidarr is down if they were
/// loaded before.
async fn server(
    State(state): State<AppState>,
    SignedIn(actor): SignedIn,
    Path(id): Path<i64>,
) -> ApiResult<Json<Value>> {
    require(chooses_options(&actor))?;
    let server = state.settings.lidarr_server(Some(id)).await;
    let server = server.filter(|server| server.id == id);
    let server = server.ok_or_else(|| ApiError::not_found("Lidarr server not found."))?;
    let options = state.catalog.lidarr_options(&server).await?;
    Ok(Json(json!(options)))
}
