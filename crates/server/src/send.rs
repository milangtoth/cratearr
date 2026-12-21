//! Sends an approved request to Lidarr. The idea is Seerr's `sendToSonarr`
//! (https://github.com/seerr-team/seerr, server/subscriber/MediaRequestSubscriber.ts,
//! Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md),
//! but every step can be repeated, because a restart runs it again from the start.

use std::collections::HashSet;

use cratearr_core::{MediaRequestStatus, http::Retry};
use cratearr_lidarr::{Error as LidarrError, Lidarr, NewArtist};
use cratearr_metadata::{ArtistRef, Error as MetadataError, MusicId};

use crate::{
    AppState,
    auth::now,
    fallback,
    media::{Media, set_mbid, update_statuses},
    notify::{self, Message},
    requests::Request,
    resolve::{Match, Wanted},
    settings::LidarrInstance,
    users::User,
};

pub enum Outcome {
    Finished,
    /// After a pause that grows
    Retry,
    /// Lidarr is still loading the artist
    Soon,
}

enum Stop {
    Soon,
    Retry(String),
    Failed(String),
    NeedsMapping,
    Broken(anyhow::Error),
}

impl From<sqlx::Error> for Stop {
    fn from(error: sqlx::Error) -> Self {
        Self::Broken(error.into())
    }
}

impl From<LidarrError> for Stop {
    fn from(error: LidarrError) -> Self {
        match error {
            // Somebody else added it a moment ago; the next run finds it.
            LidarrError::Exists => Self::Soon,
            LidarrError::Rejected(_) | LidarrError::Unauthorized => Self::Failed(error.to_string()),
            _ => Self::Retry(error.to_string()),
        }
    }
}

impl From<MetadataError> for Stop {
    fn from(error: MetadataError) -> Self {
        Self::Retry(error.to_string())
    }
}

pub async fn run(state: &AppState, request_id: i64) -> anyhow::Result<Outcome> {
    let Some(request) = Request::find(&state.db, request_id).await? else {
        return Ok(Outcome::Finished);
    };
    if request.status != MediaRequestStatus::Approved as i64 {
        return Ok(Outcome::Finished);
    }
    let failed = MediaRequestStatus::Failed as i64;
    let (outcome, status, fulfillment, error) = match send(state, &request).await {
        Ok(()) => {
            tracing::info!(request = request_id, "sent a request to Lidarr");
            (Outcome::Finished, request.status, "sent", None)
        }
        Err(Stop::Soon) => return Ok(Outcome::Soon),
        Err(Stop::Retry(error)) => (Outcome::Retry, request.status, "retrying", Some(error)),
        Err(Stop::Failed(error)) => (Outcome::Finished, failed, "none", Some(error)),
        Err(Stop::NeedsMapping) => (Outcome::Finished, request.status, "needs_mapping", None),
        Err(Stop::Broken(error)) => return Err(error),
    };
    if let Some(error) = &error {
        tracing::warn!(
            request = request_id,
            error,
            "a request did not reach Lidarr"
        );
    }

    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    // Only if nobody declined or deleted it in the meantime
    let changed = sqlx::query(
        "UPDATE media_request SET status = ?1, fulfillment_error = ?3,
           fulfillment_since = CASE WHEN fulfillment_state <> ?2 THEN ?6 ELSE fulfillment_since END,
           fulfillment_state = ?2
         WHERE id = ?4 AND status = ?5",
    )
    .bind(status)
    .bind(fulfillment)
    .bind(&error)
    .bind(request_id)
    .bind(request.status)
    .bind(now())
    .execute(&mut *tx)
    .await?;
    if changed.rows_affected() == 1 {
        let outcome = match fulfillment {
            "sent" => "ok",
            "retrying" => "retryable_error",
            _ => "error",
        };
        let detail = error
            .as_deref()
            .or((fulfillment == "needs_mapping").then_some("Needs mapping"));
        // Once per change: a request that waits for Lidarr is not written every time
        if request.fulfillment_state != fulfillment {
            let trigger = if request.fulfillment_state == "retrying" {
                "retry"
            } else {
                "approval"
            };
            fallback::record_attempt(
                &mut tx, request_id, None, None, "lidarr", trigger, outcome, detail,
            )
            .await;
        }
        if fulfillment == "sent" && request.monitor.as_deref() == Some("all") {
            // More albums are monitored now. "Available" was about the ones
            // before, and would complete this request at once.
            sqlx::query("UPDATE media SET status = 4 WHERE id = ? AND status = 5")
                .bind(request.media_id)
                .execute(&mut *tx)
                .await?;
        }
        update_statuses(&mut tx).await?;
        let problem = match fulfillment {
            "needs_mapping" => Some("Needs mapping"),
            "none" => Some("Request failed"),
            _ => None,
        };
        if let Some(problem) = problem {
            let artist = Media::find(&mut tx, request.media_id).await?;
            let message = Message {
                title: format!("{problem}: {}", artist.title),
                text: error.unwrap_or_else(|| "Choose the right match in Cratearr.".into()),
                page: "/requests".into(),
            };
            let queued = notify::queue(state, &mut tx, &message).await;
            queued.map_err(|error| anyhow::anyhow!(error.message))?;
        }
    }
    tx.commit().await?;
    state.wake.all();
    Ok(outcome)
}

