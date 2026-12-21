//! Users and their permissions. Rules ported from Seerr
//! (https://github.com/seerr-team/seerr), server/routes/user/{index,usersettings}.ts
//! Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.

use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use cratearr_core::{CheckType, Permission, has_permission};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::{FromRow, SqlitePool};

use crate::{
    AppState,
    auth::{
        SignedIn, UserManager, end_sessions,
        limit::ClientIp,
        local::{hash_password, verify_password},
        start_session,
    },
    error::{ApiError, ApiResult},
    media::update_statuses,
    requests,
};

/// The admin made during setup. Only they may appoint or change other admins.
pub const OWNER_ID: i64 = 1;

/// Seerr's values; 1 (Plex) and 4 (Emby) are for M7.
#[derive(Debug, Clone, Copy)]
pub enum UserType {
    Local = 2,
    Jellyfin = 3,
    Oidc = 6,
}

#[derive(Debug, Clone, FromRow)]
pub struct User {
    pub id: i64,
    pub email: Option<String>,
    pub username: Option<String>,
    pub password_hash: Option<String>,
    pub user_type: i64,
    pub permissions: u32,
    pub jellyfin_username: Option<String>,
    pub locale: String,
    pub discover_region: String,
    pub created_at: String,
    pub updated_at: String,
}

impl User {
    pub async fn find(db: &SqlitePool, id: i64) -> sqlx::Result<Option<Self>> {
        sqlx::query_as("SELECT * FROM user WHERE id = ?")
            .bind(id)
            .fetch_optional(db)
            .await
    }

    pub fn can(&self, permission: Permission) -> bool {
        has_permission(&[permission], self.permissions, CheckType::And)
    }

    /// Never the whole email address, since everyone may see the display name.
    pub fn display_name(&self) -> String {
        [&self.username, &self.jellyfin_username]
            .into_iter()
            .flatten()
            .find(|name| !name.is_empty())
            .cloned()
            .or_else(|| Some(self.email.as_deref()?.split('@').next()?.to_owned()))
            .unwrap_or_else(|| format!("User {}", self.id))
    }

    /// `private` adds what only the user and user managers may see.
    pub fn to_view(&self, private: bool) -> Value {
        let mut view = json!({
            "id": self.id,
            "displayName": self.display_name(),
            "username": self.username,
            "avatar": "/user-icon-192x192.png",
            "permissions": self.permissions,
            "userType": self.user_type,
            "createdAt": self.created_at,
            "updatedAt": self.updated_at,
            "requestCount": 0,
            "warnings": [],
        });
        if private {
            view["email"] = json!(self.email);
            view["jellyfinUsername"] = json!(self.jellyfin_username);
            view["settings"] = json!({
                "locale": self.locale,
                "discoverRegion": self.discover_region,
            });
        }
        view
    }

    /// Whether this user may change `target`.
    fn may_modify(&self, target: &Self) -> bool {
        self.id == OWNER_ID
            || self.id == target.id
            || (target.id != OWNER_ID && !target.can(Permission::Admin))
    }

    /// Only the owner can make someone an admin.
    fn may_grant(&self, permissions: u32) -> bool {
        self.id == OWNER_ID || permissions & Permission::Admin.bits() == 0
    }
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/user", get(list).post(create).put(set_permissions_of_many))
        .route("/user/{id}", get(show).delete(remove))
        .route("/user/{id}/settings/main", get(profile).post(save_profile))
        .route(
            "/user/{id}/settings/password",
            get(has_password).post(change_password),
        )
        .route(
            "/user/{id}/settings/permissions",
            get(permissions).post(set_permissions),
        )
        .route("/user/{id}/requests", get(requests))
}

async fn find(state: &AppState, id: i64) -> ApiResult<User> {
    let user = User::find(&state.db, id).await?;
    user.ok_or_else(|| ApiError::not_found("User not found."))
}

/// The user behind a settings page: your own, or anyone's for user managers.
async fn find_editable(state: &AppState, actor: &User, id: i64) -> ApiResult<User> {
    if actor.id != id && !actor.can(Permission::ManageUsers) {
        return Err(not_allowed());
    }
    find(state, id).await
}

fn not_allowed() -> ApiError {
    ApiError::forbidden("You do not have permission to modify this user.")
}

