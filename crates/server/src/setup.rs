//! First-run setup and the admin's settings API.

use axum::{
    Json, Router,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post, put},
};
use cratearr_core::{Permission, http::Retry};
use cratearr_lidarr::Lidarr;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::{
    AppState,
    auth::{Admin, jellyfin, oidc, sign_in},
    error::{ApiError, ApiResult},
    notify,
    settings::{LidarrInstance, LoginSettings, MetadataSettings, NotificationSettings},
    users::create_owner,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/setup/owner", post(owner))
        .route("/settings/initialize", post(initialize))
        .route("/settings/main", get(main_settings).post(save_main))
        .route("/settings/main/regenerate", post(regenerate_api_key))
        .route("/settings/login", get(login).post(save_login))
        .route("/settings/login/test", post(test_login))
        .route(
            "/settings/notifications/ntfy",
            get(notifications).post(update_notifications),
        )
        .route(
            "/settings/notifications/ntfy/test",
            post(test_notifications),
        )
        .route("/settings/metadata", get(metadata).post(update_metadata))
        .route("/settings/lidarr", get(list_lidarr).post(add_lidarr))
        .route("/settings/lidarr/test", post(test_lidarr))
        .route(
            "/settings/lidarr/{id}",
            put(save_lidarr).delete(delete_lidarr),
        )
}

#[derive(Deserialize)]
struct Owner {
    email: String,
    username: Option<String>,
    password: String,
}

/// Open to anyone, but only until the first user exists.
async fn owner(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<Owner>,
) -> ApiResult<Response> {
    let closed = || ApiError::forbidden("Cratearr already has an owner.");
    if state.has_owner().await? {
        return Err(closed());
    }
    let email = body.email.trim();
    if email.is_empty() {
        return Err(ApiError::bad_request("Enter an email address."));
    }
    let user = create_owner(&state, email, body.username, body.password).await?;
    sign_in(&state, &headers, &user.ok_or_else(closed)?).await
}

async fn initialize(State(state): State<AppState>, _: Admin) -> ApiResult<Json<Value>> {
    state.settings.set_initialized().await?;
    Ok(Json(json!({"initialized": true})))
}

// General -------------------------------------------------------------------

async fn main_settings(State(state): State<AppState>, _: Admin) -> ApiResult<Json<Value>> {
    main_view(&state).await
}

async fn main_view(state: &AppState) -> ApiResult<Json<Value>> {
    let mut view = json!(state.settings.main().await);
    view["apiKey"] = json!(state.settings.api_key().await);
    view["locked"] = json!(state.settings.main_locked());
    Ok(Json(view))
}

async fn save_main(
    State(state): State<AppState>,
    _: Admin,
    Json(changes): Json<Map<String, Value>>,
) -> ApiResult<Json<Value>> {
    let admin = u64::from(Permission::Admin.bits());
    let default = changes.get("defaultPermissions").and_then(Value::as_u64);
    if default.is_some_and(|permissions| permissions & admin != 0) {
        return Err(ApiError::bad_request(
            "New users cannot be admins by default.",
        ));
    }
    state.settings.update_main(changes).await?;
    main_view(&state).await
}

async fn regenerate_api_key(State(state): State<AppState>, _: Admin) -> ApiResult<Json<Value>> {
    state.settings.regenerate_api_key().await?;
    main_view(&state).await
}

// Sign-in methods -----------------------------------------------------------

async fn login(State(state): State<AppState>, _: Admin) -> Json<Value> {
    Json(state.settings.login_view().await)
}

