//! Keeps what Cratearr knows of the library in step with Lidarr: availability
//! of artists and albums, completed requests and download progress.
//!
//! Lidarr is the truth, but only when it answers clearly. An error, a timeout
//! or an empty answer never marks anything as deleted.

use std::collections::{HashMap, HashSet};

use cratearr_core::{MediaStatus, MediaType, http::Retry};
use cratearr_lidarr::{Lidarr, Statistics, SyncedAlbum, SyncedArtist};
use cratearr_metadata::lidarr;
use sqlx::{SqliteConnection, SqlitePool};

use crate::{
    AppState,
    auth::now,
    fallback,
    media::{LibraryRow, Media, update_statuses},
    settings::LidarrInstance,
};

/// Rows per transaction, so a big library does not hold the database.
const BATCH: usize = 200;
const AVAILABLE: i64 = MediaStatus::Available as i64;
const PARTIAL: i64 = MediaStatus::PartiallyAvailable as i64;
const DELETED: i64 = MediaStatus::Deleted as i64;
const BLOCKLISTED: i64 = MediaStatus::Blocklisted as i64;

/// Every server that is asked: those that are not secondary.
pub async fn servers(state: &AppState) -> Vec<LidarrInstance> {
    let all = state.settings.lidarr().await;
    all.into_iter().filter(|s| !s.is_secondary).collect()
}

pub fn client(state: &AppState, server: &LidarrInstance) -> anyhow::Result<Lidarr> {
    let url = server
        .url()
        .map_err(|error| anyhow::anyhow!(error.message))?;
    Ok(Lidarr::new(
        state.http.clone(),
        url,
        server.api_key.clone(),
        Retry::Idempotent,
    ))
}

/// The Deezer page Lidarr links to. With several, the lowest id: the main one.
fn deezer_id(artist: &SyncedArtist) -> Option<i64> {
    let links = artist.links.iter().flatten();
    links
        .filter_map(|link| {
            let (_, id) = link.url.split_once("deezer.com/artist/")?;
            id.trim_end_matches('/').parse::<i64>().ok()
        })
        .min()
}

/// `2020-05-01T00:00:00Z` as a date. Year 0001 means unknown.
fn date(text: Option<&str>) -> Option<String> {
    let date = text?.get(..10)?;
    let year: u32 = date.get(..4)?.parse().ok()?;
    (year > 1).then(|| date.to_owned())
}

/// The new status of a row for what Lidarr says, or `None` to leave it.
fn new_status(old: i64, files: i64, complete: bool, standalone: bool) -> Option<i64> {
    if old == BLOCKLISTED {
        return None;
    }
    // The fallback put it in our own library folder: Lidarr has nothing to say.
    if standalone && files == 0 {
        return None;
    }
    if files > 0 {
        return Some(if complete { AVAILABLE } else { PARTIAL });
    }
    // It was there and the files are gone
    matches!(old, AVAILABLE | PARTIAL).then_some(DELETED)
}

fn album_status(old: i64, stats: Option<&Statistics>, standalone: bool) -> Option<i64> {
    let stats = stats.cloned().unwrap_or_default();
    new_status(old, stats.track_file_count, stats.is_complete(), standalone)
}

/// An artist is available when all monitored albums that are out have files.
fn artist_status(old: i64, stats: Option<&Statistics>) -> Option<i64> {
    let stats = stats.cloned().unwrap_or_default();
    let complete = stats.track_file_count >= stats.track_count;
    new_status(old, stats.track_file_count, complete, false)
}

async fn set_status(conn: &mut SqliteConnection, id: i64, status: i64) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE media SET status = ?, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ') WHERE id = ?",
    )
    .bind(status)
    .bind(id)
    .execute(conn)
    .await?;
    Ok(())
}

/// Rows that became available, for the log.
#[derive(Default)]
pub struct Changes {
    available: Vec<String>,
}

