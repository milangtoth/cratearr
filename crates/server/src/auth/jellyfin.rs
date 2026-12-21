//! Sign-in with a Jellyfin account. The login call is ported from Seerr
//! (https://github.com/seerr-team/seerr), server/api/jellyfin.ts and server/routes/auth.ts
//! Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.
//!
//! Unlike Seerr, this never sets up the server or its first admin, and it keeps
//! neither the password nor Jellyfin's access token.

use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode, header},
    response::Response,
};
use cratearr_core::http::{self, Retry};
use serde::Deserialize;
use serde_json::json;
use sha2::{Digest, Sha256};

use super::{limit::ClientIp, sign_in, sign_up_closed};
use crate::{
    AppState,
    error::{ApiError, ApiResult},
    users::{User, UserType},
};

// `ApiErrorCode` values the UI translates
const INVALID_CREDENTIALS: &str = "INVALID_CREDENTIALS";
const CONNECTION_ERROR: &str = "CONNECTION_ERROR";

#[derive(Deserialize)]
pub struct Credentials {
    username: String,
    password: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct LoginResponse {
    user: Account,
    access_token: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Account {
    id: String,
    name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct PublicInfo {
    server_name: String,
    version: String,
}

fn endpoint(base: &str, path: &str) -> String {
    format!("{}/{path}", base.trim_end_matches('/'))
}

fn unreachable(error: impl std::fmt::Display) -> ApiError {
    tracing::warn!(%error, "Jellyfin did not answer as expected");
    ApiError::new(StatusCode::BAD_GATEWAY, CONNECTION_ERROR)
}

pub async fn login(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    headers: HeaderMap,
    Json(body): Json<Credentials>,
) -> ApiResult<Response> {
    let base = state.settings.login().await.jellyfin_url;
    let main = state.settings.main().await;
    // The first account must be the owner's.
    let open = state.settings.initialized().await && main.media_server_login;
    if base.is_empty() || !open {
        return Err(ApiError::forbidden("Jellyfin sign-in is disabled."));
    }
    let username = body.username.trim();
    // Shares its counters with the password form, hence the prefix
    let account = format!("jellyfin:{username}");
    state.limiter.attempt(&ip, &account)?;

    let user = check_credentials(&state, &base, username, &body.password)
        .await
        .inspect_err(|error| {
            if error.message == INVALID_CREDENTIALS {
                tracing::warn!(ip, "failed Jellyfin sign-in");
            }
        })?;
    state.limiter.succeeded(&ip, &account);

    if main.new_plex_login {
        sqlx::query(
            "INSERT INTO user (user_type, permissions, jellyfin_user_id, jellyfin_username)
             VALUES (?, ?, ?, ?) ON CONFLICT DO NOTHING",
        )
        .bind(UserType::Jellyfin as i64)
        .bind(main.default_permissions)
        .bind(&user.id)
        .bind(&user.name)
        .execute(&state.db)
        .await?;
    }
    let user: Option<User> = sqlx::query_as(
        "UPDATE user SET jellyfin_username = ? WHERE jellyfin_user_id = ? RETURNING *",
    )
    .bind(&user.name)
    .bind(&user.id)
    .fetch_optional(&state.db)
    .await?;
    sign_in(&state, &headers, &user.ok_or_else(sign_up_closed)?).await
}

async fn check_credentials(
    state: &AppState,
    base: &str,
    username: &str,
    password: &str,
) -> ApiResult<Account> {
    // Jellyfin keeps one session per device id, so each user needs their own.
    let device = hex::encode(&Sha256::digest(username.to_lowercase())[..8]);
    let client = format!(
        r#"MediaBrowser Client="Cratearr", Device="Cratearr", DeviceId="cratearr-{device}", Version="{}""#,
        env!("CARGO_PKG_VERSION")
    );
    let request = state
        .http
        .post(endpoint(base, "Users/AuthenticateByName"))
        .header(header::AUTHORIZATION, &client)
        .json(&json!({"Username": username, "Pw": password}));
    // Never repeat a request that Jellyfin may have counted as a failed attempt.
    let response = http::send(request, Retry::ConnectOnly)
        .await
        .map_err(unreachable)?;
    match response.status() {
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
            return Err(ApiError::forbidden(INVALID_CREDENTIALS));
        }
        status if !status.is_success() => return Err(unreachable(status)),
        _ => {}
    }
    let login: LoginResponse = response.json().await.map_err(unreachable)?;

    // We only needed to know who it is, so close the session this opened.
    let request = state.http.post(endpoint(base, "Sessions/Logout")).header(
        header::AUTHORIZATION,
        format!(r#"{client}, Token="{}""#, login.access_token),
    );
    tokio::spawn(async move {
        match http::send(request, Retry::Idempotent).await {
            Ok(response) if response.status().is_success() => {}
            Ok(response) => {
                tracing::warn!(status = %response.status(), "could not close the Jellyfin session");
            }
            Err(error) => tracing::warn!(%error, "could not close the Jellyfin session"),
        }
    });
    Ok(login.user)
}

/// For the settings page: the server's name and version.
pub async fn server_info(state: &AppState, base: &str) -> ApiResult<String> {
    let request = state.http.get(endpoint(base, "System/Info/Public"));
    let response = http::send(request, Retry::Never)
        .await
        .map_err(unreachable)?;
    let info: PublicInfo = response.json().await.map_err(unreachable)?;
    Ok(format!("{} ({})", info.server_name, info.version))
}
