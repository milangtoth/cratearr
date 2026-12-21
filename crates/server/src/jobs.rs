//! Work that must survive a restart: sending requests to Lidarr and pushing
//! notifications. One loop per kind takes the due jobs one after the other. A job
//! stays in the table until it is done, so one that was interrupted runs again.

use std::time::Duration;

use serde_json::Value;
use sqlx::{FromRow, SqliteConnection, SqlitePool};
use tokio::sync::Notify;

use crate::{
    AppState,
    auth::now,
    notify,
    send::{self, Outcome},
};

#[derive(Debug, Clone, Copy)]
pub enum Kind {
    Send,
    Push,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Self::Send => "send",
            Self::Push => "push",
        }
    }
}

/// Wakes the loops when there is new work.
#[derive(Default)]
pub struct Wake {
    send: Notify,
    push: Notify,
}

impl Wake {
    fn of(&self, kind: Kind) -> &Notify {
        match kind {
            Kind::Send => &self.send,
            Kind::Push => &self.push,
        }
    }

    pub fn all(&self) {
        self.send.notify_one();
        self.push.notify_one();
    }
}

#[derive(Debug, FromRow)]
struct Job {
    id: i64,
    request_id: Option<i64>,
    payload: Option<String>,
    attempts: u32,
}

/// Longest wait after errors, so a server that comes back is noticed soon.
const LONGEST_WAIT: i64 = 10 * 60;
const MAX_PUSH_ATTEMPTS: u32 = 12;

/// 30 seconds, doubled for each attempt
fn wait_after(attempts: u32) -> i64 {
    (30 << attempts.min(10)).min(LONGEST_WAIT)
}

/// Runs now, also if it was waiting for a later attempt.
pub async fn queue_send(conn: &mut SqliteConnection, request_id: i64) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO job (kind, request_id, run_after) VALUES ('send', ?, ?)
         ON CONFLICT (request_id) WHERE kind = 'send'
         DO UPDATE SET run_after = excluded.run_after, attempts = 0",
    )
    .bind(request_id)
    .bind(now())
    .execute(conn)
    .await?;
    Ok(())
}

pub async fn queue_push(conn: &mut SqliteConnection, message: &Value) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO job (kind, payload, run_after) VALUES ('push', ?, ?)")
        .bind(message.to_string())
        .bind(now())
        .execute(conn)
        .await?;
    Ok(())
}

pub async fn work(state: AppState, kind: Kind) {
    loop {
        match run_next(&state, kind).await {
            Ok(true) => continue,
            Ok(false) => {}
            Err(error) => {
                tracing::error!(
                    error = format!("{error:#}"),
                    kind = kind.name(),
                    "job failed"
                );
            }
        }
        let pause = next_due(&state.db, kind).await.unwrap_or(LONGEST_WAIT);
        let pause = Duration::from_secs(pause.clamp(1, 60).unsigned_abs());
        tokio::select! {
            () = tokio::time::sleep(pause) => {}
            () = state.wake.of(kind).notified() => {}
        }
    }
}

/// Seconds until the next job
async fn next_due(db: &SqlitePool, kind: Kind) -> Option<i64> {
    let at: Option<i64> = sqlx::query_scalar("SELECT min(run_after) FROM job WHERE kind = ?")
        .bind(kind.name())
        .fetch_one(db)
        .await
        .ok()?;
    Some(at? - now())
}

/// Returns whether a job was due.
pub async fn run_next(state: &AppState, kind: Kind) -> anyhow::Result<bool> {
    let job: Option<Job> = sqlx::query_as(
        "SELECT id, request_id, payload, attempts FROM job
         WHERE kind = ? AND run_after <= ? ORDER BY run_after, id LIMIT 1",
    )
    .bind(kind.name())
    .bind(now())
    .fetch_optional(&state.db)
    .await?;
    let Some(job) = job else {
        return Ok(false);
    };
    // Pushed back first, so an unexpected error can't make the loop spin.
    sqlx::query("UPDATE job SET run_after = ?, attempts = attempts + 1 WHERE id = ?")
        .bind(now() + wait_after(job.attempts))
        .bind(job.id)
        .execute(&state.db)
        .await?;
    let done = match kind {
        Kind::Send => run_send(state, &job).await?,
        Kind::Push => run_push(state, &job).await,
    };
    if done {
        sqlx::query("DELETE FROM job WHERE id = ?")
            .bind(job.id)
            .execute(&state.db)
            .await?;
    }
    Ok(true)
}

async fn run_send(state: &AppState, job: &Job) -> anyhow::Result<bool> {
    let Some(request_id) = job.request_id else {
        return Ok(true);
    };
    match send::run(state, request_id).await? {
        Outcome::Finished => Ok(true),
        Outcome::Retry => Ok(false),
        Outcome::Soon => {
            // Lidarr loads a new artist's albums within seconds, or minutes for a
            // long discography.
            let wait = if job.attempts < 30 { 2 } else { 60 };
            sqlx::query("UPDATE job SET run_after = ? WHERE id = ?")
                .bind(now() + wait)
                .bind(job.id)
                .execute(&state.db)
                .await?;
            Ok(false)
        }
    }
}

async fn run_push(state: &AppState, job: &Job) -> bool {
    let message = job.payload.as_deref().map(serde_json::from_str);
    let Some(Ok(message)) = message else {
        return true;
    };
    match notify::send(state, &message).await {
        Ok(()) => true,
        Err(error) => {
            let give_up = !error.is_temporary() || job.attempts >= MAX_PUSH_ATTEMPTS;
            tracing::warn!(%error, give_up, "notification not sent");
            give_up
        }
    }
}
