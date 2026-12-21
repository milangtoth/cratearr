//! Serves the embedded React build (web/dist) with an SPA fallback.

#[cfg(feature = "embed-web")]
use axum::http::{HeaderValue, header};
use axum::{
    http::{StatusCode, Uri},
    response::{IntoResponse, Response},
};

#[cfg(feature = "embed-web")]
#[derive(rust_embed::RustEmbed)]
#[folder = "../../web/dist"]
struct Assets;

pub async fn handler(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    if path.starts_with("api/") {
        return (StatusCode::NOT_FOUND, "Not found").into_response();
    }
    serve(path)
}

#[cfg(feature = "embed-web")]
fn serve(path: &str) -> Response {
    let (file, name) = match Assets::get(path).filter(|_| !path.is_empty()) {
        Some(f) => (f, path),
        // SPA fallback: client-side routes resolve to index.html
        None => match Assets::get("index.html") {
            Some(f) => (f, "index.html"),
            None => return (StatusCode::NOT_FOUND, "web build missing").into_response(),
        },
    };
    let mime = mime_guess::from_path(name).first_or_octet_stream();
    let cache = if name.starts_with("assets/") {
        "public, max-age=31536000, immutable" // Vite content-hashed files
    } else {
        "no-cache"
    };
    let mut resp = (StatusCode::OK, file.data.into_owned()).into_response();
    let h = resp.headers_mut();
    if let Ok(v) = HeaderValue::from_str(mime.as_ref()) {
        h.insert(header::CONTENT_TYPE, v);
    }
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
    resp
}

#[cfg(not(feature = "embed-web"))]
fn serve(_path: &str) -> Response {
    (
        StatusCode::NOT_FOUND,
        "Built without embedded UI. Run the Vite dev server (`make dev`).",
    )
        .into_response()
}
