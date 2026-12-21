//! Apple's iTunes Search API, the last fallback for search. It needs no key.

use cratearr_core::http::Guard;
use reqwest::{Client, Url};
use serde::Deserialize;
use serde_json::Value;

use crate::{
    Album, AlbumSummary, Artist, ArtistRef, ArtistSummary, Error, MusicId, Result, SearchItem,
    SearchPage, Source, Track, api::Api, date, images::proxied, is_various,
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

/// Apple only tells singles and EPs apart by their title.
fn split_title(name: &str) -> (&str, &'static str) {
    if let Some(title) = name.strip_suffix(" - Single") {
        (title, "single")
    } else if let Some(title) = name.strip_suffix(" - EP") {
        (title, "ep")
    } else {
        (name, "album")
    }
}

/// Apple's own page for "Various Artists", in every language.
const VARIOUS_ARTISTS: u64 = 80_204_262;

/// An entry of Apple's top list. `None` if it lacks what a request needs.
fn top_album(entry: &Value) -> Option<AlbumSummary> {
    let label = |value: &Value| value["label"].as_str().map(str::trim).map(String::from);
    let id: u64 = entry["id"]["attributes"]["im:id"].as_str()?.parse().ok()?;
    let name = label(&entry["im:name"])?;
    let (title, album_type) = split_title(&name);
    let artist_name = label(&entry["im:artist"])?;
    // The address of the artist's page ends with the id: `/artist/raye/261686?uo=2`
    let href = entry["im:artist"]["attributes"]["href"].as_str()?;
    let last = href
        .split(['?', '#'])
        .next()?
        .trim_end_matches('/')
        .rsplit('/')
        .next()?;
    let artist_id: u64 = last.parse().ok().filter(|id| *id > 0)?;
    if artist_id == VARIOUS_ARTISTS || is_various(&artist_name) || title.trim().is_empty() {
        return None;
    }
    // The last picture is the biggest.
    let images = entry["im:image"].as_array()?;
    let image = images
        .iter()
        .rev()
        .find_map(|image| image["label"].as_str());
    Some(AlbumSummary {
        id: MusicId::Apple(id).to_string(),
        title: title.to_owned(),
        artist: ArtistRef {
            id: MusicId::Apple(artist_id).to_string(),
            name: artist_name,
        },
        image: image.and_then(|url| proxied(&bigger(url))),
        disambiguation: String::new(),
        release_date: entry["im:releaseDate"]["label"].as_str().and_then(date),
        album_type: album_type.into(),
        secondary_types: vec![],
    })
}

/// `…/170x170bb.png` is the size of a thumbnail; Apple makes any size.
fn bigger(url: &str) -> String {
    let Some((folder, name)) = url.rsplit_once('/') else {
        return url.to_owned();
    };
    match name.split_once("bb.") {
        Some((size, extension)) if size.contains('x') => format!("{folder}/500x500bb.{extension}"),
        _ => url.to_owned(),
    }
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
        let (title, album_type) = split_title(&self.collection_name);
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

    /// Apple's most bought albums of a storefront (`nl`), with release dates.
    /// A feed with one entry has an object instead of a list.
    pub async fn top_albums(&self, storefront: &str) -> Result<Vec<AlbumSummary>> {
        let path = format!("{storefront}/rss/topalbums/limit=100/json");
        let body: Value = self.0.get(&path, &[]).await?;
        let entries = match &body["feed"]["entry"] {
            Value::Array(entries) => entries.iter().collect(),
            entry @ Value::Object(_) => vec![entry],
            _ => vec![],
        };
        Ok(entries.into_iter().filter_map(top_album).collect())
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
