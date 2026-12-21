//! Optional yt-dlp fallback: YouTube Music matching, downloading, lofty
//! tagging and file naming. Off by default; the server decides when to call it.
//!
//! The crate knows nothing about the database or Lidarr. Design: docs/02 §5.
//! Unix only: it kills process groups.

mod download;
mod error;
mod find;
mod health;
mod naming;
mod runner;
mod score;
mod tags;
mod titles;
mod urls;

use std::{ffi::OsString, path::PathBuf, time::Duration};

use serde::{Deserialize, Serialize};
use tokio::{sync::Mutex, time::Instant};

pub use error::Error;
pub use health::ytdlp_age_days;
pub use naming::{clean_file_name, join_inside, track_path};
pub use tags::{Tags, tag};
pub use tokio_util::sync::CancellationToken;
pub use urls::{Link, LinkError};

/// The external programs. Bare names are looked up on `PATH`.
#[derive(Debug, Clone)]
pub struct Programs {
    pub yt_dlp: PathBuf,
    pub deno: PathBuf,
    pub ffmpeg: PathBuf,
}

impl Default for Programs {
    fn default() -> Self {
        Self {
            yt_dlp: "yt-dlp".into(),
            deno: "deno".into(),
            ffmpeg: "ffmpeg".into(),
        }
    }
}

/// Waits and limits. The defaults are for real use; tests shorten them.
#[derive(Debug, Clone)]
pub struct Timing {
    /// Least time between two YouTube lookups.
    pub pace: Duration,
    /// A program that prints nothing for this long is killed.
    pub stall: Duration,
    /// Longest a search or album lookup may take.
    pub lookup: Duration,
    /// Longest one track download may take.
    pub download: Duration,
    /// First wait before a retry; doubles, with jitter.
    pub retry: Duration,
    /// Pause before the one fresh try after a 403 on a media file.
    pub stale_link: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            pace: Duration::from_secs(1),
            stall: Duration::from_secs(120),
            lookup: Duration::from_secs(90),
            download: Duration::from_secs(20 * 60),
            retry: Duration::from_secs(5),
            stale_link: Duration::from_secs(30),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Options {
    pub programs: Programs,
    /// Kept between runs (yt-dlp's cache with the player code, Deno's cache).
    pub cache_dir: PathBuf,
    pub cookies: Option<PathBuf>,
    /// Kilobytes per second (yt-dlp's `--limit-rate <n>K`).
    pub rate_limit_kbps: Option<u32>,
    pub timing: Timing,
}

impl Options {
    pub fn new(cache_dir: impl Into<PathBuf>) -> Self {
        Self {
            programs: Programs::default(),
            cache_dir: cache_dir.into(),
            cookies: None,
            rate_limit_kbps: None,
            timing: Timing::default(),
        }
    }
}

pub struct Fallback {
    options: Options,
    /// When the last YouTube lookup started.
    last_lookup: Mutex<Instant>,
}

impl Fallback {
    pub fn new(options: Options) -> Self {
        let long_ago = Instant::now()
            .checked_sub(Duration::from_secs(3600))
            .unwrap_or_else(Instant::now);
        Self {
            options,
            last_lookup: Mutex::new(long_ago),
        }
    }

    /// Arguments every yt-dlp call starts with: no config files, plugins or
    /// hooks, our own cache, and the programs we checked.
    fn base_args(&self) -> Vec<OsString> {
        let o = &self.options;
        let mut args: Vec<OsString> = vec![
            "--ignore-config".into(),
            "--no-plugin-dirs".into(),
            "--no-exec".into(),
            "--no-update".into(),
            "--color".into(),
            "no_color".into(),
            "--socket-timeout".into(),
            "30".into(),
            "--cache-dir".into(),
            o.cache_dir.join("yt-dlp").into(),
        ];
        if let Some(deno) = health::locate(&o.programs.deno) {
            args.push("--js-runtimes".into());
            args.push(format!("deno:{}", deno.display()).into());
        }
        if let Some(ffmpeg) = health::locate(&o.programs.ffmpeg) {
            args.push("--ffmpeg-location".into());
            args.push(ffmpeg.into());
        }
        if let Some(cookies) = o.cookies.as_deref().filter(|p| p.is_file()) {
            args.push("--cookies".into());
            args.push(cookies.into());
        }
        args
    }

    fn envs(&self) -> Vec<(&'static str, OsString)> {
        vec![("DENO_DIR", self.options.cache_dir.join("deno").into())]
    }
}

/// One line of `--version` output per program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgramHealth {
    pub name: &'static str,
    pub version: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WantedTrack {
    pub disc: u32,
    pub position: u32,
    pub title: String,
    pub duration_s: Option<u32>,
    pub isrc: Option<String>,
}

/// What we want. `tracks` are in the order disc, position.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WantedAlbum {
    pub artist: String,
    pub title: String,
    pub release_date: Option<String>,
    pub album_type: String,
    pub tracks: Vec<WantedTrack>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceTrack {
    pub url: String,
    pub title: String,
    pub duration_s: Option<u32>,
    pub channel: Option<String>,
    pub score: f64,
    /// Paired with its wanted track by position only, so a person must check it.
    #[serde(default)]
    pub by_position: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Candidate {
    pub title: String,
    pub artist: String,
    pub url: String,
    /// Found track by track, not as one album.
    pub by_track: bool,
    pub score: f64,
    /// In the order of the wanted tracks; `None` where nothing matched.
    pub tracks: Vec<Option<SourceTrack>>,
    pub notes: Vec<String>,
    /// Made from a link a person gave. Jobs stored before this existed lack it.
    #[serde(default)]
    pub from_link: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Download,
    Review,
    Fail,
}

impl Candidate {
    /// 0.85 and up downloads, 0.6 and up goes to a person, below fails.
    pub fn verdict(&self) -> Verdict {
        if self.score >= score::DOWNLOAD {
            Verdict::Download
        } else if self.score >= score::REVIEW {
            Verdict::Review
        } else {
            Verdict::Fail
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Progress {
    /// 0.0 to 1.0 for this track.
    pub fraction: f32,
    pub eta_s: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Downloaded {
    pub path: PathBuf,
    /// `opus`, `aac`, `mp3` or `vorbis`.
    pub codec: String,
    pub bitrate_kbps: Option<u32>,
}

/// A path is safe to use as a file stem: short, plain, no separators or `%`.
fn valid_stem(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 100
        && !name.starts_with('.')
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.'))
}
