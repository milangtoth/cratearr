//! Artists and albums for the UI: whom to ask, in which order, and the cache.
//!
//! Every answer is cached in SQLite. An old answer is served at once and
//! refreshed in the background, so pages people saw before keep working when a
//! provider is down.

mod discover;

use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use cratearr_core::http::{Guard, Retry};
use cratearr_lidarr::{Lidarr, Profile, RootFolder, Tag};
use cratearr_metadata::{
    Album, AlbumSummary, Artist, ArtistSummary, Error, MusicId, Result, SearchPage, Source,
    deezer::{self, Deezer},
    itunes::{self, Itunes},
    lastfm::{self, About, LastFm},
    lidarr, same_title,
    wikidata::{self, Wikidata},
};
use reqwest::{Client, Url};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sqlx::SqlitePool;
use tokio::sync::OnceCell;

use crate::{
    auth::now,
    settings::{LidarrInstance, Settings},
};

/// How long search waits for Lidarr before it asks Deezer.
const LIDARR_PATIENCE: Duration = Duration::from_secs(3);
/// Nobody should wait longer than this for a biography.
const LASTFM_PATIENCE: Duration = Duration::from_secs(2);
const HOUR: i64 = 60 * 60;
const DAY: i64 = 24 * HOUR;
/// Rows nobody refreshed for this long are deleted.
const KEEP: i64 = 30 * DAY;
/// Raise this when a cached type changes its shape.
const VERSION: u32 = 1;

type Loading = Arc<OnceCell<Result<String>>>;

/// Where the providers are. Tests put fake ones here.
pub struct Providers {
    pub deezer: Url,
    pub itunes: Url,
    pub lastfm: Url,
    pub wikidata: Url,
}

/// What a request can choose from on a Lidarr server.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LidarrOptions {
    pub profiles: Vec<Profile>,
    pub metadata_profiles: Vec<Profile>,
    pub root_folders: Vec<RootFolder>,
    pub tags: Vec<Tag>,
}

impl Default for Providers {
    fn default() -> Self {
        let url = |text: &str| text.parse().expect("a constant URL is valid");
        Self {
            deezer: url(deezer::URL),
            itunes: url(itunes::URL),
            lastfm: url(lastfm::URL),
            wikidata: url(wikidata::URL),
        }
    }
}

#[derive(Clone)]
pub struct Catalog(Arc<Inner>);

struct Inner {
    db: SqlitePool,
    http: Client,
    settings: Arc<Settings>,
    deezer: Deezer,
    itunes: Itunes,
    lastfm: LastFm,
    wikidata: Wikidata,
    lidarr_guard: Guard,
    /// Requests under way, so that the same question is asked once.
    loading: Mutex<HashMap<String, Loading>>,
    /// Background lookups under way, so that each is made once
    matching: Mutex<HashSet<String>>,
    /// Held by the one loop of lookups on Deezer that runs in the background
    lookups: Arc<tokio::sync::Mutex<()>>,
}

