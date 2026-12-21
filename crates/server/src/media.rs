//! Artists and albums that somebody requested. One row can carry the ids of
//! several sources.

use std::collections::HashMap;

use cratearr_core::{MediaStatus, MediaType};
use cratearr_metadata::{AlbumSummary, Artist, ArtistRef, MusicId};
use serde_json::{Value, json};
use sqlx::{FromRow, SqliteConnection, SqlitePool};

use crate::{
    downloads::Downloads,
    fallback,
    resolve::{Wanted, same_album},
};

#[derive(Debug, Clone, FromRow)]
pub struct Media {
    pub id: i64,
    /// The artist's row, for an album
    pub artist_id: Option<i64>,
    pub title: String,
    pub image: Option<String>,
    pub release_date: Option<String>,
    pub album_type: Option<String>,
    pub mbid: Option<String>,
    pub deezer_id: Option<i64>,
    pub apple_id: Option<i64>,
    pub status: i64,
    pub server_id: Option<i64>,
    pub lidarr_id: Option<i64>,
}

#[derive(Default)]
struct Ids {
    mbid: Option<String>,
    deezer: Option<i64>,
    apple: Option<i64>,
}

impl From<&MusicId> for Ids {
    fn from(id: &MusicId) -> Self {
        let mut ids = Self::default();
        match id {
            MusicId::Mbid(mbid) => ids.mbid = Some(mbid.clone()),
            MusicId::Deezer(id) => ids.deezer = i64::try_from(*id).ok(),
            MusicId::Apple(id) => ids.apple = i64::try_from(*id).ok(),
        }
        ids
    }
}

/// An artist or album as Lidarr lists it.
pub struct LibraryRow<'a> {
    pub kind: MediaType,
    pub mbid: &'a str,
    pub deezer: Option<i64>,
    pub title: &'a str,
    /// The artist's row, for an album
    pub parent: Option<i64>,
    pub release_date: Option<&'a str>,
    pub album_type: Option<&'a str>,
    pub server_id: i64,
    pub lidarr_id: i64,
    /// Lidarr's cover, as the browser loads it
    pub image: Option<&'a str>,
}

fn kind_name(kind: MediaType) -> &'static str {
    match kind {
        MediaType::Artist => "artist",
        MediaType::Album => "album",
    }
}

impl Media {
    pub async fn find(conn: &mut SqliteConnection, id: i64) -> sqlx::Result<Self> {
        sqlx::query_as("SELECT * FROM media WHERE id = ?")
            .bind(id)
            .fetch_one(conn)
            .await
    }

    /// The id that is not from MusicBrainz, to resolve it with.
    pub fn source_id(&self) -> Option<MusicId> {
        let id = |id: Option<i64>| u64::try_from(id?).ok();
        id(self.deezer_id)
            .map(MusicId::Deezer)
            .or_else(|| id(self.apple_id).map(MusicId::Apple))
    }

    /// What the pages of the UI are called.
    pub fn music_id(&self) -> String {
        let id = self.mbid.clone().map(MusicId::Mbid);
        let id = id.or_else(|| self.source_id());
        id.map(|id| id.to_string()).unwrap_or_default()
    }

    /// Lists can show it under any of these.
    fn music_ids(&self) -> Vec<String> {
        let known = |id: Option<i64>| u64::try_from(id?).ok();
        let ids = [
            self.mbid.clone().map(MusicId::Mbid),
            known(self.deezer_id).map(MusicId::Deezer),
            known(self.apple_id).map(MusicId::Apple),
        ];
        ids.iter().flatten().map(MusicId::to_string).collect()
    }

    pub fn to_view(&self) -> Value {
        json!({
            "id": self.id,
            "musicId": self.music_id(),
            "musicIds": self.music_ids(),
            "title": self.title,
            "image": self.image,
            "releaseDate": self.release_date,
            "status": self.status,
            "needsMapping": self.mbid.is_none(),
        })
    }

    async fn save(
        conn: &mut SqliteConnection,
        kind: MediaType,
        ids: Ids,
        title: &str,
        image: Option<&str>,
    ) -> sqlx::Result<Self> {
        // A Deezer page can belong to several MusicBrainz artists, so a row that
        // has another MBID is not this one.
        let known: Option<i64> = sqlx::query_scalar(
            "SELECT id FROM media WHERE media_type = ?1
               AND (mbid = ?2 OR ((deezer_id = ?3 OR apple_id = ?4) AND (mbid IS NULL OR ?2 IS NULL)))
             ORDER BY mbid IS NULL LIMIT 1",
        )
        .bind(kind_name(kind))
        .bind(&ids.mbid)
        .bind(ids.deezer)
        .bind(ids.apple)
        .fetch_optional(&mut *conn)
        .await?;
        let id = match known {
            Some(id) => id,
            None => {
                sqlx::query_scalar(
                    "INSERT INTO media (media_type, title) VALUES (?, ?) RETURNING id",
                )
                .bind(kind_name(kind))
                .bind(title)
                .fetch_one(&mut *conn)
                .await?
            }
        };
        add_ids(conn, id, &ids).await?;
        sqlx::query_as(
            "UPDATE media SET title = ?, image = coalesce(?, image) WHERE id = ? RETURNING *",
        )
        .bind(title)
        .bind(image)
        .bind(id)
        .fetch_one(conn)
        .await
    }

