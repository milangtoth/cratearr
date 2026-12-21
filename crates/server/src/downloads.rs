//! Progress of Lidarr's downloads, kept in memory from its queue. Nothing here
//! is stored: after a restart the next queue poll fills it again.

use std::{
    collections::HashMap,
    sync::{Mutex, MutexGuard, PoisonError},
};

use cratearr_lidarr::QueueItem;
use serde_json::{Value, json};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Queued,
    Downloading,
    Importing,
    Warning,
}

impl State {
    fn name(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Downloading => "downloading",
            Self::Importing => "importing",
            Self::Warning => "warning",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Download {
    pub progress: f64,
    pub time_left: Option<String>,
    pub state: State,
    pub message: Option<String>,
}

impl Download {
    /// `message` only for people who manage requests.
    pub fn to_view(&self, with_message: bool) -> Value {
        json!({
            "progress": self.progress,
            "timeLeft": self.time_left,
            "state": self.state.name(),
            "message": if with_message { self.message.clone() } else { None },
        })
    }
}

#[derive(Default)]
struct Queue {
    /// (server, Lidarr album id)
    albums: HashMap<(i64, i64), Download>,
    /// (server, Lidarr artist id)
    artists: HashMap<(i64, i64), Download>,
}

#[derive(Default)]
pub struct Downloads(Mutex<Queue>);

impl Downloads {
    fn lock(&self) -> MutexGuard<'_, Queue> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn is_empty(&self) -> bool {
        self.lock().albums.is_empty()
    }

    pub fn album(&self, server: i64, id: i64) -> Option<Download> {
        self.lock().albums.get(&(server, id)).cloned()
    }

    pub fn artist(&self, server: i64, id: i64) -> Option<Download> {
        self.lock().artists.get(&(server, id)).cloned()
    }

    /// Replaces what was known of this server.
    pub fn replace(&self, server: i64, items: &[QueueItem]) {
        let mut albums: HashMap<i64, Vec<(Download, f64)>> = HashMap::new();
        let mut artists: HashMap<i64, Vec<(Download, f64)>> = HashMap::new();
        for item in items {
            let download = from_item(item);
            let weight = item.size.max(1.0);
            if let Some(id) = item.album_id {
                albums
                    .entry(id)
                    .or_default()
                    .push((download.clone(), weight));
            }
            if let Some(id) = item.artist_id {
                artists.entry(id).or_default().push((download, weight));
            }
        }
        let merge = |map: HashMap<i64, Vec<(Download, f64)>>| {
            map.into_iter()
                .map(|(id, list)| ((server, id), combine(&list)))
                .collect::<HashMap<_, _>>()
        };
        let mut queue = self.lock();
        queue.albums.retain(|(s, _), _| *s != server);
        queue.artists.retain(|(s, _), _| *s != server);
        queue.albums.extend(merge(albums));
        queue.artists.extend(merge(artists));
    }
}

fn from_item(item: &QueueItem) -> Download {
    let lower = |text: &Option<String>| text.as_deref().unwrap_or_default().to_lowercase();
    let (status, tracked, state) = (
        lower(&item.status),
        lower(&item.tracked_download_status),
        lower(&item.tracked_download_state),
    );
    let progress = if item.size > 0.0 {
        (1.0 - item.sizeleft / item.size).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let bad = tracked == "warning"
        || tracked == "error"
        || matches!(
            state.as_str(),
            "importblocked" | "importfailed" | "downloadfailed" | "downloadfailedpending"
        )
        || status == "warning"
        || status == "failed";
    let kind = if bad {
        State::Warning
    } else if state.starts_with("import") {
        State::Importing
    } else if matches!(status.as_str(), "queued" | "paused" | "delay" | "pending")
        || progress == 0.0
    {
        State::Queued
    } else {
        State::Downloading
    };
    let message = bad.then(|| message(item)).flatten();
    Download {
        progress: if kind == State::Importing {
            1.0
        } else {
            progress
        },
        time_left: item.timeleft.as_deref().map(readable),
        state: kind,
        message,
    }
}

fn message(item: &QueueItem) -> Option<String> {
    if let Some(error) = item.error_message.as_ref().filter(|text| !text.is_empty()) {
        return Some(error.clone());
    }
    let messages: Vec<String> = item
        .status_messages
        .iter()
        .flatten()
        .flat_map(|status| status.messages.iter().flatten().cloned())
        .collect();
    (!messages.is_empty()).then(|| messages.join(" "))
}

/// `1.02:03:04` or `00:12:34.5` as `26h 3m` or `12m`.
fn readable(span: &str) -> String {
    let (days, clock) = match span.split_once('.') {
        Some((days, rest)) if rest.contains(':') && !days.contains(':') => (days, rest),
        _ => ("0", span),
    };
    let mut parts = clock.split(':');
    let mut next = || -> u64 {
        let part = parts.next().unwrap_or("0");
        part.split('.').next().unwrap_or("0").parse().unwrap_or(0)
    };
    let hours = next() + days.parse::<u64>().unwrap_or(0) * 24;
    let minutes = next();
    let seconds = next();
    match (hours, minutes) {
        (0, 0) => format!("{seconds}s"),
        (0, minutes) => format!("{minutes}m"),
        (hours, minutes) => format!("{hours}h {minutes}m"),
    }
}

/// Several downloads of one artist or album: the least advanced state shows.
fn combine(list: &[(Download, f64)]) -> Download {
    let total: f64 = list.iter().map(|(_, weight)| weight).sum();
    let progress = list
        .iter()
        .map(|(download, weight)| download.progress * weight)
        .sum::<f64>()
        / total;
    let rank = |state: State| match state {
        State::Warning => 0,
        State::Downloading => 1,
        State::Queued => 2,
        State::Importing => 3,
    };
    let first = list
        .iter()
        .map(|(download, _)| download)
        .min_by_key(|download| rank(download.state))
        .expect("a list is never empty");
    Download {
        progress,
        time_left: first.time_left.clone(),
        state: first.state,
        message: list
            .iter()
            .find_map(|(download, _)| download.message.clone()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(state: &str) -> QueueItem {
        QueueItem {
            size: 100.0,
            sizeleft: 50.0,
            status: Some("completed".into()),
            tracked_download_state: Some(state.into()),
            ..QueueItem::default()
        }
    }

    #[test]
    fn reads_the_states_lidarr_sends() {
        // Lidarr's TrackedDownloadState, camel cased
        for state in [
            "importBlocked",
            "importFailed",
            "downloadFailed",
            "downloadFailedPending",
        ] {
            assert_eq!(from_item(&item(state)).state, State::Warning, "{state}");
        }
        for state in ["importPending", "importing"] {
            assert_eq!(from_item(&item(state)).state, State::Importing, "{state}");
        }
        assert_eq!(from_item(&item("downloading")).state, State::Downloading);
    }

    #[test]
    fn shows_time_left_in_words() {
        assert_eq!(readable("00:12:34"), "12m");
        assert_eq!(readable("1.02:03:04"), "26h 3m");
        assert_eq!(readable("00:00:09.5"), "9s");
    }
}
