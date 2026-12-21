//! Only YouTube Music and YouTube links with a well-formed id reach yt-dlp.
//! We rebuild the URL from the id, so nothing else from the input is passed on.

use url::Url;

const HOSTS: &[&str] = &[
    "music.youtube.com",
    "www.youtube.com",
    "youtube.com",
    "m.youtube.com",
];

fn parse(url: &str) -> Option<Url> {
    let url = Url::parse(url).ok()?;
    let host_ok = url.host_str().is_some_and(|host| HOSTS.contains(&host));
    (url.scheme() == "https" && host_ok && url.username().is_empty() && url.port().is_none())
        .then_some(url)
}

fn valid_id(id: &str, min: usize, max: usize) -> bool {
    (min..=max).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn query(url: &Url, key: &str) -> Option<String> {
    url.query_pairs()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.into_owned())
}

/// The 11 character video id of a `/watch?v=` link.
pub fn watch_id(url: &str) -> Option<String> {
    let url = parse(url)?;
    if url.path() != "/watch" {
        return None;
    }
    query(&url, "v").filter(|id| id.len() == 11 && valid_id(id, 11, 11))
}

pub fn watch_url(id: &str) -> String {
    format!("https://music.youtube.com/watch?v={id}")
}

pub fn list_url(id: &str) -> String {
    format!("https://music.youtube.com/playlist?list={id}")
}

/// An album as search results and playlists name it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AlbumRef {
    /// `MPREb_…` from a search.
    Browse(String),
    /// `OLAK5uy_…`, the playlist behind a browse page.
    Playlist(String),
}

impl AlbumRef {
    pub fn parse(url: &str) -> Option<Self> {
        let url = parse(url)?;
        if let Some(id) = url.path().strip_prefix("/browse/") {
            return (id.starts_with("MPREb_") && valid_id(id, 7, 64))
                .then(|| Self::Browse(id.to_string()));
        }
        if url.path() == "/playlist" {
            let id = query(&url, "list")?;
            return (id.starts_with("OLAK5uy_") && valid_id(&id, 9, 64))
                .then_some(Self::Playlist(id));
        }
        None
    }

    pub fn from_playlist_id(id: &str) -> Option<Self> {
        (id.starts_with("OLAK5uy_") && valid_id(id, 9, 64)).then(|| Self::Playlist(id.into()))
    }

    pub fn url(&self) -> String {
        match self {
            Self::Browse(id) => format!("https://music.youtube.com/browse/{id}"),
            Self::Playlist(id) => format!("https://music.youtube.com/playlist?list={id}"),
        }
    }
}

/// A link a person pasted. Only ids are kept; the address is rebuilt from them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Link {
    /// An album page or its `OLAK5uy_` playlist.
    Album(AlbumRef),
    /// A plain `PL` playlist.
    Playlist(String),
    /// A song or video, with the album or playlist it was opened from.
    Video { id: String, list: Option<String> },
}

/// Why a link was refused, in a sentence for a person.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct LinkError(&'static str);

const NOT_YOUTUBE: LinkError =
    LinkError("This is not a YouTube or YouTube Music link (https, without a port or user name).");
const NOT_SUPPORTED: LinkError = LinkError(
    "This link is not supported. Use an album, a playlist (not a mix or a private list) or a song.",
);

fn list_id(id: &str) -> Option<String> {
    ((id.starts_with("OLAK5uy_") && valid_id(id, 9, 64))
        || (id.starts_with("PL") && valid_id(id, 3, 64)))
    .then(|| id.to_string())
}

impl Link {
    pub fn parse(input: &str) -> Result<Self, LinkError> {
        let url = Url::parse(input.trim()).map_err(|_| NOT_YOUTUBE)?;
        let host = url.host_str().unwrap_or_default();
        let short = host == "youtu.be";
        if url.scheme() != "https"
            || !(short || HOSTS.contains(&host))
            || !url.username().is_empty()
            || url.password().is_some()
            || url.port().is_some()
        {
            return Err(NOT_YOUTUBE);
        }
        let list = query(&url, "list");
        if short {
            let id = url.path().trim_start_matches('/');
            return if id.len() == 11 && valid_id(id, 11, 11) {
                Ok(Self::Video {
                    id: id.into(),
                    list: list.as_deref().and_then(list_id),
                })
            } else {
                Err(NOT_SUPPORTED)
            };
        }
        if let Some(id) = url.path().strip_prefix("/browse/") {
            return (id.starts_with("MPREb_") && valid_id(id, 7, 64))
                .then(|| Self::Album(AlbumRef::Browse(id.to_string())))
                .ok_or(NOT_SUPPORTED);
        }
        match url.path() {
            "/playlist" => {
                let id = list.as_deref().and_then(list_id).ok_or(NOT_SUPPORTED)?;
                Ok(match AlbumRef::from_playlist_id(&id) {
                    Some(album) => Self::Album(album),
                    None => Self::Playlist(id),
                })
            }
            // A mix or a private list next to a song is dropped: the song is meant.
            "/watch" => query(&url, "v")
                .filter(|id| id.len() == 11 && valid_id(id, 11, 11))
                .map(|id| Self::Video {
                    id,
                    list: list.as_deref().and_then(list_id),
                })
                .ok_or(NOT_SUPPORTED),
            _ => Err(NOT_SUPPORTED),
        }
    }

    /// The address rebuilt from the ids, as stored on the job.
    pub fn canonical(&self) -> String {
        match self {
            Self::Album(album) => album.url(),
            Self::Playlist(id) => list_url(id),
            Self::Video { id, list: None } => watch_url(id),
            Self::Video {
                id,
                list: Some(list),
            } => format!("{}&list={list}", watch_url(id)),
        }
    }
}