    /// A row from Lidarr's library, merged with what requests made of it.
    pub async fn save_library(
        conn: &mut SqliteConnection,
        row: &LibraryRow<'_>,
    ) -> sqlx::Result<Self> {
        let ids = Ids {
            mbid: Some(row.mbid.to_owned()),
            ..Ids::default()
        };
        let saved = Self::save(conn, row.kind, ids, row.title, row.image).await?;
        // Not used to find the row: several artists can share a Deezer page, so
        // it must not decide a match that waits for the resolver or a person.
        let deezer = Ids {
            deezer: row.deezer,
            ..Ids::default()
        };
        add_ids(conn, saved.id, &deezer).await?;
        sqlx::query_as(
            "UPDATE media SET artist_id = coalesce(?, artist_id),
               release_date = coalesce(?, release_date), album_type = coalesce(?, album_type),
               server_id = ?, lidarr_id = ? WHERE id = ? RETURNING *",
        )
        .bind(row.parent)
        .bind(row.release_date)
        .bind(row.album_type)
        .bind(row.server_id)
        .bind(row.lidarr_id)
        .bind(saved.id)
        .fetch_one(conn)
        .await
    }

    pub async fn save_artist(
        conn: &mut SqliteConnection,
        id: &MusicId,
        artist: &Artist,
    ) -> sqlx::Result<Self> {
        let mut ids = Ids::from(id);
        ids.deezer = ids
            .deezer
            .or(artist.deezer_id.and_then(|id| i64::try_from(id).ok()));
        let summary = &artist.summary;
        Self::save(
            conn,
            MediaType::Artist,
            ids,
            &summary.name,
            summary.image.as_deref(),
        )
        .await
    }

    pub async fn save_album(
        conn: &mut SqliteConnection,
        id: &MusicId,
        artist: &Self,
        album: &AlbumSummary,
    ) -> sqlx::Result<Self> {
        let image = album.image.as_deref();
        let saved = Self::save(conn, MediaType::Album, id.into(), &album.title, image).await?;
        sqlx::query_as(
            "UPDATE media SET artist_id = ?, release_date = ?, album_type = ? WHERE id = ? RETURNING *",
        )
        .bind(artist.id)
        .bind(&album.release_date)
        .bind(&album.album_type)
        .bind(saved.id)
        .fetch_one(conn)
        .await
    }
}

/// Fills in missing ids, except those that another row has.
async fn add_ids(conn: &mut SqliteConnection, id: i64, ids: &Ids) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE media SET
           mbid = coalesce(mbid, ?2),
           deezer_id = coalesce(deezer_id, (SELECT ?3 WHERE NOT EXISTS
             (SELECT 1 FROM media o WHERE o.media_type = media.media_type AND o.deezer_id = ?3))),
           apple_id = coalesce(apple_id, (SELECT ?4 WHERE NOT EXISTS
             (SELECT 1 FROM media o WHERE o.media_type = media.media_type AND o.apple_id = ?4))),
           updated_at = strftime('%Y-%m-%dT%H:%M:%fZ')
         WHERE id = ?1",
    )
    .bind(id)
    .bind(&ids.mbid)
    .bind(ids.deezer)
    .bind(ids.apple)
    .execute(conn)
    .await?;
    Ok(())
}

/// Stores a resolved MBID. If another row has it already, both are the same
/// music: this row's requests move to that one, and this row goes away.
pub async fn set_mbid(conn: &mut SqliteConnection, id: i64, mbid: &str) -> sqlx::Result<()> {
    let twin: Option<i64> = sqlx::query_scalar(
        "SELECT o.id FROM media o JOIN media m ON m.media_type = o.media_type
         WHERE m.id = ? AND o.mbid = ? AND o.id <> m.id",
    )
    .bind(id)
    .bind(mbid)
    .fetch_optional(&mut *conn)
    .await?;
    let Some(twin) = twin else {
        sqlx::query("UPDATE media SET mbid = ? WHERE id = ?")
            .bind(mbid)
            .bind(id)
            .execute(conn)
            .await?;
        return Ok(());
    };
    let old = Media::find(conn, id).await?;
    for sql in [
        "UPDATE media SET artist_id = ?1 WHERE artist_id = ?2",
        "UPDATE media_request SET media_id = ?1 WHERE media_id = ?2",
        "UPDATE OR IGNORE request_album SET media_id = ?1 WHERE media_id = ?2",
        "UPDATE OR IGNORE download_job SET album_media_id = ?1 WHERE album_media_id = ?2",
        "UPDATE fulfillment_attempt SET album_media_id = ?1 WHERE album_media_id = ?2",
        "DELETE FROM media WHERE id = ?2 AND id <> ?1",
    ] {
        sqlx::query(sql)
            .bind(twin)
            .bind(id)
            .execute(&mut *conn)
            .await?;
    }
    let ids = Ids {
        mbid: None,
        deezer: old.deezer_id,
        apple: old.apple_id,
    };
    add_ids(conn, twin, &ids).await
}

