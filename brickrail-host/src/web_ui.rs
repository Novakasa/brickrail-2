//! The built web UI, carried inside the host library and served to
//! browsers. See "Deployments" in `docs/design/architecture.md`.

use axum::http::{StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use include_dir::{Dir, include_dir};

/// `web/dist` as it was when this crate was built; empty when it was not
/// built then.
static WEB_UI_FILES: Dir = include_dir!("$BRICKRAIL_WEB_UI_DIR");

/// Whether this build carries a web UI.
pub fn is_embedded() -> bool {
    WEB_UI_FILES.get_file("index.html").is_some()
}

/// Answers a request for a file of the web UI.
pub async fn serve_web_ui_file(uri: Uri) -> Response {
    let path = match uri.path().trim_start_matches('/') {
        "" => "index.html",
        path => path,
    };
    match WEB_UI_FILES.get_file(path) {
        Some(file) => {
            let content_type = mime_guess::from_path(path).first_or_octet_stream();
            (
                [(header::CONTENT_TYPE, content_type.as_ref().to_string())],
                file.contents(),
            )
                .into_response()
        }
        None => StatusCode::NOT_FOUND.into_response(),
    }
}