fn trimmed(value: Option<String>) -> Option<String> {
    value
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

fn or_conflict(error: sqlx::Error) -> ApiError {
    match &error {
        sqlx::Error::Database(database) if database.is_unique_violation() => {
            ApiError::new(StatusCode::CONFLICT, "USER_EXISTS")
        }
        _ => error.into(),
    }
}

/// Creates the first user. Returns `None` if there already is one.
pub async fn create_owner(
    state: &AppState,
    email: &str,
    username: Option<String>,
    password: String,
) -> ApiResult<Option<User>> {
    let hash = hash_password(password).await?;
    let user = sqlx::query_as(
        "INSERT INTO user (id, email, username, password_hash, user_type, permissions)
         SELECT ?, ?, ?, ?, ?, ? WHERE NOT EXISTS (SELECT 1 FROM user) RETURNING *",
    )
    .bind(OWNER_ID)
    .bind(email)
    .bind(username)
    .bind(hash)
    .bind(UserType::Local as i64)
    .bind(Permission::Admin.bits())
    .fetch_optional(&state.db)
    .await?;
    Ok(user)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct ListQuery {
    take: i64,
    skip: i64,
    sort: String,
    sort_direction: String,
    q: String,
}

impl Default for ListQuery {
    fn default() -> Self {
        Self {
            take: 10,
            skip: 0,
            sort: String::new(),
            sort_direction: String::new(),
            q: String::new(),
        }
    }
}

async fn list(
    State(state): State<AppState>,
    _: UserManager,
    Query(query): Query<ListQuery>,
) -> ApiResult<Json<Value>> {
    let take = query.take.clamp(1, 100);
    let skip = query.skip.max(0);
    // Fixed strings only: nothing from the request goes into the SQL.
    let order = match query.sort.as_str() {
        "created" => "created_at",
        "updated" => "updated_at",
        "displayname" => "coalesce(username, jellyfin_username, email) COLLATE NOCASE",
        "usertype" => "user_type",
        "role" => "(id = 1) + (permissions & 2 != 0)",
        _ => "id",
    };
    let direction = if query.sort_direction.eq_ignore_ascii_case("desc") {
        "DESC"
    } else {
        "ASC"
    };
    let filter = "instr(lower(coalesce(username, '') || ' ' || coalesce(jellyfin_username, '')
        || ' ' || coalesce(email, '')), lower(?)) > 0";

    let total: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT count(*) FROM user WHERE {filter}"
    )))
    .bind(&query.q)
    .fetch_one(&state.db)
    .await?;
    let users: Vec<User> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT * FROM user WHERE {filter} ORDER BY {order} {direction}, id LIMIT ? OFFSET ?"
    )))
    .bind(&query.q)
    .bind(take)
    .bind(skip)
    .fetch_all(&state.db)
    .await?;

    let mut results = Vec::with_capacity(users.len());
    for user in &users {
        let mut view = user.to_view(true);
        count_requests(&state.db, user, &mut view).await?;
        results.push(view);
    }
    Ok(Json(json!({
        "pageInfo": {
            "pages": (total + take - 1) / take,
            "pageSize": take,
            "results": total,
            "page": skip / take + 1,
        },
        "results": results,
    })))
}

/// The requests on a profile page.
async fn requests(
    State(state): State<AppState>,
    SignedIn(actor): SignedIn,
    Path(id): Path<i64>,
    Query(mut query): Query<requests::ListQuery>,
) -> ApiResult<Json<Value>> {
    query.requested_by = Some(id);
    Ok(Json(requests::page(&state, &actor, query).await?))
}

async fn count_requests(db: &SqlitePool, user: &User, view: &mut Value) -> sqlx::Result<()> {
    let count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM media_request WHERE requested_by = ?")
            .bind(user.id)
            .fetch_one(db)
            .await?;
    view["requestCount"] = json!(count);
    Ok(())
}

async fn show(
    State(state): State<AppState>,
    SignedIn(actor): SignedIn,
    Path(id): Path<i64>,
) -> ApiResult<Json<Value>> {
    let user = find(&state, id).await?;
    let private = actor.id == id || actor.can(Permission::ManageUsers);
    let mut view = user.to_view(private);
    count_requests(&state.db, &user, &mut view).await?;
    Ok(Json(view))
}

