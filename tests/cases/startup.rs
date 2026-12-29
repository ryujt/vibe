use super::*;
use sha2::{Digest, Sha256};
use std::os::unix::fs::MetadataExt;
use std::path::PathBuf;

fn generation(root: &Path) -> PathBuf {
    let base = root.join("data/agent");
    let receipt: Value =
        serde_json::from_slice(&fs::read(base.join("receipt.json")).unwrap()).unwrap();
    base.join(receipt["bundles"]["claude"].as_str().unwrap())
}

fn previous_release(root: &Path) -> PathBuf {
    let dir = generation(root);
    let file = dir.join("manifest.json");
    let mut old: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    let previous = b"---\nname: vibe-workflow\n---\nPrevious release workflow text\n";
    fs::write(dir.join("vibe-workflow/SKILL.md"), previous).unwrap();
    for skill in old.as_array_mut().unwrap() {
        if skill["id"] == "vibe-workflow" {
            skill["files"]["SKILL.md"] = json!(hex::encode(Sha256::digest(previous)));
        }
        skill["version"] = json!("previous-release")
    }
    fs::write(file, serde_json::to_vec(&old).unwrap()).unwrap();
    dir
}

fn manifest(root: &Path) -> Value {
    serde_json::from_slice(&fs::read(generation(root).join("manifest.json")).unwrap()).unwrap()
}

#[cfg(target_os = "macos")]
#[tokio::test]
#[ignore = "requires a macOS graphical session, Cocoa/WebKit, and Xcode Command Line Tools"]
async fn project_deletion_choices_in_webkit() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    fixture_providers(root);
    let reader = webkit::compile(root).await;
    let app = Service::start(root).await;
    app.post("skills", json!({"agent":"claude"})).await;
    let keep = root.join("keep");
    let remove = root.join("remove");
    for dir in [&keep, &remove] {
        fs::create_dir(dir).unwrap();
        fs::write(dir.join("file.txt"), "contents").unwrap();
    }
    let first = app.post("projects", json!({"path":keep})).await;
    let second = app.post("projects", json!({"path":remove})).await;
    webkit::run(
        root,
        &reader,
        "delete-project-browser.js",
        json!({"keepId":first["id"], "removeId":second["id"]}),
    )
    .await;
    assert_eq!(fs::read(keep.join("file.txt")).unwrap(), b"contents");
    assert!(!remove.exists());
    assert_eq!(app.get("projects").await, json!([]));
}

async fn create_chat(app: &Service, root: &Path) -> String {
    let folder = root.join("fixture-project");
    fs::create_dir(&folder).unwrap();
    let project = app
        .post("projects", json!({"name":"Startup fixture","path":folder}))
        .await;
    let route = format!("projects/{}/chats", project["id"].as_str().unwrap());
    let chats = app.get(&route).await;
    format!("{route}/{}", chats[0]["id"].as_str().unwrap())
}

#[tokio::test]
async fn selected_profile_and_automatic_upgrade_on_ask_or_probe() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    fixture_providers(root);
    let mut app = Service::start(root).await;
    assert_eq!(app.get("agents/selected").await, Value::Null);
    assert!(!root.join("data/agent/receipt.json").exists());
    app.post("skills", json!({"agent":"claude"})).await;
    let selected = json!({"id":"claude","name":"Claude Code"});
    assert_eq!(app.get("agents/selected").await, selected);
    let current = manifest(root);
    let workflow = fs::read(generation(root).join("vibe-workflow/SKILL.md")).unwrap();
    let chat = create_chat(&app, root).await;

    let before = previous_release(root);
    // No status scan or setup action occurs between the old install and this model request.
    let turn = app
        .post(
            &format!("{chat}/turns"),
            json!({"requestId":"stale-ask","input":"service smoke"}),
        )
        .await;
    assert!(turn["content"]
        .as_str()
        .unwrap()
        .contains("fixture completed"));
    assert_ne!(before, generation(root));
    assert_eq!(manifest(root), current);
    assert_eq!(
        fs::read(generation(root).join("vibe-workflow/SKILL.md")).unwrap(),
        workflow
    );

    let before = previous_release(root);
    let profiles = app.get("agents").await;
    assert!(profiles
        .as_array()
        .unwrap()
        .iter()
        .any(|v| v["id"] == "claude" && v["ready"] == true && v["selected"] == true));
    assert_ne!(before, generation(root));
    assert_eq!(manifest(root), current);
    assert_eq!(
        fs::read(generation(root).join("vibe-workflow/SKILL.md")).unwrap(),
        workflow
    );
    let dir = generation(root);
    let manifest_file = dir.join("manifest.json");
    let original = fs::metadata(&manifest_file).unwrap();
    let receipt = root.join("data/agent/receipt.json");
    let original_receipt = fs::metadata(&receipt).unwrap();
    app.child.kill().await.unwrap();

    let mut restarted = Service::start(root).await;
    assert_eq!(restarted.get("agents/selected").await, selected);
    let _ = restarted.get("agents").await;
    assert_eq!(generation(root), dir);
    let unchanged = fs::metadata(manifest_file).unwrap();
    assert_eq!(
        (unchanged.ino(), unchanged.modified().unwrap()),
        (original.ino(), original.modified().unwrap())
    );
    let persisted = fs::metadata(receipt).unwrap();
    assert_eq!(
        (persisted.ino(), persisted.modified().unwrap()),
        (original_receipt.ino(), original_receipt.modified().unwrap())
    );
    restarted.child.kill().await.unwrap();
}

