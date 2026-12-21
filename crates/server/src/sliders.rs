//! The sliders of the Discover page, and the admin's API to change them.
//!
//! Built-in sliders are kept by their type, which code defines: a version that
//! adds one gets a row for it the first time the list is read. Custom sliders
//! have a title and data, and the data only ever goes into encoded parts of an
//! address.

use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::{FromRow, SqliteConnection};

use crate::{
    AppState,
    auth::{Admin, SignedIn},
    error::{ApiError, ApiResult},
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/settings/discover", get(list).post(save))
        .route("/settings/discover/add", post(add))
        .route("/settings/discover/reset", post(reset))
        .route(
            "/settings/discover/{id}",
            axum::routing::put(edit).delete(remove),
        )
}

/// Recently added, recent requests, popular albums, new releases, popular
/// artists, similar artists, genres, Last.fm top artists, Last.fm top tags.
/// In their default order.
const BUILT_IN: [i64; 9] = [1, 2, 101, 103, 102, 107, 104, 105, 106];
/// Genre albums, genre artists, Last.fm tag, search
const CUSTOM: [i64; 4] = [201, 202, 203, 204];
/// Sliders that need the key of Last.fm
const LASTFM: [i64; 3] = [105, 106, 203];
const MAX_TITLE: usize = 100;
const MAX_DATA: usize = 200;

#[derive(Debug, Clone, FromRow)]
struct Slider {
    id: i64,
    #[sqlx(rename = "type")]
    kind: i64,
    title: Option<String>,
    data: Option<String>,
    enabled: bool,
    is_built_in: bool,
}

impl Slider {
    fn to_view(&self, order: usize) -> Value {
        json!({
            "id": self.id,
            "type": self.kind,
            "title": self.title,
            "data": self.data,
            "enabled": self.enabled,
            "isBuiltIn": self.is_built_in,
            "order": order,
        })
    }
}

/// Custom sliders for the refresh job: their type and data.
pub async fn custom(db: &sqlx::SqlitePool) -> sqlx::Result<Vec<(i64, String)>> {
    sqlx::query_as(
        "SELECT type, data FROM discover_slider WHERE is_built_in = 0 AND enabled = 1 AND data IS NOT NULL",
    )
    .fetch_all(db)
    .await
}

