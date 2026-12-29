//! The web UI, embedded into the binary.

use axum::{
    http::{StatusCode, Uri, header},
    response::{IntoResponse, Response},
};
use rust_embed::RustEmbed;

#[derive(RustEmbed)]
#[folder = "web/dist"]
struct Assets;

/// Changes when a page or anything it uses does, as names contain hashes.
pub fn version(page: &str) -> String {
    let file = Assets::get(page).map(|file| file.metadata.sha256_hash());
    let hash = file.unwrap_or_default();
    hash[..8].iter().map(|byte| format!("{byte:02x}")).collect()
}

pub async fn serve(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    if path.starts_with("api/") {
        return StatusCode::NOT_FOUND.into_response();
    }
    // Unknown paths are pages of the single page app, or of what people without
    // an account can open.
    let page = match path.split_once('/') {
        Some(("shared", _)) => "shared.html",
        Some(("wall", _)) => "wall.html",
        _ => "index.html",
    };
    let (path, file) = match Assets::get(path) {
        Some(file) if !path.is_empty() => (path, file),
        _ if path.starts_with("assets/") => return StatusCode::NOT_FOUND.into_response(),
        _ => match Assets::get(page) {
            Some(file) => (page, file),
            None => {
                let hint = "The web UI has not been built, run `npm run build` in web/";
                return (StatusCode::NOT_FOUND, hint).into_response();
            }
        },
    };
    // Vite puts a content hash in the names of files in assets/.
    let cache = if path.starts_with("assets/") {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    let mime = mime_guess::from_path(path).first_or_octet_stream();
    let mut response = (
        [
            (header::CONTENT_TYPE, mime.as_ref()),
            (header::CACHE_CONTROL, cache),
        ],
        file.data,
    )
        .into_response();
    if path != "index.html" && path.ends_with(".html") {
        crate::guests::hide(response.headers_mut());
    }
    response
}
