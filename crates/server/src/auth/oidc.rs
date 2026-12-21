//! Sign-in with an OpenID Connect provider such as Authentik: authorization code
//! flow with PKCE. Accounts are matched on issuer and subject only. An email
//! address is not proof of identity, because some providers let users edit it.

use std::{
    collections::HashMap,
    pin::Pin,
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

use anyhow::{Context, anyhow, ensure};
use axum::{
    extract::{Query, State},
    http::{HeaderMap, HeaderValue, header},
    response::{AppendHeaders, IntoResponse, Redirect, Response},
};
use cratearr_core::http::{self, Retry};
use openidconnect::{
    AccessTokenHash, AsyncHttpClient, AuthorizationCode, ClientId, ClientSecret, CsrfToken,
    EndpointMaybeSet, EndpointNotSet, EndpointSet, HttpRequest, HttpResponse, IssuerUrl, Nonce,
    OAuth2TokenResponse, PkceCodeChallenge, PkceCodeVerifier, RedirectUrl, Scope, TokenResponse,
    core::{CoreAuthenticationFlow, CoreClient, CoreProviderMetadata},
};
use serde::Deserialize;

use super::{cookie, read_cookie, sign_up_closed, start_session};
use crate::{
    AppState,
    error::{ApiError, ApiResult},
    settings::LoginSettings,
    users::{User, UserType},
};

const CALLBACK: &str = "/api/v1/auth/oidc/callback";
const STATE_COOKIE: &str = "cratearr.oidc";
const LOGIN_SECS: u32 = 10 * 60;
const MAX_PENDING: usize = 1_000;

type Client = CoreClient<
    EndpointSet,
    EndpointNotSet,
    EndpointNotSet,
    EndpointNotSet,
    EndpointMaybeSet,
    EndpointMaybeSet,
>;

struct Pending {
    nonce: Nonce,
    verifier: PkceCodeVerifier,
    started: Instant,
}

/// Sign-ins waiting for the provider to send the browser back, by `state`.
#[derive(Default)]
pub struct PendingLogins(Mutex<HashMap<String, Pending>>);

impl PendingLogins {
    fn add(&self, state: String, pending: Pending) {
        let mut logins = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        logins.retain(|_, login| !login.expired());
        if logins.len() >= MAX_PENDING {
            let oldest = logins.iter().min_by_key(|(_, login)| login.started);
            if let Some(oldest) = oldest.map(|(state, _)| state.clone()) {
                logins.remove(&oldest);
            }
        }
        logins.insert(state, pending);
    }

    /// Each one can be used once.
    fn take(&self, state: &str) -> Option<Pending> {
        let mut logins = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        logins.remove(state).filter(|login| !login.expired())
    }
}

impl Pending {
    fn expired(&self) -> bool {
        self.started.elapsed() > Duration::from_secs(LOGIN_SECS.into())
    }
}

/// Lets the OIDC library use our client and its retry policy.
struct Transport<'a>(&'a reqwest::Client);

impl<'c> AsyncHttpClient<'c> for Transport<'_> {
    type Error = SendError;
    type Future = Pin<Box<dyn Future<Output = Result<HttpResponse, SendError>> + Send + 'c>>;

    fn call(&'c self, request: HttpRequest) -> Self::Future {
        Box::pin(send(self.0, request))
    }
}

async fn send(client: &reqwest::Client, request: HttpRequest) -> Result<HttpResponse, SendError> {
    // Only discovery and the key set are safe to repeat; a code works once.
    let retry = if request.method().is_safe() {
        Retry::Idempotent
    } else {
        Retry::ConnectOnly
    };
    let request = reqwest::Request::try_from(request)?;
    let request = reqwest::RequestBuilder::from_parts(client.clone(), request);
    let response = http::send(request, retry).await?;
    let mut converted = HttpResponse::new(Vec::new());
    *converted.status_mut() = response.status();
    *converted.headers_mut() = response.headers().clone();
    *converted.body_mut() = response.bytes().await?.into();
    Ok(converted)
}

