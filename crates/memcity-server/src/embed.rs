//! Embedded static files: `frontend/dist`, `assets/buildings`, `assets/props`, `assets/streetkit`.
//!
//! Release builds serve everything from the binary. Debug builds (rust-embed default) read the same
//! folders from disk. Only `*.glb` and `manifest.json` are exposed from `assets/`; `.py`, `.blend`
//! and `.png` files are never served.
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use rust_embed::RustEmbed;

/// Hash of every embedded file, computed by `build.rs`. Reading it with `env!` makes cargo
/// recompile this crate (and so re-embed the files) whenever the frontend or assets change.
pub const EMBED_HASH: &str = env!("MEMCITY_EMBED_HASH");

#[derive(RustEmbed)]
#[folder = "../../frontend/dist"]
pub struct FrontendDist;

#[derive(RustEmbed)]
#[folder = "../../assets/buildings"]
#[include = "*.glb"]
#[include = "manifest.json"]
pub struct BuildingAssets;

#[derive(RustEmbed)]
#[folder = "../../assets/props"]
#[include = "*.glb"]
#[include = "manifest.json"]
pub struct PropAssets;

#[derive(RustEmbed)]
#[folder = "../../assets/streetkit"]
#[include = "*.glb"]
#[include = "manifest.json"]
pub struct StreetkitAssets;

const BUILDINGS_PREFIX: &str = "assets/buildings/";
const STREETKIT_PREFIX: &str = "assets/streetkit/";
const PROPS_PREFIX: &str = "assets/props/";

/// Content type by file extension.
pub fn content_type(path: &str) -> &'static str {
    let ext = path.rsplit('/').next().and_then(|f| f.rsplit_once('.')).map(|(_, e)| e);
    match ext.map(str::to_ascii_lowercase).as_deref() {
        Some("glb") => "model/gltf-binary",
        Some("gltf") => "model/gltf+json",
        Some("json") => "application/json",
        Some("html") | Some("htm") => "text/html; charset=utf-8",
        Some("js") | Some("mjs") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("wasm") => "application/wasm",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("ico") => "image/x-icon",
        Some("woff2") => "font/woff2",
        Some("woff") => "font/woff",
        Some("txt") => "text/plain; charset=utf-8",
        Some("map") => "application/json",
        _ => "application/octet-stream",
    }
}

fn file_response(path: &str, data: Vec<u8>) -> Response {
    let mut res = (StatusCode::OK, data).into_response();
    let headers = res.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type(path)));
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    res
}

fn plain_404(message: &str) -> Response {
    (
        StatusCode::NOT_FOUND,
        [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
        message.to_string(),
    )
        .into_response()
}

/// Bytes of an embedded building asset (`*.glb` / `manifest.json`).
pub fn building_asset(name: &str) -> Option<Vec<u8>> {
    BuildingAssets::get(name).map(|f| f.data.into_owned())
}

/// Bytes of an embedded prop asset (`*.glb` / `manifest.json`).
pub fn prop_asset(name: &str) -> Option<Vec<u8>> {
    PropAssets::get(name).map(|f| f.data.into_owned())
}

/// Bytes of an embedded street kit asset (`*.glb` / `manifest.json`).
pub fn streetkit_asset(name: &str) -> Option<Vec<u8>> {
    StreetkitAssets::get(name).map(|f| f.data.into_owned())
}

/// Resolves a request path (with leading `/`) to an embedded file.
///
/// `/assets/buildings/*`, `/assets/props/*` and `/assets/streetkit/*` map to the asset embeds. Everything else is looked up
/// in `frontend/dist` first (Vite also emits `/assets/index-*.js`), and extension-less paths fall back
/// to `index.html` for the single-page app.
pub fn serve_static(request_path: &str) -> Response {
    let path = request_path.trim_start_matches('/');
    if path.contains("..") || path.contains('\\') || path.contains('\0') {
        return plain_404("not found");
    }

    if let Some(rest) = path.strip_prefix(BUILDINGS_PREFIX) {
        return match BuildingAssets::get(rest) {
            Some(f) => file_response(rest, f.data.into_owned()),
            None => plain_404("not found"),
        };
    }
    if let Some(rest) = path.strip_prefix(STREETKIT_PREFIX) {
        return match StreetkitAssets::get(rest) {
            Some(f) => file_response(rest, f.data.into_owned()),
            None => plain_404("not found"),
        };
    }
    if let Some(rest) = path.strip_prefix(PROPS_PREFIX) {
        return match PropAssets::get(rest) {
            Some(f) => file_response(rest, f.data.into_owned()),
            None => plain_404("not found"),
        };
    }

    let lookup = if path.is_empty() { "index.html" } else { path };
    if let Some(f) = FrontendDist::get(lookup) {
        return file_response(lookup, f.data.into_owned());
    }
    let last = lookup.rsplit('/').next().unwrap_or(lookup);
    if !last.contains('.') {
        if let Some(f) = FrontendDist::get("index.html") {
            return file_response("index.html", f.data.into_owned());
        }
        return plain_404("frontend not built: run `bun install && bun run build` in frontend/");
    }
    plain_404("not found")
}
