//! Exercise the same headless executable, grant exchange, and routes as the desktop UI.
#![cfg(unix)]

use reqwest::{Client, Method, StatusCode, Url};
use serde_json::{json, Value};
use std::{fs, os::unix::fs::PermissionsExt, path::Path, process::Stdio, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    process::{Child, Command},
};

struct Service {
    child: Child,
    http: Client,
    origin: String,
    cookie: String,
}

impl Service {
    async fn start(root: &Path) -> Self {
        Self::start_with(root, &[]).await
    }
    async fn start_with(root: &Path, options: &[&str]) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_vibe"))
            .env_clear()
            .env("HOME", root)
            .env("PATH", root.join("bin"))
            .env("VIBE_FIXTURE_LOG", root.join("calls"))
            .arg("--headless")
            .arg("--data")
            .arg(root.join("data"))
            .arg("--port")
            .arg("0")
            .args(options)
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        let mut output = BufReader::new(child.stdout.take().unwrap());
        let mut line = String::new();
        tokio::time::timeout(Duration::from_secs(10), output.read_line(&mut line))
            .await
            .unwrap()
            .unwrap();
        let link = Url::parse(line.split_whitespace().last().expect("startup grant URL")).unwrap();
        let host = link.host_str().unwrap();
        assert!(host.ends_with(".localhost"));
        let socket = ([127, 0, 0, 1], link.port().unwrap()).into();
        let http = Client::builder()
            .no_proxy()
            .resolve(host, socket)
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(10))
            .build()
            .unwrap();
        let origin = link.origin().ascii_serialization();
        assert_eq!(
            http.get(format!("{origin}/api/projects"))
                .send()
                .await
                .unwrap()
                .status(),
            StatusCode::FORBIDDEN
        );
        let grant = http.get(link.clone()).send().await.unwrap();
        assert!(grant.status().is_redirection());
        let cookie = grant.headers()["set-cookie"]
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_owned();
        assert!(!http
            .get(link)
            .send()
            .await
            .unwrap()
            .headers()
            .contains_key("set-cookie"));
        Self {
            child,
            http,
            origin,
            cookie,
        }
    }

    async fn api(&self, method: Method, path: &str, body: Option<&Value>) -> Value {
        let mut req = self
            .http
            .request(method, format!("{}/api/{path}", self.origin))
            .header("Cookie", &self.cookie)
            .header("Origin", &self.origin);
        if let Some(v) = body {
            req = req.json(v)
        }
        let response = req.send().await.unwrap();
        let status = response.status();
        let payload = response.json::<Value>().await.unwrap();
        assert!(status.is_success(), "{path}: {status} {payload}");
        payload
    }

    async fn get(&self, path: &str) -> Value {
        self.api(Method::GET, path, None).await
    }
    async fn post(&self, path: &str, payload: Value) -> Value {
        self.api(Method::POST, path, Some(&payload)).await
    }
}

fn fixture_providers(root: &Path) {
    fs::create_dir(root.join("bin")).unwrap();
    let claude = root.join("bin/claude");
    fs::write(&claude, include_bytes!("fixtures/service-claude.sh")).unwrap();
    fs::set_permissions(&claude, fs::Permissions::from_mode(0o700)).unwrap();

    // Finder may extend PATH to look for locally installed CLIs. Shadow every
    // supported provider so the smoke test never probes real user accounts.
    for id in ["codex", "gemini"] {
        let path = root.join("bin").join(id);
        fs::write(&path, b"#!/bin/sh\nexit 1\n").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
    }
}

#[tokio::test]
async fn full_access_chat_runs_in_project_and_persists_across_restart() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    fixture_providers(root);
    let mut app = Service::start(root).await;
    assert_eq!(app.get("settings").await["fullAccess"], false);
    app.api(Method::PUT, "settings", Some(&json!({"fullAccess":true})))
        .await;
    app.api(
        Method::PUT,
        "settings",
        Some(&json!({"root":root.join("projects")})),
    )
    .await;
    app.child.kill().await.unwrap();
    let app = Service::start(root).await;
    assert_eq!(app.get("settings").await["fullAccess"], true);
    app.post("skills", json!({"agent":"claude"})).await;
    let folder = root.join("실행 테스트");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("package.json"), "{}").unwrap();
    let project = app.post("projects", json!({"path":folder})).await;
    let base = format!("projects/{}/chats", project["id"].as_str().unwrap());
    let chats = app.get(&base).await;
    let path = format!("{base}/{}/turns", chats[0]["id"].as_str().unwrap());
    let request = json!({"requestId":"direct","input":"full access fixture"});
    for _ in 0..2 {
        assert_eq!(
            app.post(&path, request.clone()).await["content"],
            "직접 실행 완료"
        );
    }
    assert_eq!(
        fs::read_to_string(folder.join("direct-run.log")).unwrap(),
        "executed\n"
    );
}

