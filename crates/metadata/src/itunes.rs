//! Apple's iTunes Search API, the last fallback for search. It needs no key.

use cratearr_core::http::Guard;
use reqwest::{Client, Url};
use serde::Deserialize;
use serde_json::Value;

use crate::{
    Album, AlbumSummary, Artist, ArtistRef, ArtistSummary, Error, MusicId, Result, SearchItem,
    SearchPage, Source, Track, api::Api, date, images::proxied,
};

pub const URL: &str = "https://itunes.apple.com/";

pub struct Itunes(Api);

#[derive(Deserialize)]
struct Results {
    results: Vec<Item>,
}

/// An artist, album or track, told apart by `wrapper_type`.
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Item {
    wrapper_type: String,
    artist_id: u64,
    artist_name: String,
    collection_id: u64,
    collection_name: String,
    collection_type: String,
    artwork_url100: Option<String>,
    track_count: u32,
    track_name: String,
    track_number: u32,
    disc_number: u32,
    track_time_millis: u32,
    release_date: String,
    primary_genre_name: String,
}

impl Item {
    fn artist(&self) -> ArtistSummary {
        ArtistSummary {
            id: MusicId::Apple(self.artist_id).to_string(),
            name: self.artist_name.clone(),
            image: None,
            disambiguation: self.primary_genre_name.clone(),
        }
    }

    fn album(&self) -> AlbumSummary {
        // Apple only tells singles and EPs apart by their title.
        let name = self.collection_name.as_str();
        let (title, album_type) = if let Some(title) = name.strip_suffix(" - Single") {
            (title, "single")
        } else if let Some(title) = name.strip_suffix(" - EP") {
            (title, "ep")
        } else {
            (name, "album")
        };
        let compilation = self.collection_type == "Compilation";
        let artwork = self.artwork_url100.as_ref();
        AlbumSummary {
            id: MusicId::Apple(self.collection_id).to_string(),
            title: title.to_owned(),
            artist: ArtistRef {
                id: MusicId::Apple(self.artist_id).to_string(),
                name: self.artist_name.clone(),
            },
            image: artwork.and_then(|url| proxied(&url.replace("100x100bb", "500x500bb"))),
            disambiguation: String::new(),
            release_date: date(&self.release_date),
            album_type: album_type.into(),
            secondary_types: compilation
                .then(|| "compilation".to_owned())
                .into_iter()
                .collect(),
        }
    }
}

impl Itunes {
    pub fn new(http: Client, base: Url) -> Self {
        // The limit is about 20 requests a minute.
        let guard = Guard::new(10, 0.3);
        let check = |_: &Value| Ok(());
        Self(Api::new("iTunes", http, base, guard, check))
    }

    async fn items(&self, path: &str, query: &[(&str, &str)], kind: &str) -> Result<Vec<Item>> {
        let results: Results = self.0.get(path, query).await?;
        let mut items = results.results;
        items.retain(|item| item.wrapper_type == kind);
        Ok(items)
    }

    /// One page with everything Apple returns at once.
    pub async fn search(&self, query: &str) -> Result<SearchPage> {
        let artist_query = [("term", query), ("entity", "musicArtist"), ("limit", "10")];
        let album_query = [("term", query), ("entity", "album"), ("limit", "50")];
        let (artists, albums) = tokio::try_join!(
            self.items("search", &artist_query, "artist"),
            self.items("search", &album_query, "collection"),
        )?;
        let results: Vec<_> = artists
            .iter()
            .map(|item| SearchItem::Artist(item.artist()))
            .chain(albums.iter().map(|item| SearchItem::Album(item.album())))
            .collect();
        Ok(SearchPage {
            source: Source::Apple,
            page: 1,
            total_pages: 1,
            total_results: results.len() as u32,
            results,
        })
    }

    pub async fn artist(&self, id: u64) -> Result<Artist> {
        let id = id.to_string();
        let items = self.items("lookup", &[("id", &id)], "artist").await?;
        let item = items.first().ok_or(Error::NotFound)?;
        Ok(Artist {
            summary: ArtistSummary {
                disambiguation: String::new(),
                ..item.artist()
            },
            source: Source::Apple,
            backdrop: None,
            overview: String::new(),
            overview_source: None,
            genres: genres(item),
            deezer_id: None,
        })
    }

    pub async fn artist_albums(&self, id: u64) -> Result<Vec<AlbumSummary>> {
        let id = id.to_string();
        let query = [("id", id.as_str()), ("entity", "album"), ("limit", "200")];
        let items = self.items("lookup", &query, "collection").await?;
        let mut albums: Vec<_> = items.iter().map(Item::album).collect();
        albums.sort_by(|a, b| b.release_date.cmp(&a.release_date));
        Ok(albums)
    }

    pub async fn album(&self, id: u64) -> Result<Album> {
        let id = id.to_string();
        let query = [("id", id.as_str()), ("entity", "song"), ("limit", "200")];
        let results: Results = self.0.get("lookup", &query).await?;
        let find = |kind| {
            results
                .results
                .iter()
                .filter(move |i| i.wrapper_type == kind)
        };
        let album = find("collection").next().ok_or(Error::NotFound)?;
        let tracks: Vec<_> = find("track")
            .map(|item| Track {
                title: item.track_name.clone(),
                artist: item.artist_name.clone(),
                disc: item.disc_number.max(1),
                position: item.track_number,
                duration: item.track_time_millis / 1000,
            })
            .collect();
        Ok(Album {
            summary: album.album(),
            source: Source::Apple,
            overview: String::new(),
            genres: genres(album),
            label: String::new(),
            track_count: album.track_count,
            duration: tracks.iter().map(|track| track.duration).sum(),
            tracks,
            tracks_source: None,
        })
    }
}

fn genres(item: &Item) -> Vec<String> {
    let name = &item.primary_genre_name;
    (!name.is_empty())
        .then(|| name.clone())
        .into_iter()
        .collect()
}
