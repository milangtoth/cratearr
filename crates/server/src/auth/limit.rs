//! Slows down password guessing: a limit per account and address, and a wider
//! one per address.

use std::{
    collections::HashMap,
    convert::Infallible,
    net::SocketAddr,
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

use axum::{
    extract::{ConnectInfo, FromRequestParts},
    http::{StatusCode, request::Parts},
};

use crate::{
    AppState,
    error::{ApiError, ApiResult},
};

const WINDOW: Duration = Duration::from_secs(15 * 60);
const MAX_PER_ACCOUNT: u32 = 10;
const MAX_PER_ADDRESS: u32 = 50;
/// Keeps made-up account names from filling the memory.
const MAX_KEYS: usize = 10_000;

/// The client's IP address, for rate limiting and the log.
pub struct ClientIp(pub String);

impl FromRequestParts<AppState> for ClientIp {
    type Rejection = Infallible;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Infallible> {
        // Only the last entry was added by our proxy; clients can send the others.
        let forwarded = parts
            .headers
            .get_all("x-forwarded-for")
            .iter()
            .next_back()
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.rsplit(',').next())
            .filter(|_| state.trust_proxy);
        let peer = parts.extensions.get::<ConnectInfo<SocketAddr>>();
        Ok(Self(match (forwarded, peer) {
            (Some(address), _) => address.trim().to_owned(),
            (None, Some(ConnectInfo(address))) => address.ip().to_string(),
            (None, None) => "unknown".into(),
        }))
    }
}

#[derive(Default)]
pub struct Limiter(Mutex<HashMap<String, (u32, Instant)>>);

impl Limiter {
    fn keys(ip: &str, account: &str) -> [(String, u32); 2] {
        [
            (format!("{ip} {}", account.to_lowercase()), MAX_PER_ACCOUNT),
            (ip.to_owned(), MAX_PER_ADDRESS),
        ]
    }

    /// Counts an attempt before it is checked, so parallel guesses count too.
    pub fn attempt(&self, ip: &str, account: &str) -> ApiResult<()> {
        let mut attempts = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if attempts.len() >= MAX_KEYS {
            attempts.retain(|_, (_, start)| start.elapsed() < WINDOW);
        }
        for (key, max) in Self::keys(ip, account) {
            let (count, start) = attempts.entry(key).or_insert((0, Instant::now()));
            if start.elapsed() >= WINDOW {
                (*count, *start) = (0, Instant::now());
            }
            if *count >= max {
                tracing::warn!(ip, "too many sign-in attempts");
                return Err(ApiError::new(
                    StatusCode::TOO_MANY_REQUESTS,
                    "Too many attempts. Try again in 15 minutes.",
                ));
            }
            *count += 1;
        }
        Ok(())
    }

    /// Successful sign-ins do not count.
    pub fn succeeded(&self, ip: &str, account: &str) {
        let mut attempts = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let [(account, _), (address, _)] = Self::keys(ip, account);
        attempts.remove(&account);
        if let Some((count, _)) = attempts.get_mut(&address) {
            *count = count.saturating_sub(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_accounts_and_addresses() {
        let limiter = Limiter::default();
        for _ in 0..MAX_PER_ACCOUNT {
            limiter.attempt("1.1.1.1", "Admin").unwrap();
        }
        assert!(limiter.attempt("1.1.1.1", "admin").is_err());
        limiter.attempt("2.2.2.2", "admin").unwrap();

        for n in MAX_PER_ACCOUNT..MAX_PER_ADDRESS {
            limiter.attempt("1.1.1.1", &format!("user{n}")).unwrap();
        }
        assert!(limiter.attempt("1.1.1.1", "someone").is_err());
    }

    #[test]
    fn success_clears_the_count() {
        let limiter = Limiter::default();
        for _ in 0..200 {
            limiter.attempt("1.1.1.1", "admin").unwrap();
            limiter.succeeded("1.1.1.1", "admin");
        }
    }
}