#[derive(Debug, thiserror::Error)]
#[error(transparent)]
struct SendError(#[from] reqwest::Error);

async fn discover(state: &AppState, issuer: &str) -> anyhow::Result<CoreProviderMetadata> {
    CoreProviderMetadata::discover_async(
        IssuerUrl::new(issuer.to_owned())?,
        &Transport(&state.http),
    )
    .await
    .context("reading the provider's discovery document failed")
}

async fn client(state: &AppState, login: &LoginSettings) -> anyhow::Result<Client> {
    // The first account must be the owner's.
    ensure!(state.settings.initialized().await, "setup is not finished");
    let application_url = state.settings.main().await.application_url;
    ensure!(
        !application_url.is_empty(),
        "the application URL is not set"
    );
    let metadata = discover(state, &login.oidc_issuer_url).await?;
    let client = CoreClient::from_provider_metadata(
        metadata,
        ClientId::new(login.oidc_client_id.clone()),
        Some(ClientSecret::new(login.oidc_client_secret.clone())),
    );
    Ok(client.set_redirect_uri(RedirectUrl::new(format!("{application_url}{CALLBACK}"))?))
}

/// For the settings page.
pub async fn check_issuer(state: &AppState, issuer: &str) -> ApiResult<()> {
    discover(state, issuer).await.map(|_| ()).map_err(|error| {
        tracing::warn!(error = format!("{error:#}"), "OIDC discovery failed");
        ApiError::bad_request(
            "No OpenID provider answered at this issuer URL. It must match the provider's \
             issuer exactly, including a slash at the end.",
        )
    })
}

/// The user sees a short message on the login page, the log has the details.
fn failed(error: &anyhow::Error) -> Response {
    tracing::warn!(error = format!("{error:#}"), "OIDC sign-in failed");
    Redirect::to("/login?error=oidc").into_response()
}

pub async fn login(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let login = state.settings.login().await;
    if !login.oidc_configured() {
        return failed(&anyhow!("OIDC is not configured"));
    }
    let client = match client(&state, &login).await {
        Ok(client) => client,
        Err(error) => return failed(&error),
    };
    let (challenge, verifier) = PkceCodeChallenge::new_random_sha256();
    let (url, csrf, nonce) = client
        .authorize_url(
            CoreAuthenticationFlow::AuthorizationCode,
            CsrfToken::new_random,
            Nonce::new_random,
        )
        .add_scope(Scope::new("profile".into()))
        .add_scope(Scope::new("email".into()))
        .set_pkce_challenge(challenge)
        .url();
    let pending = Pending {
        nonce,
        verifier,
        started: Instant::now(),
    };
    state.oidc.add(csrf.secret().clone(), pending);
    let cookie = state_cookie(&headers, csrf.secret(), LOGIN_SECS.into());
    ([(header::SET_COOKIE, cookie)], Redirect::to(url.as_str())).into_response()
}

fn state_cookie(headers: &HeaderMap, value: &str, max_age: i64) -> HeaderValue {
    cookie(headers, STATE_COOKIE, value, CALLBACK, max_age)
}

#[derive(Deserialize)]
pub struct Callback {
    code: Option<String>,
    state: Option<String>,
    error: Option<String>,
}

pub async fn callback(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<Callback>,
) -> Response {
    let user = match finish(&state, &headers, query).await {
        Ok(Some(user)) => user,
        Ok(None) => {
            tracing::warn!("OIDC sign-in by an unknown user while new accounts are off");
            let code = sign_up_closed().message;
            return Redirect::to(&format!("/login?error={code}")).into_response();
        }
        Err(error) => return failed(&error),
    };
    match start_session(&state, &headers, &user).await {
        Ok(session) => {
            let cookies = AppendHeaders([
                (header::SET_COOKIE, session),
                (header::SET_COOKIE, state_cookie(&headers, "", 0)),
            ]);
            (cookies, Redirect::to("/")).into_response()
        }
        Err(error) => error.into_response(),
    }
}

/// `None` means the person has no account and may not get one.
async fn finish(
    state: &AppState,
    headers: &HeaderMap,
    query: Callback,
) -> anyhow::Result<Option<User>> {
    if let Some(error) = query.error {
        return Err(anyhow!("the provider answered with {error:?}"));
    }
    let csrf = query.state.context("the state parameter is missing")?;
    // Without this check, someone could sign a victim in to the attacker's account.
    ensure!(
        read_cookie(headers, STATE_COOKIE) == Some(csrf.as_str()),
        "the sign-in was started in another browser"
    );
    let pending = state.oidc.take(&csrf).context("the sign-in has expired")?;
    let code = query.code.context("the code parameter is missing")?;

    let login = state.settings.login().await;
    ensure!(login.oidc_configured(), "OIDC is not configured");
    let client = client(state, &login).await?;
    let tokens = client
        .exchange_code(AuthorizationCode::new(code))?
        .set_pkce_verifier(pending.verifier)
        .request_async(&Transport(&state.http))
        .await
        .context("exchanging the code failed")?;
    let id_token = tokens.id_token().context("the provider sent no ID token")?;
    let verifier = client.id_token_verifier();
    let claims = id_token
        .claims(&verifier, &pending.nonce)
        .context("the ID token is not valid")?;
    if let Some(expected) = claims.access_token_hash() {
        let actual = AccessTokenHash::from_token(
            tokens.access_token(),
            id_token.signing_alg()?,
            id_token.signing_key(&verifier)?,
        )?;
        ensure!(actual == *expected, "the access token was replaced");
    }

    let issuer = claims.issuer().as_str();
    let subject = claims.subject().as_str();
    let known: Option<User> =
        sqlx::query_as("SELECT * FROM user WHERE oidc_issuer = ? AND oidc_subject = ?")
            .bind(issuer)
            .bind(subject)
            .fetch_optional(&state.db)
            .await?;
    let main = state.settings.main().await;
    if known.is_some() || !main.new_plex_login {
        return Ok(known);
    }

    let name = claims
        .name()
        .and_then(|name| name.get(None))
        .map(|name| name.as_str())
        .or_else(|| claims.preferred_username().map(|name| name.as_str()));
    let email = claims
        .email()
        .filter(|_| claims.email_verified() == Some(true))
        .map(|email| email.as_str());
    // Leave the email out if another account has it; never join the two.
    let user = sqlx::query_as(
        "INSERT INTO user (user_type, permissions, oidc_issuer, oidc_subject, username, email)
         VALUES (?1, ?2, ?3, ?4, ?5,
           CASE WHEN EXISTS (SELECT 1 FROM user WHERE email = ?6) THEN NULL ELSE ?6 END)
         ON CONFLICT (oidc_issuer, oidc_subject) WHERE oidc_subject IS NOT NULL
           DO UPDATE SET oidc_subject = excluded.oidc_subject
         RETURNING *",
    )
    .bind(UserType::Oidc as i64)
    .bind(main.default_permissions)
    .bind(issuer)
    .bind(subject)
    .bind(name)
    .bind(email)
    .fetch_one(&state.db)
    .await?;
    Ok(Some(user))
}
