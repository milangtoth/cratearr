//! The yt-dlp fallback (docs/02 §5, 03 §7). Off by default: while it is off, no
//! external program is ever started. The matching, downloading and tagging are in
//! the `cratearr-fallback` crate; this module is the queue around them, and the
//! hand-off to Lidarr.

mod api;
mod handoff;
mod tick;
mod view;
mod worker;

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicI64, Ordering},
    },
    time::Duration,
};

use cratearr_fallback::{CancellationToken, Fallback, Options, Programs, Timing, ytdlp_age_days};
use serde_json::{Value, json};
use sqlx::SqliteConnection;
use tokio::sync::Notify;

use crate::{AppState, auth::now, config::FallbackEnv, sync::iso};

pub use api::router;
pub use handoff::clear_upgraded;
pub use tick::tick;
pub use view::{album_state, fallback_download, lossy_of};
#[cfg(test)]
pub use worker::process_next;
pub use worker::{cancel_for_request, startup, work};

/// States in which a job is under way, or waits for a person.
pub const ACTIVE: &str = "'matching', 'review', 'queued', 'downloading', 'tagging', 'importing'";
/// How long the queue rests after YouTube said no.
const PAUSE: i64 = 30 * 60;
/// Older than this, yt-dlp is probably out of date (docs/02 §5.6).
const OUTDATED_DAYS: i64 = 60;

/// Waits and sizes. Tests shorten them.
#[derive(Debug, Clone)]
pub struct Tuning {
    pub pause: i64,
    pub poll: Duration,
    /// Longest Lidarr may take for one import command
    pub import_wait: Duration,
    /// Seconds before asking an unreachable Lidarr again
    pub retry_wait: i64,
    pub timing: Timing,
}