/// Derives "requested" and "processing" from the requests. What is in the
/// library stays as it is, and so does "deleted" until somebody asks again.
pub async fn update_statuses(conn: &mut SqliteConnection) -> sqlx::Result<()> {
    sqlx::query(
        "WITH open AS (
           SELECT media_id, status FROM media_request WHERE monitor IS NOT NULL AND status IN (1, 2)
           UNION ALL
           SELECT a.media_id, r.status FROM request_album a
             JOIN media_request r ON r.id = a.request_id WHERE r.status IN (1, 2)
         ), new AS (
           SELECT m.id, coalesce((SELECT max(status) + 1 FROM open WHERE media_id = m.id),
                                 CASE WHEN m.status = 7 THEN 7 ELSE 1 END) AS status
           FROM media m
         )
         UPDATE media SET status = new.status FROM new
         WHERE new.id = media.id AND media.status IN (1, 2, 3, 7) AND media.status <> new.status",
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// What a page shows of an artist or album.
#[derive(Debug, Clone, Copy)]
pub struct Found {
    /// The row of the music, if there is one
    pub id: Option<i64>,
    pub status: i64,
    pub server_id: Option<i64>,
    pub lidarr_id: Option<i64>,
}

/// The albums of artists in the library, by the artist's id on the page.
pub type Library = HashMap<String, Vec<Media>>;

fn summary(album: &Media, artist: &ArtistRef) -> AlbumSummary {
    AlbumSummary {
        id: album.music_id(),
        title: album.title.clone(),
        artist: artist.clone(),
        image: None,
        disambiguation: String::new(),
        release_date: album.release_date.clone(),
        album_type: album.album_type.clone().unwrap_or_default(),
        secondary_types: vec![],
    }
}

/// The album of the library that has this title and belongs to the artist
/// with these ids. Lidarr's rows have MusicBrainz ids and pages have Deezer
/// ones, so only the title can tell, by the resolver's strict rule.
async fn library_twin(
    db: impl sqlx::SqliteExecutor<'_>,
    library: &mut Library,
    artist: &Ids,
    key: &str,
    wanted: (&str, Option<&str>, &str),
) -> sqlx::Result<Option<Media>> {
    if !library.contains_key(key) {
        let albums = sqlx::query_as(
            "SELECT a.* FROM media a JOIN media r ON r.id = a.artist_id
             WHERE a.media_type = 'album' AND a.mbid IS NOT NULL AND a.server_id IS NOT NULL
               AND r.media_type = 'artist' AND (r.mbid = ? OR r.deezer_id = ? OR r.apple_id = ?)",
        )
        .bind(&artist.mbid)
        .bind(artist.deezer)
        .bind(artist.apple)
        .fetch_all(db)
        .await?;
        library.insert(key.to_owned(), albums);
    }
    let rows = &library[key];
    let by = ArtistRef {
        id: key.to_owned(),
        name: String::new(),
    };
    let summaries: Vec<AlbumSummary> = rows.iter().map(|row| summary(row, &by)).collect();
    let (title, release_date, album_type) = wanted;
    let wanted = Wanted {
        artist: &by,
        title,
        release_date,
        album_type,
    };
    let same = same_album(&wanted, &summaries).map(|same| same.id.clone());
    Ok(same.and_then(|id| rows.iter().find(|row| row.music_id() == id).cloned()))
}

/// The library's album that an album from a request or a page is.
pub async fn twin_of(
    db: impl sqlx::SqliteExecutor<'_>,
    library: &mut Library,
    artist_id: &str,
    album: &Media,
) -> sqlx::Result<Option<Media>> {
    let Ok(id) = artist_id.parse::<MusicId>() else {
        return Ok(None);
    };
    let ids = Ids::from(&id);
    let wanted = (
        album.title.as_str(),
        album.release_date.as_deref(),
        album.album_type.as_deref().unwrap_or_default(),
    );
    library_twin(db, library, &ids, artist_id, wanted).await
}

/// The status of an artist or album on a page. An album also counts as requested
/// when somebody requested everything by its artist.
async fn status(
    db: &SqlitePool,
    library: &mut Library,
    kind: MediaType,
    ids: &Ids,
    item: &Value,
) -> sqlx::Result<Found> {
    let own: Option<Found> = sqlx::query_as::<_, (i64, i64, Option<i64>, Option<i64>)>(
        "SELECT id, status, server_id, lidarr_id FROM media
         WHERE media_type = ? AND (mbid = ? OR deezer_id = ? OR apple_id = ?)
         ORDER BY status DESC LIMIT 1",
    )
    .bind(kind_name(kind))
    .bind(&ids.mbid)
    .bind(ids.deezer)
    .bind(ids.apple)
    .fetch_optional(db)
    .await?
    .map(|(id, status, server_id, lidarr_id)| Found {
        id: Some(id),
        status,
        server_id,
        lidarr_id,
    });
    let unknown = MediaStatus::Unknown as i64;
    // Not requested or in the library, but Lidarr may be downloading it
    let none = Found {
        id: own.and_then(|own| own.id),
        status: unknown,
        server_id: own.and_then(|own| own.server_id),
        lidarr_id: own.and_then(|own| own.lidarr_id),
    };
    if let Some(found) = own.filter(|found| found.status != unknown) {
        return Ok(found);
    }
    if kind == MediaType::Artist {
        return Ok(none);
    }
    let artist_text = item["artist"]["id"].as_str().unwrap_or_default();
    let artist: Ids = artist_text
        .parse::<MusicId>()
        .map(|id| Ids::from(&id))
        .unwrap_or_default();
    // Not in the library under its own id: maybe under the MusicBrainz id.
    let wanted = (
        item["title"].as_str().unwrap_or_default(),
        item["releaseDate"].as_str(),
        item["albumType"].as_str().unwrap_or_default(),
    );
    if let Some(twin) = library_twin(db, library, &artist, artist_text, wanted).await? {
        return Ok(Found {
            id: Some(twin.id),
            status: twin.status,
            server_id: twin.server_id,
            lidarr_id: twin.lidarr_id,
        });
    }
    let by_artist: Option<i64> = sqlx::query_scalar(
        "SELECT max(r.status) + 1 FROM media_request r JOIN media m ON m.id = r.media_id
         WHERE r.monitor = 'all' AND r.status IN (1, 2) AND m.media_type = 'artist'
           AND (m.mbid = ? OR m.deezer_id = ? OR m.apple_id = ?)",
    )
    .bind(&artist.mbid)
    .bind(artist.deezer)
    .bind(artist.apple)
    .fetch_one(db)
    .await?;
    Ok(Found {
        status: by_artist.unwrap_or(unknown),
        ..none
    })
}

/// Who is asking, and what the page already looked up.
pub struct Viewer<'a> {
    pub db: &'a SqlitePool,
    pub downloads: &'a Downloads,
    /// May see why a download has trouble
    pub manages: bool,
    pub library: Library,
}

