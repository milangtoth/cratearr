//! Finds the MusicBrainz id of an artist or album that a visitor picked from
//! Deezer or Apple Music (docs/03-architecture.md §5). Runs only for requests.
//!
//! A wrong match would download the wrong music, so anything short of an
//! explicit link or an unambiguous title goes to an admin.

use cratearr_metadata::{AlbumSummary, ArtistRef, ArtistSummary, MusicId, Result, lidarr};
use serde::Serialize;

use crate::catalog::Catalog;

#[derive(Debug, PartialEq, Eq)]
pub enum Match {
    One(String),
    Unsure,
}

impl Match {
    fn only(mut mbids: Vec<String>) -> Self {
        mbids.sort_unstable();
        mbids.dedup();
        match <[String; 1]>::try_from(mbids) {
            Ok([mbid]) => Self::One(mbid),
            Err(_) => Self::Unsure,
        }
    }
}

/// Something an admin can pick.
#[derive(Debug, Serialize)]
#[serde(untagged)]
pub enum Candidate {
    Artist {
        #[serde(flatten)]
        artist: ArtistSummary,
        /// MusicBrainz links it to the page the visitor picked it from.
        linked: bool,
    },
    Album(AlbumSummary),
}

fn mbid(id: &str) -> Option<String> {
    match id.parse() {
        Ok(MusicId::Mbid(mbid)) => Some(mbid),
        _ => None,
    }
}

impl Catalog {
    /// By a link from MusicBrainz, which Lidarr passes on, or else by Wikidata.
    /// Two artists can link to the same page; then neither is trusted.
    pub async fn match_artist(&self, id: &MusicId, name: &str) -> Result<Match> {
        let found = self
            .ask_lidarr(async |client| lidarr::artists_like(client, name, id).await)
            .await?;
        let linked = found.iter().filter(|(_, linked)| *linked);
        let linked: Vec<_> = linked.filter_map(|(artist, _)| mbid(&artist.id)).collect();
        if !linked.is_empty() {
            return Ok(Match::only(linked));
        }
        Ok(from_wikidata(self.wikidata().artist(id).await))
    }

    /// By title among the albums of an artist who is already known, or else by
    /// Wikidata.
    pub async fn match_album(&self, id: &MusicId, album: &Wanted<'_>) -> Result<Match> {
        let found = self
            .ask_lidarr(async |client| {
                lidarr::albums_like(client, album.artist, base_title(album.title)).await
            })
            .await?;
        if let Some(mbid) = same_album(album, &found).and_then(|same| mbid(&same.id)) {
            return Ok(Match::One(mbid));
        }
        Ok(from_wikidata(self.wikidata().album(id).await))
    }

    pub async fn artist_candidates(&self, id: &MusicId, name: &str) -> Result<Vec<Candidate>> {
        let mut found = self
            .ask_lidarr(async |client| lidarr::artists_like(client, name, id).await)
            .await?;
        found.sort_by_key(|(_, linked)| !linked);
        let candidate = |(artist, linked)| Candidate::Artist { artist, linked };
        Ok(found.into_iter().map(candidate).collect())
    }

    pub async fn album_candidates(
        &self,
        artist: &ArtistRef,
        title: &str,
    ) -> Result<Vec<Candidate>> {
        let found = self
            .ask_lidarr(async |client| lidarr::albums_like(client, artist, base_title(title)).await)
            .await?;
        Ok(found.into_iter().map(Candidate::Album).collect())
    }
}

/// Wikidata only adds to what Lidarr knows, so an admin decides when it is down.
fn from_wikidata(answer: Result<Vec<String>>) -> Match {
    match answer {
        Ok(mbids) => Match::only(mbids),
        Err(error) => {
            tracing::warn!(%error, "no answer from Wikidata");
            Match::Unsure
        }
    }
}

/// The album to find.
pub struct Wanted<'a> {
    pub artist: &'a ArtistRef,
    pub title: &'a str,
    pub release_date: Option<&'a str>,
    pub album_type: &'a str,
}

const EDITION_WORDS: [&str; 7] = [
    "remaster",
    "deluxe",
    "edition",
    "expanded",
    "anniversary",
    "bonus track",
    "reissue",
];

/// The title without endings such as "(Remastered 2009)" or "- EP". MusicBrainz
/// keeps editions together in one release group.
fn base_title(title: &str) -> &str {
    let mut title = title.trim();
    loop {
        let shorter = match title.chars().next_back() {
            Some(')') => title.rfind('('),
            Some(']') => title.rfind('['),
            _ => None,
        }
        .filter(|start| {
            let ending = title[*start..].to_lowercase();
            ending == "(ep)" || EDITION_WORDS.iter().any(|word| ending.contains(word))
        })
        .map(|start| title[..start].trim_end())
        .or_else(|| {
            let suffixes = [" - EP", " - Single", " EP"];
            suffixes.iter().find_map(|end| title.strip_suffix(end))
        });
        match shorter {
            Some(shorter) if !shorter.is_empty() => title = shorter,
            _ => return title,
        }
    }
}

