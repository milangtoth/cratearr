//! Deezer's public API. It needs no key.

use cratearr_core::http::Guard;
use reqwest::{Client, Url};
use serde::Deserialize;
use serde_json::Value;

use crate::{
    Album, AlbumSummary, Artist, ArtistRef, ArtistSummary, Error, MusicId, Result, SearchItem,
    SearchPage, Source, Track, api::Api, date, images::proxied,
};

pub const URL: &str = "https://api.deezer.com/";
const ALBUMS_PER_PAGE: u32 = 20;
const ARTISTS_PER_PAGE: u32 = 10;
/// Deezer's largest page
const LIST_LIMIT: &str = "100";
const MAX_LIST_PAGES: u32 = 5;

pub struct Deezer(Api);

#[derive(Deserialize)]
struct List<T> {
    data: Vec<T>,
    #[serde(default)]
    total: u32,
    next: Option<String>,
}

#[derive(Deserialize)]
struct DeezerArtist {
    id: u64,
    name: String,
    picture_big: Option<String>,
    picture_xl: Option<String>,
}

#[derive(Deserialize)]
struct DeezerAlbum {
    id: u64,
    title: String,
    cover_big: Option<String>,
    record_type: Option<String>,
    release_date: Option<String>,
    /// Missing in an artist's album list
    artist: Option<DeezerArtist>,
    label: Option<String>,
    #[serde(default)]
    nb_tracks: u32,
    #[serde(default)]
    duration: u32,
    genres: Option<List<Genre>>,
}

#[derive(Deserialize)]
struct Genre {
    name: String,
}

#[derive(Deserialize)]
struct DeezerTrack {
    title: String,
    duration: u32,
    track_position: Option<u32>,
    disk_number: Option<u32>,
    artist: Option<DeezerArtistName>,
}

#[derive(Deserialize)]
struct DeezerArtistName {
    name: String,
}

/// Deezer reports errors with status 200.
fn check(body: &Value) -> Result<()> {
    let Some(error) = body.get("error") else {
        return Ok(());
    };
    if error["code"] == 800 {
        return Err(Error::NotFound);
    }
    let message = error["message"].as_str().unwrap_or("unknown error");
    Err(Error::Unavailable(format!("Deezer: {message}")))
}

/// Deezer sends an address without a picture id when it has no picture.
fn picture(url: Option<&String>) -> Option<String> {
    let url = url?;
    let path = url.split_once("://")?.1;
    (!path.contains("//")).then(|| proxied(url))?
}

impl DeezerArtist {
    fn summary(&self) -> ArtistSummary {
        ArtistSummary {
            id: MusicId::Deezer(self.id).to_string(),
            name: self.name.clone(),
            image: picture(self.picture_big.as_ref()),
            disambiguation: String::new(),
        }
    }
}

impl DeezerAlbum {
    fn summary(&self, artist: Option<&ArtistRef>) -> AlbumSummary {
        let own = self.artist.as_ref().map(|artist| ArtistRef {
            id: MusicId::Deezer(artist.id).to_string(),
            name: artist.name.clone(),
        });
        let (album_type, secondary) = match self.record_type.as_deref() {
            Some("compile" | "compilation") => ("album", Some("compilation")),
            Some("ep") => ("ep", None),
            Some("single") => ("single", None),
            _ => ("album", None),
        };
        AlbumSummary {
            id: MusicId::Deezer(self.id).to_string(),
            title: self.title.clone(),
            artist: own
                .or_else(|| artist.cloned())
                .unwrap_or_else(|| ArtistRef {
                    id: String::new(),
                    name: String::new(),
                }),
            image: picture(self.cover_big.as_ref()),
            disambiguation: String::new(),
            release_date: self.release_date.as_deref().and_then(date),
            album_type: album_type.into(),
            secondary_types: secondary.into_iter().map(Into::into).collect(),
        }
    }
}

impl Deezer {
    pub fn new(http: Client, base: Url) -> Self {
        // The limit is 50 requests in 5 seconds.
        let guard = Guard::new(40, 8.0);
        Self(Api::new("Deezer", http, base, guard, check))
    }