impl<'a> Viewer<'a> {
    pub fn new(db: &'a SqlitePool, downloads: &'a Downloads, manages: bool) -> Self {
        Self {
            db,
            downloads,
            manages,
            library: Library::new(),
        }
    }

    /// Adds `status` and `download` to an artist or album from the catalog.
    pub async fn add_status(&mut self, item: &mut Value) -> sqlx::Result<()> {
        let ids = |id: &Value| -> Ids {
            let id = id.as_str().and_then(|id| id.parse::<MusicId>().ok());
            id.as_ref().map(Ids::from).unwrap_or_default()
        };
        let mut own = ids(&item["id"]);
        let kind = if item.get("artist").is_some() {
            MediaType::Album
        } else {
            own.deezer = own.deezer.or(item["deezerId"].as_i64());
            MediaType::Artist
        };
        let found = status(self.db, &mut self.library, kind, &own, item).await?;
        item["status"] = json!(found.status);
        item["download"] = self.download(kind, found);
        if kind == MediaType::Album
            && let Some(id) = found.id
        {
            item["lossy"] = fallback::lossy_of(self.db, id).await;
        }
        Ok(())
    }

    fn download(&self, kind: MediaType, found: Found) -> Value {
        let (Some(server), Some(id)) = (found.server_id, found.lidarr_id) else {
            return Value::Null;
        };
        let download = match kind {
            MediaType::Album => self.downloads.album(server, id),
            MediaType::Artist => self.downloads.artist(server, id),
        };
        download.map_or(Value::Null, |download| download.to_view(self.manages))
    }

    /// Adds `download` to a media row's view, as `to_view` made it.
    pub fn add_download(&self, kind: MediaType, media: &Media, view: &mut Value) {
        let found = Found {
            id: Some(media.id),
            status: media.status,
            server_id: media.server_id,
            lidarr_id: media.lidarr_id,
        };
        view["download"] = self.download(kind, found);
    }
}