fn plain(title: &str) -> String {
    let letters = title.chars().filter(|char| char.is_alphanumeric());
    letters.flat_map(char::to_lowercase).collect()
}

fn year(date: Option<&str>) -> Option<i32> {
    date?.get(..4)?.parse().ok()
}

/// The one album with the same title. The type or the year must agree as well.
pub fn same_album<'a>(wanted: &Wanted, albums: &'a [AlbumSummary]) -> Option<&'a AlbumSummary> {
    let same_type = |album: &AlbumSummary| album.album_type == wanted.album_type;
    let same_year = |album: &AlbumSummary| {
        let years = year(wanted.release_date).zip(year(album.release_date.as_deref()));
        years.is_some_and(|(a, b)| a.abs_diff(b) <= 1)
    };
    // The full title first: "(Deluxe)" can be part of a title of its own.
    let titles = [plain(wanted.title), plain(base_title(wanted.title))];
    let mut same: Vec<&AlbumSummary> = titles
        .iter()
        .filter(|title| !title.is_empty())
        .map(|title| albums.iter().filter(|album| plain(&album.title) == *title))
        .map(Iterator::collect::<Vec<_>>)
        .find(|same| !same.is_empty())?;
    for agrees in [&same_type as &dyn Fn(&AlbumSummary) -> bool, &same_year] {
        if same.len() > 1 && same.iter().any(|album| agrees(album)) {
            same.retain(|album| agrees(album));
        }
    }
    match same[..] {
        [album] if same_type(album) || same_year(album) => Some(album),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn album(id: &str, title: &str, year: u32, kind: &str) -> AlbumSummary {
        AlbumSummary {
            id: id.into(),
            title: title.into(),
            artist: artist(),
            image: None,
            disambiguation: String::new(),
            release_date: Some(format!("{year}-05-01")),
            album_type: kind.into(),
            secondary_types: vec![],
        }
    }

    fn artist() -> ArtistRef {
        ArtistRef {
            id: "mbid:x".into(),
            name: "X".into(),
        }
    }

    fn find(title: &str, year: u32, kind: &str, albums: &[AlbumSummary]) -> Option<String> {
        let wanted = Wanted {
            artist: &artist(),
            title,
            release_date: Some(&format!("{year}-01-01")),
            album_type: kind,
        };
        same_album(&wanted, albums).map(|album| album.id.clone())
    }

    #[test]
    fn leaves_editions_out_of_titles() {
        for (title, expected) in [
            ("The Beatles (Remastered 2009)", "The Beatles"),
            ("Let It Be... Naked (Remastered)", "Let It Be... Naked"),
            ("X (Live) [Deluxe Edition]", "X (Live)"),
            ("Drill EP", "Drill"),
            ("Ritual Spirit (EP)", "Ritual Spirit"),
            ("Red (Taylor's Version)", "Red (Taylor's Version)"),
            ("(Deluxe)", "(Deluxe)"),
        ] {
            assert_eq!(base_title(title), expected);
        }
    }

    // Titles and years are from real Deezer and MusicBrainz discographies.
    #[test]
    fn matches_only_what_is_clear() {
        let albums = [
            album("takk", "Takk…", 2005, "album"),
            album("takk-ep", "Takk…", 2025, "ep"),
            album("misnomer", "Misnomer", 1998, "single"),
            album("white", "The Beatles", 1968, "album"),
            album("remixes", "Pink Remixes", 2014, "ep"),
            album("one", "Same", 2001, "album"),
            album("two", "Same", 2001, "album"),
        ];
        let find = |title, year, kind| find(title, year, kind, &albums);
        assert_eq!(find("Takk...", 2005, "album").unwrap(), "takk");
        assert_eq!(find("Misnomer", 1999, "ep").unwrap(), "misnomer");
        assert_eq!(
            find("The Beatles (Remastered 2009)", 2015, "album").unwrap(),
            "white"
        );
        assert_eq!(find("Pink Remixes", 2016, "ep").unwrap(), "remixes");
        assert_eq!(find("Misnomer", 2020, "album"), None, "nothing agrees");
        assert_eq!(find("Same", 2001, "album"), None, "ambiguous");
        assert_eq!(find("Tak", 2005, "album"), None);
    }

    #[test]
    fn a_shared_link_is_not_a_match() {
        let ids = |ids: &[&str]| ids.iter().map(|&id| id.to_owned()).collect();
        assert_eq!(Match::only(ids(&["a", "a"])), Match::One("a".into()));
        assert_eq!(Match::only(ids(&["a", "b"])), Match::Unsure);
        assert_eq!(Match::only(ids(&[])), Match::Unsure);
    }
}