impl Default for Tuning {
    fn default() -> Self {
        Self {
            pause: PAUSE,
            poll: Duration::from_secs(2),
            import_wait: Duration::from_secs(10 * 60),
            retry_wait: 120,
            timing: Timing::default(),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Folder {
    pub path: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Health {
    pub available: bool,
    pub reason: Option<String>,
    pub programs: Vec<(String, Option<String>, Option<String>)>,
    pub staging: Folder,
    pub library: Folder,
}

pub struct Runtime {
    pub env: FallbackEnv,
    data_dir: PathBuf,
    health: Mutex<Option<Health>>,
    tokens: Mutex<HashMap<i64, CancellationToken>>,
    crate_handle: Mutex<Option<(String, Arc<Fallback>)>>,
    paused_until: AtomicI64,
    pub tuning: Mutex<Tuning>,
    pub wake: Notify,
    /// One album at a time
    busy: tokio::sync::Mutex<()>,
}

impl Runtime {
    pub fn new(env: FallbackEnv, data_dir: PathBuf) -> Self {
        Self {
            env,
            data_dir,
            health: Mutex::default(),
            tokens: Mutex::default(),
            crate_handle: Mutex::default(),
            paused_until: AtomicI64::new(0),
            tuning: Mutex::default(),
            wake: Notify::new(),
            busy: tokio::sync::Mutex::new(()),
        }
    }

    fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
        mutex.lock().unwrap_or_else(PoisonError::into_inner)
    }

    #[cfg(test)]
    pub fn tune(&self, change: impl FnOnce(&mut Tuning)) {
        change(&mut Self::lock(&self.tuning));
    }

    pub fn tuning(&self) -> Tuning {
        Self::lock(&self.tuning).clone()
    }

    pub fn health(&self) -> Option<Health> {
        Self::lock(&self.health).clone()
    }

    pub fn paused_until(&self) -> i64 {
        self.paused_until.load(Ordering::Relaxed)
    }

    pub fn staging(&self) -> Option<&Path> {
        self.env.staging_dir.as_deref()
    }

    /// The cancel token of a job that is under way.
    fn token(&self, job: i64) -> CancellationToken {
        Self::lock(&self.tokens).entry(job).or_default().clone()
    }

    /// Stops a job's work, if it runs.
    pub fn cancel(&self, job: i64) {
        if let Some(token) = Self::lock(&self.tokens).get(&job) {
            token.cancel();
        }
    }

    fn forget(&self, job: i64) {
        Self::lock(&self.tokens).remove(&job);
    }

    fn cancel_all(&self) {
        for token in Self::lock(&self.tokens).values() {
            token.cancel();
        }
    }

    /// The crate's handle. It keeps its own pacing, so it is made again only
    /// when the settings that go into it change.
    async fn handle(&self, state: &AppState) -> Arc<Fallback> {
        let settings = state.settings.fallback().await;
        let tuning = self.tuning();
        let key = format!("{:?}|{:?}", settings.rate_limit_kbps, tuning.timing);
        let mut held = Self::lock(&self.crate_handle);
        if let Some((known, handle)) = held.as_ref()
            && *known == key
        {
            return Arc::clone(handle);
        }
        let mut options = Options::new(self.data_dir.join("cache/fallback"));
        options.programs = Programs {
            yt_dlp: self.env.yt_dlp.clone().unwrap_or_else(|| "yt-dlp".into()),
            deno: self.env.deno.clone().unwrap_or_else(|| "deno".into()),
            ffmpeg: self.env.ffmpeg.clone().unwrap_or_else(|| "ffmpeg".into()),
        };
        options.cookies = Some(self.data_dir.join("cookies.txt"));
        options.rate_limit_kbps = settings.rate_limit_kbps;
        options.timing = tuning.timing;
        let handle = Arc::new(Fallback::new(options));
        *held = Some((key, Arc::clone(&handle)));
        handle
    }

    fn cookies(&self) -> bool {
        self.data_dir.join("cookies.txt").is_file()
    }
}

/// On, and the programs and folders are fine.
pub async fn active(state: &AppState) -> bool {
    state.settings.fallback().await.enabled
        && state
            .fallback
            .health()
            .is_some_and(|health| health.available)
}

/// Looks at the programs and folders. Runs yt-dlp, deno and ffmpeg with their
/// version flags, so never call it while the fallback is off.
pub async fn check_health(state: &AppState) -> Health {
    let runtime = &state.fallback;
    let handle = runtime.handle(state).await;
    let programs: Vec<_> = handle
        .health()
        .await
        .into_iter()
        .map(|program| (program.name.to_owned(), program.version, program.error))
        .collect();
    let staging = match runtime.staging() {
        Some(path) => check_folder(path, true).await,
        None => Folder {
            path: None,
            error: Some(
                "Set CRATEARR_FALLBACK_STAGING_DIR to a folder that Lidarr can see too.".into(),
            ),
        },
    };
    let library = match runtime.env.library_dir.as_deref() {
        Some(path) => check_folder(path, false).await,
        None => Folder::default(),
    };
    let broken = programs
        .iter()
        .find_map(|(name, _, error)| Some(format!("{name}: {}", error.as_ref()?)));
    let reason = broken.or_else(|| {
        let error = staging.error.as_ref()?;
        Some(format!("Staging folder: {error}"))
    });
    let health = Health {
        available: reason.is_none(),
        reason,
        programs,
        staging,
        library,
    };
    *Runtime::lock(&runtime.health) = Some(health.clone());
    if !health.available {
        note(state, None, health.reason.as_deref()).await;
    }
    health
}

/// A folder works when files can be made in it. For the staging folder, also
/// its `.partial`, where the work happens.
async fn check_folder(path: &Path, partial: bool) -> Folder {
    let shown = Some(path.display().to_string());
    let probe = async {
        let dir = if partial {
            path.join(".partial")
        } else {
            path.to_path_buf()
        };
        tokio::fs::create_dir_all(&dir).await?;
        let file = dir.join(".cratearr-check");
        tokio::fs::write(&file, b"ok").await?;
        tokio::fs::remove_file(&file).await
    };
    match probe.await {
        Ok(()) => Folder {
            path: shown,
            error: None,
        },
        Err(error) => Folder {
            path: shown,
            error: Some(match error.kind() {
                std::io::ErrorKind::PermissionDenied => "can't write there".to_owned(),
                std::io::ErrorKind::ReadOnlyFilesystem => "it is read-only".to_owned(),
                _ => "it can't be used".to_owned(),
            }),
        },
    }
}

/// The last success and the last error, for the health card.
async fn note(state: &AppState, success: Option<i64>, error: Option<&str>) {
    if success.is_none() && error.is_none() {
        return;
    }
    let result = sqlx::query(
        "INSERT INTO job_state (id, last_run_at, last_error) VALUES ('fallback', ?1, ?2)
         ON CONFLICT (id) DO UPDATE SET
           last_run_at = coalesce(?1, last_run_at),
           last_error = CASE WHEN ?1 IS NOT NULL THEN NULL ELSE coalesce(?2, last_error) END",
    )
    .bind(success)
    .bind(error)
    .execute(&state.db)
    .await;
    if let Err(error) = result {
        tracing::warn!(%error, "saving the fallback's state failed");
    }
}

/// The album has music now, from Lidarr or elsewhere: the job has no reason left
/// to run, so it ends as cancelled (and no YouTube call is made). Only for jobs
/// that have handed nothing over yet.
pub async fn there_now(state: &AppState, job: &worker::Job) -> bool {
    let status: Option<i64> = sqlx::query_scalar("SELECT status FROM media WHERE id = ?")
        .bind(job.album_media_id)
        .fetch_optional(&state.db)
        .await
        .ok()
        .flatten();
    if !matches!(status, Some(4..=6)) {
        return false;
    }
    if let Err(error) = worker::cancel_job(state, job.id, Some("Lidarr has this music now.")).await
    {
        tracing::warn!(%error, "cancelling a fallback job failed");
    }
    worker::clean_all(state, job.id).await;
    true
}

/// Rests the whole queue after YouTube said no.
async fn pause(state: &AppState, reason: &str) {
    let until = now() + state.fallback.tuning().pause;
    state.fallback.paused_until.store(until, Ordering::Relaxed);
    let saved = sqlx::query(
        "INSERT INTO job_state (id, last_run_at) VALUES ('fallback-pause', ?1)
         ON CONFLICT (id) DO UPDATE SET last_run_at = ?1",
    )
    .bind(until)
    .execute(&state.db)
    .await;
    if let Err(error) = saved {
        tracing::warn!(%error, "saving the pause failed");
    }
    note(state, None, Some(reason)).await;
    tracing::warn!(until, reason, "YouTube said no: the fallback queue rests");
}

/// For `GET /settings/fallback/health`.
pub async fn health_view(state: &AppState) -> Value {
    let settings = state.settings.fallback().await;
    let runtime = &state.fallback;
    let health = runtime.health();
    let row: Option<(Option<i64>, Option<String>)> =
        sqlx::query_as("SELECT last_run_at, last_error FROM job_state WHERE id = 'fallback'")
            .fetch_optional(&state.db)
            .await
            .ok()
            .flatten();
    let (last_success, last_error) = row.unwrap_or_default();
    let until = runtime.paused_until();
    let ytdlp_old = health.as_ref().is_some_and(|health| {
        let version = health
            .programs
            .iter()
            .find(|(name, ..)| name == "yt-dlp")
            .and_then(|(_, version, _)| version.as_deref());
        version
            .and_then(|version| ytdlp_age_days(version, now()))
            .is_some_and(|days| days > OUTDATED_DAYS)
    });
    let off = !settings.enabled;
    let health = health.unwrap_or_default();
    let reason = if off {
        Some("The fallback is switched off.".to_owned())
    } else if runtime.health().is_none() {
        Some("Not checked yet.".to_owned())
    } else {
        health.reason.clone()
    };
    let folder = |folder: &Folder, configured: Option<&Path>| {
        json!({
            "path": folder.path.clone().or_else(|| configured.map(|p| p.display().to_string())),
            "error": folder.error,
        })
    };
    json!({
        "available": !off && health.available,
        "reason": reason,
        "programs": health.programs.iter().map(|(name, version, error)| {
            json!({"name": name, "version": version, "error": error})
        }).collect::<Vec<_>>(),
        "stagingDir": folder(&health.staging, runtime.env.staging_dir.as_deref()),
        "libraryDir": folder(&health.library, runtime.env.library_dir.as_deref()),
        "cookies": runtime.cookies(),
        "lastSuccessAt": last_success.map(iso),
        "lastError": last_error,
        "pausedUntil": (until > now()).then(|| iso(until)),
        "ytDlpOutdated": ytdlp_old,
    })
}

/// Sets the pool's view of "now" for tests of pauses: loads the persisted pause.
pub async fn load_pause(state: &AppState) {
    let until: Option<i64> =
        sqlx::query_scalar("SELECT last_run_at FROM job_state WHERE id = 'fallback-pause'")
            .fetch_optional(&state.db)
            .await
            .ok()
            .flatten();
    state
        .fallback
        .paused_until
        .store(until.unwrap_or(0), Ordering::Relaxed);
}

/// Records how a request was fulfilled (docs/04, `fulfillment_attempt`). Takes
/// a connection, so that a caller with a transaction open writes inside it:
/// another connection would wait for the lock the caller holds.
#[allow(clippy::too_many_arguments)]
pub async fn record_attempt(
    db: &mut SqliteConnection,
    request: i64,
    album: Option<i64>,
    job: Option<i64>,
    source: &str,
    trigger: &str,
    outcome: &str,
    detail: Option<&str>,
) {
    let saved = sqlx::query(
        "INSERT INTO fulfillment_attempt
           (request_id, album_media_id, job_id, source, trigger, outcome, detail)
         VALUES (?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(request)
    .bind(album)
    .bind(job)
    .bind(source)
    .bind(trigger)
    .bind(outcome)
    .bind(detail)
    .execute(&mut *db)
    .await;
    if let Err(error) = saved {
        tracing::warn!(%error, "saving a fulfillment attempt failed");
    }
}

/// An error text that is safe to show: no paths, no addresses with keys.
pub fn safe_message(text: &str) -> String {
    text.split_whitespace()
        .map(|word| {
            if word.starts_with('/') || word.contains(":\\") {
                "<path>"
            } else if word.starts_with("http") {
                word.split(['?', '#']).next().unwrap_or("")
            } else {
                word
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(300)
        .collect()
}
