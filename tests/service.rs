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
    restored.child.kill().await.unwrap();
}

#[cfg(target_os = "macos")]
#[path = "cases/smartmd.rs"]
mod smartmd;

#[cfg(target_os = "macos")]
#[path = "cases/webkit.rs"]
mod webkit;

#[path = "cases/startup.rs"]
mod startup;
