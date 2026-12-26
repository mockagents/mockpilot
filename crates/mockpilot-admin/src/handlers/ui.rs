use axum::body::Body;
use axum::http::{header, StatusCode};
use axum::response::IntoResponse;

#[cfg(feature = "embed-ui")]
use rust_embed::Embed;

#[cfg(feature = "embed-ui")]
#[derive(Embed)]
#[folder = "../../ui/dist/"]
struct UiAssets;

/// Serve the index.html for the embedded UI root.
pub async fn serve_ui_index() -> impl IntoResponse {
    serve_embedded_file("index.html")
}

/// Serve embedded UI assets by path (JS, CSS, images, fonts, etc.).
pub async fn serve_ui_assets(
    axum::extract::Path(path): axum::extract::Path<String>,
) -> impl IntoResponse {
    serve_embedded_file(&path)
}

#[cfg(feature = "embed-ui")]
fn serve_embedded_file(path: &str) -> axum::http::Response<Body> {
    match UiAssets::get(path) {
        Some(content) => {
            let mime = mime_from_ext(path);
            let mut builder = axum::http::Response::builder()
                .status(StatusCode::OK)
                .header(header::CONTENT_TYPE, mime);

            // Cache static assets aggressively (they have content hashes in filenames)
            if path.starts_with("assets/") {
                builder =
                    builder.header(header::CACHE_CONTROL, "public, max-age=31536000, immutable");
            }

            builder.body(Body::from(content.data.to_vec())).unwrap()
        }
        None => {
            if path
                .rsplit('/')
                .next()
                .is_some_and(|name| name.contains('.'))
            {
                return axum::http::Response::builder()
                    .status(StatusCode::NOT_FOUND)
                    .body(Body::empty())
                    .unwrap();
            }
            // SPA fallback: serve index.html for any non-file path.
            match UiAssets::get("index.html") {
                Some(content) => axum::http::Response::builder()
                    .status(StatusCode::OK)
                    .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
                    .body(Body::from(content.data.to_vec()))
                    .unwrap(),
                // The crate was built with `embed-ui` but `ui/dist/` was empty
                // (UI not built). Serve a helpful placeholder instead of 404.
                None => ui_not_built_response(),
            }
        }
    }
}

#[cfg(not(feature = "embed-ui"))]
fn serve_embedded_file(_path: &str) -> axum::http::Response<Body> {
    ui_not_built_response()
}

fn ui_not_built_response() -> axum::http::Response<Body> {
    axum::http::Response::builder()
        .status(StatusCode::SERVICE_UNAVAILABLE)
        .header(header::CONTENT_TYPE, "text/plain; charset=utf-8")
        .body(Body::from(
            "MockPilot admin UI is not available in this build.\n\
             Build it with `cd ui && npm install && npm run build`, then rebuild \
             the server with the `embed-ui` feature (enabled by default).",
        ))
        .unwrap()
}

#[cfg(feature = "embed-ui")]
fn mime_from_ext(path: &str) -> &'static str {
    match path.rsplit('.').next() {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "application/javascript",
        Some("css") => "text/css",
        Some("json") => "application/json",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("svg") => "image/svg+xml",
        Some("ico") => "image/x-icon",
        Some("woff2") => "font/woff2",
        Some("woff") => "font/woff",
        Some("ttf") => "font/ttf",
        Some("map") => "application/json",
        _ => "application/octet-stream",
    }
}
