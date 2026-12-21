//! Maps Lidarr's search and lookup results. Their ids are MusicBrainz ids, so a
//! request for one needs no resolving.

use cratearr_lidarr::{
    Album as LidarrAlbum, Artist as LidarrArtist, Image, Lidarr, Release, SearchResult,
};

use crate::{
    Album, AlbumSummary, Artist, ArtistRef, ArtistSummary, Error, MusicId, Result, SearchItem,
    SearchPage, Source, date, images::proxied,
};

fn failed(error: cratearr_lidarr::Error) -> Error {
    Error::Unavailable(format!("Lidarr: {error}"))
}

/// The picture of this kind (`cover` for an album), as the browser loads it.
pub fn cover(images: Option<&Vec<Image>>, kind: &str) -> Option<String> {
    let image = images?.iter().find(|image| image.cover_type == kind)?;
    let url = image.remote_url.as_ref()?;
    // The Cover Art Archive also has a small version, a quarter of the size.
    proxied(&match url.strip_suffix("-1200.jpg") {
        Some(name) if url.contains("coverartarchive.org") => format!("{name}-500.jpg"),
        _ => url.clone(),
    })
}

/// Lidarr knows other sites' pages for an artist. An artist with several Deezer
/// pages has the main one first in time, so with the lowest id.
fn deezer_id(artist: &LidarrArtist) -> Option<u64> {
    let links = artist.links.iter().flatten();
    links
        .filter_map(|link| {
            let (_, id) = link.url.split_once("deezer.com/artist/")?;
            id.trim_end_matches('/').parse().ok()
        })
        .min()
}

/// Whether one of the links is the page of `id` on Deezer or Apple Music.
fn links_to(artist: &LidarrArtist, id: &MusicId) -> bool {
    let (site, id) = match id {
        MusicId::Deezer(id) => ("deezer.com/", id.to_string()),
        MusicId::Apple(id) => ("music.apple.com/", id.to_string()),
        MusicId::Mbid(_) => return false,
    };
    artist.links.iter().flatten().any(|link| {
        let page = link.url.split(['?', '#']).next().unwrap_or_default();
        let mut parts = page.trim_end_matches('/').rsplit('/');
        page.contains(site)
            && page.contains("/artist/")
            && parts
                .next()
                .is_some_and(|last| last.trim_start_matches("id") == id)
    })
}

/// Artists a search for `name` finds, and whether each links to `id`.
pub async fn artists_like(
    lidarr: &Lidarr,
    name: &str,
    id: &MusicId,
) -> Result<Vec<(ArtistSummary, bool)>> {
    let found = lidarr.artist_lookup(name).await.map_err(failed)?;
    let with_link = |artist| (artist_summary(artist), links_to(artist, id));
    Ok(found.iter().map(with_link).collect())
}

/// Albums of this artist that a search for `title` finds.
pub async fn albums_like(
    lidarr: &Lidarr,
    artist: &ArtistRef,
    title: &str,
) -> Result<Vec<AlbumSummary>> {
    let term = format!("{} {title}", artist.name);
    let found = lidarr.album_lookup(&term).await.map_err(failed)?;
    let albums = found.iter().map(album_summary);
    Ok(albums
        .filter(|album| album.artist.id == artist.id)
        .collect())
}

fn artist_summary(artist: &LidarrArtist) -> ArtistSummary {
    ArtistSummary {
        id: MusicId::Mbid(artist.foreign_artist_id.clone()).to_string(),
        name: artist.artist_name.clone(),
        image: cover(artist.images.as_ref(), "poster"),
        disambiguation: artist.disambiguation.clone().unwrap_or_default(),
    }
}

