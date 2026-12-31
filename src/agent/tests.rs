use super::*;
use serde_json::json;

#[test]
fn receipt_migration_integrity_and_repair() {
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path();
    let legacy = base.join("bundle-legacy");
    fs::create_dir(&legacy).unwrap();
    fs::write(
        legacy.join("manifest.json"),
        r#"[{"id":"develop","version":"1"}]"#,
    )
    .unwrap();
    fs::write(
        base.join("receipt.json"),
        r#"{"selected":"codex","bundles":{"codex":"bundle-legacy"}}"#,
    )
    .unwrap();
    let mut receipt = Receipt::read(base).unwrap();
    assert!(receipt.prepare(base, "claude", BundleAction::Use).is_err());
    receipt.prepare(base, "codex", BundleAction::Use).unwrap();
    assert!(!legacy.exists());
    let first = receipt.bundles["codex"].clone();
    let verified = receipt.load(base, "codex").unwrap();
    assert!(verified.instructions.contains("name: project-guides"));
    assert!(verified.instructions.contains("name: vibe-workflow"));
    assert!(verified
        .resources
        .contains_key("guides/prd-writing-guide.md"));
    let smartmd = verified.resources["guides/tools/smartmd-output.md"];
    assert_eq!(
        verified.resources["guides/diagram-output-guide.md"],
        smartmd
    );
    assert!(verified.instructions.contains(smartmd));
    for guide in [
        "navigation-diagram-guide",
        "state-diagram-guide",
        "job-flow-diagram-guide",
    ] {
        assert!(verified
            .resources
            .contains_key(format!("guides/{guide}.md").as_str()));
    }
    assert!(!verified.resources.contains_key("../private"));
    // Go's manifest uses struct field order. Equivalent JSON must stay valid.
    let manifest = base.join(&first).join("manifest.json");
    let value: Value = serde_json::from_slice(&fs::read(&manifest).unwrap()).unwrap();
    assert_eq!(value.as_array().unwrap().len(), 2);
    fs::write(manifest, serde_json::to_vec(&value).unwrap()).unwrap();
    let mut receipt = Receipt::read(base).unwrap();
    receipt.prepare(base, "codex", BundleAction::Use).unwrap();
    assert_eq!(first, receipt.bundles["codex"]);
    fs::write(
        base.join(&first)
            .join("project-guides/guides/diagram-output-guide.md"),
        "damaged",
    )
    .unwrap();
    assert!(receipt.load(base, "codex").is_err());
    receipt.prepare(base, "codex", BundleAction::Use).unwrap();
    assert_ne!(first, receipt.bundles["codex"]);
    assert!(!base.join(&first).exists());
}

#[test]
fn manual_reinstall_replaces_current_skills_and_preserves_selection() {
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path();
    let mut receipt = Receipt::default();
    receipt
        .prepare(base, "claude", BundleAction::Install)
        .unwrap();
    receipt
        .prepare(base, "codex", BundleAction::Install)
        .unwrap();
    let codex = receipt.bundles["codex"].clone();
    let previous = receipt.bundles["claude"].clone();
    receipt
        .prepare(base, "claude", BundleAction::Reinstall)
        .unwrap();
    let saved = Receipt::read(base).unwrap();
    assert_eq!(saved.selected, "codex");
    assert_eq!(saved.bundles["codex"], codex);
    assert_ne!(saved.bundles["claude"], previous);
    assert!(!base.join(previous).exists());
    saved.load(base, "claude").unwrap();
}

