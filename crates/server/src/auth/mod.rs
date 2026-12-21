//! Sessions, the API key, and the extractors that guard routes.

pub mod jellyfin;
pub mod limit;
pub mod local;
pub mod oidc;

use axum::{
    Json, Router,
    extract::{FromRequestParts, Request, State},
    http::{HeaderMap, HeaderValue, Method, StatusCode, header, request::Parts},
    middleware::Next,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use cratearr_core::Permission;
use hmac::{Hmac, Mac};
use serde_json::{Value, json};
use sha2::Sha256;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::{
    AppState,
    error::{ApiError, ApiResult},
    users::{OWNER_ID, User},
};

const COOKIE: &str = "cratearr.sid";
const SESSION_SECS: i64 = 30 * 24 * 60 * 60;
/// Renewing at most daily keeps reads from becoming writes.
const RENEW_AFTER_SECS: i64 = 24 * 60 * 60;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/auth/me", get(me))
        .route("/auth/local", post(local::login))
        .route("/auth/jellyfin", post(jellyfin::login))
        .route("/auth/oidc/login", get(oidc::login))
        .route("/auth/oidc/callback", get(oidc::callback))
        .route("/auth/logout", post(logout))
}

/// 256 random bits, hex encoded.
pub fn random_token() -> String {
    let mut bytes = [0_u8; 32];
    getrandom::fill(&mut bytes).expect("the operating system provides randomness");
    hex::encode(bytes)
}

/// Unix seconds
pub fn now() -> i64 {
    let elapsed = SystemTime::now().duration_since(UNIX_EPOCH);
    elapsed.map_or(0, |elapsed| elapsed.as_secs().cast_signed())
}

/// The database holds only this, so a stolen backup contains no usable session.
async fn session_id(state: &AppState, token: &str) -> String {
    let secret = state.settings.session_secret().await;
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("any key length works");
    mac.update(token.as_bytes());
    hex::encode(mac.finalize().into_bytes())
}

/// Starts a session and returns its cookie.
pub async fn start_session(
    state: &AppState,
    headers: &HeaderMap,
    user: &User,
) -> ApiResult<HeaderValue> {
    let token = random_token();
    sqlx::query("DELETE FROM session WHERE expires_at <= ?")
        .bind(now())
        .execute(&state.db)
        .await?;
    sqlx::query("INSERT INTO session (id, user_id, expires_at, created_at) VALUES (?, ?, ?, ?)")
        .bind(session_id(state, &token).await)
        .bind(user.id)
        .bind(now() + SESSION_SECS)
        .bind(now())
        .execute(&state.db)
        .await?;
    tracing::info!(user = user.id, "signed in");
    Ok(cookie(headers, COOKIE, &token, "/", SESSION_SECS))
}

/// Ends all sessions of a user, e.g. after a password change.
pub async fn end_sessions(state: &AppState, user_id: i64) -> ApiResult<()> {
    sqlx::query("DELETE FROM session WHERE user_id = ?")
        .bind(user_id)
        .execute(&state.db)
        .await?;
    Ok(())
}

fn cookie(headers: &HeaderMap, name: &str, value: &str, path: &str, max_age: i64) -> HeaderValue {
    // Set by the TLS proxy. Plain HTTP on localhost must keep working, so that the
    // owner can get in when the proxy is down. A forged header only affects the sender.
    let https = headers
        .get("x-forwarded-proto")
        .is_some_and(|proto| proto.as_bytes().eq_ignore_ascii_case(b"https"));
    let secure = if https { "; Secure" } else { "" };
    format!("{name}={value}; Path={path}; Max-Age={max_age}; HttpOnly; SameSite=Lax{secure}")
        .parse()
        .expect("cookie values are hex or URL-safe")
}

fn read_cookie<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .find_map(|pair| {
            let (key, value) = pair.trim().split_once('=')?;
            (key == name).then_some(value)
        })
}

/// Rejects cross-site writes and puts the signed-in [`User`] into the request.
pub async fn authenticate(
    State(state): State<AppState>,
    mut request: Request,
    next: Next,
) -> Response {
    if is_cross_site_write(request.method(), request.headers()) {
        return ApiError::forbidden("Cross-site request blocked.").into_response();
    }
    let user = match find_user(&state, request.headers()).await {
        Ok(user) => user,
        Err(error) => return error.into_response(),
    };
    let mut renewed = None;
    if let Some((user, cookie)) = user {
        request.extensions_mut().insert(user);
        renewed = cookie;
    }
    let mut response = next.run(request).await;
    // Not when the handler set the cookie itself (sign-in, sign-out)
    if let Some(cookie) = renewed
        && !response.headers().contains_key(header::SET_COOKIE)
    {
        response.headers_mut().insert(header::SET_COOKIE, cookie);
    }
    response
}

