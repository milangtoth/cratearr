//! Password sign-in. Meant for the owner, so that an outage of Jellyfin or the
//! OIDC provider cannot lock them out; an admin may allow it for other users.

use std::sync::LazyLock;

use anyhow::anyhow;
use argon2::{
    Argon2,
    password_hash::{PasswordHasher, PasswordVerifier, phc::PasswordHash},
};
use axum::{Json, extract::State, http::HeaderMap, response::Response};
use serde::Deserialize;
use tokio::sync::Semaphore;

use super::{limit::ClientIp, sign_in};
use crate::{
    AppState,
    error::{ApiError, ApiResult},
    users::{OWNER_ID, User},
};

const MIN_PASSWORD_LENGTH: usize = 8;

/// Each hash takes about 19 MiB, so cap how many run at once.
static HASHING: Semaphore = Semaphore::const_new(4);

/// Checked when there is no such user, so that both cases take equally long.
static DUMMY_HASH: LazyLock<String> =
    LazyLock::new(|| hash("not a real password").expect("hashing works"));

fn hash(password: &str) -> anyhow::Result<String> {
    Argon2::default()
        .hash_password(password.as_bytes())
        .map(|hash| hash.to_string())
        .map_err(|error| anyhow!("hashing failed: {error}"))
}

pub async fn hash_password(password: String) -> ApiResult<String> {
    if password.chars().count() < MIN_PASSWORD_LENGTH {
        return Err(ApiError::bad_request(
            "Password must be at least 8 characters.",
        ));
    }
    let _permit = HASHING.acquire().await.map_err(anyhow::Error::from)?;
    let hash = tokio::task::spawn_blocking(move || hash(&password)).await;
    Ok(hash.map_err(anyhow::Error::from)??)
}

pub async fn verify_password(password: String, hash: Option<String>) -> ApiResult<bool> {
    let _permit = HASHING.acquire().await.map_err(anyhow::Error::from)?;
    let matches = tokio::task::spawn_blocking(move || {
        let known = hash.is_some();
        let hash = hash.unwrap_or_else(|| DUMMY_HASH.clone());
        let hash = PasswordHash::new(&hash).map_err(|error| anyhow!("invalid hash: {error}"))?;
        let matches = Argon2::default().verify_password(password.as_bytes(), &hash);
        anyhow::Ok(matches.is_ok() && known)
    })
    .await
    .map_err(anyhow::Error::from)??;
    Ok(matches)
}

#[derive(Deserialize)]
pub struct Credentials {
    email: String,
    password: String,
}

pub async fn login(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    headers: HeaderMap,
    Json(body): Json<Credentials>,
) -> ApiResult<Response> {
    let email = body.email.trim();
    state.limiter.attempt(&ip, email)?;

    let local_login = state.settings.main().await.local_login;
    let user: Option<User> = sqlx::query_as("SELECT * FROM user WHERE email = ?")
        .bind(email)
        .fetch_optional(&state.db)
        .await?;
    let user = user.filter(|user| local_login || user.id == OWNER_ID);
    let hash = user.as_ref().and_then(|user| user.password_hash.clone());
    let matches = verify_password(body.password, hash).await?;
    let Some(user) = user.filter(|_| matches) else {
        tracing::warn!(ip, "failed password sign-in");
        return Err(ApiError::forbidden("Access denied."));
    };
    state.limiter.succeeded(&ip, email);
    sign_in(&state, &headers, &user).await
}
