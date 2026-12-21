//! The scheduler: one task that starts the jobs when they are due. A job never
//! runs twice at the same time; if it is still running when it is due again,
//! that round is skipped. Times are UTC.

use std::{
    sync::{Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use serde_json::{Value, json};
use tokio::sync::Mutex as AsyncMutex;

use crate::{AppState, auth::now, fallback, images, sliders, sync};

const DAY: i64 = 24 * 60 * 60;
/// How long after a failure a job runs again, unless it is due sooner
const RETRY: i64 = 5 * 60;

#[derive(Clone, Copy)]
enum When {
    Every(i64),
    /// Seconds after midnight
    Daily(i64),
}

struct Def {
    id: &'static str,
    name: &'static str,
    interval: &'static str,
    /// Cron style, for people to read
    schedule: &'static str,
    when: When,
    at_startup: bool,
}

const JOBS: [Def; 8] = [
    Def {
        id: "lidarr-scan",
        name: "Lidarr library scan",
        interval: "fixed",
        schedule: "0 0 3 * * *",
        when: When::Daily(3 * 3600),
        at_startup: true,
    },
    Def {
        id: "lidarr-recent-sync",
        name: "Lidarr recent changes",
        interval: "minutes",
        schedule: "0 */5 * * * *",
        when: When::Every(5 * 60),
        at_startup: true,
    },
    Def {
        id: "download-sync",
        name: "Download progress",
        interval: "minutes",
        schedule: "0 * * * * *",
        when: When::Every(60),
        at_startup: false,
    },
    Def {
        id: "availability-sync",
        name: "Availability check",
        interval: "fixed",
        schedule: "0 0 4 * * *",
        when: When::Daily(4 * 3600),
        at_startup: false,
    },
    Def {
        id: "fulfillment-tick",
        name: "Fallback triggers",
        interval: "minutes",
        schedule: "0 */5 * * * *",
        when: When::Every(5 * 60),
        at_startup: false,
    },
    Def {
        id: "ytdlp-health",
        name: "Fallback health check",
        interval: "fixed",
        schedule: "0 0 2 * * *",
        when: When::Daily(2 * 3600),
        at_startup: false,
    },
    Def {
        id: "discover-refresh",
        name: "Discover charts and new releases",
        interval: "hours",
        schedule: "0 0 */6 * * *",
        when: When::Every(6 * 3600),
        at_startup: true,
    },
    Def {
        id: "cache-clean-up",
        name: "Cache clean-up",
        interval: "fixed",
        schedule: "0 0 5 * * *",
        when: When::Daily(5 * 3600),
        at_startup: false,
    },
];

#[derive(Default, Clone)]
struct Run {
    next: i64,
    last: Option<i64>,
    error: Option<String>,
    running: bool,
}

pub struct Schedule {
    runs: Mutex<Vec<Run>>,
    /// Held while asking Lidarr about its library and storing the answer
    syncing: AsyncMutex<()>,
}

impl Default for Schedule {
    fn default() -> Self {
        let start = now();
        let runs = JOBS
            .iter()
            .map(|def| Run {
                next: if def.at_startup {
                    start
                } else {
                    next_after(def.when, start)
                },
                ..Run::default()
            })
            .collect();
        Self {
            runs: Mutex::new(runs),
            syncing: AsyncMutex::default(),
        }
    }
}

fn next_after(when: When, from: i64) -> i64 {
    match when {
        When::Every(seconds) => from + seconds,
        When::Daily(at) => {
            let today = from - from.rem_euclid(DAY) + at;
            if today > from { today } else { today + DAY }
        }
    }
}

fn iso(seconds: Option<i64>) -> Value {
    seconds.map_or(Value::Null, |seconds| json!(sync::iso(seconds)))
}

impl Schedule {
    fn runs(&self) -> MutexGuard<'_, Vec<Run>> {
        self.runs.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn syncing(&self) -> &AsyncMutex<()> {
        &self.syncing
    }

    pub fn view(&self, id: &str) -> Option<Value> {
        let index = JOBS.iter().position(|def| def.id == id)?;
        let def = &JOBS[index];
        let run = self.runs()[index].clone();
        Some(json!({
            "id": def.id,
            "name": def.name,
            "interval": def.interval,
            "schedule": def.schedule,
            "nextExecutionTime": iso((!run.running).then_some(run.next)),
            "lastExecutionTime": iso(run.last),
            "lastError": run.error,
            "running": run.running,
        }))
    }

    pub fn views(&self) -> Vec<Value> {
        JOBS.iter().filter_map(|def| self.view(def.id)).collect()
    }

    /// Marks the job as running. `false` if it already is.
    fn begin(&self, index: usize) -> bool {
        let mut runs = self.runs();
        if runs[index].running {
            return false;
        }
        runs[index].running = true;
        true
    }

    fn end(&self, index: usize, error: Option<String>) {
        let mut runs = self.runs();
        let run = &mut runs[index];
        run.running = false;
        run.last = Some(now());
        run.next = next_after(JOBS[index].when, now());
        if error.is_some() {
            // Lidarr may still be starting: don't wait for the next night
            run.next = run.next.min(now() + RETRY);
        }
        run.error = error;
    }

    /// Starts the job in the background, unless it is running.
    pub fn start(&self, state: &AppState, id: &str, forced: bool) {
        let Some(index) = JOBS.iter().position(|def| def.id == id) else {
            return;
        };
        if !self.begin(index) {
            return;
        }
        let state = state.clone();
        tokio::spawn(async move {
            let result = execute(&state, JOBS[index].id, forced).await;
            let error = result.err().map(|error| format!("{error:#}"));
            if let Some(error) = &error {
                tracing::warn!(job = JOBS[index].id, error, "job failed");
            }
            state.schedule.end(index, error.clone());
            save(&state, JOBS[index].id, error).await;
        });
    }

    /// Runs what is due. Called every few seconds.
    fn tick(&self, state: &AppState) {
        let due: Vec<&str> = {
            let runs = self.runs();
            let at = now();
            let jobs = JOBS.iter().zip(runs.iter());
            jobs.filter(|(_, run)| !run.running && run.next <= at)
                .map(|(def, _)| def.id)
                .collect()
        };
        for id in due {
            self.start(state, id, false);
        }
    }

    /// Takes the times of earlier runs from the database.
    async fn load(&self, state: &AppState) {
        let rows: Vec<(String, Option<i64>, Option<String>)> =
            sqlx::query_as("SELECT id, last_run_at, last_error FROM job_state")
                .fetch_all(&state.db)
                .await
                .unwrap_or_default();
        let mut runs = self.runs();
        for (id, last, error) in rows {
            if let Some(index) = JOBS.iter().position(|def| def.id == id) {
                runs[index].last = last;
                runs[index].error = error;
            }
        }
    }
}

async fn save(state: &AppState, id: &str, error: Option<String>) {
    let saved = sqlx::query(
        "INSERT INTO job_state (id, last_run_at, last_error) VALUES (?, ?, ?)
         ON CONFLICT (id) DO UPDATE SET last_run_at = excluded.last_run_at,
           last_error = excluded.last_error",
    )
    .bind(id)
    .bind(now())
    .bind(error)
    .execute(&state.db)
    .await;
    if let Err(error) = saved {
        tracing::warn!(%error, "saving a job's state failed");
    }
}

/// The scheduler's task.
pub async fn run(state: AppState) {
    state.schedule.load(&state).await;
    loop {
        state.schedule.tick(&state);
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
}

/// The work of one job. Public for tests, which do not wait for the clock.
pub async fn execute(state: &AppState, id: &str, forced: bool) -> anyhow::Result<()> {
    match id {
        "lidarr-scan" | "availability-sync" => {
            let mut failed = None;
            for server in sync::servers(state).await {
                if let Err(error) = sync::scan(state, &server).await {
                    failed = Some(error);
                }
            }
            failed.map_or(Ok(()), Err)
        }
        "lidarr-recent-sync" => {
            let mut failed = None;
            for server in sync::servers(state).await {
                if let Err(error) = sync::recent(state, &server).await {
                    failed = Some(error);
                }
            }
            failed.map_or(Ok(()), Err)
        }
        "download-sync" => {
            if forced || something_is_processing(state).await {
                sync::download_sync(state).await?;
            }
            Ok(())
        }
        "fulfillment-tick" => fallback::tick(state).await,
        "ytdlp-health" => {
            // Not while it is off: then no program is ever started.
            if state.settings.fallback().await.enabled {
                fallback::check_health(state).await;
            }
            Ok(())
        }
        "discover-refresh" => discover_refresh(state).await,
        "cache-clean-up" => {
            state.catalog.clean_up().await?;
            let dir = state.image_dir.clone();
            tokio::task::spawn_blocking(move || images::clean_up(&dir)).await??;
            Ok(())
        }
        _ => Ok(()),
    }
}

/// At most this many countries are refreshed at once.
const MAX_REGIONS: usize = 10;

/// Fills the caches of the Discover page for the countries that people use, so
/// that its pages are quick.
async fn discover_refresh(state: &AppState) -> anyhow::Result<()> {
    let main = state.settings.main().await.discover_region;
    let own: Vec<String> = sqlx::query_scalar("SELECT DISTINCT discover_region FROM user")
        .fetch_all(&state.db)
        .await?;
    let mut regions: Vec<String> = Vec::new();
    // A user without a country sees the main setting's, or the worldwide chart.
    let default = cratearr_metadata::regions::code(main.trim()).unwrap_or_default();
    let used = std::iter::once(default).chain(
        own.iter()
            .map(|own| crate::discover::user_region(own, &main)),
    );
    for region in used {
        // Countries without a chart of their own share the worldwide one.
        let same = |other: &String| {
            let chart = cratearr_metadata::regions::playlist;
            let store = cratearr_metadata::regions::storefront;
            chart(other) == chart(&region) && store(other) == store(&region)
        };
        if !regions.iter().any(same) && regions.len() < MAX_REGIONS {
            regions.push(region);
        }
    }
    let custom = sliders::custom(&state.db).await?;
    let errors = state.catalog.refresh_discover(&regions, &custom).await;
    anyhow::ensure!(errors.is_empty(), "{}", errors.join("; "));
    Ok(())
}

/// Downloads are worth asking about while a request waits for its files, or
/// the last answer still had some.
async fn something_is_processing(state: &AppState) -> bool {
    if !state.downloads.is_empty() {
        return true;
    }
    let waiting = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM media WHERE status = 3)")
        .fetch_one(&state.db)
        .await;
    waiting.unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn daily_jobs_run_at_their_hour() {
        let three = When::Daily(3 * 3600);
        assert_eq!(next_after(three, 0), 3 * 3600);
        assert_eq!(next_after(three, 3 * 3600), 3 * 3600 + DAY);
        assert_eq!(next_after(When::Every(60), 100), 160);
    }

    #[test]
    fn a_failed_daily_job_runs_again_soon() {
        let schedule = Schedule::default();
        assert!(schedule.begin(0));
        assert!(!schedule.begin(0), "never twice at once");
        schedule.end(0, Some("Lidarr is down".into()));
        assert!(schedule.runs()[0].next <= now() + RETRY);
    }
}
