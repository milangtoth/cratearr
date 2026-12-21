//! The lists of the Discover page: charts, new releases, genres and Last.fm.
//!
//! Every list is cached for 6 hours and served when old. Looking up what
//! Deezer calls the albums and artists that Apple and Last.fm name happens in
//! the background and slowly, because Deezer allows about 50 calls in 5 seconds
//! for everybody. A visitor never waits for it.

use std::time::Duration;

use cratearr_metadata::{
    AlbumSummary, ArtistSummary, Error, MusicId, Result,
    deezer::{Chart, Genre},
    lastfm::Named,
    plain, regions,
};
use serde::{Serialize, de::DeserializeOwned};

use std::sync::Arc;

use super::{Catalog, DAY, HOUR, VERSION};
use crate::resolve::{Wanted, same_album};
use crate::{auth::now, sync::iso};

const LIST_TTL: i64 = 6 * HOUR;
/// New releases are albums from the last 60 days.
const NEW_DAYS: i64 = 60;
/// An answer "Deezer has no such album" may change within days.
const MISSING_TTL: i64 = 2 * DAY;
const FOUND_TTL: i64 = 30 * DAY;
/// Between two background lookups, so that visitors' calls fit in.
const PACE: Duration = if cfg!(test) {
    Duration::ZERO
} else {
    Duration::from_millis(300)
};

/// Whether to take a list from the cache or fetch it again.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Cache {
    Use,
    Refresh,
}

impl Catalog {
    async fn list<T, F, Fut>(&self, mode: Cache, key: String, fetch: F) -> Result<T>
    where
        T: Serialize + DeserializeOwned + Send + 'static,
        F: FnOnce(Self) -> Fut + Send + 'static,
        Fut: Future<Output = Result<T>> + Send,
    {
        if mode == Cache::Use {
            return self.cached(key, LIST_TTL, fetch).await;
        }
        let value = fetch(self.clone()).await?;
        let json = serde_json::to_string(&value).map_err(|e| Error::Unavailable(e.to_string()))?;
        let key = format!("{VERSION}|{key}");
        if let Err(error) = self.store(&key, &json, LIST_TTL).await {
            tracing::warn!(%error, "writing the provider cache failed");
        }
        Ok(value)
    }

    /// An answer that is in the cache and not too old. Never asks anyone.
    async fn peek<T: DeserializeOwned>(&self, key: &str) -> Option<T> {
        let key = format!("{VERSION}|{key}");
        let row: Option<(String,)> = sqlx::query_as(
            "SELECT value FROM provider_cache WHERE key = ? AND fetched_at + ttl_secs > ?",
        )
        .bind(key)
        .bind(now())
        .fetch_optional(&self.0.db)
        .await
        .ok()?;
        serde_json::from_str(&row?.0).ok()
    }

    async fn chart(&self, mode: Cache, playlist: u64) -> Result<Chart> {
        let key = format!("deezer|chart|{playlist}");
        let fetch = async move |catalog: Self| catalog.0.deezer.playlist_chart(playlist).await;
        self.list(mode, key, fetch).await
    }

    async fn genre_albums(&self, mode: Cache, genre: u64) -> Result<Vec<AlbumSummary>> {
        let key = format!("deezer|genre-albums|{genre}");
        let fetch = async move |catalog: Self| catalog.0.deezer.genre_albums(genre).await;
        self.list(mode, key, fetch).await
    }

    async fn genre_artists(&self, mode: Cache, genre: u64) -> Result<Vec<ArtistSummary>> {
        let key = format!("deezer|genre-artists|{genre}");
        let fetch = async move |catalog: Self| catalog.0.deezer.genre_artists(genre).await;
        self.list(mode, key, fetch).await
    }

    async fn genre_list(&self, mode: Cache) -> Result<Vec<Genre>> {
        let fetch = async |catalog: Self| catalog.0.deezer.genres().await;
        self.list(mode, "deezer|genres".into(), fetch).await
    }

