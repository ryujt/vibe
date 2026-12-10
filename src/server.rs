use crate::{agent, jobs::Jobs, site, turns, workspace, Instance, Result};
use axum::{
    body::{to_bytes, Body},
    extract::{Request, State},
    http::{HeaderMap, Method, StatusCode},
    response::{IntoResponse, Redirect, Response},
    Json, Router,
};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
include!(concat!(env!("OUT_DIR"), "/web.rs"));

pub(crate) struct App {
    pub data: PathBuf,
    pub jobs: Jobs,
    project_locks: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    host: String,
    session: String,
    activation: String,
    cookie: String,
    headless: bool,
    grants: Mutex<HashMap<String, Instant>>,
}
impl App {
    pub fn project_lock(&self, id: &str) -> Arc<tokio::sync::Mutex<()>> {
        self.project_locks
            .lock()
            .unwrap()
            .entry(id.into())
            .or_default()
            .clone()
    }
}
pub fn router(data: PathBuf, i: &Instance, grant: String, headless: bool) -> Router {
    let host = i.host();
    let app = Arc::new(App {
        data,
        jobs: Jobs::default(),
        project_locks: Mutex::default(),
        session: crate::token(),
        cookie: format!("vibe_{}", host.replace(':', "_")),
        host,
        activation: i.key.clone(),
        headless,
        grants: Mutex::new(HashMap::from([(
            grant,
            Instant::now() + Duration::from_secs(24 * 3600),
        )])),
    });
    Router::new().fallback(entry).with_state(app)
}
fn header<'a>(headers: &'a HeaderMap, key: &str) -> &'a str {
    headers.get(key).and_then(|s| s.to_str().ok()).unwrap_or("")
}
fn error(code: StatusCode, msg: impl AsRef<str>) -> Response {
    (code, Json(json!({"error":msg.as_ref()}))).into_response()
}
fn json_response(result: Result<Value>) -> Response {
    match result {
        Ok(v) => Json(v).into_response(),
        Err(e) => error(StatusCode::CONFLICT, e),
    }
}
async fn entry(State(app): State<Arc<App>>, req: Request) -> Response {
    let path = req.uri().path();
    let policy = if path == "/smartmd/diagram-frame.html" {
        "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data:; connect-src 'none'; frame-ancestors 'self'; base-uri 'none'; form-action 'none'; sandbox allow-scripts"
    } else if path.starts_with("/api/projects/") && path.ends_with("/image") {
        "default-src 'none'; style-src 'unsafe-inline'; frame-ancestors 'none'; sandbox"
    } else {
        "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'self'"
    };
    let mut res = guard(app, req).await;
    let h = res.headers_mut();
    for (k, v) in [
        ("cache-control", "no-store"),
        ("referrer-policy", "no-referrer"),
        ("x-content-type-options", "nosniff"),
        ("content-security-policy", policy),
    ] {
        h.insert(k, v.parse().unwrap());
    }
    res
}
async fn guard(app: Arc<App>, req: Request) -> Response {
    let path = req.uri().path().to_owned();
    let h = req.headers();
    let method = req.method().clone();
    if header(h, "host") != app.host {
        return error(StatusCode::FORBIDDEN, "잘못된 호스트입니다.");
    }
    if method == Method::POST
        && path == "/activate"
        && header(h, "origin").is_empty()
        && header(h, "authorization") == format!("Bearer {}", app.activation)
    {
        let token = crate::token();
        let mut grants = app.grants.lock().unwrap();
        grants.retain(|_, until| *until > Instant::now());
        grants.insert(token.clone(), Instant::now() + Duration::from_secs(60));
        #[cfg(target_os = "macos")]
        if !app.headless && header(h, "x-vibe-show") == "1" {
            crate::desktop::show()
        }
        let mode = if app.headless { "0" } else { "1" };
        return ([("x-vibe-desktop", mode)], Json(token)).into_response();
    }
    if method == Method::GET && path.starts_with("/open/") {
        let mut resp = Redirect::to("/").into_response();
        if app
            .grants
            .lock()
            .unwrap()
            .remove(&path[6..])
            .is_some_and(|t| t > Instant::now())
        {
            resp.headers_mut().insert(
                "set-cookie",
                format!(
                    "{}={}; Path=/; HttpOnly; SameSite=Strict",
                    app.cookie, app.session
                )
                .parse()
                .unwrap(),
            );
        }
        return resp;
    }
    let expected = format!("{}={}", app.cookie, app.session);
    if !header(h, "cookie").split(';').any(|c| c.trim() == expected) {
        return error(
            StatusCode::FORBIDDEN,
            "Vibe를 다시 실행해 작업 공간을 열어 주세요.",
        );
    }
    let origin = header(h, "origin");
    if (!origin.is_empty() && origin != format!("http://{}", app.host))
        || matches!(header(h, "sec-fetch-site"), "cross-site" | "same-site")
    {
        return error(StatusCode::FORBIDDEN, "잘못된 요청 출처입니다.");
    }
    if !path.starts_with("/api/") {
        if method != Method::GET && method != Method::HEAD {
            return error(StatusCode::METHOD_NOT_ALLOWED, "잘못된 요청입니다.");
        }
        let name = if path == "/" {
            "index.html"
        } else {
            path.trim_start_matches('/')
        };
        return match WEB.iter().find(|(k, _)| *k == name) {
            Some((_, data)) => (
                [(
                    "content-type",
                    mime_guess::from_path(name)
                        .first_or_octet_stream()
                        .to_string(),
                )],
                Body::from(*data),
            )
                .into_response(),
            None => StatusCode::NOT_FOUND.into_response(),
        };
    }
    let parts: Vec<_> = path[5..].split('/').collect();
    if !parts.iter().all(|p| valid_key(p)) {
        return error(StatusCode::BAD_REQUEST, "잘못된 API 경로입니다.");
    }
    if let ["projects", id, "image"] = parts.as_slice() {
        if method != Method::GET {
            return StatusCode::METHOD_NOT_ALLOWED.into_response();
        }
        #[derive(serde::Deserialize)]
        struct ImageQuery {
            path: String,
        }
        let Ok(query) = axum::extract::Query::<ImageQuery>::try_from_uri(req.uri()) else {
            return StatusCode::BAD_REQUEST.into_response();
        };
        return match workspace::read_image(&app.data, id, &query.path) {
            Ok((mime, bytes)) => ([("content-type", mime)], Body::from(bytes)).into_response(),
            Err(_) => StatusCode::NOT_FOUND.into_response(),
        };
    }
    if let ["projects", id, "events"] = parts.as_slice() {
        if method == Method::GET {
            if workspace::project_path(&app.data, id).is_err() {
                return error(StatusCode::NOT_FOUND, "프로젝트를 찾을 수 없습니다.");
            }
            let cursor = header(h, "last-event-id");
            let seq = if cursor.is_empty() {
                0
            } else if let Ok(n) = cursor.parse() {
                n
            } else {
                return error(StatusCode::BAD_REQUEST, "사건 번호가 잘못되었습니다.");
            };
            return crate::jobs::stream(app, id.to_string(), seq);
        }
    }
    let mut body = Value::Null;
    if method != Method::GET && method != Method::HEAD {
        if header(h, "content-type").split(';').next() != Some("application/json") {
            return error(
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                "JSON 요청이 필요합니다.",
            );
        }
        let Ok(b) = to_bytes(req.into_body(), 9 << 20).await else {
            return error(StatusCode::PAYLOAD_TOO_LARGE, "요청 크기가 너무 큽니다.");
        };
        if !b.is_empty() {
            match serde_json::from_slice(&b) {
                Ok(v) => body = v,
                Err(_) => return error(StatusCode::BAD_REQUEST, "JSON 요청을 확인해 주세요."),
            }
        }
    }
    let m = method.as_str();
    let _delete_guard = if let ("DELETE", ["projects", id]) = (m, parts.as_slice()) {
        match app.project_lock(id).try_lock_owned() {
            Ok(guard) => Some(guard),
            Err(_) => {
                return error(
                    StatusCode::CONFLICT,
                    "진행 중인 프로젝트 작업이 끝난 뒤 다시 삭제해 주세요.",
                )
            }
        }
    } else {
        None
    };
    if let Some(answer) = workspace::handle(&app.data, m, &parts, &body).await {
        if let ("DELETE", ["projects", id]) = (m, parts.as_slice()) {
            if answer.is_ok() {
                site::stop_preview(&app.data.join("builds").join(id));
                app.jobs.close_events(id);
            }
        }
        return match answer {
            Ok(value)
                if matches!(
                    (m, parts.as_slice()),
                    ("POST", ["projects"] | ["projects", _, "chats"])
                ) =>
            {
                (StatusCode::CREATED, Json(value)).into_response()
            }
            Err(message) if message == workspace::MISSING => error(StatusCode::NOT_FOUND, message),
            Err(message)
                if message == workspace::INVALID || message == "절대 경로를 입력해 주세요" =>
            {
                error(StatusCode::BAD_REQUEST, message)
            }
            other => json_response(other),
        };
    }
    if let Some(answer) = agent::handle(&app.data, m, &parts, &body).await {
        return json_response(answer);
    }
    match (m, parts.as_slice()) {
        ("POST", ["folder"]) => json_response(pick_folder().await),
        ("POST", ["projects", id, "chats", chat, "turns"]) => {
            let id = id.to_string();
            let chat = chat.to_string();
            // Detach model work from WebView navigation. An explicit cancel request stops it.
            json_response(
                tokio::spawn(async move { turns::turn(app, &id, &chat, body).await })
                    .await
                    .unwrap_or_else(|e| Err(e.to_string())),
            )
        }
        ("GET", ["projects", id, "chats", chat, "jobs"]) => {
            json_response(app.jobs.list(&app.data, id, chat))
        }
        ("POST", ["projects", id, "chats", chat, "jobs", key, "cancel"]) => {
            json_response(app.jobs.cancel(id, chat, key))
        }
        ("POST", ["projects", id, "documents", doc, "generate"]) => {
            json_response(turns::document(&app, id, doc, &body).await)
        }
        (_, ["projects", id, "build", ..] | ["projects", id, "run"]) => {
            let lock = app.project_lock(id);
            let _guard = if method == Method::POST {
                Some(lock.lock().await)
            } else {
                None
            };
            if let Some(answer) = site::handle(&app.data, m, &parts, &body).await {
                return json_response(answer);
            }
            StatusCode::NOT_FOUND.into_response()
        }
        _ => error(StatusCode::NOT_FOUND, "경로를 찾을 수 없습니다."),
    }
}
pub fn valid_key(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
}
async fn pick_folder() -> Result<Value> {
    #[cfg(target_os = "macos")]
    {
        let out = tokio::process::Command::new("/usr/bin/osascript")
            .args([
                "-e",
                "POSIX path of (choose folder with prompt \"Vibe에서 사용할 폴더 선택\")",
            ])
            .kill_on_drop(true)
            .output()
            .await
            .map_err(|e| e.to_string())?;
        if out.status.success() {
            return Ok(json!({"path":String::from_utf8_lossy(&out.stdout).trim_end()}));
        }
    }
    Err("폴더 선택이 취소되었거나 지원되지 않습니다. 폴더 경로를 직접 입력해 주세요.".into())
}