#[derive(Deserialize)]
struct NewUser {
    email: Option<String>,
    username: Option<String>,
    password: Option<String>,
}

async fn create(
    State(state): State<AppState>,
    UserManager(actor): UserManager,
    Json(body): Json<NewUser>,
) -> ApiResult<Response> {
    let username = trimmed(body.username);
    // The sign-in name, as in Seerr
    let email = trimmed(body.email)
        .or_else(|| username.clone())
        .ok_or_else(|| ApiError::bad_request("Enter an email address or a username."))?;
    let password = body
        .password
        .ok_or_else(|| ApiError::bad_request("Enter a password."))?;
    let permissions = state.settings.main().await.default_permissions;
    if !actor.may_grant(permissions) {
        return Err(not_allowed());
    }
    let user: User = sqlx::query_as(
        "INSERT INTO user (email, username, password_hash, user_type, permissions)
         VALUES (?, ?, ?, ?, ?) RETURNING *",
    )
    .bind(email)
    .bind(username)
    .bind(hash_password(password).await?)
    .bind(UserType::Local as i64)
    .bind(permissions)
    .fetch_one(&state.db)
    .await
    .map_err(or_conflict)?;
    Ok((StatusCode::CREATED, Json(user.to_view(true))).into_response())
}

async fn remove(
    State(state): State<AppState>,
    UserManager(actor): UserManager,
    Path(id): Path<i64>,
) -> ApiResult<Json<Value>> {
    let user = find(&state, id).await?;
    if user.id == OWNER_ID {
        return Err(ApiError::new(
            StatusCode::METHOD_NOT_ALLOWED,
            "This account cannot be deleted.",
        ));
    }
    if !actor.may_modify(&user) {
        return Err(not_allowed());
    }
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    // Takes the user's requests along.
    sqlx::query("DELETE FROM user WHERE id = ?")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    update_statuses(&mut tx).await?;
    tx.commit().await?;
    tracing::info!(user = id, by = actor.id, "deleted a user");
    Ok(Json(user.to_view(true)))
}

// Permissions ---------------------------------------------------------------

async fn change_permissions(
    state: &AppState,
    actor: &User,
    ids: &[i64],
    permissions: u32,
) -> ApiResult<Vec<User>> {
    // The frontend checks these with signed 32-bit arithmetic.
    if permissions > i32::MAX.cast_unsigned() {
        return Err(ApiError::bad_request("Invalid permissions."));
    }
    if !actor.may_grant(permissions) {
        return Err(ApiError::forbidden(
            "You do not have permission to grant this level of access.",
        ));
    }
    let mut transaction = state.db.begin().await?;
    let mut updated = Vec::with_capacity(ids.len());
    for id in ids {
        let user = find(state, *id).await?;
        // Nobody can change their own permissions, and the owner's are fixed.
        if user.id == OWNER_ID || user.id == actor.id || !actor.may_modify(&user) {
            return Err(not_allowed());
        }
        let user: User = sqlx::query_as(
            "UPDATE user SET permissions = ?, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ')
             WHERE id = ? RETURNING *",
        )
        .bind(permissions)
        .bind(id)
        .fetch_one(&mut *transaction)
        .await?;
        updated.push(user);
    }
    transaction.commit().await?;
    tracing::info!(users = ?ids, permissions, by = actor.id, "changed permissions");
    Ok(updated)
}

#[derive(Deserialize)]
struct ManyPermissions {
    ids: Vec<i64>,
    permissions: u32,
}

async fn set_permissions_of_many(
    State(state): State<AppState>,
    UserManager(actor): UserManager,
    Json(body): Json<ManyPermissions>,
) -> ApiResult<Json<Vec<Value>>> {
    let users = change_permissions(&state, &actor, &body.ids, body.permissions).await?;
    Ok(Json(users.iter().map(|user| user.to_view(true)).collect()))
}

async fn permissions(
    State(state): State<AppState>,
    _: UserManager,
    Path(id): Path<i64>,
) -> ApiResult<Json<Value>> {
    let user = find(&state, id).await?;
    Ok(Json(json!({"permissions": user.permissions})))
}

#[derive(Deserialize)]
struct Permissions {
    permissions: u32,
}

