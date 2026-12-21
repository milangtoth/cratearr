//! HTTP client policy shared by every external client (docs/03-architecture.md §3).

use std::{
    sync::{Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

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

/// Rate limit and circuit breaker of one external service.
///
/// Call [`Guard::acquire`] before a request and [`Guard::record`] after it.
pub struct Guard {
    burst: f64,
    per_second: f64,
    state: Mutex<GuardState>,
}

struct GuardState {
    /// Below zero, callers are waiting for their turn.
    tokens: f64,
    refilled: Instant,
    failures: u32,
    open_until: Option<Instant>,
}

/// The service failed too often, or its rate limit leaves no room soon.
#[derive(Debug, PartialEq, Eq)]
pub struct Blocked;

const FAILURES_TO_OPEN: u32 = 5;
const OPEN_FOR: Duration = Duration::from_secs(60);
/// Someone is waiting for the answer, so a longer queue is a failure.
const MAX_WAIT_SECS: f64 = 5.0;

impl Guard {
    /// Allows `burst` requests at once and `per_second` in the long run.
    pub fn new(burst: u32, per_second: f64) -> Self {
        Self {
            burst: f64::from(burst),
            per_second,
            state: Mutex::new(GuardState {
                tokens: f64::from(burst),
                refilled: Instant::now(),
                failures: 0,
                open_until: None,
            }),
        }
    }

    fn state(&self) -> MutexGuard<'_, GuardState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits for the rate limit.
    pub async fn acquire(&self) -> Result<(), Blocked> {
        let wait = {
            let mut state = self.state();
            let now = Instant::now();
            if state.open_until.is_some_and(|until| now < until) {
                return Err(Blocked);
            }
            let refill = now.duration_since(state.refilled).as_secs_f64() * self.per_second;
            state.tokens = (state.tokens + refill).min(self.burst);
            state.refilled = now;
            let wait = (1.0 - state.tokens).max(0.0) / self.per_second;
            if wait > MAX_WAIT_SECS {
                return Err(Blocked);
            }
            state.tokens -= 1.0;
            wait
        };
        tokio::time::sleep(Duration::from_secs_f64(wait)).await;
        Ok(())
    }

    /// `ok` means the service answered properly; "not found" is a proper answer.
    pub fn record(&self, ok: bool) {
        let mut state = self.state();
        if ok {
            state.failures = 0;
            state.open_until = None;
            return;
        }
        // The count stays high while open, so one failure after the pause opens it again.
        state.failures += 1;
        if state.failures >= FAILURES_TO_OPEN {
            state.open_until = Some(Instant::now() + OPEN_FOR);
        }
    }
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

    #[tokio::test]
    async fn guard_opens_after_repeated_failures_only() {
        let guard = Guard::new(10, 10.0);
        for _ in 0..FAILURES_TO_OPEN - 1 {
            guard.record(false);
        }
        assert_eq!(guard.acquire().await, Ok(()));
        guard.record(true);
        for _ in 0..FAILURES_TO_OPEN {
            assert_eq!(guard.acquire().await, Ok(()));
            guard.record(false);
        }
        assert_eq!(guard.acquire().await, Err(Blocked));
    }

    #[tokio::test]
    async fn guard_spreads_requests_and_refuses_a_long_queue() {
        let guard = Guard::new(2, 20.0);
        let start = Instant::now();
        for _ in 0..4 {
            guard.acquire().await.unwrap();
        }
        assert!(start.elapsed() >= Duration::from_millis(90));

        let slow = Guard::new(1, 0.1);
        slow.acquire().await.unwrap();
        assert_eq!(slow.acquire().await, Err(Blocked));
    }
}