/// A YouTube Music search. The user's words stay inside the encoded query.
pub fn search_url(text: &str, kind: &str) -> String {
    let text: String = text.chars().filter(|c| !c.is_control()).take(200).collect();
    let mut url = Url::parse("https://music.youtube.com/search").expect("constant");
    url.query_pairs_mut().append_pair("q", text.trim());
    url.set_fragment(Some(kind));
    url.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_youtube_links_only() {
        assert_eq!(
            watch_id("https://music.youtube.com/watch?v=fa5IWHDbftI"),
            Some("fa5IWHDbftI".into())
        );
        assert_eq!(
            watch_id("https://www.youtube.com/watch?v=fa5IWHDbftI&list=x"),
            Some("fa5IWHDbftI".into())
        );
        for bad in [
            "http://music.youtube.com/watch?v=fa5IWHDbftI",
            "https://evil.example/watch?v=fa5IWHDbftI",
            "https://music.youtube.com.evil.example/watch?v=fa5IWHDbftI",
            "https://user@music.youtube.com/watch?v=fa5IWHDbftI",
            "https://music.youtube.com:8443/watch?v=fa5IWHDbftI",
            "https://music.youtube.com/watch?v=short",
            "https://music.youtube.com/watch?v=fa5IWHDbf;I",
            "https://music.youtube.com/watch?v=--exec=ls&x",
            "file:///etc/passwd",
            "--exec=id",
            "",
        ] {
            assert_eq!(watch_id(bad), None, "{bad}");
        }
    }

    #[test]
    fn album_refs() {
        assert_eq!(
            AlbumRef::parse("https://music.youtube.com/browse/MPREb_7ltM34kr0mH"),
            Some(AlbumRef::Browse("MPREb_7ltM34kr0mH".into()))
        );
        let playlist =
            "https://www.youtube.com/playlist?list=OLAK5uy_mz6eafmqdRHSaR4IwG0ll6J6rgv0_ZpGw";
        assert!(matches!(
            AlbumRef::parse(playlist),
            Some(AlbumRef::Playlist(_))
        ));
        assert_eq!(
            AlbumRef::parse("https://music.youtube.com/browse/UC123"),
            None
        );
        assert_eq!(
            AlbumRef::parse("https://music.youtube.com/playlist?list=PLabc"),
            None
        );
    }

    #[test]
    fn links_are_rebuilt_from_their_ids() {
        let id = "OLAK5uy_mz6eafmqdRHSaR4IwG0ll6J6rgv0_ZpGw";
        for (input, canonical) in [
            (
                "https://music.youtube.com/browse/MPREb_7ltM34kr0mH?si=x&utm=1",
                "https://music.youtube.com/browse/MPREb_7ltM34kr0mH",
            ),
            (
                &format!("https://www.youtube.com/playlist?list={id}&si=x"),
                &format!("https://music.youtube.com/playlist?list={id}"),
            ),
            (
                "https://youtube.com/playlist?list=PLabc123_-x",
                "https://music.youtube.com/playlist?list=PLabc123_-x",
            ),
            (
                "https://m.youtube.com/watch?v=fa5IWHDbftI&t=3s",
                "https://music.youtube.com/watch?v=fa5IWHDbftI",
            ),
            (
                "https://youtu.be/fa5IWHDbftI?si=abc",
                "https://music.youtube.com/watch?v=fa5IWHDbftI",
            ),
            (
                "  https://music.youtube.com/watch?v=fa5IWHDbftI&list=PLabc&index=2 ",
                "https://music.youtube.com/watch?v=fa5IWHDbftI&list=PLabc",
            ),
            // A mix next to a song is dropped
            (
                "https://music.youtube.com/watch?v=fa5IWHDbftI&list=RDAMVMfa5IWHDbftI",
                "https://music.youtube.com/watch?v=fa5IWHDbftI",
            ),
        ] {
            let link = Link::parse(input).unwrap_or_else(|e| panic!("{input}: {e}"));
            assert_eq!(link.canonical(), canonical);
            assert_eq!(Link::parse(canonical).unwrap(), link, "round trip");
        }
    }

    #[test]
    fn other_links_are_refused() {
        for bad in [
            "https://music.youtube.com/playlist?list=RDCLAK5uy_abc",
            "https://music.youtube.com/playlist?list=WL",
            "https://www.youtube.com/playlist?list=LL",
            "https://www.youtube.com/@channel",
            "https://www.youtube.com/channel/UC1234567890",
            "https://music.youtube.com/browse/UC123",
            "https://music.youtube.com/watch?v=short",
            "https://music.youtube.com/watch?v=fa5IWHDbf;I",
            "https://youtu.be/",
            "https://youtu.be.evil.example/fa5IWHDbftI",
            "https://evil.example/watch?v=fa5IWHDbftI",
            "https://music.youtube.com.evil.example/watch?v=fa5IWHDbftI",
            "http://music.youtube.com/watch?v=fa5IWHDbftI",
            "https://user@music.youtube.com/watch?v=fa5IWHDbftI",
            "https://music.youtube.com:8443/watch?v=fa5IWHDbftI",
            "https://vimeo.com/123",
            "--exec=id",
            "",
        ] {
            assert!(Link::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn search_text_stays_in_the_query() {
        let url = search_url("AC/DC & Co #1 \" -J --exec x\n", "albums");
        assert!(url.starts_with("https://music.youtube.com/search?q="));
        assert!(url.ends_with("#albums"));
        assert!(!url.contains(' ') && !url.contains('\n'));
        let parsed = Url::parse(&url).unwrap();
        assert_eq!(parsed.host_str(), Some("music.youtube.com"));
        assert_eq!(parsed.path(), "/search");
        assert_eq!(parsed.fragment(), Some("albums"));
    }
}