async fn set_permissions(
    State(state): State<AppState>,
    UserManager(actor): UserManager,
    Path(id): Path<i64>,
    Json(body): Json<Permissions>,
) -> ApiResult<Json<Value>> {
    change_permissions(&state, &actor, &[id], body.permissions).await?;
    Ok(Json(json!({"permissions": body.permissions})))
}

// Profile and password ------------------------------------------------------

fn profile_view(user: &User) -> Json<Value> {
    Json(json!({
        "username": user.username,
        "email": user.email,
        "locale": user.locale,
        "discoverRegion": user.discover_region,
    }))
}

async fn profile(
    State(state): State<AppState>,
    SignedIn(actor): SignedIn,
    Path(id): Path<i64>,
) -> ApiResult<Json<Value>> {
    Ok(profile_view(&find_editable(&state, &actor, id).await?))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Profile {
    username: Option<String>,
    email: Option<String>,
    locale: Option<String>,
    discover_region: Option<String>,
}

async fn save_profile(
    State(state): State<AppState>,
    SignedIn(actor): SignedIn,
    Path(id): Path<i64>,
    Json(body): Json<Profile>,
) -> ApiResult<Json<Value>> {
    let user = find_editable(&state, &actor, id).await?;
    if !actor.may_modify(&user) {
        return Err(not_allowed());
    }
    let region = body.discover_region.as_deref().unwrap_or_default().trim();
    // Empty: the main setting's. `all`: worldwide.
    let region = if region.eq_ignore_ascii_case("all") {
        "all".to_owned()
    } else {
        cratearr_metadata::regions::chosen(region)
            .ok_or_else(|| ApiError::bad_request("Choose a country from the list."))?
    };
    // An empty email keeps the old one, or a password would have no name to go with it.
    let user: User = sqlx::query_as(
        "UPDATE user SET username = ?, email = coalesce(?, email), locale = ?, discover_region = ?,
           updated_at = strftime('%Y-%m-%dT%H:%M:%fZ')
         WHERE id = ? RETURNING *",
    )
    .bind(trimmed(body.username))
    .bind(trimmed(body.email))
    .bind(body.locale.unwrap_or_default())
    .bind(region)
    .bind(id)
    .fetch_one(&state.db)
    .await
    .map_err(or_conflict)?;
    Ok(profile_view(&user))
}

async fn has_password(
    State(state): State<AppState>,
    SignedIn(actor): SignedIn,
    Path(id): Path<i64>,
) -> ApiResult<Json<Value>> {
    let user = find_editable(&state, &actor, id).await?;
    Ok(Json(json!({"hasPassword": user.password_hash.is_some()})))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PasswordChange {
    current_password: Option<String>,
    new_password: String,
}

async fn change_password(
    State(state): State<AppState>,
    SignedIn(actor): SignedIn,
    ClientIp(ip): ClientIp,
    Path(id): Path<i64>,
    headers: HeaderMap,
    Json(body): Json<PasswordChange>,
) -> ApiResult<Response> {
    let user = find_editable(&state, &actor, id).await?;
    if !actor.may_modify(&user) {
        return Err(not_allowed());
    }
    let own = actor.id == user.id;
    if own && user.password_hash.is_some() {
        let account = format!("password:{id}");
        state.limiter.attempt(&ip, &account)?;
        let current = body.current_password.unwrap_or_default();
        if !verify_password(current, user.password_hash.clone()).await? {
            return Err(ApiError::forbidden("Current password is invalid."));
        }
        state.limiter.succeeded(&ip, &account);
    }
    let hash = hash_password(body.new_password).await?;
    set_password_hash(&state.db, id, &hash).await?;
    // Whoever knew the old password is signed out; the person changing it stays.
    end_sessions(&state, id).await?;
    if own {
        let cookie = start_session(&state, &headers, &user).await?;
        return Ok((StatusCode::NO_CONTENT, [(header::SET_COOKIE, cookie)]).into_response());
    }
    Ok(StatusCode::NO_CONTENT.into_response())
}

pub async fn set_password_hash(db: &SqlitePool, id: i64, hash: &str) -> sqlx::Result<u64> {
    let result = sqlx::query(
        "UPDATE user SET password_hash = ?, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ')
         WHERE id = ?",
    )
    .bind(hash)
    .bind(id)
    .execute(db)
    .await?;
    Ok(result.rows_affected())
}