/// Writes artists and their albums, in batches. Returns the Lidarr ids found.
async fn apply(
    db: &SqlitePool,
    server: i64,
    artists: &[SyncedArtist],
    albums: &[SyncedAlbum],
    changes: &mut Changes,
) -> sqlx::Result<()> {
    let mut rows: HashMap<i64, i64> = HashMap::new();
    let standalone = standalone_albums(db).await?;
    for batch in artists.chunks(BATCH) {
        let mut tx = db.begin_with("BEGIN IMMEDIATE").await?;
        for artist in batch {
            if artist.foreign_artist_id.is_empty() {
                continue;
            }
            let row = LibraryRow {
                kind: MediaType::Artist,
                mbid: &artist.foreign_artist_id,
                deezer: deezer_id(artist),
                title: &artist.artist_name,
                parent: None,
                release_date: None,
                album_type: None,
                server_id: server,
                lidarr_id: artist.id,
                image: None,
            };
            let saved = Media::save_library(&mut tx, &row).await?;
            rows.insert(artist.id, saved.id);
            if let Some(status) = artist_status(saved.status, artist.statistics.as_ref()) {
                set_status(&mut tx, saved.id, status).await?;
            }
        }
        tx.commit().await?;
    }
    for batch in albums.chunks(BATCH) {
        let mut tx = db.begin_with("BEGIN IMMEDIATE").await?;
        for album in batch {
            let Some(parent) = rows.get(&album.artist_id).copied() else {
                continue;
            };
            if album.foreign_album_id.is_empty() {
                continue;
            }
            let date = date(album.release_date.as_deref());
            let kind = album.album_type.as_deref().map(str::to_lowercase);
            let image = lidarr::cover(album.images.as_ref(), "cover");
            let row = LibraryRow {
                kind: MediaType::Album,
                mbid: &album.foreign_album_id,
                deezer: None,
                title: &album.title,
                parent: Some(parent),
                release_date: date.as_deref(),
                album_type: kind.as_deref(),
                server_id: server,
                lidarr_id: album.id,
                image: image.as_deref(),
            };
            let saved = Media::save_library(&mut tx, &row).await?;
            let alone = standalone.contains(&saved.id);
            if let Some(status) = album_status(saved.status, album.statistics.as_ref(), alone) {
                if status == AVAILABLE && saved.status != AVAILABLE {
                    changes.available.push(saved.title.clone());
                }
                set_status(&mut tx, saved.id, status).await?;
            }
        }
        tx.commit().await?;
    }
    Ok(())
}

/// Albums that the fallback put in our own library folder. They are there
/// without Lidarr, so Lidarr having no files for them means nothing.
async fn standalone_albums(db: &SqlitePool) -> sqlx::Result<HashSet<i64>> {
    let ids: Vec<i64> = sqlx::query_scalar(
        "SELECT DISTINCT album_media_id FROM download_job
         WHERE state = 'done' AND placement = 'standalone'",
    )
    .fetch_all(db)
    .await?;
    Ok(ids.into_iter().collect())
}

/// Available rows of this server that Lidarr no longer lists are deleted.
/// `artist` limits it to the rows below one Lidarr artist.
async fn mark_gone(
    db: &SqlitePool,
    server: i64,
    kind: MediaType,
    artist: Option<i64>,
    present: &HashSet<i64>,
) -> sqlx::Result<u64> {
    let (kind_name, sql) = match kind {
        MediaType::Artist => (
            "artist",
            "SELECT id, lidarr_id FROM media WHERE server_id = ?1 AND media_type = ?2
               AND lidarr_id IS NOT NULL AND status IN (4, 5)",
        ),
        MediaType::Album => (
            "album",
            "SELECT a.id, a.lidarr_id FROM media a LEFT JOIN media r ON r.id = a.artist_id
             WHERE a.server_id = ?1 AND a.media_type = ?2 AND a.lidarr_id IS NOT NULL
               AND a.status IN (4, 5) AND (?3 IS NULL OR r.lidarr_id = ?3)",
        ),
    };
    let query = sqlx::query_as::<_, (i64, i64)>(sqlx::AssertSqlSafe(sql))
        .bind(server)
        .bind(kind_name);
    let query = if kind == MediaType::Album {
        query.bind(artist)
    } else {
        query
    };
    let known = query.fetch_all(db).await?;
    let standalone = standalone_albums(db).await?;
    let gone: Vec<i64> = known
        .into_iter()
        .filter(|(id, lidarr_id)| !present.contains(lidarr_id) && !standalone.contains(id))
        .map(|(id, _)| id)
        .collect();
    for batch in gone.chunks(BATCH) {
        let mut tx = db.begin_with("BEGIN IMMEDIATE").await?;
        for id in batch {
            set_status(&mut tx, *id, DELETED).await?;
        }
        tx.commit().await?;
    }
    Ok(gone.len() as u64)
}

