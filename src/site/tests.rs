use super::*;
use crate::workspace;
use serde_json::json;
use tempfile::{tempdir, TempDir};
struct Fixture {
    _t: TempDir,
    data: PathBuf,
    dir: PathBuf,
    id: String,
    chat: String,
}
async fn fixture() -> Fixture {
    let t = tempdir().unwrap();
    let dir = t.path().join("웹소스");
    fs::create_dir(&dir).unwrap();
    let data = t.path().join("앱데이터");
    let p = workspace::handle(&data, "POST", &["projects"], &json!({"path":dir}))
        .await
        .unwrap()
        .unwrap();
    let id = p["id"].as_str().unwrap().to_string();
    let chat = workspace::chats(&data, &id).unwrap()[0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    fs::write(dir.join("index.html"), "<h1>지도</h1>").unwrap();
    Fixture {
        _t: t,
        data,
        dir,
        id,
        chat,
    }
}
#[tokio::test]
async fn model_edit_writes_recover_with_receipt() {
    let f = fixture().await;
    let base = snapshot(&f.dir).unwrap();
    let edits = vec![
        Change {
            path: "index.html".into(),
            content: "새 지도".into(),
        },
        Change {
            path: "assets/app.js".into(),
            content: "const a = 1".into(),
        },
    ];
    assert!(apply(
        &f.data,
        &f.id,
        &f.dir,
        (&f.chat, "bad"),
        &base,
        &edits,
        || Err("저장 실패".into())
    )
    .is_err());
    assert_eq!(snapshot(&f.dir).unwrap(), base);
    assert!(!txn(&f.data, &f.id).exists());
    apply(
        &f.data,
        &f.id,
        &f.dir,
        (&f.chat, "ok"),
        &base,
        &edits,
        || workspace::add_turn(&f.data, &f.id, &f.chat, "ok", "입력", "결과"),
    )
    .unwrap();
    assert_eq!(
        workspace::messages(&f.data, &f.id, &f.chat)
            .unwrap()
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        fs::read_to_string(f.dir.join("index.html")).unwrap(),
        "새 지도"
    );
    let go_journal = json!({"ProjectPath":f.dir.canonicalize().unwrap(),"Chat":f.chat,"Request":"interrupted","Entries":[{"Path":"index.html","Before":STANDARD.encode("복구"),"After":STANDARD.encode("새 지도"),"Existed":true}]});
    save_json(&txn(&f.data, &f.id), &go_journal).unwrap();
    recover(&f.data, &f.id, &f.dir.canonicalize().unwrap()).unwrap();
    assert_eq!(
        fs::read_to_string(f.dir.join("index.html")).unwrap(),
        "복구"
    );
}
#[cfg(unix)]
#[tokio::test]
async fn launcher_can_run_after_apply_and_recovers_its_original_mode() {
    use std::os::unix::fs::PermissionsExt;
    let f = fixture().await;
    let root = workspace::project_dir(&f.data, &f.id).unwrap();
    let scripts = ["run.sh", "stop.sh"];
    let changes = scripts.map(|name| Change {
        path: name.into(),
        content: format!("#!/bin/sh\nprintf '%s' '{name}'\n"),
    });
    let apply_script = |commit_ok| {
        apply(
            &f.data,
            &f.id,
            &f.dir,
            (&f.chat, "launcher"),
            &source_snapshot(&root)?,
            &changes,
            || {
                if commit_ok {
                    Ok(())
                } else {
                    Err("저장 실패".into())
                }
            },
        )
    };
    apply_script(true).unwrap();
    for name in scripts {
        let path = f.dir.join(name);
        let output = std::process::Command::new(&path).output().unwrap();
        assert!(output.status.success());
        assert_eq!(output.stdout, name.as_bytes());
        assert!(!snapshot(&f.dir).unwrap().contains_key(name));
        assert!(!editable(&format!("sub/{name}")));
        fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
    }
    assert!(apply_script(false).is_err());
    for name in scripts {
        assert_eq!(launcher_mode(&root, name).unwrap(), Some(0o640));
    }
    apply_script(true).unwrap();
    for name in scripts {
        assert_eq!(launcher_mode(&root, name).unwrap(), Some(0o740));
    }
}

impl Fixture {
    async fn request(&self, method: &str, action: &str) -> R<Value> {
        handle(
            &self.data,
            method,
            &["projects", &self.id, action],
            &json!({}),
        )
        .await
        .unwrap()
    }
}
#[tokio::test]
async fn preview_checks_live_source_artifact_and_profile() {
    let f = fixture().await;
    assert_eq!(f.request("POST", "build").await.unwrap()["ready"], true);
    let preview = f.request("POST", "run").await.unwrap();
    assert_eq!(f.request("POST", "run").await.unwrap(), preview);
    let body = reqwest::get(preview["url"].as_str().unwrap())
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert_eq!(body, "<h1>지도</h1>");
    let dir = f.data.join("builds").join(&f.id);
    let file = dir.join("current.json");
    let mut receipt: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    receipt["Profile"] = json!("old");
    save_json(&file, &receipt).unwrap();
    assert!(f.request("POST", "run").await.is_err());
    assert_eq!(f.request("POST", "build").await.unwrap()["ready"], true);
    fs::write(
        dir.join(receipt["Output"].as_str().unwrap())
            .join("index.html"),
        "damaged",
    )
    .unwrap();
    assert_eq!(f.request("GET", "build").await.unwrap()["ready"], false);
    assert_eq!(f.request("POST", "build").await.unwrap()["ready"], true);
    fs::write(f.dir.join("index.html"), "changed").unwrap();
    assert!(f.request("POST", "run").await.is_err());
    fs::remove_file(f.dir.join("index.html")).unwrap();
    assert!(f.request("POST", "build").await.is_err());
    assert!(f.request("GET", "build").await.unwrap()["detail"]
        .as_str()
        .unwrap()
        .contains("실패"));
}
#[tokio::test]
#[ignore = "실제 Go 바이너리가 생성한 데이터 경로가 필요합니다"]
async fn real_go_catalog_and_receipt() {
    let dir = PathBuf::from(std::env::var_os("VIBE_GO_FIXTURE").expect("VIBE_GO_FIXTURE"));
    let data = dir.join("data");
    let id = fs::read_to_string(dir.join("id")).unwrap();
    let projects = workspace::handle(&data, "GET", &["projects"], &Value::Null)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(projects[0]["name"], "Go 이전 지도");
    assert_eq!(
        workspace::read_document(&data, &id, "requirements").unwrap()["content"],
        "Go 문서 초안"
    );
    let status = handle(&data, "GET", &["projects", &id, "build"], &Value::Null)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(status["ready"], true);
    let run = handle(&data, "POST", &["projects", &id, "run"], &Value::Null)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        reqwest::get(run["url"].as_str().unwrap())
            .await
            .unwrap()
            .text()
            .await
            .unwrap(),
        "<h1>Go 산출물</h1>"
    );
}
#[tokio::test]
#[ignore = "빈 PATH와 공식 macOS Node.js 다운로드를 사용하는 격리 시험"]
async fn official_node_download_and_resume() {
    assert!(node::supported());
    let f = fixture().await;
    assert!(
        node::probe(&f.data).await.is_none(),
        "Run the test binary with an empty PATH"
    );
    fs::write(f.dir.join("app.js"), "const ready=true;").unwrap();
    let approval = f.request("POST", "build").await.unwrap();
    let plan = approval["approval"]["id"].as_str().unwrap();
    assert_eq!(
        f.request("GET", "build").await.unwrap()["approval"]["id"],
        plan
    );
    let decide = |id: &str, approve| json!({"id":id,"approve":approve});
    let route = ["projects", f.id.as_str(), "build", "decision"];
    let rejected = handle(&f.data, "POST", &route, &decide(plan, false))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(rejected["ready"], false);
    assert_eq!(
        handle(&f.data, "POST", &route, &decide(plan, true))
            .await
            .unwrap()
            .unwrap(),
        rejected
    );
    let next = f.request("POST", "build").await.unwrap();
    let id = next["approval"]["id"].as_str().unwrap();
    assert_ne!(id, plan);
    let file = f.data.join("builds").join(&f.id).join("current.json");
    let mut receipt: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    receipt["Phase"] = json!("installing");
    receipt["Decisions"][id] = json!(true);
    save_json(&file, &receipt).unwrap();
    let status = f.request("GET", "build").await.unwrap();
    assert_eq!(status["approval"]["recheck"], true);
    let retry = handle(&f.data, "POST", &route, &decide(id, true))
        .await
        .unwrap()
        .unwrap();
    assert!(node::probe(&f.data).await.is_none());
    let final_id = retry["approval"]["id"].as_str().unwrap();
    assert_ne!(final_id, id);
    let built = handle(&f.data, "POST", &route, &decide(final_id, true))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(built["ready"], true);
    assert_eq!(node::probe(&f.data).await.unwrap().1, "v24.23.0");
    assert_eq!(f.request("GET", "build").await.unwrap()["ready"], true);
    assert!(f.request("POST", "run").await.is_ok());
}

#[tokio::test]
async fn replacement_folder_cannot_receive_a_pending_edit() {
    let f = fixture().await;
    let original = snapshot(&f.dir).unwrap();
    fs::rename(&f.dir, f.dir.with_extension("moved")).unwrap();
    fs::create_dir(&f.dir).unwrap();
    fs::write(f.dir.join("index.html"), &original["index.html"]).unwrap();
    let edit = Change {
        path: "index.html".into(),
        content: "후보".into(),
    };
    assert!(apply(
        &f.data,
        &f.id,
        &f.dir,
        (&f.chat, "id"),
        &original,
        &[edit],
        || Ok(())
    )
    .is_err());
    assert_eq!(snapshot(&f.dir).unwrap(), original);
}