    async fn apple_top(&self, mode: Cache, storefront: String) -> Result<Vec<AlbumSummary>> {
        let key = format!("apple|top|{storefront}");
        let fetch = async move |catalog: Self| catalog.0.itunes.top_albums(&storefront).await;
        self.list(mode, key, fetch).await
    }

    /// The key of Last.fm, or "not found": without one there is nothing to show.
    async fn lastfm_key(&self) -> Result<String> {
        let key = self.0.settings.lastfm_api_key().await;
        if key.is_empty() {
            Err(Error::NotFound)
        } else {
            Ok(key)
        }
    }

    async fn lastfm_top(&self, mode: Cache) -> Result<Vec<Named>> {
        let key = self.lastfm_key().await?;
        let fetch = async move |catalog: Self| catalog.0.lastfm.top_artists(&key).await;
        self.list(mode, "lastfm|top-artists".into(), fetch).await
    }

    async fn lastfm_tag(&self, mode: Cache, tag: &str) -> Result<Vec<Named>> {
        let key = self.lastfm_key().await?;
        let cache_key = format!("lastfm|tag|{}", plain(tag));
        let tag = tag.to_owned();
        let fetch = async move |catalog: Self| catalog.0.lastfm.tag_artists(&key, &tag).await;
        self.list(mode, cache_key, fetch).await
    }

    // What the pages ask for -----------------------------------------------

    pub async fn popular_albums(
        &self,
        region: &str,
        genre: Option<u64>,
    ) -> Result<Vec<AlbumSummary>> {
        match genre {
            Some(genre) => self.genre_albums(Cache::Use, genre).await,
            None => Ok(self
                .chart(Cache::Use, regions::playlist(region))
                .await?
                .albums),
        }
    }

    pub async fn popular_artists(
        &self,
        region: &str,
        genre: Option<u64>,
    ) -> Result<Vec<ArtistSummary>> {
        match genre {
            Some(genre) => self.genre_artists(Cache::Use, genre).await,
            None => Ok(self
                .chart(Cache::Use, regions::playlist(region))
                .await?
                .artists),
        }
    }

    pub async fn genres(&self) -> Result<Vec<Genre>> {
        self.genre_list(Cache::Use).await
    }

    /// Albums of the last 60 days from Apple's lists for the region, newest
    /// first. Those that Deezer has under its own id are the same as anywhere
    /// else on the site; the rest keep Apple's.
    pub async fn new_releases(&self, region: &str) -> Result<Vec<AlbumSummary>> {
        let top = self
            .apple_top(Cache::Use, regions::storefront(region))
            .await?;
        let (albums, missing) = self.deezer_versions(recent(top, now())).await;
        if !missing.is_empty() {
            self.find_in_background(missing, vec![]);
        }
        Ok(albums)
    }

    /// The albums with Deezer's ids where they are known, and those that are not.
    async fn deezer_versions(
        &self,
        albums: Vec<AlbumSummary>,
    ) -> (Vec<AlbumSummary>, Vec<AlbumSummary>) {
        let mut merged = Vec::with_capacity(albums.len());
        let mut missing = Vec::new();
        for apple in albums {
            let key = album_key(&apple);
            match self.peek::<Option<AlbumSummary>>(&key).await {
                Some(Some(found)) => merged.push(AlbumSummary {
                    release_date: apple.release_date.clone().or(found.release_date.clone()),
                    image: found.image.clone().or(apple.image.clone()),
                    ..found
                }),
                Some(None) => merged.push(apple),
                None => {
                    missing.push(apple.clone());
                    merged.push(apple);
                }
            }
        }
        let mut seen = std::collections::HashSet::new();
        merged.retain(|album| seen.insert(album.id.clone()));
        (merged, missing)
    }

    /// Last.fm's top artists, with Deezer's ids and pictures where known.
    pub async fn lastfm_artists(&self) -> Result<Vec<ArtistSummary>> {
        let top = self.lastfm_top(Cache::Use).await?;
        Ok(self.deezer_artists(top).await)
    }