/// `SameSite=Lax` stops other sites but not other subdomains, such as another
/// self-hosted app, so check where the request comes from as well.
fn is_cross_site_write(method: &Method, headers: &HeaderMap) -> bool {
    if matches!(*method, Method::GET | Method::HEAD | Method::OPTIONS) {
        return false;
    }
    if let Some(site) = headers.get("sec-fetch-site") {
        return site != "same-origin" && site != "none";
    }
    // Browsers leave out Sec-Fetch-Site on plain HTTP.
    let Some(origin) = headers.get(header::ORIGIN) else {
        return false;
    };
    let origin = origin
        .to_str()
        .ok()
        .and_then(|origin| origin.split_once("://"));
    let host = headers
        .get(header::HOST)
        .and_then(|host| host.to_str().ok());
    origin.map(|(_, host)| host) != host
}

async fn find_user(
    state: &AppState,
    headers: &HeaderMap,
) -> ApiResult<Option<(User, Option<HeaderValue>)>> {
    if let Some(key) = headers.get("x-api-key") {
        let expected = state.settings.api_key().await;
        // Comparing hashes hides how much of the key matched.
        if session_id(state, key.to_str().unwrap_or_default()).await
            != session_id(state, &expected).await
        {
            return Ok(None);
        }
        let id = match headers.get("x-api-user") {
            Some(id) => id.to_str().ok().and_then(|id| id.parse().ok()).unwrap_or(0),
            None => OWNER_ID,
        };
        return Ok(User::find(&state.db, id).await?.map(|user| (user, None)));
    }

    let Some(token) = read_cookie(headers, COOKIE) else {
        return Ok(None);
    };
    let id = session_id(state, token).await;
    let session: Option<(i64, i64)> =
        sqlx::query_as("SELECT user_id, expires_at FROM session WHERE id = ? AND expires_at > ?")
            .bind(&id)
            .bind(now())
            .fetch_optional(&state.db)
            .await?;
    let Some((user_id, expires_at)) = session else {
        return Ok(None);
    };
    let mut renewed = None;
    if expires_at < now() + SESSION_SECS - RENEW_AFTER_SECS {
        sqlx::query("UPDATE session SET expires_at = ? WHERE id = ?")
            .bind(now() + SESSION_SECS)
            .bind(&id)
            .execute(&state.db)
            .await?;
        renewed = Some(cookie(headers, COOKIE, token, "/", SESSION_SECS));
    }
    let user = User::find(&state.db, user_id).await?;
    Ok(user.map(|user| (user, renewed)))
}

fn signed_in(parts: &Parts) -> ApiResult<User> {
    let user = parts.extensions.get::<User>().cloned();
    // Seerr answers 403, not 401, and the copied UI relies on it.
    user.ok_or_else(|| ApiError::forbidden("You must be signed in to do this."))
}

fn with_permission(parts: &Parts, permission: Permission) -> ApiResult<User> {
    let user = signed_in(parts)?;
    if user.can(permission) {
        Ok(user)
    } else {
        Err(ApiError::forbidden(
            "You do not have permission to do this.",
        ))
    }
}

/// Any signed-in user.
pub struct SignedIn(pub User);

impl FromRequestParts<AppState> for SignedIn {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, _: &AppState) -> ApiResult<Self> {
        signed_in(parts).map(Self)
    }
}

/// A user with ADMIN.
pub struct Admin;

impl FromRequestParts<AppState> for Admin {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, _: &AppState) -> ApiResult<Self> {
        with_permission(parts, Permission::Admin).map(|_| Self)
    }
}

/// A user with MANAGE_USERS.
pub struct UserManager(pub User);

impl FromRequestParts<AppState> for UserManager {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, _: &AppState) -> ApiResult<Self> {
        with_permission(parts, Permission::ManageUsers).map(Self)
    }
}

async fn me(SignedIn(user): SignedIn) -> Json<Value> {
    Json(user.to_view(true))
}

async fn logout(State(state): State<AppState>, headers: HeaderMap) -> ApiResult<Response> {
    if let Some(token) = read_cookie(&headers, COOKIE) {
        sqlx::query("DELETE FROM session WHERE id = ?")
            .bind(session_id(&state, token).await)
            .execute(&state.db)
            .await?;
    }
    let cookie = cookie(&headers, COOKIE, "", "/", 0);
    Ok((
        [(header::SET_COOKIE, cookie)],
        Json(json!({"status": "ok"})),
    )
        .into_response())
}

/// The response to a successful sign-in with a form.
pub async fn sign_in(state: &AppState, headers: &HeaderMap, user: &User) -> ApiResult<Response> {
    let cookie = start_session(state, headers, user).await?;
    Ok(([(header::SET_COOKIE, cookie)], Json(user.to_view(true))).into_response())
}

/// Someone signed in with Jellyfin or OIDC but may not get an account.
pub fn sign_up_closed() -> ApiError {
    ApiError::new(StatusCode::FORBIDDEN, "NEW_USERS_DISABLED")
}
