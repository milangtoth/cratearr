//! `/imageproxy`: covers and artist pictures, cached in `<data>/cache/images`.

use std::{
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use anyhow::Context;
use axum::{
    extract::{Query, State},
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use cratearr_core::http::{self, Retry};
use cratearr_metadata::images::allowed;
use reqwest::Url;
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::{
    AppState,
    auth::{SignedIn, random_token},
    error::{ApiError, ApiResult},
};

const MAX_IMAGE_BYTES: usize = 10 * 1024 * 1024;
const MAX_CACHE_BYTES: u64 = 1024 * 1024 * 1024;
const KEEP: Duration = Duration::from_secs(30 * 24 * 60 * 60);

#[derive(Deserialize)]
pub struct Params {
    url: String,
}

/// Only for signed-in users, so strangers can't use the server to load images.
pub async fn proxy(
    State(state): State<AppState>,
    _: SignedIn,
    Query(params): Query<Params>,
) -> ApiResult<Response> {
    let url = allowed(&params.url).ok_or_else(|| ApiError::bad_request("Unknown image host."))?;
    let name = hex::encode(Sha256::digest(url.as_str()));
    let file = state.image_dir.join(name);
    let image = match tokio::fs::read(&file).await {
        Ok(image) => image,
        Err(_) => load(&state, url, &file).await?,
    };
    let kind = image_type(&image).ok_or_else(|| anyhow::anyhow!("a cached image is broken"))?;
    let headers = [
        (header::CONTENT_TYPE, HeaderValue::from_static(kind)),
        (
            header::CACHE_CONTROL,
            HeaderValue::from_static("private, max-age=2592000, immutable"),
        ),
        (
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        ),
    ];
    Ok((headers, image).into_response())
}

/// The image behind a page address such as `/imageproxy?url=…`, for tagging.
/// The same cache and the same host rules as the proxy. `None` if there is none.
pub async fn cover(state: &AppState, page_address: &str) -> Option<Vec<u8>> {
    let params = Url::parse(&format!("http://x{page_address}")).ok()?;
    let (_, original) = params.query_pairs().find(|(key, _)| key == "url")?;
    let url = allowed(&original)?;
    let file = state
        .image_dir
        .join(hex::encode(Sha256::digest(url.as_str())));
    let image = match tokio::fs::read(&file).await {
        Ok(image) => image,
        Err(_) => load(state, url, &file).await.ok()?,
    };
    // Tags take JPEG and PNG
    matches!(image_type(&image), Some("image/jpeg" | "image/png")).then_some(image)
}

async fn load(state: &AppState, url: Url, file: &Path) -> ApiResult<Vec<u8>> {
    let failed = |reason: &dyn std::fmt::Display| {
        tracing::warn!(%reason, "loading an image failed");
        ApiError::new(StatusCode::BAD_GATEWAY, "The image can't be loaded.")
    };
    let mut response = http::send(state.http.get(url), Retry::Idempotent)
        .await
        .map_err(|error| failed(&error))?;
    if response.status() == StatusCode::NOT_FOUND {
        return Err(ApiError::not_found("Not found."));
    }
    if !response.status().is_success() {
        return Err(failed(&response.status()));
    }
    let mut image = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|error| failed(&error))? {
        if image.len() + chunk.len() > MAX_IMAGE_BYTES {
            return Err(failed(&"it is too large"));
        }
        image.extend_from_slice(&chunk);
    }
    if image_type(&image).is_none() {
        return Err(failed(&"it is not an image"));
    }
    // A full disk should not hide the image.
    if let Err(error) = save(file, &image).await {
        tracing::warn!(error = format!("{error:#}"), "caching an image failed");
    }
    Ok(image)
}

/// Through a temporary name, so nobody reads half a file.
async fn save(file: &Path, image: &[u8]) -> anyhow::Result<()> {
    let dir = file.parent().context("the file is in a directory")?;
    tokio::fs::create_dir_all(dir).await?;
    let partial = file.with_extension(random_token());
    tokio::fs::write(&partial, image).await?;
    tokio::fs::rename(&partial, file).await?;
    Ok(())
}

/// By content, because the type a server claims could make a browser run it.
fn image_type(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0xff, 0xd8, 0xff, ..] => Some("image/jpeg"),
        [0x89, b'P', b'N', b'G', ..] => Some("image/png"),
        [b'G', b'I', b'F', b'8', ..] => Some("image/gif"),
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'E',
            b'B',
            b'P',
            ..,
        ] => Some("image/webp"),
        _ => None,
    }
}

/// Deletes images after 30 days, and the oldest ones above 1 GB.
pub fn clean_up(dir: &Path) -> std::io::Result<()> {
    if !dir.exists() {
        return Ok(());
    }
    let mut files: Vec<(SystemTime, u64, PathBuf)> = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let meta = entry.metadata()?;
        if meta.is_file() {
            files.push((meta.modified()?, meta.len(), entry.path()));
        }
    }
    files.sort_by(|a, b| b.cmp(a));
    let mut total = 0;
    for (modified, size, path) in files {
        total += size;
        let old = modified.elapsed().is_ok_and(|age| age > KEEP);
        if old || total > MAX_CACHE_BYTES {
            std::fs::remove_file(path)?;
        }
    }
    Ok(())
}

/// Number and size of the cached images.
pub fn stats(dir: &Path) -> (u64, u64) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return (0, 0);
    };
    let sizes = entries
        .filter_map(Result::ok)
        .filter_map(|entry| entry.metadata().ok())
        .filter(|meta| meta.is_file());
    sizes.fold((0, 0), |(files, bytes), meta| {
        (files + 1, bytes + meta.len())
    })
}

/// Deletes every cached image.
pub fn flush(dir: &Path) -> std::io::Result<()> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Ok(());
    };
    for entry in entries {
        let entry = entry?;
        if entry.metadata()?.is_file() {
            std::fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}
