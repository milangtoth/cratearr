//! MBID resolver chain (cache → Wikidata → Last.fm → [MusicBrainz] → Lidarr lookup)
//! with confidence scoring. Runs only when an approved request is sent to Lidarr.
//!
//! Implemented in M3. Design: docs/02-lidarr-metadata-ytdlp.md §4, docs/03-architecture.md §5.

/// Accept threshold for automatic resolution (0–100).
pub const DEFAULT_ACCEPT_THRESHOLD: u8 = 80;
/// Below the accept threshold but at or above this, candidates are kept for admin review.
pub const DEFAULT_SUGGEST_THRESHOLD: u8 = 50;
