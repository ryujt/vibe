use crate::{
    agent, jobs::Jobs, presence::Presence, project_request::Request as ProjectRequest, site, turns,
    workspace, Instance, Result,
};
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
    presence: Option<Arc<Presence>>,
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
pub fn router(
    data: PathBuf,
    i: &Instance,
    grant: String,
    headless: bool,
    presence: Option<Arc<Presence>>,
) -> Router {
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
        presence,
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
#[derive(Clone)]
struct MarkNonce(String);

// Keep the raw file endpoint script-free. Only the interactive preview
// includes trusted marking code, authorized by a fresh response nonce.
fn marked_preview(source: &str) -> Response {
    let nonce = crate::token();
    let script = concat!(
        include_str!("../web/mark-layer.js"),
        "\n;\n",
        include_str!("../web/mark-frame.js")
    );
    let source = source.trim_start();
    let source = if source
        .get(..15)
        .is_some_and(|s| s.eq_ignore_ascii_case("<!doctype html>"))
    {
        &source[15..]
    } else {
        source
    };
    let html = format!(r#"<!doctype html><script nonce="{nonce}">{script}</script>{source}"#);
    let mut response = axum::response::Html(html).into_response();
    response.extensions_mut().insert(MarkNonce(nonce));
    response
}

async fn entry(State(app): State<Arc<App>>, req: Request) -> Response {
    let path = req.uri().path();
    let policy = if path == "/smartmd/diagram-frame.html" {
        "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data:; connect-src 'none'; frame-ancestors 'self'; base-uri 'none'; form-action 'none'; sandbox allow-scripts"
    } else if path.starts_with("/api/projects/") && path.ends_with("/screen-preview") {
        "default-src 'none'; style-src 'unsafe-inline'; img-src data:; frame-ancestors 'self'; base-uri 'none'; form-action 'none'; sandbox"
    } else if path.starts_with("/api/projects/") && path.ends_with("/image") {
        "default-src 'none'; style-src 'unsafe-inline'; frame-ancestors 'none'; sandbox"
    } else {
        "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; media-src 'self' blob:; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'self'"
    };
    let mut res = guard(app, req).await;
    let marked_policy;
    let policy = if let Some(MarkNonce(nonce)) = res.extensions_mut().remove::<MarkNonce>() {
        marked_policy = format!("default-src 'none'; script-src 'nonce-{nonce}'; style-src 'unsafe-inline'; img-src data:; frame-ancestors 'self'; base-uri 'none'; form-action 'none'; sandbox allow-scripts");
        marked_policy.as_str()
    } else {
        policy
    };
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
        if let Some(presence) = &app.presence {
            presence.extend(Duration::from_secs(60));
        }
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
    if let ["projects", id, "documents", "screens", revision, index, "screen-preview"] =
        parts.as_slice()
    {
        if method != Method::GET {
            return StatusCode::METHOD_NOT_ALLOWED.into_response();
        }
        let Ok(doc) = workspace::read_document(&app.data, id, "screens") else {
            return StatusCode::NOT_FOUND.into_response();
        };
        if doc["revision"] != *revision {
            return (
                StatusCode::CONFLICT,
                "화면이 변경되었습니다. 다시 열어 주세요.",
            )
                .into_response();
        }
        let source = doc["content"].as_str().unwrap_or_default();
        let screen = index
            .parse::<usize>()
            .ok()
            .and_then(|n| crate::screens::blocks(source).ok()?.into_iter().nth(n));
        return match screen {
            Some(item) if req.uri().query() == Some("marks") => marked_preview(&source[item.html]),
            Some(item) => axum::response::Html(source[item.html].to_owned()).into_response(),
            None => StatusCode::NOT_FOUND.into_response(),
        };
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
    if method == Method::GET && parts == ["presence"] {
        // 204 tells EventSource not to reconnect when nothing waits for the page to close.
        return match &app.presence {
            Some(presence) => presence.stream(),
            None => StatusCode::NO_CONTENT.into_response(),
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
        let Ok(b) = to_bytes(req.into_body(), 20 << 20).await else {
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
    // Read requests and cancellation must remain available while an agent is busy.
    if let Some(title) = work_title(m, &parts) {
        let route = parts[1..].join("/");
        let method = m.to_owned();
        let is_chat_creation = matches!(parts.as_slice(), ["projects", _, "chats"]);
        let result =
            tokio::spawn(async move { project_work(app, &method, &route, &title, body).await })
                .await
                .unwrap_or_else(|e| Err(e.to_string()));
        return match result {
            Ok(v) if is_chat_creation => (StatusCode::CREATED, Json(v)).into_response(),
            Err(message) if message == workspace::MISSING => error(StatusCode::NOT_FOUND, message),
            Err(message) if message == workspace::INVALID => {
                error(StatusCode::BAD_REQUEST, message)
            }
            other => json_response(other),
        };
    }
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
        ("GET", ["projects", id, "chats", chat, "jobs"]) => {
            json_response(app.jobs.list(&app.data, id, chat))
        }
        ("POST", ["projects", id, "chats", chat, "jobs", key, "cancel"]) => {
            json_response(app.jobs.cancel(id, chat, key))
        }
        ("GET", ["projects", _, "build"]) => {
            if let Some(answer) = site::handle(&app.data, m, &parts, &body).await {
                return json_response(answer);
            }
            StatusCode::NOT_FOUND.into_response()
        }
        _ => error(StatusCode::NOT_FOUND, "경로를 찾을 수 없습니다."),
    }
}
fn work_title(method: &str, path: &[&str]) -> Option<String> {
    let title = match (method, path) {
        ("POST", ["projects", _, "chats"]) => "새 채팅",
        ("POST", ["projects", _, "chats", _, "turns"]) => "채팅 요청",
        ("POST", ["projects", _, "documents", doc, "generate"]) => {
            return Some(format!("설계 문서 생성·개정 · {doc}"))
        }
        ("PUT", ["projects", _, "documents", doc]) => {
            return Some(format!("설계 문서 저장 · {doc}"))
        }
        ("POST", ["projects", _, "build"]) => "프로젝트 빌드",
        ("POST", ["projects", _, "build", "decision"]) => "빌드 도구 설치 결정",
        ("POST", ["projects", _, "run"]) => "프로젝트 실행",
        _ => return None,
    };
    Some(title.into())
}

// Keep work alive across WebView navigation and serialize the source operation and
// its checkpoint under the same lock, including manual saves and no-change requests.
async fn project_work(
    app: Arc<App>,
    method: &str,
    route: &str,
    title: &str,
    mut body: Value,
) -> Result<Value> {
    let mut parts = vec!["projects"];
    parts.extend(route.split('/'));
    let id = parts[1];
    if body.is_null() {
        body = json!({});
    }
    if !body.is_object() {
        return Err(workspace::INVALID.into());
    }
    let key = match body.get("requestId") {
        Some(value) => value
            .as_str()
            .filter(|v| valid_key(v))
            .ok_or("잘못된 요청 ID입니다.")?
            .to_owned(),
        None => crate::token(),
    };
    let lock = app.project_lock(id);
    let _guard = lock.lock().await;
    let service = app.clone();
    let target = route.to_owned();
    let verb = method.to_owned();
    let label = title.to_owned();
    let request_key = key.clone();
    let (request, cached, mut body) = tokio::task::spawn_blocking(move || {
        let (request, cached) =
            ProjectRequest::prepare(&service, &verb, &target, &label, &body, &request_key)?;
        Ok::<_, String>((request, cached, body))
    })
    .await
    .map_err(|e| e.to_string())??;
    if let Some(value) = cached {
        if let ["projects", _, "chats", chat, "turns"] = parts.as_slice() {
            app.jobs.reconcile_committed(&app.data, id, chat, &key)?;
        }
        // A preview URL belongs to the running process. Reopen it after restart
        // without checkpointing the same request a second time.
        if let ["projects", _, "run"] = parts.as_slice() {
            return site::handle(&app.data, method, &parts, &body)
                .await
                .unwrap();
        }
        return Ok(value);
    }
    body["requestId"] = json!(key);
    request.begin()?;
    let mut agent_started = false;
    let result = match (method, parts.as_slice()) {
        ("POST", ["projects", _, "chats", chat, "turns"]) => {
            turns::turn(&app, id, chat, body, &mut agent_started).await
        }
        ("POST", ["projects", _, "documents", doc, "generate"]) => {
            turns::document(&app, id, doc, &body, request.attempt(), &mut agent_started).await
        }
        ("POST", ["projects", _, "chats"]) => workspace::create_chat(
            &app.data,
            id,
            body["name"].as_str().unwrap_or(""),
            request.attempt(),
        ),
        ("PUT", ["projects", _, "documents", "screens"]) if body.get("screen").is_some() => {
            workspace::save_screen(&app.data, id, &body, request.attempt())
        }
        ("PUT", ["projects", _, "documents", doc]) => workspace::save_document_edit(
            &app.data,
            id,
            doc,
            body["content"].as_str().unwrap_or(""),
            body["revision"].as_str().unwrap_or(""),
            "",
            Some(request.attempt()),
        ),
        _ => site::handle(&app.data, method, &parts, &body)
            .await
            .unwrap(),
    };
    let record_failure =
        agent_started || matches!(parts.as_slice(), ["projects", _, "build" | "run"]);
    let data = app.data.clone();
    let project = id.to_owned();
    let cancelled = result
        .as_ref()
        .is_err_and(|message| message == turns::CANCELLED);
    let result = tokio::task::spawn_blocking(move || {
        request.finish(&data, &project, result, record_failure)
    })
    .await
    .map_err(|e| e.to_string())?;
    if let ["projects", _, "chats", chat, "turns"] = parts.as_slice() {
        if agent_started {
            app.jobs
                .finish(&app.data, id, chat, &key, &result, cancelled)?;
        }
    }
    result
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