/// Adds the built-in sliders that have no row yet, after the others. Safe to
/// run at the same time as itself.
async fn add_built_in(conn: &mut SqliteConnection) -> sqlx::Result<()> {
    for kind in BUILT_IN {
        sqlx::query(
            "INSERT OR IGNORE INTO discover_slider (type, enabled, position, is_built_in)
             SELECT ?, 1, coalesce(max(position) + 1, 0), 1 FROM discover_slider",
        )
        .bind(kind)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

async fn all(conn: &mut SqliteConnection) -> sqlx::Result<Vec<Slider>> {
    add_built_in(conn).await?;
    sqlx::query_as("SELECT * FROM discover_slider ORDER BY position, id")
        .fetch_all(conn)
        .await
}

/// The sliders a visitor sees, in order: those of Last.fm only with a key, and
/// those that are off only for admins.
async fn shown(state: &AppState, admin: bool) -> ApiResult<Vec<Slider>> {
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let sliders = all(&mut tx).await?;
    tx.commit().await?;
    let lastfm = !state.settings.lastfm_api_key().await.is_empty();
    let visible =
        |slider: &&Slider| (lastfm || !LASTFM.contains(&slider.kind)) && (admin || slider.enabled);
    Ok(sliders.iter().filter(visible).cloned().collect())
}

async fn everything(state: &AppState) -> ApiResult<Vec<Slider>> {
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let sliders = all(&mut tx).await?;
    tx.commit().await?;
    Ok(sliders)
}

async fn view(state: &AppState, admin: bool) -> ApiResult<Json<Value>> {
    let sliders = shown(state, admin).await?;
    Ok(Json(
        sliders
            .iter()
            .enumerate()
            .map(|(order, slider)| slider.to_view(order))
            .collect(),
    ))
}

/// One slider as the admin's list shows it, also when it is not shown there
/// because Last.fm has no key.
async fn view_of(state: &AppState, id: i64) -> ApiResult<Json<Value>> {
    let sliders = everything(state).await?;
    let lastfm = !state.settings.lastfm_api_key().await.is_empty();
    let visible = |slider: &&Slider| lastfm || !LASTFM.contains(&slider.kind);
    let before = sliders.iter().take_while(|slider| slider.id != id);
    let slider = sliders.iter().find(|slider| slider.id == id);
    let slider = slider.ok_or_else(|| ApiError::not_found("Slider not found."))?;
    Ok(Json(slider.to_view(before.filter(visible).count())))
}

async fn list(State(state): State<AppState>, SignedIn(viewer): SignedIn) -> ApiResult<Json<Value>> {
    view(&state, viewer.can(cratearr_core::Permission::Admin)).await
}

#[derive(Deserialize)]
struct Order {
    id: i64,
    enabled: Option<bool>,
}

/// The whole list: the order of the sliders, and which are on. Sliders that the
/// list does not name (those of Last.fm without a key, or ones that somebody
/// else just added) keep their places.
async fn save(
    State(state): State<AppState>,
    _: Admin,
    Json(order): Json<Vec<Order>>,
) -> ApiResult<Json<Value>> {
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let mut sliders = all(&mut tx).await?;
    let mut named = std::collections::HashSet::new();
    for entry in &order {
        if !sliders.iter().any(|slider| slider.id == entry.id) {
            return Err(ApiError::bad_request(format!(
                "Slider {} does not exist.",
                entry.id
            )));
        }
        if !named.insert(entry.id) {
            return Err(ApiError::bad_request(format!(
                "Slider {} is in the list twice.",
                entry.id
            )));
        }
    }
    // The named sliders take the places of the named sliders, in the new order.
    let places: Vec<usize> = (0..sliders.len())
        .filter(|i| named.contains(&sliders[*i].id))
        .collect();
    let before = sliders.clone();
    for (place, entry) in places.into_iter().zip(&order) {
        sliders[place] = before
            .iter()
            .find(|slider| slider.id == entry.id)
            .cloned()
            .expect("checked");
        if let Some(enabled) = entry.enabled {
            sliders[place].enabled = enabled;
        }
    }
    for (position, slider) in sliders.iter().enumerate() {
        sqlx::query("UPDATE discover_slider SET position = ?, enabled = ? WHERE id = ?")
            .bind(position as i64)
            .bind(slider.enabled)
            .bind(slider.id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    view(&state, true).await
}

#[derive(Deserialize)]
struct NewSlider {
    #[serde(rename = "type")]
    kind: i64,
    title: String,
    data: String,
}

fn no_control(text: &str) -> bool {
    !text.chars().any(char::is_control)
}

/// The title and data of a custom slider, trimmed.
fn check(kind: i64, title: &str, data: &str) -> ApiResult<(String, String)> {
    if !CUSTOM.contains(&kind) {
        return Err(ApiError::bad_request(
            "Choose a type of slider that can be added.",
        ));
    }
    let (title, data) = (title.trim(), data.trim());
    if title.is_empty() || title.chars().count() > MAX_TITLE || !no_control(title) {
        return Err(ApiError::bad_request(
            "Enter a title of 1 to 100 characters.",
        ));
    }
    if data.is_empty() || data.chars().count() > MAX_DATA || !no_control(data) {
        return Err(ApiError::bad_request("Enter data of 1 to 200 characters."));
    }
    let data = if matches!(kind, 201 | 202) {
        // The id of a genre on Deezer
        match data.parse::<u64>() {
            Ok(id) if id > 0 && data.bytes().all(|byte| byte.is_ascii_digit()) => id.to_string(),
            _ => return Err(ApiError::bad_request("Enter the number of a Deezer genre.")),
        }
    } else {
        data.to_owned()
    };
    Ok((title.to_owned(), data))
}

async fn add(
    State(state): State<AppState>,
    _: Admin,
    Json(body): Json<NewSlider>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let (title, data) = check(body.kind, &body.title, &body.data)?;
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    add_built_in(&mut tx).await?;
    let slider: Slider = sqlx::query_as(
        "INSERT INTO discover_slider (type, title, data, enabled, position, is_built_in)
         SELECT ?, ?, ?, 1, coalesce(max(position) + 1, 0), 0 FROM discover_slider RETURNING *",
    )
    .bind(body.kind)
    .bind(title)
    .bind(data)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, view_of(&state, slider.id).await?))
}

#[derive(Deserialize)]
struct Changes {
    title: String,
    data: String,
}

async fn find(conn: &mut SqliteConnection, id: i64) -> ApiResult<Slider> {
    let slider = sqlx::query_as("SELECT * FROM discover_slider WHERE id = ?")
        .bind(id)
        .fetch_optional(conn)
        .await?;
    slider.ok_or_else(|| ApiError::not_found("Slider not found."))
}

async fn edit(
    State(state): State<AppState>,
    _: Admin,
    Path(id): Path<i64>,
    Json(body): Json<Changes>,
) -> ApiResult<Json<Value>> {
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let slider = find(&mut tx, id).await?;
    if slider.is_built_in {
        return Err(ApiError::bad_request("Built-in sliders can't be changed."));
    }
    let (title, data) = check(slider.kind, &body.title, &body.data)?;
    let slider: Slider =
        sqlx::query_as("UPDATE discover_slider SET title = ?, data = ? WHERE id = ? RETURNING *")
            .bind(title)
            .bind(data)
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
    tx.commit().await?;
    view_of(&state, slider.id).await
}

async fn remove(
    State(state): State<AppState>,
    _: Admin,
    Path(id): Path<i64>,
) -> ApiResult<StatusCode> {
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    if find(&mut tx, id).await?.is_built_in {
        return Err(ApiError::bad_request("Built-in sliders can't be deleted."));
    }
    sqlx::query("DELETE FROM discover_slider WHERE id = ?")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Back to the built-in sliders in their default order, all on. Custom sliders go.
async fn reset(State(state): State<AppState>, _: Admin) -> ApiResult<Json<Value>> {
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    sqlx::query("DELETE FROM discover_slider")
        .execute(&mut *tx)
        .await?;
    add_built_in(&mut tx).await?;
    tx.commit().await?;
    view(&state, true).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_what_an_admin_enters() {
        assert_eq!(
            check(201, " Pop ", " 0132 ").unwrap(),
            ("Pop".into(), "132".into())
        );
        assert_eq!(check(203, "Tag", "post-rock").unwrap().1, "post-rock");
        for (kind, title, data) in [
            (1, "Title", "x"),
            (999, "Title", "x"),
            (201, "", "1"),
            (201, "Title", "pop"),
            (201, "Title", "0"),
            (201, "Title", "1/../2"),
            (201, "Title", "+5"),
            (203, "Title", ""),
            (204, "Ti\ntle", "x"),
            (204, "Title", "x\u{0}"),
        ] {
            assert!(
                check(kind, title, data).is_err(),
                "{kind} {title:?} {data:?}"
            );
        }
        assert!(check(204, &"x".repeat(101), "x").is_err());
        assert!(check(204, "x", &"x".repeat(201)).is_err());
    }
}