async fn send(state: &AppState, request: &Request) -> Result<(), Stop> {
    let (instance, client) = server(state, request).await?;
    resolve(state, request).await?;
    // Resolving can merge rows, so read them again.
    let request = Request::find(&state.db, request.id).await?;
    let request = request.ok_or(Stop::Soon)?;
    let mut conn = state.db.acquire().await?;
    let artist = Media::find(&mut conn, request.media_id).await?;
    let albums = request.albums(&mut conn).await?;
    drop(conn);
    let artist_mbid = artist.mbid.as_deref().ok_or(Stop::NeedsMapping)?;

    let missing = |what: &str| {
        Stop::Failed(format!(
            "Choose a {what} for {} under Settings, Services.",
            instance.name
        ))
    };
    let folder = request.root_folder.clone();
    let folder = folder.unwrap_or_else(|| instance.active_directory.clone());
    let new_artist = NewArtist {
        foreign_artist_id: artist_mbid.to_owned(),
        artist_name: artist.title.clone(),
        quality_profile_id: request
            .quality_profile_id
            .or(instance.active_profile_id)
            .ok_or_else(|| missing("quality profile"))?,
        metadata_profile_id: request
            .metadata_profile_id
            .or(instance.active_metadata_profile_id)
            .ok_or_else(|| missing("metadata profile"))?,
        root_folder_path: Some(folder)
            .filter(|folder| !folder.is_empty())
            .ok_or_else(|| missing("root folder"))?,
    };

    let in_library = match client.artist_by_mbid(artist_mbid).await? {
        Some(artist) => artist,
        None => {
            // New releases only when the whole artist was requested
            let new_items = if request.monitor.is_some() {
                "all"
            } else {
                "none"
            };
            let monitor = request.monitor.as_deref().unwrap_or("none");
            let added = client.add_artist(&new_artist, monitor, new_items).await;
            match added {
                Err(LidarrError::UnknownId) => return forget(state, &artist).await,
                added => added?,
            }
        }
    };
    if in_library.is_loading() {
        return Err(Stop::Soon);
    }

    let library = client.albums(in_library.id).await?;
    let mut wanted: Vec<i64> = Vec::new();
    if request.monitor.as_deref() == Some("all") {
        wanted.extend(library.iter().map(|album| album.id));
    }
    let mut in_lidarr = vec![(artist.id, in_library.id)];
    for album in &albums {
        let mbid = album.mbid.as_deref().ok_or(Stop::NeedsMapping)?;
        let known = library.iter().find(|known| known.foreign_album_id == mbid);
        let id = match known {
            Some(known) => known.id,
            None => match client.add_album(mbid, &new_artist).await {
                Err(LidarrError::UnknownId) => return forget(state, album).await,
                added => added?.id,
            },
        };
        wanted.push(id);
        in_lidarr.push((album.id, id));
    }

    let tags = tags(state, &request, &instance, &client).await?;
    let new_items = request.monitor.as_ref().map(|_| "all");
    client
        .monitor_artist(in_library.id, new_items, &tags)
        .await?;
    if !wanted.is_empty() {
        client.monitor_albums(&wanted).await?;
        // Lidarr has quietly undone this before, when it was still loading.
        let library = client.albums(in_library.id).await?;
        let monitored = library.iter().filter(|album| album.monitored);
        let monitored: HashSet<i64> = monitored.map(|album| album.id).collect();
        if !wanted.iter().all(|id| monitored.contains(id)) {
            return Err(Stop::Retry("Lidarr did not monitor every album.".into()));
        }
        if !instance.prevent_search {
            match request.monitor {
                Some(_) => client.search_artist(in_library.id).await?,
                None => client.search_albums(&wanted).await?,
            }
        }
    }

    for (media_id, lidarr_id) in in_lidarr {
        sqlx::query("UPDATE media SET server_id = ?, lidarr_id = ? WHERE id = ?")
            .bind(instance.id)
            .bind(lidarr_id)
            .bind(media_id)
            .execute(&state.db)
            .await?;
    }
    Ok(())
}