impl Inner {
    fn loading(&self) -> MutexGuard<'_, HashMap<String, Loading>> {
        self.loading.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Catalog {
    pub fn new(
        db: SqlitePool,
        http: Client,
        settings: Arc<Settings>,
        providers: Providers,
    ) -> Self {
        Self(Arc::new(Inner {
            deezer: Deezer::new(http.clone(), providers.deezer),
            itunes: Itunes::new(http.clone(), providers.itunes),
            lastfm: LastFm::new(http.clone(), providers.lastfm),
            wikidata: Wikidata::new(http.clone(), providers.wikidata),
            // Lidarr has no limit of its own; this one only stops floods.
            lidarr_guard: Guard::new(20, 10.0),
            loading: Mutex::default(),
            matching: Mutex::default(),
            lookups: Arc::default(),
            db,
            http,
            settings,
        }))
    }

    /// Every page comes from one source. Lidarr and iTunes answer with a single
    /// page, so any later page belongs to a Deezer search.
    pub async fn search(&self, query: &str, page: u32) -> Result<SearchPage> {
        if page == 1 && self.lidarr().await.is_some() {
            match tokio::time::timeout(LIDARR_PATIENCE, self.search_lidarr(query)).await {
                Ok(Ok(found)) => return Ok(found),
                Ok(Err(error)) => tracing::warn!(%error, "Lidarr search failed, asking Deezer"),
                Err(_) => {
                    // The request goes on and fills the cache.
                    self.0.lidarr_guard.record(false);
                    tracing::warn!("Lidarr search is slow, asking Deezer");
                }
            }
        }
        let error = match self.search_deezer(query, page).await {
            Ok(found) => return Ok(found),
            Err(error) => error,
        };
        if page > 1 {
            return Err(error);
        }
        tracing::warn!(%error, "Deezer search failed, asking iTunes");
        self.search_itunes(query).await
    }

    async fn search_lidarr(&self, query: &str) -> Result<SearchPage> {
        let key = format!("lidarr|search|{query}");
        let query = query.to_owned();
        self.cached(key, HOUR, async move |catalog: Self| {
            catalog
                .ask_lidarr(async |client| lidarr::search(client, &query).await)
                .await
        })
        .await
    }

    async fn search_deezer(&self, query: &str, page: u32) -> Result<SearchPage> {
        let key = format!("deezer|search|{page}|{query}");
        let query = query.to_owned();
        self.cached(key, HOUR, async move |catalog: Self| {
            catalog.0.deezer.search(&query, page).await
        })
        .await
    }

    async fn search_itunes(&self, query: &str) -> Result<SearchPage> {
        let key = format!("apple|search|{query}");
        let query = query.to_owned();
        self.cached(key, HOUR, async move |catalog: Self| {
            catalog.0.itunes.search(&query).await
        })
        .await
    }

    /// The artist, with a biography and tags from Last.fm where they are missing.
    pub async fn artist(&self, id: &MusicId) -> Result<Artist> {
        let mut artist = self.plain_artist(id).await?;
        if !artist.overview.is_empty() && !artist.genres.is_empty() {
            return Ok(artist);
        }
        let about = self.about(id, &artist.summary.name);
        if let Ok(Ok(about)) = tokio::time::timeout(LASTFM_PATIENCE, about).await {
            if artist.overview.is_empty() && !about.overview.is_empty() {
                artist.overview = about.overview;
                artist.overview_source = Some(Source::LastFm);
            }
            if artist.genres.is_empty() {
                artist.genres = about.genres;
            }
        }
        Ok(artist)
    }

    async fn plain_artist(&self, id: &MusicId) -> Result<Artist> {
        let source = id.clone();
        self.cached(
            format!("artist|{id}"),
            DAY,
            async move |catalog: Self| match source {
                MusicId::Mbid(id) => {
                    catalog
                        .ask_lidarr(async |client| lidarr::artist(client, &id).await)
                        .await
                }
                MusicId::Deezer(id) => catalog.0.deezer.artist(id).await,
                MusicId::Apple(id) => catalog.0.itunes.artist(id).await,
            },
        )
        .await
    }

    async fn about(&self, id: &MusicId, name: &str) -> Result<About> {
        let api_key = self.0.settings.lastfm_api_key().await;
        if api_key.is_empty() {
            return Err(Error::NotFound);
        }
        let (id, name) = (id.clone(), name.to_owned());
        self.cached(
            format!("lastfm|artist|{id}"),
            7 * DAY,
            async move |catalog: Self| catalog.0.lastfm.about(&api_key, &id, &name).await,
        )
        .await
    }

    /// The discography. For an artist from Lidarr it comes from the Deezer page
    /// that Lidarr links to, because Lidarr itself has no such list.
    pub async fn artist_albums(&self, id: &MusicId) -> Result<Vec<AlbumSummary>> {
        if let MusicId::Apple(apple) = *id {
            return self
                .cached(format!("albums|{id}"), DAY, async move |catalog: Self| {
                    catalog.0.itunes.artist_albums(apple).await
                })
                .await;
        }
        let artist = self.plain_artist(id).await?;
        if let Some(deezer) = artist.deezer_id {
            return self.deezer_albums(deezer, &artist.summary.name).await;
        }
        self.cached(format!("albums|{id}"), DAY, async move |catalog: Self| {
            catalog
                .ask_lidarr(async |client| lidarr::some_albums(client, &artist.summary).await)
                .await
        })
        .await
    }

    async fn deezer_albums(&self, id: u64, name: &str) -> Result<Vec<AlbumSummary>> {
        let name = name.to_owned();
        self.cached(
            format!("albums|deezer:{id}"),
            DAY,
            async move |catalog: Self| catalog.0.deezer.artist_albums(id, &name).await,
        )
        .await
    }

    /// Empty when nobody knows.
    pub async fn related(&self, id: &MusicId) -> Result<Vec<ArtistSummary>> {
        let Some(deezer) = self.plain_artist(id).await?.deezer_id else {
            return Ok(vec![]);
        };
        self.cached(
            format!("related|deezer:{deezer}"),
            DAY,
            async move |catalog: Self| catalog.0.deezer.related(deezer).await,
        )
        .await
    }

    pub async fn album(&self, id: &MusicId) -> Result<Album> {
        let source = id.clone();
        let mut album: Album = self
            .cached(
                format!("album|{id}"),
                DAY,
                async move |catalog: Self| match source {
                    MusicId::Mbid(id) => {
                        catalog
                            .ask_lidarr(async |client| lidarr::album(client, &id).await)
                            .await
                    }
                    MusicId::Deezer(id) => catalog.0.deezer.album(id).await,
                    MusicId::Apple(id) => catalog.0.itunes.album(id).await,
                },
            )
            .await?;
        if album.tracks.is_empty() {
            match self.same_on_deezer(&album.summary).await {
                Ok(same) => {
                    album.tracks = same.tracks;
                    album.tracks_source = Some(Source::Deezer);
                }
                Err(Error::NotFound) => {}
                Err(error) => tracing::warn!(%error, "no track list"),
            }
        }
        Ok(album)
    }

    /// The album with this title by the same artist, for its track list. The
    /// artist is matched by an explicit link. Only the title is compared, so use
    /// this to show something, never to decide what to download.
    async fn same_on_deezer(&self, album: &AlbumSummary) -> Result<Album> {
        let artist: MusicId = album.artist.id.parse().map_err(|_| Error::NotFound)?;
        let artist = self.plain_artist(&artist).await?;
        let deezer = artist.deezer_id.ok_or(Error::NotFound)?;
        let discography = self.deezer_albums(deezer, &artist.summary.name).await?;
        let same = same_title(album, &discography).ok_or(Error::NotFound)?;
        let Ok(MusicId::Deezer(id)) = same.id.parse() else {
            return Err(Error::NotFound);
        };
        self.cached(
            format!("album|{}", same.id),
            DAY,
            async move |catalog: Self| catalog.0.deezer.album(id).await,
        )
        .await
    }

    pub fn wikidata(&self) -> &Wikidata {
        &self.0.wikidata
    }

    pub async fn lidarr_options(&self, instance: &LidarrInstance) -> Result<LidarrOptions> {
        let failed =
            |reason: &dyn std::fmt::Display| Error::Unavailable(format!("Lidarr: {reason}"));
        let url = instance.url().map_err(|error| failed(&error.message))?;
        let key = format!("lidarr|options|{url}");
        let http = self.0.http.clone();
        let client = Lidarr::new(http, url, instance.api_key.clone(), Retry::Never);
        self.cached(key, HOUR, async move |_| {
            let (profiles, metadata_profiles, root_folders, tags) = tokio::try_join!(
                client.quality_profiles(),
                client.metadata_profiles(),
                client.root_folders(),
                client.tags(),
            )
            .map_err(|error| failed(&error))?;
            Ok(LidarrOptions {
                profiles,
                metadata_profiles,
                root_folders,
                tags,
            })
        })
        .await
    }

    /// The default Lidarr server.
    async fn lidarr(&self) -> Option<Lidarr> {
        let instance = self.0.settings.lidarr_server(None).await?;
        let url = instance.url().ok()?;
        // Someone is waiting, and there is Deezer: do not repeat a failed request.
        let http = self.0.http.clone();
        Some(Lidarr::new(http, url, instance.api_key, Retry::Never))
    }

    pub async fn ask_lidarr<T>(&self, ask: impl AsyncFnOnce(&Lidarr) -> Result<T>) -> Result<T> {
        let unavailable = |reason: &str| Error::Unavailable(reason.into());
        let client = self.lidarr().await;
        let client = client.ok_or_else(|| unavailable("no Lidarr server is set up"))?;
        let guard = &self.0.lidarr_guard;
        let turn = guard.acquire().await;
        turn.map_err(|_| unavailable("Lidarr is paused after errors"))?;
        let result = ask(&client).await;
        guard.record(!matches!(result, Err(Error::Unavailable(_))));
        result
    }

    async fn cached<T, F, Fut>(&self, key: String, ttl: i64, fetch: F) -> Result<T>
    where
        T: Serialize + DeserializeOwned + Send + 'static,
        F: FnOnce(Self) -> Fut + Send + 'static,
        Fut: Future<Output = Result<T>> + Send,
    {
        let key = format!("{VERSION}|{key}");
        let row: Option<(String, bool)> = sqlx::query_as(
            "SELECT value, fetched_at + ttl_secs > ? FROM provider_cache WHERE key = ?",
        )
        .bind(now())
        .bind(&key)
        .fetch_optional(&self.0.db)
        .await
        .unwrap_or_else(|error| {
            tracing::warn!(%error, "reading the provider cache failed");
            None
        });
        let old = row.and_then(|(json, fresh)| Some((serde_json::from_str(&json).ok()?, fresh)));
        if let Some((value, true)) = old {
            return Ok(value);
        }

        // In its own task, so it finishes when the visitor leaves or loses patience.
        let catalog = self.clone();
        let loading = Arc::clone(self.0.loading().entry(key.clone()).or_default());
        let task = tokio::spawn(async move {
            let load = async || {
                let value = fetch(catalog.clone()).await?;
                let json = serde_json::to_string(&value)
                    .map_err(|error| Error::Unavailable(error.to_string()))?;
                if let Err(error) = catalog.store(&key, &json, ttl).await {
                    tracing::warn!(%error, "writing the provider cache failed");
                }
                Ok(json)
            };
            let result = loading.get_or_init(load).await.clone();
            catalog.0.loading().remove(&key);
            result
        });
        if let Some((value, false)) = old {
            return Ok(value);
        }
        let failed = |error: &dyn std::fmt::Display| Error::Unavailable(error.to_string());
        let json = task.await.map_err(|error| failed(&error))??;
        serde_json::from_str(&json).map_err(|error| failed(&error))
    }

    async fn store(&self, key: &str, json: &str, ttl: i64) -> sqlx::Result<()> {
        sqlx::query("INSERT OR REPLACE INTO provider_cache VALUES (?, ?, ?, ?)")
            .bind(key)
            .bind(json)
            .bind(now())
            .bind(ttl)
            .execute(&self.0.db)
            .await?;
        Ok(())
    }

    pub async fn clean_up(&self) -> sqlx::Result<()> {
        sqlx::query("DELETE FROM provider_cache WHERE fetched_at < ?")
            .bind(now() - KEEP)
            .execute(&self.0.db)
            .await?;
        Ok(())
    }
}