#[tokio::test]
async fn headless_setup_turn_build_preview_and_restart() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    fixture_providers(root);
    let mut app = Service::start(root).await;
    let landing = app
        .http
        .get(format!("{}/", app.origin))
        .header("Cookie", &app.cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(landing.status(), StatusCode::OK);
    assert!(landing.text().await.unwrap().contains("/app.js"));
    let profiles = app.get("agents").await;
    assert_eq!(
        profiles
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["id"] == "claude")
            .unwrap()["status"],
        "needs_skills"
    );
    let selected = app.post("skills", json!({"agent":"claude"})).await;
    assert_eq!(selected["ready"], true);
    app.api(
        Method::PUT,
        "settings",
        Some(&json!({"root":root.join("projects")})),
    )
    .await;
    let project = app.post("projects", json!({"name":"서비스 테스트"})).await;
    let project_route = format!("projects/{}", project["id"].as_str().unwrap());
    let chats = app.get(&format!("{project_route}/chats")).await;
    let chat = format!("{project_route}/chats/{}", chats[0]["id"].as_str().unwrap());
    let turn = json!({"requestId":"smoke-turn","input":"service smoke"});
    let reply = app.post(&format!("{chat}/turns"), turn.clone()).await;
    assert!(reply["content"]
        .as_str()
        .unwrap()
        .contains("fixture completed"));
    assert_eq!(app.post(&format!("{chat}/turns"), turn).await, reply);
    assert_eq!(
        fs::read_to_string(root.join("calls"))
            .unwrap()
            .lines()
            .count(),
        1
    );
    let messages = app.get(&format!("{chat}/messages")).await;
    assert_eq!(messages.as_array().unwrap().len(), 2);
    assert_eq!(
        app.get(&format!("{chat}/jobs")).await[0]["status"],
        "completed"
    );

    let build = app.post(&format!("{project_route}/build"), json!({})).await;
    assert_eq!(build["ready"], true, "{build}");
    let run = app.post(&format!("{project_route}/run"), json!({})).await;
    let preview = Url::parse(run["url"].as_str().unwrap()).unwrap();
    assert_ne!(preview.origin().ascii_serialization(), app.origin);
    assert_eq!(preview.host_str(), Some("127.0.0.1"));
    let html = app
        .http
        .get(preview)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .text()
        .await
        .unwrap();
    assert_eq!(html, "<!doctype html><title>Vibe smoke</title>");

    app.child.kill().await.unwrap();
    let mut restored = Service::start(root).await;
    assert_eq!(restored.get("projects").await[0]["id"], project["id"]);
    assert_eq!(restored.get(&format!("{chat}/messages")).await, messages);
    assert_eq!(
        restored.get(&format!("{project_route}/build")).await["ready"],
        true
    );
    let profiles = restored.get("agents").await;
    assert!(profiles
        .as_array()
        .unwrap()
        .iter()
        .any(|a| a["id"] == "claude" && a["selected"] == true && a["ready"] == true));
    restored
        .api(
            Method::DELETE,
            &project_route,
            Some(&json!({"deleteFiles":false})),
        )
        .await;
    assert_eq!(restored.get("projects").await, json!([]));
    assert!(Path::new(project["path"].as_str().unwrap())
        .join("index.html")
        .is_file());
    let id = project["id"].as_str().unwrap();
    assert!(!root.join("data/jobs").join(id).exists());
    assert!(!root.join("data/builds").join(id).exists());
    assert!(!root.join(format!("data/events/{id}.jsonl")).exists());
    restored.child.kill().await.unwrap();
}