async fn save_login(
    State(state): State<AppState>,
    _: Admin,
    Json(body): Json<LoginSettings>,
) -> ApiResult<Json<Value>> {
    let needs_url = !body.oidc_issuer_url.is_empty();
    if needs_url && state.settings.main().await.application_url.is_empty() {
        return Err(ApiError::bad_request(
            "Set the application URL first. The provider sends people back to it.",
        ));
    }
    state.settings.update_login(body).await?;
    Ok(Json(state.settings.login_view().await))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", default)]
#[derive(Default)]
struct LoginTest {
    jellyfin_url: String,
    oidc_issuer_url: String,
}

/// Answers with the Jellyfin server's name and version, if one was given.
async fn test_login(
    State(state): State<AppState>,
    _: Admin,
    Json(body): Json<LoginTest>,
) -> ApiResult<Json<Value>> {
    let mut jellyfin = None;
    if !body.jellyfin_url.is_empty() {
        let info = jellyfin::server_info(&state, &body.jellyfin_url).await;
        jellyfin = Some(
            info.map_err(|_| ApiError::bad_request("No Jellyfin server answered at this URL."))?,
        );
    }
    if !body.oidc_issuer_url.is_empty() {
        oidc::check_issuer(&state, &body.oidc_issuer_url).await?;
    }
    Ok(Json(json!({"jellyfin": jellyfin})))
}

// Metadata ------------------------------------------------------------------

async fn metadata(State(state): State<AppState>, _: Admin) -> Json<Value> {
    Json(state.settings.metadata_view().await)
}

async fn update_metadata(
    State(state): State<AppState>,
    _: Admin,
    Json(body): Json<MetadataSettings>,
) -> ApiResult<Json<Value>> {
    state.settings.update_metadata(body).await?;
    Ok(Json(state.settings.metadata_view().await))
}

// Notifications -------------------------------------------------------------

async fn notifications(State(state): State<AppState>, _: Admin) -> Json<Value> {
    Json(state.settings.notifications_view().await)
}

async fn update_notifications(
    State(state): State<AppState>,
    _: Admin,
    Json(body): Json<NotificationSettings>,
) -> ApiResult<Json<Value>> {
    state.settings.update_notifications(body).await?;
    Ok(Json(state.settings.notifications_view().await))
}

/// Tries the settings in the form without saving them.
async fn test_notifications(
    State(state): State<AppState>,
    _: Admin,
    Json(body): Json<NotificationSettings>,
) -> ApiResult<StatusCode> {
    let settings = state.settings.checked_notifications(body).await?;
    notify::test(&state, &settings.ntfy_url, &settings.ntfy_token).await?;
    Ok(StatusCode::NO_CONTENT)
}

// Lidarr --------------------------------------------------------------------

async fn list_lidarr(State(state): State<AppState>, _: Admin) -> Json<Vec<Value>> {
    let instances = state.settings.lidarr().await;
    Json(instances.iter().map(LidarrInstance::to_view).collect())
}

async fn add_lidarr(
    State(state): State<AppState>,
    _: Admin,
    Json(body): Json<LidarrInstance>,
) -> ApiResult<Response> {
    let saved = state.settings.save_lidarr(None, body).await?;
    // Music that is there already should show without waiting for the night.
    state.schedule.start(&state, "lidarr-scan", true);
    Ok((StatusCode::CREATED, Json(saved.to_view())).into_response())
}

async fn save_lidarr(
    State(state): State<AppState>,
    _: Admin,
    Path(id): Path<i64>,
    Json(body): Json<LidarrInstance>,
) -> ApiResult<Json<Value>> {
    let saved = state.settings.save_lidarr(Some(id), body).await?;
    state.schedule.start(&state, "lidarr-scan", true);
    Ok(Json(saved.to_view()))
}

async fn delete_lidarr(
    State(state): State<AppState>,
    _: Admin,
    Path(id): Path<i64>,
) -> ApiResult<StatusCode> {
    state.settings.delete_lidarr(id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Without `id`, tests a server that is not saved yet.
#[derive(Deserialize)]
struct LidarrTest {
    id: Option<i64>,
    #[serde(flatten)]
    instance: Map<String, Value>,
}

async fn test_lidarr(
    State(state): State<AppState>,
    _: Admin,
    Json(body): Json<LidarrTest>,
) -> ApiResult<Json<Value>> {
    let instance: LidarrInstance = serde_json::from_value(Value::Object(body.instance))
        .map_err(|error| ApiError::bad_request(format!("Invalid settings: {error}")))?;
    let instance = state.settings.with_lidarr_key(body.id, instance).await?;
    let url = instance.url()?;
    let lidarr = Lidarr::new(state.http.clone(), url, instance.api_key, Retry::Never);

    let failed = |error: cratearr_lidarr::Error| ApiError::bad_request(error.to_string());
    let status = lidarr.system_status().await.map_err(failed)?;
    let (profiles, metadata_profiles, root_folders, tags) = tokio::try_join!(
        lidarr.quality_profiles(),
        lidarr.metadata_profiles(),
        lidarr.root_folders(),
        lidarr.tags(),
    )
    .map_err(failed)?;
    Ok(Json(json!({
        "version": status.version,
        "urlBase": status.url_base,
        "profiles": profiles,
        "metadataProfiles": metadata_profiles,
        "rootFolders": root_folders,
        "tags": tags,
    })))
}