/// Settles what the new statuses mean for requests.
pub async fn finish(state: &AppState, changes: &Changes) -> sqlx::Result<()> {
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    update_statuses(&mut tx).await?;
    let done = complete_requests(&mut tx).await?;
    tx.commit().await?;
    for title in &changes.available {
        tracing::info!(album = title, "now available");
    }
    if done > 0 {
        tracing::info!(requests = done, "requests completed");
    }
    Ok(())
}

/// A request is completed when its music is there: all chosen albums, or the
/// artist for `all` once it was sent. `future` has no end. Nothing is reopened.
async fn complete_requests(conn: &mut SqliteConnection) -> sqlx::Result<u64> {
    let done = sqlx::query(
        "UPDATE media_request SET status = 5, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ')
         WHERE status = 2 AND (
           (monitor IS NULL
             AND EXISTS (SELECT 1 FROM request_album a WHERE a.request_id = media_request.id)
             AND NOT EXISTS (SELECT 1 FROM request_album a JOIN media m ON m.id = a.media_id
                             WHERE a.request_id = media_request.id AND m.status <> 5))
           OR (monitor = 'all' AND fulfillment_state = 'sent'
             AND (SELECT status FROM media WHERE id = media_request.media_id) = 5))",
    )
    .execute(conn)
    .await?;
    Ok(done.rows_affected())
}

/// The whole library of one server.
pub async fn scan(state: &AppState, server: &LidarrInstance) -> anyhow::Result<()> {
    let lidarr = client(state, server)?;
    // One at a time: an old answer must not overwrite a newer one.
    let _turn = state.schedule.syncing().lock().await;
    // Taken before asking: where polling starts when it has no place yet.
    let started = iso(now());
    let first = !has_cursor(&state.db, server.id).await?;
    let artists = lidarr.library_artists().await?;
    let albums = lidarr.library_albums().await?;
    if artists.is_empty() && albums.is_empty() {
        // A library that was just emptied looks like this, and so does a broken
        // answer. Better to keep what we know.
        tracing::warn!(
            server = server.id,
            "Lidarr listed no music, keeping what is known"
        );
        return Ok(());
    }
    anyhow::ensure!(
        !artists.is_empty(),
        "Lidarr listed albums but no artists, so the answer is not trusted"
    );
    let mut changes = Changes::default();
    apply(&state.db, server.id, &artists, &albums, &mut changes).await?;
    let ids = |list: Vec<i64>| list.into_iter().collect::<HashSet<_>>();
    let present = ids(artists.iter().map(|artist| artist.id).collect());
    mark_gone(&state.db, server.id, MediaType::Artist, None, &present).await?;
    if !albums.is_empty() {
        let present = ids(albums.iter().map(|album| album.id).collect());
        mark_gone(&state.db, server.id, MediaType::Album, None, &present).await?;
    }
    finish(state, &changes).await?;
    date_available(
        &state.db,
        &lidarr,
        &albums,
        server.id,
        first.then_some(&started),
    )
    .await;
    sqlx::query(
        "INSERT INTO sync_cursor (server_id, history_since, library_dated) VALUES (?1, ?2, 1)
         ON CONFLICT (server_id) DO UPDATE SET library_dated = 1",
    )
    .bind(server.id)
    .bind(&started)
    .execute(&state.db)
    .await?;
    fallback::clear_upgraded(state, server, None).await;
    tracing::info!(
        server = server.id,
        artists = artists.len(),
        albums = albums.len(),
        "library synced"
    );
    Ok(())
}

/// Whether a scan already dated the available albums of this server.
async fn has_cursor(db: &SqlitePool, server: i64) -> sqlx::Result<bool> {
    let dated = sqlx::query_scalar("SELECT library_dated FROM sync_cursor WHERE server_id = ?")
        .bind(server)
        .fetch_optional(db)
        .await?;
    Ok(dated.unwrap_or(0_i64) == 1)
}

