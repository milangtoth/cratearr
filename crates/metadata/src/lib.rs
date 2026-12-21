//! Metadata providers (Lidarr search, Deezer, iTunes, Last.fm, Discogs, Wikidata) behind the
//! `MetadataProvider` trait, with a SQLite-backed TTL cache.
//!
//! Implemented in M2. Design: docs/03-architecture.md §4.
//! Search asks Lidarr first and falls back to Deezer. Nothing here talks to
//! MusicBrainz directly.

/// Identifies a metadata source. Cross-provider identity comes only from
/// explicit IDs (UPC, ISRC, Wikidata), never from names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProviderId {
    Lidarr,
    Deezer,
    Apple,
    LastFm,
    Discogs,
    Wikidata,
}
