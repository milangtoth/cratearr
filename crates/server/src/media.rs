//! Artists and albums that somebody requested. One row can carry the ids of
//! several sources.

use cratearr_core::{MediaStatus, MediaType};
use cratearr_metadata::{AlbumSummary, Artist, MusicId};
use serde_json::{Value, json};
use sqlx::{FromRow, SqliteConnection, SqlitePool};

#[derive(Debug, Clone, FromRow)]
pub struct Media {
    pub id: i64,
    pub title: String,
    pub image: Option<String>,
    pub release_date: Option<String>,
    pub album_type: Option<String>,
    pub mbid: Option<String>,
    pub deezer_id: Option<i64>,
    pub apple_id: Option<i64>,
    pub status: i64,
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
/// library (from M4 on) stays as it is.
pub async fn update_statuses(conn: &mut SqliteConnection) -> sqlx::Result<()> {
    sqlx::query(
        "WITH open AS (
           SELECT media_id, status FROM media_request WHERE monitor IS NOT NULL AND status IN (1, 2)
           UNION ALL
           SELECT a.media_id, r.status FROM request_album a
             JOIN media_request r ON r.id = a.request_id WHERE r.status IN (1, 2)
         ), new AS (
           SELECT m.id, coalesce((SELECT max(status) + 1 FROM open WHERE media_id = m.id), 1) AS status
           FROM media m
         )
         UPDATE media SET status = new.status FROM new
         WHERE new.id = media.id AND media.status IN (1, 2, 3) AND media.status <> new.status",
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// The status of an artist or album on a page. An album also counts as requested
/// when somebody requested everything by its artist.
async fn status(db: &SqlitePool, kind: MediaType, ids: &Ids, artist: &Ids) -> sqlx::Result<i64> {
    let own: Option<i64> = sqlx::query_scalar(
        "SELECT max(status) FROM media
         WHERE media_type = ? AND (mbid = ? OR deezer_id = ? OR apple_id = ?)",
    )
    .bind(kind_name(kind))
    .bind(&ids.mbid)
    .bind(ids.deezer)
    .bind(ids.apple)
    .fetch_one(db)
    .await?;
    let unknown = MediaStatus::Unknown as i64;
    match own.filter(|status| *status != unknown) {
        Some(status) => Ok(status),
        None if kind == MediaType::Artist => Ok(unknown),
        None => {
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
            Ok(by_artist.unwrap_or(unknown))
        }
    }
}

/// Adds `status` to an artist or album from the catalog.
pub async fn add_status(db: &SqlitePool, item: &mut Value) -> sqlx::Result<()> {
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
    let status = status(db, kind, &own, &ids(&item["artist"]["id"])).await?;
    item["status"] = json!(status);
    Ok(())
}
