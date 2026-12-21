/// What can go wrong. `Blocked` pauses the whole queue; the others fail one job.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A program is not installed or cannot be started.
    #[error("{0} is not installed")]
    Missing(&'static str),
    /// HTTP 429, 403 or a "confirm you're not a bot" answer. `reason` is
    /// yt-dlp's last ERROR line without cookie paths or signed links.
    /// `forbidden` is set when it was only a 403 (often a stale link).
    #[error("YouTube is blocking requests: {reason}")]
    Blocked { reason: String, forbidden: bool },
    /// The video or album is gone, private or not available here.
    #[error("not available: {0}")]
    Unavailable(String),
    #[error("cancelled")]
    Cancelled,
    /// Total time or time without output ran out.
    #[error("timed out")]
    TimedOut,
    /// Something is wrong with a link a person gave (a sentence for them).
    #[error("{0}")]
    Link(String),
    #[error("{0}")]
    Failed(String),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}
