use super::*;
use axum::{
    extract::Path as RoutePath,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
    Router,
};
use std::sync::{Arc, LazyLock, Mutex};
struct Preview {
    digest: String,
    url: String,
    worker: tokio::task::JoinHandle<()>,
}
static PREVIEWS: LazyLock<Mutex<BTreeMap<PathBuf, Preview>>> =
    LazyLock::new(|| Mutex::new(BTreeMap::new()));
pub(crate) fn stop_preview(key: &Path) {
    if let Some(preview) = PREVIEWS.lock().unwrap().remove(key) {
        preview.worker.abort();
    }
}
pub(super) async fn serve(key: &Path, hash: &str, assets: Snapshot) -> R<Value> {
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .map_err(err)?;
    let host = listener.local_addr().map_err(err)?.to_string();
    let prefix = format!("/{}/", Uuid::new_v4().simple());
    let url = format!("http://{host}{prefix}");
    let mut all = PREVIEWS.lock().map_err(err)?;
    if let Some(prev) = all.get(key) {
        if prev.digest == hash && !prev.worker.is_finished() {
            return Ok(serde_json::json!({"url":prev.url}));
        }
    }
    let assets = Arc::new(assets);
    let respond = move |headers: HeaderMap, name: String| -> Response {
        if headers.get("host").and_then(|v| v.to_str().ok()) != Some(&host) {
            return StatusCode::NOT_FOUND.into_response();
        }
        match assets.get(&name) {
            Some(bytes) => (
                [
                    (
                        "Content-Type",
                        mime_guess::from_path(&name)
                            .first_or_octet_stream()
                            .as_ref(),
                    ),
                    ("X-Content-Type-Options", "nosniff"),
                    ("Cache-Control", "no-store"),
                    ("Referrer-Policy", "no-referrer"),
                ],
                bytes.clone(),
            )
                .into_response(),
            None => StatusCode::NOT_FOUND.into_response(),
        }
    };
    let index = respond.clone();
    let app = Router::new()
        .route(
            &prefix,
            get(move |h: HeaderMap| async move { index(h, "index.html".into()) }),
        )
        .route(
            &format!("{prefix}{{*name}}"),
            get(move |h: HeaderMap, RoutePath(n): RoutePath<String>| async move { respond(h, n) }),
        );
    let worker = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    if let Some(old) = all.insert(
        key.into(),
        Preview {
            digest: hash.into(),
            url: url.clone(),
            worker,
        },
    ) {
        old.worker.abort()
    }
    Ok(serde_json::json!({"url":url}))
}