/// `2026-01-02T03:04:05.678+01:00` as `2026-01-02T03:04:05Z`, or the same for a
/// plain date. Years before 1970 mean "unknown".
fn stamp(text: &str) -> Option<String> {
    let text = text.trim();
    let time = match text.len() {
        10 => format!("{text}T00:00:00"),
        19.. => text.get(..19)?.to_owned(),
        _ => return None,
    };
    let year: u32 = time.get(..4)?.parse().ok()?;
    let shaped = time.as_bytes()[4] == b'-' && time.as_bytes()[10] == b'T';
    (year >= 1970 && shaped).then(|| format!("{time}Z"))
}

/// What the scan shows when nothing says when an album was added
const UNKNOWN_DATE: &str = "1970-01-01T00:00:00Z";

/// Gives the albums that are there without a date of when they became
/// available the date Lidarr knows: when it imported the files, else when it
/// got to know the album. Albums turn available with the time of now, which is
/// right except in a library that was there before: so `first_scan` (the time
/// the scan started) also takes back what this scan stamped.
async fn date_available(
    db: &SqlitePool,
    lidarr: &Lidarr,
    albums: &[SyncedAlbum],
    server: i64,
    first_scan: Option<&String>,
) {
    let rows = sqlx::query_as::<_, (i64, i64)>(
        "SELECT id, lidarr_id FROM media
         WHERE server_id = ?1 AND media_type = 'album' AND status IN (4, 5)
           AND lidarr_id IS NOT NULL
           AND (available_at IS NULL OR (?2 IS NOT NULL AND available_at >= ?2))",
    )
    .bind(server)
    .bind(first_scan)
    .fetch_all(db)
    .await;
    let rows = rows.unwrap_or_else(|error| {
        tracing::warn!(%error, "reading albums without a date failed");
        vec![]
    });
    if !rows.is_empty() {
        let history = lidarr.imports_since(UNKNOWN_DATE).await.unwrap_or_else(|error| {
            tracing::warn!(%error, "Lidarr's history is not available, using the dates albums were added");
            vec![]
        });
        let mut imported: HashMap<i64, String> = HashMap::new();
        for item in &history {
            if let Some(date) = stamp(&item.date) {
                let newest = imported.entry(item.album_id).or_default();
                *newest = date.max(newest.clone());
            }
        }
        let added: HashMap<i64, String> = albums
            .iter()
            .filter_map(|album| Some((album.id, stamp(album.added.as_deref()?)?)))
            .collect();
        for batch in rows.chunks(BATCH) {
            let done = async {
                let mut tx = db.begin_with("BEGIN IMMEDIATE").await?;
                for (id, lidarr_id) in batch {
                    let date = imported.get(lidarr_id).or_else(|| added.get(lidarr_id));
                    sqlx::query("UPDATE media SET available_at = ? WHERE id = ?")
                        .bind(date.map_or(UNKNOWN_DATE, String::as_str))
                        .bind(id)
                        .execute(&mut *tx)
                        .await?;
                }
                tx.commit().await
            };
            if let Err(error) = done.await {
                tracing::warn!(%error, "dating albums failed");
            }
        }
    }
    // Music that Lidarr does not list: when the row last changed
    let rest = sqlx::query(
        "UPDATE media SET available_at = substr(updated_at, 1, 19) || 'Z'
         WHERE media_type = 'album' AND status IN (4, 5) AND available_at IS NULL
           AND lidarr_id IS NULL",
    )
    .execute(db)
    .await;
    if let Err(error) = rest {
        tracing::warn!(%error, "dating albums failed");
    }
}

/// One artist, after Lidarr said something happened to it.
pub async fn sync_artist(
    state: &AppState,
    server: &LidarrInstance,
    artist_id: i64,
) -> anyhow::Result<()> {
    let lidarr = client(state, server)?;
    let _turn = state.schedule.syncing().lock().await;
    let mut changes = Changes::default();
    match lidarr.library_artist(artist_id).await? {
        Some(artist) => {
            let albums = lidarr.artist_albums(artist_id).await?;
            apply(
                &state.db,
                server.id,
                std::slice::from_ref(&artist),
                &albums,
                &mut changes,
            )
            .await?;
            let present = albums.iter().map(|album| album.id).collect();
            // An artist that lists no albums at all is not trusted to have lost them.
            if !albums.is_empty() {
                mark_gone(
                    &state.db,
                    server.id,
                    MediaType::Album,
                    Some(artist_id),
                    &present,
                )
                .await?;
            }
        }
        None => {
            // Only the full list can say the artist is really gone.
            let artists = lidarr.library_artists().await?;
            if artists.is_empty() || artists.iter().any(|artist| artist.id == artist_id) {
                return Ok(());
            }
            let none = HashSet::new();
            mark_gone(
                &state.db,
                server.id,
                MediaType::Album,
                Some(artist_id),
                &none,
            )
            .await?;
            let present = artists.iter().map(|artist| artist.id).collect();
            mark_gone(&state.db, server.id, MediaType::Artist, None, &present).await?;
        }
    }
    finish(state, &changes).await?;
    fallback::clear_upgraded(state, server, Some(artist_id)).await;
    Ok(())
}