#[cfg(target_os = "macos")]
#[tokio::test]
#[ignore = "requires a macOS graphical session, Cocoa/WebKit, and Xcode Command Line Tools"]
async fn fresh_opens_setup_and_configured_projects_open_with_a_missing_cli_or_old_skills() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    fixture_providers(root);
    let reader = webkit::compile(root).await;
    let mut app = Service::start(root).await;
    // Unavailable providers are explicit fixtures and record any expensive startup probe.
    let claude = root.join("bin/claude");
    let working = fs::read(&claude).unwrap();
    let unavailable = b"#!/bin/sh\necho probed >> \"$HOME/probes\"\nexit 1\n";
    for name in ["claude", "codex", "gemini"] {
        fs::write(root.join("bin").join(name), unavailable).unwrap();
    }
    webkit::run(
        root,
        &reader,
        "startup-browser.js",
        json!({"scenario":"fresh","hasProject":false}),
    )
    .await;
    assert!(
        root.join("probes").exists(),
        "initial setup did not scan any CLI"
    );
    fs::remove_file(root.join("probes")).unwrap();
    fs::write(&claude, &working).unwrap();
    app.post("skills", json!({"agent":"claude"})).await;
    create_chat(&app, root).await;
    app.child.kill().await.unwrap();

    // This machine has no system-wide Claude. On a machine which does, shadow it
    // with an unavailable fixture so no user account can accidentally be probed.
    let system_cli = ["/opt/homebrew/bin/claude", "/usr/local/bin/claude"]
        .iter()
        .any(|p| Path::new(p).exists());
    if system_cli {
        fs::write(&claude, unavailable).unwrap();
    } else {
        fs::remove_file(&claude).unwrap();
    }
    let mut app = Service::start(root).await;
    assert_eq!(
        app.get("agents/selected").await,
        json!({"id":"claude","name":"Claude Code"})
    );
    webkit::run(
        root,
        &reader,
        "startup-browser.js",
        json!({"scenario":"configured but unavailable","hasProject":true}),
    )
    .await;
    assert!(!root.join("probes").exists());
    app.child.kill().await.unwrap();

    fs::write(&claude, &working).unwrap();
    fs::set_permissions(&claude, fs::Permissions::from_mode(0o700)).unwrap();
    previous_release(root);
    let mut app = Service::start(root).await;
    webkit::run(
        root,
        &reader,
        "startup-browser.js",
        json!({"scenario":"outdated skill bundle","hasProject":true}),
    )
    .await;
    app.get("agents").await;
    let installed = generation(root);
    webkit::run(
        root,
        &reader,
        "startup-browser.js",
        json!({"scenario":"manual skill reinstall","hasProject":true}),
    )
    .await;
    assert_ne!(installed, generation(root));
    assert!(!installed.exists());
    app.child.kill().await.unwrap();
}

#[tokio::test]
async fn exits_after_the_last_page_closes_only_when_requested() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    fixture_providers(root);
    let open = |app: &Service| {
        app.http
            .get(format!("{}/api/presence", app.origin))
            .header("cookie", &app.cookie)
            .timeout(Duration::from_secs(60))
            .send()
    };
    let mut app = Service::start(root).await;
    assert_eq!(open(&app).await.unwrap().status(), StatusCode::NO_CONTENT);
    app.child.kill().await.unwrap();

    let mut app = Service::start_with(root, &["--exit-on-close"]).await;
    let page = open(&app).await.unwrap();
    assert_eq!(page.status(), StatusCode::OK);
    drop(page);
    // A reload reconnects before the service gives up on the page.
    tokio::time::sleep(Duration::from_secs(2)).await;
    let page = open(&app).await.unwrap();
    let waited = tokio::time::timeout(Duration::from_secs(12), app.child.wait()).await;
    assert!(waited.is_err(), "service stopped while a page was open");
    drop(page);
    let status = tokio::time::timeout(Duration::from_secs(20), app.child.wait())
        .await
        .expect("service kept running after its last page closed")
        .unwrap();
    assert!(status.success());
    assert!(!root.join("data/instance.json").exists());
}
