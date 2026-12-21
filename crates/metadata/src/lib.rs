//! Artists and albums from Lidarr, Deezer, iTunes and Last.fm in one shape.
//!
//! Design: docs/03-architecture.md §4. The server decides whom to ask and caches
//! the answers. Nothing here talks to MusicBrainz.

mod api;
pub mod deezer;
pub mod images;
pub mod itunes;
pub mod lastfm;
pub mod lidarr;
pub mod regions;
pub mod wikidata;

use std::{fmt, str::FromStr};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("not found")]
    NotFound,
    /// Worth trying again later, or asking someone else.
    #[error("{0}")]
    Unavailable(String),
}

pub type Result<T> = std::result::Result<T, Error>;

/// Identity of an artist or album: who described it, and their id for it.
/// Written as `mbid:<uuid>`, `deezer:<id>` or `apple:<id>`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum MusicId {
    /// From Lidarr. MusicBrainz artist or release group.
    Mbid(String),
    Deezer(u64),
    Apple(u64),
}

impl fmt::Display for MusicId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Mbid(id) => write!(f, "mbid:{id}"),
            Self::Deezer(id) => write!(f, "deezer:{id}"),
            Self::Apple(id) => write!(f, "apple:{id}"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("not a valid id")]
pub struct InvalidId;

impl FromStr for MusicId {
    type Err = InvalidId;

    fn from_str(text: &str) -> std::result::Result<Self, InvalidId> {
        let (source, id) = text.split_once(':').ok_or(InvalidId)?;
        let number = || id.parse().map_err(|_| InvalidId);
        match source {
            "mbid" if is_uuid(id) => Ok(Self::Mbid(id.to_ascii_lowercase())),
            "deezer" => Ok(Self::Deezer(number()?)),
            "apple" => Ok(Self::Apple(number()?)),
            _ => Err(InvalidId),
        }
    }
}

fn is_uuid(text: &str) -> bool {
    text.len() == 36
        && text.bytes().enumerate().all(|(index, byte)| match index {
            8 | 13 | 18 | 23 => byte == b'-',
            _ => byte.is_ascii_hexdigit(),
        })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Lidarr,
    Deezer,
    Apple,
    LastFm,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtistSummary {
    pub id: String,
    pub name: String,
    pub image: Option<String>,
    /// Tells artists with the same name apart.
    pub disambiguation: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtistRef {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AlbumSummary {
    pub id: String,
    pub title: String,
    pub artist: ArtistRef,
    pub image: Option<String>,
    pub disambiguation: String,
    /// `YYYY-MM-DD`
    pub release_date: Option<String>,
    /// `album`, `ep`, `single` or `other`
    pub album_type: String,
    /// Such as `live` or `compilation`
    pub secondary_types: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Artist {
    #[serde(flatten)]
    pub summary: ArtistSummary,
    pub source: Source,
    pub backdrop: Option<String>,
    pub overview: String,
    pub overview_source: Option<Source>,
    pub genres: Vec<String>,
    /// The same artist on Deezer, by an explicit link and never by name.
    pub deezer_id: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Album {
    #[serde(flatten)]
    pub summary: AlbumSummary,
    pub source: Source,
    pub overview: String,
    pub genres: Vec<String>,
    pub label: String,
    pub track_count: u32,
    /// Seconds
    pub duration: u32,
    pub tracks: Vec<Track>,
    /// Set when the tracks come from someone other than `source`.
    pub tracks_source: Option<Source>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Track {
    pub title: String,
    pub artist: String,
    pub disc: u32,
    pub position: u32,
    /// Seconds
    pub duration: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mediaType", rename_all = "lowercase")]
pub enum SearchItem {
    Artist(ArtistSummary),
    Album(AlbumSummary),
}

/// All results of a page come from one source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchPage {
    pub source: Source,
    pub page: u32,
    pub total_pages: u32,
    pub total_results: u32,
    pub results: Vec<SearchItem>,
}

/// The release on Deezer that has the same title as `album`. Only for the
/// discography of one known artist: across artists, equal titles mean nothing.
pub fn same_title<'a>(
    album: &AlbumSummary,
    discography: &'a [AlbumSummary],
) -> Option<&'a AlbumSummary> {
    let year = |album: &AlbumSummary| album.release_date.as_ref().map(|date| date[..4].to_owned());
    let title = plain(&album.title);
    if title.is_empty() {
        return None;
    }
    discography
        .iter()
        .filter(|other| plain(&other.title) == title)
        .min_by_key(|other| {
            (
                other.album_type != album.album_type,
                year(other) != year(album),
            )
        })
}

/// Only the letters and digits, in lower case: how strictly two titles or names
/// are compared.
pub fn plain(text: &str) -> String {
    let letters = text.chars().filter(|char| char.is_alphanumeric());
    letters.flat_map(char::to_lowercase).collect()
}

/// Deezer and Apple credit compilations to this artist, in the language of the caller.
pub fn is_various(name: &str) -> bool {
    plain(name) == "variousartists"
}

/// Dates that providers use for "unknown", or that are too short, become `None`.
fn date(text: &str) -> Option<String> {
    let date = text.get(..10)?;
    let year: u32 = date.get(..4)?.parse().ok()?;
    (year > 1).then(|| date.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_round_trip_and_reject_everything_else() {
        for id in [
            "mbid:a74b1b7f-71a5-4011-9441-d0b5e4122711",
            "deezer:399",
            "apple:657515",
        ] {
            assert_eq!(id.parse::<MusicId>().unwrap().to_string(), id);
        }
        for id in [
            "",
            "399",
            "deezer:",
            "deezer:../user/me",
            "mbid:a74b1b7f",
            "mbid:a74b1b7f-71a5-4011-9441-d0b5e412271/",
            "spotify:1",
        ] {
            assert!(id.parse::<MusicId>().is_err(), "{id}");
        }
    }

    fn album(id: &str, title: &str, date: &str, album_type: &str) -> AlbumSummary {
        AlbumSummary {
            id: id.into(),
            title: title.into(),
            artist: ArtistRef {
                id: "deezer:399".into(),
                name: "Radiohead".into(),
            },
            image: None,
            disambiguation: String::new(),
            release_date: super::date(date),
            album_type: album_type.into(),
            secondary_types: vec![],
        }
    }

    #[test]
    fn matches_whole_titles_and_prefers_the_same_release() {
        let wanted = album("mbid:x", "OK Computer", "1997-05-21", "album");
        let others = [
            album("1", "OK Computer OKNOTOK 1997 2017", "2017-06-23", "album"),
            album("2", "Ok Computer", "1997-05-21", "single"),
            album("3", "O.K. Computer", "2009-01-01", "album"),
            album("4", "OK Computer", "1997-06-16", "album"),
        ];
        assert_eq!(same_title(&wanted, &others).unwrap().id, "4");
        assert!(same_title(&wanted, &others[..1]).is_none());
        let unnamed = album("5", "( )", "2002-10-28", "album");
        assert!(same_title(&unnamed, &[album("6", "...", "2002-10-28", "album")]).is_none());
    }

    #[test]
    fn unknown_dates_are_none() {
        assert_eq!(date("1997-05-21T07:00:00Z").as_deref(), Some("1997-05-21"));
        for unknown in ["0001-01-01T00:00:00Z", "0000-00-00", "", "1997"] {
            assert_eq!(date(unknown), None);
        }
    }
}