/// Finds missing MusicBrainz ids: the artist's first, because the albums are
/// looked for among the artist's.
async fn resolve(state: &AppState, request: &Request) -> Result<(), Stop> {
    let mut conn = state.db.acquire().await?;
    let artist = Media::find(&mut conn, request.media_id).await?;
    let albums = request.albums(&mut conn).await?;
    drop(conn);

    let artist_mbid = match (&artist.mbid, artist.source_id()) {
        (Some(mbid), _) => mbid.clone(),
        (None, None) => return Err(Stop::NeedsMapping),
        (None, Some(id)) => match state.catalog.match_artist(&id, &artist.title).await? {
            Match::One(mbid) => {
                store(state, &artist, &mbid).await?;
                mbid
            }
            Match::Unsure => return Err(Stop::NeedsMapping),
        },
    };
    let by = ArtistRef {
        id: MusicId::Mbid(artist_mbid).to_string(),
        name: artist.title,
    };
    let mut unsure = false;
    for album in albums.iter().filter(|album| album.mbid.is_none()) {
        let id = album.source_id().ok_or(Stop::NeedsMapping)?;
        let wanted = Wanted {
            artist: &by,
            title: &album.title,
            release_date: album.release_date.as_deref(),
            album_type: album.album_type.as_deref().unwrap_or_default(),
        };
        match state.catalog.match_album(&id, &wanted).await? {
            Match::One(mbid) => store(state, album, &mbid).await?,
            Match::Unsure => unsure = true,
        }
    }
    if unsure {
        return Err(Stop::NeedsMapping);
    }
    Ok(())
}

async fn store(state: &AppState, media: &Media, mbid: &str) -> Result<(), Stop> {
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    set_mbid(&mut tx, media.id, mbid).await?;
    update_statuses(&mut tx).await?;
    tx.commit().await?;
    Ok(())
}

/// Lidarr does not know the MBID. If it was only a match, someone can choose
/// another one.
async fn forget(state: &AppState, media: &Media) -> Result<(), Stop> {
    if media.source_id().is_none() {
        return Err(Stop::Failed(format!("Lidarr can't find {}.", media.title)));
    }
    sqlx::query("UPDATE media SET mbid = NULL WHERE id = ?")
        .bind(media.id)
        .execute(&state.db)
        .await?;
    Err(Stop::NeedsMapping)
}

async fn server(state: &AppState, request: &Request) -> Result<(LidarrInstance, Lidarr), Stop> {
    let instance = state.settings.lidarr_server(request.server_id).await;
    let instance = instance.ok_or_else(|| Stop::Failed("No Lidarr server is set up.".into()))?;
    let url = instance
        .url()
        .map_err(|error| Stop::Failed(error.message))?;
    let client = Lidarr::new(
        state.http.clone(),
        url,
        instance.api_key.clone(),
        Retry::Idempotent,
    );
    Ok((instance, client))
}

async fn tags(
    state: &AppState,
    request: &Request,
    instance: &LidarrInstance,
    client: &Lidarr,
) -> Result<Vec<i64>, Stop> {
    let mut tags = request.tags().unwrap_or_else(|| instance.tags.clone());
    if instance.tag_requests
        && let Some(user) = User::find(&state.db, request.requested_by).await?
    {
        let name = user.display_name().to_lowercase();
        let name: String = name
            .chars()
            .map(|char| {
                if char.is_ascii_alphanumeric() {
                    char
                } else {
                    '-'
                }
            })
            .collect();
        let label = format!("{}-{}", user.id, name.trim_matches('-'));
        tags.push(client.create_tag(&label).await?.id);
    }
    Ok(tags)
}