    pub async fn lastfm_tags(&self) -> Result<Vec<String>> {
        let key = self.lastfm_key().await?;
        let fetch = async move |catalog: Self| catalog.0.lastfm.top_tags(&key).await;
        self.cached("lastfm|top-tags".into(), LIST_TTL, fetch).await
    }

    pub async fn tag_artists(&self, tag: &str) -> Result<Vec<ArtistSummary>> {
        let artists = self.lastfm_tag(Cache::Use, tag).await?;
        Ok(self.deezer_artists(artists).await)
    }

    async fn deezer_artists(&self, artists: Vec<Named>) -> Vec<ArtistSummary> {
        let mut found = Vec::with_capacity(artists.len());
        let mut missing = Vec::new();
        for artist in artists {
            let known = self
                .peek::<Option<ArtistSummary>>(&artist_key(&artist.name))
                .await;
            let id = artist.mbid.as_ref().map(|mbid| format!("mbid:{mbid}"));
            match (known, id) {
                (Some(Some(deezer)), _) => found.push(deezer),
                (known, Some(id)) => {
                    missing.extend(known.is_none().then(|| artist.name.clone()));
                    found.push(summary(id, artist.name));
                }
                (None, None) => missing.push(artist.name),
                (Some(None), None) => {}
            }
        }
        // An MBID that is not one cannot be opened.
        found.retain(|artist| artist.id.parse::<MusicId>().is_ok());
        if !missing.is_empty() {
            self.find_in_background(vec![], missing);
        }
        let mut seen = std::collections::HashSet::new();
        found.retain(|artist| seen.insert(artist.id.clone()));
        found
    }

    // Looking things up ------------------------------------------------------

    /// The job's lookups: waits for its turn.
    pub async fn find_albums(&self, albums: Vec<AlbumSummary>) {
        let _turn = self.0.lookups.lock().await;
        self.look_up_albums(albums).await;
    }

    pub async fn find_artists(&self, names: Vec<String>) {
        let _turn = self.0.lookups.lock().await;
        self.look_up_artists(names).await;
    }

    /// Lookups for a visitor's page, if none is under way: one loop at a time,
    /// or Deezer's limit would be spent on them.
    fn find_in_background(&self, albums: Vec<AlbumSummary>, names: Vec<String>) {
        let Ok(turn) = Arc::clone(&self.0.lookups).try_lock_owned() else {
            return;
        };
        let catalog = self.clone();
        tokio::spawn(async move {
            catalog.look_up_albums(albums).await;
            catalog.look_up_artists(names).await;
            drop(turn);
        });
    }

    /// Asks Deezer for each album, one after the other, and keeps the answers.
    /// Stops when Deezer does not answer.
    async fn look_up_albums(&self, albums: Vec<AlbumSummary>) {
        for album in albums {
            let key = album_key(&album);
            if !self.claim(&key) {
                continue;
            }
            let found = self
                .0
                .deezer
                .album_candidates(&album)
                .await
                .map(|found| strict(&album, &found));
            self.release(&key);
            if !self.keep(&key, found).await {
                break;
            }
            tokio::time::sleep(PACE).await;
        }
    }

    async fn look_up_artists(&self, names: Vec<String>) {
        for name in names {
            let key = artist_key(&name);
            if !self.claim(&key) {
                continue;
            }
            let found = self.0.deezer.find_artist(&name).await;
            self.release(&key);
            if !self.keep(&key, found).await {
                break;
            }
            tokio::time::sleep(PACE).await;
        }
    }

    /// Stores what was found. `false` if Deezer did not answer.
    async fn keep<T: Serialize>(&self, key: &str, found: Result<Option<T>>) -> bool {
        let found = match found {
            Ok(found) => found,
            Err(Error::NotFound) => None,
            Err(error) => {
                tracing::warn!(%error, "looking up on Deezer failed");
                return false;
            }
        };
        let ttl = if found.is_some() {
            FOUND_TTL
        } else {
            MISSING_TTL
        };
        let Ok(json) = serde_json::to_string(&found) else {
            return true;
        };
        if let Err(error) = self.store(&format!("{VERSION}|{key}"), &json, ttl).await {
            tracing::warn!(%error, "writing the provider cache failed");
        }
        true
    }