/// Artists with new history in Lidarr since the last look. A cheap way to
/// catch what a missed webhook would have said.
pub async fn recent(state: &AppState, server: &LidarrInstance) -> anyhow::Result<()> {
    let since: Option<String> =
        sqlx::query_scalar("SELECT history_since FROM sync_cursor WHERE server_id = ?")
            .bind(server.id)
            .fetch_optional(&state.db)
            .await?;
    // Taken before asking, and a bit early in case the clocks differ, so
    // nothing in between is missed.
    let started = iso(now() - 60);
    let Some(since) = since else {
        // The first look: the scan at startup covers everything before.
        return save_cursor(&state.db, server.id, &started).await;
    };
    let lidarr = client(state, server)?;
    let history = lidarr.history_since(&since).await?;
    let artists: HashSet<i64> = history
        .iter()
        .filter(|item| item.artist_id > 0)
        .map(|item| item.artist_id)
        .collect();
    for artist in artists {
        sync_artist(state, server, artist).await?;
    }
    save_cursor(&state.db, server.id, &started).await
}

async fn save_cursor(db: &SqlitePool, server: i64, since: &str) -> anyhow::Result<()> {
    sqlx::query(
        "INSERT INTO sync_cursor (server_id, history_since) VALUES (?, ?)
         ON CONFLICT (server_id) DO UPDATE SET history_since = excluded.history_since",
    )
    .bind(server)
    .bind(since)
    .execute(db)
    .await?;
    Ok(())
}

/// Unix seconds as `2026-01-02T03:04:05Z`
pub fn iso(seconds: i64) -> String {
    let days = seconds.div_euclid(86_400);
    let rest = seconds.rem_euclid(86_400);
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

/// Reads Lidarr's queue into the progress that pages show. An error leaves
/// what was there; after a while it is stale, but never wrong in a harmful way.
pub async fn download_sync(state: &AppState) -> anyhow::Result<()> {
    for server in servers(state).await {
        let lidarr = client(state, &server)?;
        let queue = lidarr.queue().await?;
        state.downloads.replace(server.id, &queue);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_times() {
        assert_eq!(iso(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso(1_782_000_000), "2026-06-21T00:00:00Z");
    }

    #[test]
    fn reads_the_dates_of_lidarr() {
        assert_eq!(
            stamp("2026-01-02T03:04:05.678+01:00").as_deref(),
            Some("2026-01-02T03:04:05Z")
        );
        assert_eq!(
            stamp("2026-01-02T03:04:05Z").as_deref(),
            Some("2026-01-02T03:04:05Z")
        );
        assert_eq!(stamp("2026-01-02").as_deref(), Some("2026-01-02T00:00:00Z"));
        for unknown in ["0001-01-01T00:00:00Z", "", "soon", "2026/01/02 03:04:05"] {
            assert_eq!(stamp(unknown), None, "{unknown}");
        }
    }

    #[test]
    fn decides_statuses() {
        assert_eq!(new_status(1, 10, true, false), Some(AVAILABLE));
        assert_eq!(new_status(5, 3, false, false), Some(PARTIAL));
        assert_eq!(new_status(5, 0, false, false), Some(DELETED));
        assert_eq!(new_status(3, 0, false, false), None);
        assert_eq!(new_status(7, 0, false, false), None);
        assert_eq!(new_status(BLOCKLISTED, 4, true, false), None);
        // Standalone music stays, until Lidarr has files of its own
        assert_eq!(new_status(5, 0, false, true), None);
        assert_eq!(new_status(5, 3, true, true), Some(AVAILABLE));
    }
}