fn album_summary(album: &LidarrAlbum) -> AlbumSummary {
    let kind = album.album_type.as_deref().unwrap_or_default();
    let kind = kind.to_lowercase();
    let artist = album.artist.clone().unwrap_or_default();
    let secondary = album.secondary_types.iter().flatten();
    AlbumSummary {
        id: MusicId::Mbid(album.foreign_album_id.clone()).to_string(),
        title: album.title.clone(),
        artist: ArtistRef {
            id: MusicId::Mbid(artist.foreign_artist_id).to_string(),
            name: artist.artist_name,
        },
        image: cover(album.images.as_ref(), "cover"),
        disambiguation: album.disambiguation.clone().unwrap_or_default(),
        release_date: album.release_date.as_deref().and_then(date),
        album_type: match kind.as_str() {
            "album" | "ep" | "single" => kind,
            _ => "other".into(),
        },
        secondary_types: secondary.map(|kind| kind.to_lowercase()).collect(),
    }
}

/// One page with everything Lidarr returns at once.
pub async fn search(lidarr: &Lidarr, query: &str) -> Result<SearchPage> {
    let found = lidarr.search(query).await.map_err(failed)?;
    let item = |result: &SearchResult| match (&result.artist, &result.album) {
        (Some(artist), _) => Some(SearchItem::Artist(artist_summary(artist))),
        (_, Some(album)) => Some(SearchItem::Album(album_summary(album))),
        _ => None,
    };
    let results: Vec<_> = found.iter().filter_map(item).collect();
    Ok(SearchPage {
        source: Source::Lidarr,
        page: 1,
        total_pages: 1,
        total_results: results.len() as u32,
        results,
    })
}

pub async fn artist(lidarr: &Lidarr, mbid: &str) -> Result<Artist> {
    let term = format!("lidarr:{mbid}");
    let found = lidarr.artist_lookup(&term).await.map_err(failed)?;
    let artist = found.first().ok_or(Error::NotFound)?;
    let overview = artist.overview.clone().unwrap_or_default();
    Ok(Artist {
        summary: artist_summary(artist),
        source: Source::Lidarr,
        backdrop: cover(artist.images.as_ref(), "fanart"),
        overview_source: (!overview.is_empty()).then_some(Source::Lidarr),
        overview,
        genres: artist.genres.clone().unwrap_or_default(),
        deezer_id: deezer_id(artist),
    })
}

/// Lidarr has no list of an artist's albums before the artist is added. This is
/// what a search for the name finds, so it can be incomplete.
pub async fn some_albums(lidarr: &Lidarr, artist: &ArtistSummary) -> Result<Vec<AlbumSummary>> {
    let found = lidarr.album_lookup(&artist.name).await.map_err(failed)?;
    let mut albums: Vec<_> = found
        .iter()
        .map(album_summary)
        .filter(|album| album.artist.id == artist.id)
        .collect();
    albums.sort_by(|a, b| b.release_date.cmp(&a.release_date));
    Ok(albums)
}

/// The first release with the most common number of tracks. Lidarr itself
/// preselects the one with the most tracks, which can be a box set.
fn usual_release(releases: &[Release]) -> Release {
    let same = |release: &Release| {
        let tracks = release.track_count;
        releases.iter().filter(|r| r.track_count == tracks).count()
    };
    let usual = releases.iter().rev().max_by_key(|release| same(release));
    usual.cloned().unwrap_or_default()
}

/// Without tracks: Lidarr does not send them.
pub async fn album(lidarr: &Lidarr, mbid: &str) -> Result<Album> {
    let term = format!("lidarr:{mbid}");
    let found = lidarr.album_lookup(&term).await.map_err(failed)?;
    let album = found.first().ok_or(Error::NotFound)?;
    let release = usual_release(album.releases.as_deref().unwrap_or_default());
    Ok(Album {
        summary: album_summary(album),
        source: Source::Lidarr,
        overview: album.overview.clone().unwrap_or_default(),
        genres: album.genres.clone().unwrap_or_default(),
        label: release.label.unwrap_or_default().join(", "),
        track_count: release.track_count,
        duration: u32::try_from(release.duration / 1000).unwrap_or_default(),
        tracks: vec![],
        tracks_source: None,
    })
}
