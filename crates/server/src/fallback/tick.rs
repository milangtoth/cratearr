//! The job `fulfillment-tick`: starts a fallback for albums that waited long
//! enough in a state that an admin chose to escalate. An album gets one
//! automatic job. After a failure or a cancel only a person starts another.

use super::{active, api::create_job, worker};
use crate::{AppState, auth::now, sync};

pub async fn tick(state: &AppState) -> anyhow::Result<()> {
    if !state.settings.fallback().await.enabled || !active(state).await {
        return Ok(());
    }
    worker::sweep(state).await;
    let settings = state.settings.fallback().await.triggers;
    let hour = 3600;
    let rules = [
        (
            "unmapped",
            "needs_mapping",
            settings.unmapped.enabled,
            i64::from(settings.unmapped.hours) * hour,
        ),
        (
            "unreachable",
            "retrying",
            settings.unreachable.enabled,
            i64::from(settings.unreachable.hours) * hour,
        ),
        (
            "notGrabbed",
            "sent",
            settings.not_grabbed.enabled,
            i64::from(settings.not_grabbed.days) * 24 * hour,
        ),
    ];
    let mut started = 0;
    for (trigger, request_state, on, wait) in rules {
        if !on {
            continue;
        }
        let rows: Vec<(i64, i64, Option<i64>, Option<i64>)> = sqlx::query_as(
            "SELECT r.id, a.media_id, m.server_id, m.lidarr_id
             FROM media_request r
             JOIN request_album a ON a.request_id = r.id
             JOIN media m ON m.id = a.media_id
             WHERE r.status = 2 AND r.monitor IS NULL AND r.fulfillment_state = ?1
               AND ?2 - coalesce(r.fulfillment_since, CAST(strftime('%s', r.created_at) AS INTEGER)) >= ?3
               AND m.status NOT IN (4, 5, 6)
               AND NOT EXISTS (SELECT 1 FROM download_job j WHERE j.album_media_id = a.media_id)
             ORDER BY r.id, a.media_id",
        )
        .bind(request_state)
        .bind(now())
        .bind(wait)
        .fetch_all(&state.db)
        .await?;
        for (request, album, server, lidarr_id) in rows {
            if trigger == "notGrabbed" && !never_grabbed(state, server, lidarr_id).await {
                continue;
            }
            if create_job(state, Some(request), album, trigger, None)
                .await?
                .is_some()
            {
                started += 1;
            }
        }
    }
    if started > 0 {
        tracing::info!(started, "the fallback started on its own");
        state.fallback.wake.notify_one();
    }
    Ok(())
}

/// Lidarr has no Grab in its history for the album. If it can't say, no.
async fn never_grabbed(state: &AppState, server: Option<i64>, album: Option<i64>) -> bool {
    let (Some(server), Some(album)) = (server, album) else {
        return false;
    };
    let Some(server) = state.settings.lidarr_server(Some(server)).await else {
        return false;
    };
    let Ok(client) = sync::client(state, &server) else {
        return false;
    };
    matches!(client.grabs(album).await, Ok(0))
}