#[test]
fn adapter_failure_and_incomplete_output() {
    assert!(providers::answer("claude", r#"{"result":"incomplete","is_error":true}"#).is_err());
    assert!(providers::answer("gemini", r#"{"response":"partial","error":{"code":400}}"#).is_err());
    assert!(providers::answer(
        "codex",
        r#"{"type":"item.completed","item":{"type":"agent_message","text":"partial"}}"#
    )
    .is_err());
    assert_eq!(providers::answer("codex","{\"type\":\"item.completed\",\"item\":{\"type\":\"agent_message\",\"text\":\"done\"}}\n{\"type\":\"turn.completed\"}").unwrap(),"done");
}

#[cfg(unix)]
#[tokio::test]
async fn dropping_future_kills_process_group() {
    let tmp = tempfile::tempdir().unwrap();
    let marker = tmp.path().join("survived");
    let run = process::run(
        Path::new("/bin/sh"),
        &[
            "-c",
            "(echo started > started; /bin/sleep 0.4; echo survived > survived) & wait",
        ],
        tmp.path(),
        "",
        None,
    );
    assert!(
        tokio::time::timeout(std::time::Duration::from_millis(120), run)
            .await
            .is_err()
    );
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    assert!(tmp.path().join("started").exists());
    assert!(!marker.exists());
}

#[tokio::test]
async fn unknown_routes_and_invalid_requests() {
    let tmp = tempfile::tempdir().unwrap();
    assert!(handle(tmp.path(), "GET", &["other"], &Value::Null)
        .await
        .is_none());
    assert!(handle(
        tmp.path(),
        "POST",
        &["skills"],
        &json!({"agent":"../claude"})
    )
    .await
    .unwrap()
    .is_err());
    assert!(ask(
        tmp.path(),
        None,
        "hello",
        &[],
        &mut Index::default(),
        |_| {}
    )
    .await
    .is_err());
}

#[cfg(unix)]
#[tokio::test]
#[ignore = "invoked as a child of installed_cli_wire with an isolated environment"]
async fn isolated_cli_client() {
    let Ok(id) = std::env::var("VIBE_TEST_PROVIDER") else {
        return;
    };
    let data = tempfile::tempdir().unwrap();
    let body = json!({"agent":id});
    let configured = handle(data.path(), "POST", &["skills"], &body)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(configured["ready"], true);
    assert_eq!(configured["selected"], true);
    let selected = handle(data.path(), "POST", &["agents", "select"], &body)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(selected["id"], id);
    let inventory = handle(data.path(), "GET", &["agents"], &Value::Null)
        .await
        .unwrap()
        .unwrap();
    let agents = inventory.as_array().unwrap();
    assert_eq!(agents.len(), 3);
    assert_eq!(
        agents
            .iter()
            .filter(|v| v["selected"] == true && v["ready"] == true)
            .count(),
        1
    );
    let folder = private_temp("vibe-marks-", None).unwrap();
    let image = folder.path().canonicalize().unwrap().join("marks-1.png");
    fs::write(&image, include_bytes!("../../tests/fixtures/mark.png")).unwrap();
    let images = [image];
    let reply = ask(
        data.path(),
        None,
        "Synthetic local transport marker 7824",
        &images,
        &mut Index::transport_fixture(),
        |_| {},
    )
    .await
    .unwrap();
    assert_eq!(reply, "fixture reply");
    let project = tempfile::tempdir().unwrap();
    let reply = ask(
        data.path(),
        Some(project.path()),
        "Direct image fixture",
        &images,
        &mut Index::default(),
        |_| {},
    )
    .await
    .unwrap();
    assert_eq!(reply, "image received");
    if id == "claude" {
        let project = tempfile::tempdir().unwrap();
        fs::write(
            project.path().join("package.json"),
            r#"{"scripts":{"test":"node check.cjs"}}"#,
        )
        .unwrap();
        fs::write(
            project.path().join("check.cjs"),
            "require('node:fs').writeFileSync('verified', 'ok'); console.log('VIBE_TEST_PASSED');",
        )
        .unwrap();
        let result = ask(
            data.path(),
            Some(project.path()),
            "Direct project execution fixture",
            &[],
            &mut Index::default(),
            |_| {},
        )
        .await
        .unwrap();
        assert_eq!(result, "npm test passed");
        assert_eq!(fs::read(project.path().join("verified")).unwrap(), b"ok");
        fs::write(
            project.path().join("background.sh"),
            "for i in $(seq 1 100); do if test -f release; then echo ok > survived; exit 0; fi; sleep 0.1; done\n",
        ).unwrap();
        let mut sections = Index::default();
        let call = ask(
            data.path(),
            Some(project.path()),
            "Direct project execution fixture: background completion fixture",
            &[],
            &mut sections,
            |_| {},
        );
        let result = tokio::time::timeout(std::time::Duration::from_secs(6), call)
            .await
            .expect("returned result while background command was running")
            .unwrap();
        assert_eq!(result, "background started");
        fs::write(project.path().join("release"), "").unwrap();
        for _ in 0..50 {
            if project.path().join("survived").exists() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        assert_eq!(fs::read(project.path().join("survived")).unwrap(), b"ok\n");
    }
}

#[cfg(unix)]
#[test]
#[ignore = "requires Python and all three supported CLIs; uses only local mock model endpoints"]
fn installed_cli_wire() {
    let bin = std::env::current_exe().unwrap();
    let status = std::process::Command::new("python3")
        .arg("-c")
        .arg(include_str!("wire_fixture.py"))
        .arg(bin)
        .status()
        .unwrap();
    assert!(status.success());
}

#[test]
fn lookups_cannot_be_confused_with_document_answers() {
    let lookup = r#"{"vibe_search_context":{"query":"출발"}}"#;
    for query in [
        lookup.to_owned(),
        format!("```JSON\n{lookup}\n```"),
        format!("```json\n{lookup}"),
    ] {
        assert!(lookup_request(&query).unwrap().is_some());
    }
    for bad in [
        r#"{"vibe_read_context":"#,
        r#"{"vibe_status":"조회"}"#,
        r#"{"vibe_read_context":[],"reply":"완료"}"#,
        r#"[{"vibe_read_context":[]}]"#,
        r#"{"vibe_read_guide":[]}"#,
    ] {
        assert!(lookup_request(bad).is_err());
    }
    assert!(lookup_request(&format!("# 예제\n```json\n{lookup}\n```"))
        .unwrap()
        .is_none());
    assert!(lookup_request(r#"{"reply":"완료","files":[]}"#)
        .unwrap()
        .is_none());
}
