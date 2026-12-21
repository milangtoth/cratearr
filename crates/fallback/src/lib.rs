//! Optional yt-dlp fallback: YouTube Music matching, download queue, lofty
//! tagging, Lidarr hand-off / standalone placement. Off by default.
//!
//! Implemented in M5. Design: docs/02-lidarr-metadata-ytdlp.md §5.

/// External programs the fallback needs. If any is missing, the feature disables itself.
pub const REQUIRED_BINARIES: [&str; 3] = ["yt-dlp", "deno", "ffmpeg"];
