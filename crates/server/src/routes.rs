//! `/api/v1` router. Paths and response shapes follow Seerr's API
//! (seerr-api.yml) so copied frontend components need minimal changes.

use axum::{Json, Router, extract::State, http::StatusCode, routing::get};
use serde::Serialize;
use utoipa::{OpenApi, ToSchema};

use crate::{
    AppState, admin, auth, discover, error::ApiResult, fallback, music, requests, setup, sliders,
    users, webhook,
};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Set at build time; must match the frontend's `COMMIT_TAG` (StatusChecker compares them).
const COMMIT: &str = match option_env!("CRATEARR_COMMIT") {
    Some(commit) => commit,
    None => "local",
};

#[derive(OpenApi)]
#[openapi(
    info(
        title = "Cratearr API",
        description = "Seerr-style request manager for Lidarr"
    ),
    paths(status, public_settings),
    components(schemas(StatusResponse, PublicSettingsResponse))
)]
pub struct ApiDoc;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/status", get(status))
        .route("/settings/public", get(public_settings))
        .merge(auth::router())
        .merge(setup::router())
        .merge(users::router())
        .merge(music::router())
        .merge(discover::router())
        .merge(sliders::router())
        .merge(requests::router())
        .merge(admin::router())
        .merge(fallback::router())
        .merge(webhook::router())
        .route("/openapi.json", get(|| async { Json(ApiDoc::openapi()) }))
}

/// Unauthenticated probes, mounted at the root.
pub fn probes() -> Router<AppState> {
    Router::new()
        .route("/healthz", get(healthz))
        .route("/version", get(version))
}

async fn healthz(State(state): State<AppState>) -> (StatusCode, &'static str) {
    match sqlx::query("SELECT 1").execute(&state.db).await {
        Ok(_) => (StatusCode::OK, "ok"),
        Err(error) => {
            tracing::error!(%error, "health check failed");
            (StatusCode::SERVICE_UNAVAILABLE, "database unavailable")
        }
    }
}

#[derive(Serialize)]
struct Version {
    version: &'static str,
    commit: &'static str,
}

async fn version() -> Json<Version> {
    Json(Version {
        version: VERSION,
        commit: COMMIT,
    })
}

/// Seerr `StatusResponse`.
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct StatusResponse {
    version: &'static str,
    commit_tag: &'static str,
    update_available: bool,
    commits_behind: u32,
    restart_required: bool,
}

#[utoipa::path(get, path = "/api/v1/status", tag = "public",
    responses((status = 200, body = StatusResponse)))]
pub async fn status() -> Json<StatusResponse> {
    Json(StatusResponse {
        version: VERSION,
        commit_tag: COMMIT,
        update_available: false,
        commits_behind: 0,
        restart_required: false,
    })
}

/// Subset of Seerr's `PublicSettingsResponse`. Field names are kept
/// (e.g. `movie4kEnabled`) until the frontend migrates to generated types.
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PublicSettingsResponse {
    initialized: bool,
    /// Whether setup already has its first user.
    owner_created: bool,
    application_title: String,
    application_url: String,
    hide_available: bool,
    hide_blocklisted: bool,
    hide_requested: bool,
    local_login: bool,
    media_server_login: bool,
    oidc_login: bool,
    /// Label of the OIDC sign-in button; may be empty.
    oidc_name: String,
    #[serde(rename = "movie4kEnabled")]
    secondary_album_enabled: bool,
    #[serde(rename = "series4kEnabled")]
    secondary_artist_enabled: bool,
    discover_region: String,
    streaming_region: String,
    original_language: String,
    /// Seerr `MediaServerType`: `JELLYFIN` = 2, `NOT_CONFIGURED` = 4.
    media_server_type: u8,
    partial_requests_enabled: bool,
    enable_special_episodes: bool,
    cache_images: bool,
    vapid_public: String,
    enable_push_registration: bool,
    locale: String,
    email_enabled: bool,
    new_plex_login: bool,
    youtube_url: String,
    version_check: bool,
    plex_client_identifier: String,
    /// The fallback is on and its programs and folders work.
    fallback_enabled: bool,
    /// There is a Last.fm key, so its sliders work.
    lastfm_enabled: bool,
}

#[utoipa::path(get, path = "/api/v1/settings/public", tag = "public",
    responses((status = 200, body = PublicSettingsResponse)))]
pub async fn public_settings(
    State(state): State<AppState>,
) -> ApiResult<Json<PublicSettingsResponse>> {
    let main = state.settings.main().await;
    let login = state.settings.login().await;
    let lidarr = state.settings.lidarr().await;
    let secondary = lidarr.iter().any(|instance| instance.is_secondary);
    let jellyfin = !login.jellyfin_url.is_empty();
    Ok(Json(PublicSettingsResponse {
        initialized: state.settings.initialized().await,
        owner_created: state.has_owner().await?,
        oidc_login: login.oidc_configured() && !main.application_url.is_empty(),
        oidc_name: login.oidc_name,
        application_title: main.application_title,
        application_url: main.application_url,
        hide_available: main.hide_available,
        hide_blocklisted: main.hide_blocklisted,
        hide_requested: main.hide_requested,
        local_login: main.local_login,
        media_server_login: main.media_server_login && jellyfin,
        secondary_album_enabled: secondary,
        secondary_artist_enabled: secondary,
        discover_region: main.discover_region,
        streaming_region: main.streaming_region,
        original_language: main.original_language,
        media_server_type: if jellyfin { 2 } else { 4 },
        partial_requests_enabled: main.partial_requests_enabled,
        enable_special_episodes: main.enable_special_episodes,
        cache_images: main.cache_images,
        vapid_public: String::new(),
        enable_push_registration: false,
        locale: main.locale,
        email_enabled: false,
        new_plex_login: main.new_plex_login,
        youtube_url: String::new(),
        version_check: main.version_check,
        plex_client_identifier: String::new(),
        fallback_enabled: fallback::active(&state).await,
        lastfm_enabled: !state.settings.lastfm_api_key().await.is_empty(),
    }))
}