    pub async fn search(&self, query: &str, page: u32) -> Result<SearchPage> {
        let before = page.saturating_sub(1);
        let list = |limit: u32| (limit.to_string(), before.saturating_mul(limit).to_string());
        let (artist_limit, artist_index) = list(ARTISTS_PER_PAGE);
        let (album_limit, album_index) = list(ALBUMS_PER_PAGE);
        let artist_query = [
            ("q", query),
            ("limit", &artist_limit),
            ("index", &artist_index),
        ];
        let album_query = [
            ("q", query),
            ("limit", &album_limit),
            ("index", &album_index),
        ];
        let (artists, albums): (List<DeezerArtist>, List<DeezerAlbum>) = tokio::try_join!(
            self.0.get("search/artist", &artist_query),
            self.0.get("search/album", &album_query),
        )?;
        let pages = artists
            .total
            .div_ceil(ARTISTS_PER_PAGE)
            .max(albums.total.div_ceil(ALBUMS_PER_PAGE));
        let artist_items = artists.data.iter().map(DeezerArtist::summary);
        let album_items = albums.data.iter().map(|album| album.summary(None));
        Ok(SearchPage {
            source: Source::Deezer,
            page,
            total_pages: pages,
            total_results: artists.total + albums.total,
            results: artist_items
                .map(SearchItem::Artist)
                .chain(album_items.map(SearchItem::Album))
                .collect(),
        })
    }

    pub async fn artist(&self, id: u64) -> Result<Artist> {
        let artist: DeezerArtist = self.0.get(&format!("artist/{id}"), &[]).await?;
        Ok(Artist {
            summary: artist.summary(),
            source: Source::Deezer,
            backdrop: picture(artist.picture_xl.as_ref()),
            overview: String::new(),
            overview_source: None,
            genres: vec![],
            deezer_id: Some(id),
        })
    }

    /// Everything the artist released, newest first.
    pub async fn artist_albums(&self, id: u64, name: &str) -> Result<Vec<AlbumSummary>> {
        let artist = ArtistRef {
            id: MusicId::Deezer(id).to_string(),
            name: name.to_owned(),
        };
        let mut albums = Vec::new();
        for _ in 0..MAX_LIST_PAGES {
            let index = albums.len().to_string();
            let query = [("limit", LIST_LIMIT), ("index", index.as_str())];
            let list: List<DeezerAlbum> =
                self.0.get(&format!("artist/{id}/albums"), &query).await?;
            let more = list.next.is_some() && !list.data.is_empty();
            albums.extend(list.data.iter().map(|album| album.summary(Some(&artist))));
            if !more {
                break;
            }
        }
        albums.sort_by(|a, b| b.release_date.cmp(&a.release_date));
        Ok(albums)
    }

    pub async fn related(&self, id: u64) -> Result<Vec<ArtistSummary>> {
        let list: List<DeezerArtist> = self
            .0
            .get(&format!("artist/{id}/related"), &[("limit", "20")])
            .await?;
        Ok(list.data.iter().map(DeezerArtist::summary).collect())
    }

    pub async fn album(&self, id: u64) -> Result<Album> {
        let path = format!("album/{id}");
        let (album, tracks): (DeezerAlbum, _) =
            tokio::try_join!(self.0.get(&path, &[]), self.tracks(id))?;
        let genres = album.genres.iter().flat_map(|genres| &genres.data);
        Ok(Album {
            summary: album.summary(None),
            source: Source::Deezer,
            overview: String::new(),
            genres: genres.map(|genre| genre.name.clone()).collect(),
            label: album.label.clone().unwrap_or_default(),
            track_count: album.nb_tracks,
            duration: album.duration,
            tracks,
            tracks_source: None,
        })
    }

    pub async fn tracks(&self, album: u64) -> Result<Vec<Track>> {
        let mut tracks = Vec::new();
        for _ in 0..MAX_LIST_PAGES {
            let index = tracks.len().to_string();
            let query = [("limit", LIST_LIMIT), ("index", index.as_str())];
            let list: List<DeezerTrack> =
                self.0.get(&format!("album/{album}/tracks"), &query).await?;
            let more = list.next.is_some() && !list.data.is_empty();
            for track in list.data {
                tracks.push(Track {
                    title: track.title,
                    artist: track.artist.map(|artist| artist.name).unwrap_or_default(),
                    disc: track.disk_number.unwrap_or(1),
                    position: track.track_position.unwrap_or(tracks.len() as u32 + 1),
                    duration: track.duration,
                });
            }
            if !more {
                break;
            }
        }
        Ok(tracks)
    }
}