    /// Whether this lookup is not under way already.
    fn claim(&self, key: &str) -> bool {
        self.0
            .matching
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(key.to_owned())
    }

    fn release(&self, key: &str) {
        self.0
            .matching
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(key);
    }

    /// The job: fetches every list that visitors of these regions need, and
    /// looks up what Deezer calls the rest, slowly. Returns what went wrong.
    pub async fn refresh_discover(
        &self,
        regions: &[String],
        extra: &[(i64, String)],
    ) -> Vec<String> {
        let mut errors = Vec::new();
        let mut note = |what: &str, result: Result<()>| {
            if let Err(error) = result {
                tracing::warn!(%error, what, "refreshing a Discover list failed");
                errors.push(format!("{what}: {error}"));
            }
        };
        for region in regions {
            let playlist = regions::playlist(region);
            note(
                "chart",
                self.chart(Cache::Refresh, playlist).await.map(drop),
            );
            let top = self
                .apple_top(Cache::Refresh, regions::storefront(region))
                .await;
            if let Ok(top) = &top {
                let (_, missing) = self.deezer_versions(recent(top.clone(), now())).await;
                self.find_albums(missing).await;
            }
            note("new releases", top.map(drop));
        }
        note("genres", self.genre_list(Cache::Refresh).await.map(drop));
        if self.lastfm_key().await.is_ok() {
            match self.lastfm_top(Cache::Refresh).await {
                Ok(top) => {
                    let names = top.into_iter().map(|artist| artist.name).collect();
                    self.find_artists(names).await;
                }
                Err(error) => note("Last.fm", Err(error)),
            }
        }
        for (kind, data) in extra {
            let result = match (kind, data.parse::<u64>()) {
                (201, Ok(genre)) => self.genre_albums(Cache::Refresh, genre).await.map(drop),
                (202, Ok(genre)) => self.genre_artists(Cache::Refresh, genre).await.map(drop),
                (203, _) if self.lastfm_key().await.is_ok() => {
                    self.lastfm_tag(Cache::Refresh, data).await.map(drop)
                }
                _ => Ok(()),
            };
            note("custom slider", result);
        }
        errors
    }
}

/// The Deezer album that is this one, by the resolver's strict rule: a request
/// can be made for it.
fn strict(wanted: &AlbumSummary, found: &[AlbumSummary]) -> Option<AlbumSummary> {
    let wanted = Wanted {
        artist: &wanted.artist,
        title: &wanted.title,
        release_date: wanted.release_date.as_deref(),
        album_type: &wanted.album_type,
    };
    same_album(&wanted, found).cloned()
}

fn album_key(album: &AlbumSummary) -> String {
    format!("deezer|match|{}", album.id)
}

/// Names are compared by their letters, so spelling variants share an answer.
fn artist_key(name: &str) -> String {
    format!("deezer|artist-match|{}", plain(name))
}

fn summary(id: String, name: String) -> ArtistSummary {
    ArtistSummary {
        id,
        name,
        image: None,
        disambiguation: String::new(),
    }
}

/// Albums released in the last 60 days and not after today, newest first, each
/// once. `at` is the time now, in Unix seconds.
pub fn recent(albums: Vec<AlbumSummary>, at: i64) -> Vec<AlbumSummary> {
    let today = iso(at)[..10].to_owned();
    let first = iso(at - NEW_DAYS * 24 * 3600)[..10].to_owned();
    let mut seen = std::collections::HashSet::new();
    let mut albums: Vec<_> = albums
        .into_iter()
        .filter(|album| {
            let date = album.release_date.as_deref();
            date.is_some_and(|date| first.as_str() <= date && date <= today.as_str())
        })
        .filter(|album| seen.insert(album.id.clone()))
        .collect();
    // Stable: albums of one day stay in the order of Apple's list.
    albums.sort_by(|a, b| b.release_date.cmp(&a.release_date));
    albums
}
