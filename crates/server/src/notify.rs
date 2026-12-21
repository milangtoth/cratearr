//! Push messages to the admin through ntfy. More agents come in M8.

use std::time::Duration;

use reqwest::{StatusCode, Url};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::SqliteConnection;

use crate::{
    AppState,
    config::parse_http_url,
    error::{ApiError, ApiResult},
    jobs,
};

#[derive(Debug, Serialize, Deserialize)]
pub struct Message {
    pub title: String,
    pub text: String,
    /// Page of the UI to open, such as `/requests`
    pub page: String,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("ntfy could not be reached.")]
    Unreachable(#[source] reqwest::Error),
    #[error("ntfy answered with status {0}.")]
    Status(StatusCode),
    #[error("The ntfy address needs a topic, as in https://ntfy.example.com/cratearr.")]
    NoTopic,
}

impl Error {
    pub fn is_temporary(&self) -> bool {
        match self {
            Self::Unreachable(_) => true,
            Self::Status(status) => status.is_server_error() || status.as_u16() == 429,
            Self::NoTopic => false,
        }
    }
}

/// Splits `https://host/topic` into the server and the topic.
pub fn split_topic(url: &str) -> Option<(Url, String)> {
    let mut url = parse_http_url(url).ok()?;
    let path = url.path().trim_end_matches('/').to_owned();
    let (base, topic) = path.rsplit_once('/')?;
    if topic.is_empty() {
        return None;
    }
    let topic = topic.to_owned();
    url.set_path(&format!("{base}/"));
    url.set_query(None);
    Some((url, topic))
}

/// Queues a message, if ntfy is set up.
pub async fn queue(
    state: &AppState,
    conn: &mut SqliteConnection,
    message: &Message,
) -> ApiResult<()> {
    if !state.settings.notifications().await.ntfy_url.is_empty() {
        jobs::queue_push(conn, &json!(message)).await?;
    }
    Ok(())
}

pub async fn send(state: &AppState, message: &Message) -> Result<(), Error> {
    let settings = state.settings.notifications().await;
    if settings.ntfy_url.is_empty() {
        return Ok(());
    }
    send_to(state, &settings.ntfy_url, &settings.ntfy_token, message).await
}

async fn send_to(state: &AppState, url: &str, token: &str, message: &Message) -> Result<(), Error> {
    let (server, topic) = split_topic(url).ok_or(Error::NoTopic)?;
    let mut body = json!({
        "topic": topic,
        "title": message.title,
        "message": message.text,
        "tags": ["musical_note"],
    });
    let application_url = state.settings.main().await.application_url;
    if !application_url.is_empty() {
        body["click"] = json!(format!("{application_url}{}", message.page));
    }
    let mut request = state.http.post(server).json(&body);
    if !token.is_empty() {
        request = request.bearer_auth(token);
    }
    let response = request.timeout(Duration::from_secs(10)).send().await;
    let status = response.map_err(Error::Unreachable)?.status();
    if status.is_success() {
        Ok(())
    } else {
        Err(Error::Status(status))
    }
}

/// For the settings page.
pub async fn test(state: &AppState, url: &str, token: &str) -> ApiResult<()> {
    let message = Message {
        title: "Cratearr".into(),
        text: "Notifications work.".into(),
        page: "/requests".into(),
    };
    send_to(state, url, token, &message)
        .await
        .map_err(|error| ApiError::bad_request(error.to_string()))
}
