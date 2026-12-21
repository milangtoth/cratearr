//! HTTP client policy shared by every external client (docs/03-architecture.md §3).
//! Rate limiting per provider and the circuit breaker come with the metadata
//! providers in M2.

use std::time::Duration;

use reqwest::{RequestBuilder, Response, StatusCode, header::RETRY_AFTER};

const USER_AGENT: &str = concat!(
    "Cratearr/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/milangtoth/cratearr)"
);
const MAX_RETRIES: u32 = 2;
const BACKOFF_BASE: Duration = Duration::from_millis(250);
const BACKOFF_CAP: Duration = Duration::from_secs(8);

/// Which failures may be sent again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Retry {
    /// Connection errors, 429 and 502/503/504. Only for requests that are safe to repeat.
    Idempotent,
    /// Only when no connection was made, so the server never saw the request.
    ConnectOnly,
    /// Fail at once, e.g. for a connection test someone is waiting on.
    Never,
}

/// Redirects are not followed: they could carry an API key or a password to
/// another host.
pub fn client() -> reqwest::Result<reqwest::Client> {
    reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(20))
        .redirect(reqwest::redirect::Policy::none())
        .build()
}

pub async fn send(mut request: RequestBuilder, retry: Retry) -> reqwest::Result<Response> {
    for attempt in 0..MAX_RETRIES {
        // `None` means a streaming body, which cannot be repeated.
        let Some(next) = request.try_clone() else {
            break;
        };
        let result = request.send().await;
        let retry_after = match &result {
            Err(error) if retry != Retry::Never && error.is_connect() => None,
            Ok(response) if retry == Retry::Idempotent && is_transient(response.status()) => {
                retry_after(response)
            }
            _ => return result,
        };
        tokio::time::sleep(retry_after.unwrap_or_else(|| backoff(attempt))).await;
        request = next;
    }
    request.send().await
}

fn is_transient(status: StatusCode) -> bool {
    matches!(status.as_u16(), 429 | 502 | 503 | 504)
}

fn retry_after(response: &Response) -> Option<Duration> {
    let seconds = response.headers().get(RETRY_AFTER)?.to_str().ok()?;
    Some(Duration::from_secs(seconds.parse().ok()?).min(BACKOFF_CAP))
}

/// Exponential backoff with full jitter.
fn backoff(attempt: u32) -> Duration {
    let ceiling = (BACKOFF_BASE * 2_u32.pow(attempt)).min(BACKOFF_CAP);
    let random = getrandom::u32().unwrap_or(u32::MAX);
    ceiling.mul_f64(f64::from(random) / f64::from(u32::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;
    use wiremock::{Mock, MockServer, ResponseTemplate, matchers::any};

    async fn status_after_one_503(retry: Retry) -> u16 {
        let server = MockServer::start().await;
        Mock::given(any())
            .respond_with(ResponseTemplate::new(503))
            .up_to_n_times(1)
            .mount(&server)
            .await;
        Mock::given(any())
            .respond_with(ResponseTemplate::new(200))
            .mount(&server)
            .await;
        let request = client().unwrap().get(server.uri());
        send(request, retry).await.unwrap().status().as_u16()
    }

    #[tokio::test]
    async fn repeats_only_what_the_policy_allows() {
        assert_eq!(status_after_one_503(Retry::Idempotent).await, 200);
        assert_eq!(status_after_one_503(Retry::ConnectOnly).await, 503);
        assert_eq!(status_after_one_503(Retry::Never).await, 503);
    }

    #[tokio::test]
    async fn does_not_follow_redirects() {
        let server = MockServer::start().await;
        Mock::given(any())
            .respond_with(ResponseTemplate::new(307).insert_header("Location", "http://other/"))
            .mount(&server)
            .await;
        let request = client().unwrap().get(server.uri());
        assert_eq!(send(request, Retry::Never).await.unwrap().status(), 307);
    }
}