#[tokio::test]
async fn chat_and_document_edits_can_read_later_design_sections() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    fixture_providers(root);
    let mut app = Service::start(root).await;
    app.post("skills", json!({"agent":"claude"})).await;
    let folder = root.join("design");
    fs::create_dir_all(folder.join("docs")).unwrap();
    fs::write(
        folder.join("docs/features.md"),
        format!(
            "{}\n## Acceptance criteria\nDesign detail 947",
            "요구사항 ".repeat(5200)
        ),
    )
    .unwrap();
    let project = app
        .post("projects", json!({"name":"설계 참조", "path":folder}))
        .await;
    let base = format!("projects/{}", project["id"].as_str().unwrap());
    let chats = app.get(&format!("{base}/chats")).await;
    let turns = format!("{base}/chats/{}/turns", chats[0]["id"].as_str().unwrap());
    let request = "archive lookup fixture";
    let reply = app.post(&turns, json!({"input":request})).await;
    assert_eq!(reply["content"], "설계 확인 완료");
    let edited = app
        .post(
            &format!("{base}/documents/goal/generate"),
            json!({"input":request, "revision":"missing"}),
        )
        .await;
    assert_eq!(edited["content"], "설계 확인 완료");
    assert_eq!(
        fs::read_to_string(root.join("calls")).unwrap(),
        "lookup\nlookup\n"
    );
    app.child.kill().await.unwrap();
}

#[tokio::test]
async fn project_design_documents_are_generated_and_revised_independently() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    fixture_providers(root);
    let mut app = Service::start(root).await;
    app.post("skills", json!({"agent":"claude"})).await;
    let folder = root.join("design");
    fs::create_dir(&folder).unwrap();
    let project = app
        .post("projects", json!({"name":"문서","path":folder}))
        .await;
    let base = format!("projects/{}/documents", project["id"].as_str().unwrap());
    let expected = [
        ("goal", "목표", "산책 경로를 저장한다."),
        ("features", "기능 목록", "- 경로에 이름 붙이기"),
        ("events", "이벤트 목록", "- 경로가 저장됨"),
        ("navigation", "네비게이션 다이어그램", "```navigation\nHome --> Map : 경로 열기\n```"),
        ("jobflow", "Job Flow", "```jobflow\nscope: 경로 저장\nObject: 사용자, 앱\n사용자.On저장 --> 앱.message.경로저장요청\n```"),
        ("screens", "화면 설계", "## 경로 목록\n```html\n<html><body>산책 목록</body></html>\n```"),
    ];
    let tree = app.get(&base).await;
    assert_eq!(tree.as_array().unwrap().len(), expected.len());
    assert!(!folder.join("docs").exists());
    for (item, (id, name, body)) in tree.as_array().unwrap().iter().zip(expected) {
        assert_eq!(
            *item,
            json!({"id":id,"name":name,"legacy":false,"written":false})
        );
        fs::write(
            root.join("bin/answer.json"),
            json!({"result":body,"is_error":false}).to_string(),
        )
        .unwrap();
        let input = if id == "goal" {
            "산책 기록 앱을 만들어요."
        } else {
            ""
        };
        let doc = app
            .post(
                &format!("{base}/{id}/generate"),
                json!({"input":input,"revision":"missing"}),
            )
            .await;
        assert_eq!(doc["content"], body);
    }
    let goal = app.get(&format!("{base}/goal")).await;
    let revised = "산책 경로를 저장하고 다시 연다.";
    fs::write(
        root.join("bin/answer.json"),
        json!({"result":revised,"is_error":false}).to_string(),
    )
    .unwrap();
    app.post(
        &format!("{base}/goal/generate"),
        json!({"input":"다시 열기를 추가해 주세요.","revision":goal["revision"]}),
    )
    .await;
    for (id, _, body) in expected {
        if id == "screens" {
            assert_eq!(
                fs::read_to_string(folder.join("docs/screens/01-경로 목록.html")).unwrap(),
                "<html><body>산책 목록</body></html>"
            );
            assert!(!folder.join("docs/screens.md").exists());
            continue;
        }
        assert_eq!(
            fs::read_to_string(folder.join("docs").join(format!("{id}.md"))).unwrap(),
            if id == "goal" { revised } else { body }
        );
    }
    fs::write(folder.join("docs/requirements.md"), "이전 요구사항").unwrap();
    let tree = app.get(&base).await;
    let items = tree.as_array().unwrap();
    assert_eq!(items.len(), expected.len() + 1);
    assert!(items.iter().all(|item| item["written"] == true));
    assert_eq!(
        items[expected.len()],
        json!({"id":"requirements","name":"요구사항","legacy":true,"written":true})
    );
    app.child.kill().await.unwrap();
}

#[cfg(target_os = "macos")]
#[path = "cases/smartmd.rs"]
mod smartmd;

#[cfg(target_os = "macos")]
#[path = "cases/webkit.rs"]
mod webkit;

#[path = "cases/startup.rs"]
mod startup;

#[path = "cases/git_history.rs"]
mod git_history;

#[path = "cases/project_context.rs"]
mod project_context;

#[cfg(target_os = "macos")]
#[path = "cases/marks.rs"]
mod marks;

#[path = "cases/recording.rs"]
mod recording;
