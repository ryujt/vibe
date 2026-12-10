use super::*;

fn git(dir: &Path, args: &[&str]) -> String {
    let output = std::process::Command::new(env!("VIBE_BUNDLED_GIT"))
        .arg("-C")
        .arg(dir)
        .args(args)
        .env_clear()
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout)
        .unwrap()
        .trim_end()
        .to_owned()
}

fn answer(root: &Path, result: &str) {
    fs::write(
        root.join("bin/answer.json"),
        json!({"result":result, "is_error":false}).to_string(),
    )
    .unwrap();
}

async fn setup(root: &Path) -> Service {
    fixture_providers(root);
    // Put a failing Git first on PATH so accidental use is observable even if
    // this developer machine has Git installed elsewhere.
    let shim = root.join("bin/git");
    fs::write(
        &shim,
        "#!/bin/sh\necho called >> \"$HOME/path-git\"\nexit 88\n",
    )
    .unwrap();
    fs::set_permissions(shim, fs::Permissions::from_mode(0o700)).unwrap();
    let app = Service::start(root).await;
    app.post("skills", json!({"agent":"claude"})).await;
    app
}

async fn turns(app: &Service, project: &str) -> String {
    let route = format!("{project}/chats");
    let chats = app.get(&route).await;
    format!("{route}/{}/turns", chats[0]["id"].as_str().unwrap())
}

async fn conflict(app: &Service, method: Method, route: &str, body: &Value) {
    let response = app
        .http
        .request(method, format!("{}/api/{route}", app.origin))
        .header("Cookie", &app.cookie)
        .header("Origin", &app.origin)
        .json(body)
        .send()
        .await
        .unwrap();
    let status = response.status();
    let payload: Value = response.json().await.unwrap();
    assert_eq!(status, StatusCode::CONFLICT, "{route}: {payload}");
    assert!(payload["error"].is_string(), "{route}: {payload}");
}

// Recreate an interruption between the workspace save and journal completion.
// The service must be stopped, with a successful result waiting for its Git commit.
fn interrupt_before_recording_outcome(root: &Path, project: &Value) {
    let pending = root
        .join("data/request-history")
        .join(project["id"].as_str().unwrap())
        .join("pending.json");
    let mut record: Value = serde_json::from_slice(&fs::read(&pending).unwrap()).unwrap();
    assert!(record["outcome"]["Ok"].is_object(), "{record}");
    record["outcome"] = Value::Null;
    fs::write(pending, serde_json::to_vec(&record).unwrap()).unwrap();
}

#[tokio::test]
async fn new_main_records_each_request_and_replays_chat_and_document_once() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let mut app = setup(root).await;
    let project = app.post("projects", json!({"name":"요청별 이력"})).await;
    let dir = Path::new(project["path"].as_str().unwrap());
    let base = format!("projects/{}", project["id"].as_str().unwrap());
    let chat = turns(&app, &base).await;
    assert_eq!(git(dir, &["symbolic-ref", "HEAD"]), "refs/heads/main");
    assert_eq!(git(dir, &["rev-list", "--count", "HEAD"]), "1");
    let request = json!({"requestId":"first-chat","input":"service smoke"});
    let (first, duplicate) = tokio::join!(
        app.post(&chat, request.clone()),
        app.post(&chat, request.clone())
    );
    assert_eq!(first, duplicate);
    assert_eq!(git(dir, &["rev-list", "--count", "HEAD"]), "2");
    assert_eq!(
        git(dir, &["show", "HEAD:index.html"]),
        "<!doctype html><title>Vibe smoke</title>"
    );
    assert_eq!(fs::read_to_string(root.join("calls")).unwrap(), "called\n");

    let previous_tree = git(dir, &["rev-parse", "HEAD^{tree}"]);
    answer(root, &json!({"reply":"완료","files":[]}).to_string());
    app.post(
        &chat,
        json!({"input":"질문만 합니다", "requestId":"question"}),
    )
    .await;
    assert_eq!(git(dir, &["rev-list", "--count", "HEAD"]), "3");
    assert_eq!(git(dir, &["rev-parse", "HEAD^{tree}"]), previous_tree);

    let doc = format!("{base}/documents/goal");
    let generate = format!("{doc}/generate");
    let generation =
        json!({"input":"목표를 기록해 주세요", "revision":"missing", "requestId":"goal-v1"});
    answer(root, "# 목표");
    let saved = app.post(&generate, generation.clone()).await;
    assert_eq!(git(dir, &["show", "HEAD:docs/goal.md"]), "# 목표");
    assert_eq!(git(dir, &["rev-list", "--count", "HEAD"]), "4");

    app.child.kill().await.unwrap();
    let mut app = Service::start(root).await;
    let saved_head = git(dir, &["rev-parse", "HEAD"]);
    assert_eq!(app.post(&chat, request).await, first);
    assert_eq!(
        app.post(&generate, generation).await["content"],
        saved["content"]
    );
    assert_eq!(git(dir, &["rev-parse", "HEAD"]), saved_head);

    let edit = json!({"content":"# 수정한 목표", "revision":saved["revision"]});
    app.api(Method::PUT, &doc, Some(&edit)).await;
    assert_eq!(git(dir, &["show", "HEAD:docs/goal.md"]), "# 수정한 목표");
    assert_eq!(git(dir, &["rev-list", "--count", "HEAD"]), "5");
    let latest = git(dir, &["rev-parse", "HEAD"]);
    conflict(
        &app,
        Method::PUT,
        &doc,
        &json!({"content":"충돌", "revision":"missing"}),
    )
    .await;
    assert_eq!(git(dir, &["rev-parse", "HEAD"]), latest);
    assert_eq!(git(dir, &["status", "--porcelain"]), "");

    app.post(&format!("{base}/chats"), json!({"name":"두 번째 채팅"}))
        .await;
    assert_eq!(git(dir, &["rev-list", "--count", "HEAD"]), "6");
    assert_eq!(
        app.post(&format!("{base}/build"), json!({})).await["ready"],
        true
    );
    assert_eq!(git(dir, &["rev-list", "--count", "HEAD"]), "7");
    let run = format!("{base}/run");
    let run_request = json!({"requestId":"local-preview"});
    let initial_url = app.post(&run, run_request.clone()).await;
    assert_eq!(git(dir, &["rev-list", "--count", "HEAD"]), "8");
    app.child.kill().await.unwrap();
    let app = Service::start(root).await;
    let restarted_url = app.post(&run, run_request).await;
    assert_ne!(initial_url["url"], restarted_url["url"]);
    assert_eq!(
        app.http
            .get(restarted_url["url"].as_str().unwrap())
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    assert_eq!(git(dir, &["rev-list", "--count", "HEAD"]), "8");
    fs::remove_file(dir.join("index.html")).unwrap();
    conflict(&app, Method::POST, &format!("{base}/build"), &json!({})).await;
    assert_eq!(git(dir, &["rev-list", "--count", "HEAD"]), "9");
    assert!(git(dir, &["log", "-1", "--format=%s"]).contains("실패"));
    assert!(!root.join("path-git").exists());
}

#[tokio::test]
async fn direct_agent_success_failure_and_cancellation_record_actual_files() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let app = setup(root).await;
    let bin = root.join("bin");
    fs::rename(bin.join("claude"), bin.join("claude-base")).unwrap();
    fs::write(
        bin.join("claude"),
        r#"#!/bin/sh
if [ "$1" != "-p" ]; then exec "${0%/*}/claude-base" "$@"; fi
/bin/cat >/dev/null
mode=$(/bin/cat "${0%/*}/mode")
echo "$mode" > actual.txt
case "$mode" in
  success)
    /bin/rm obsolete.txt
    /bin/mkdir -p node_modules
    echo unused > node_modules/cache.js
    echo private > .env
    echo '{"type":"result","result":"직접 실행 완료"}' ;;
  retry)
    echo called >> "$HOME/retry-executions"
    while [ ! -f "$HOME/release-retry" ]; do /bin/sleep 0.05; done
    echo '{"type":"result","result":"복구 완료"}' ;;
  failure) exit 2 ;;
  cancel) exec /bin/sleep 20 ;;
esac
"#,
    )
    .unwrap();
    fs::set_permissions(bin.join("claude"), fs::Permissions::from_mode(0o700)).unwrap();
    let dir = root.join("기존 프로젝트");
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("obsolete.txt"), "초기 파일").unwrap();
    fs::write(dir.join(".editorconfig"), "root = true").unwrap();
    fs::create_dir(dir.join("assets")).unwrap();
    fs::write(dir.join("assets/logo.bin"), [0x00, 0x80, 0xff]).unwrap();
    std::os::unix::fs::symlink("assets/logo.bin", dir.join("logo-link")).unwrap();
    fs::write(dir.join("run.sh"), "#!/bin/sh\nexit 0\n").unwrap();
    fs::set_permissions(dir.join("run.sh"), fs::Permissions::from_mode(0o700)).unwrap();
    let project = app.post("projects", json!({"path":dir})).await;
    assert!(!dir.join(".git").exists());
    let base = format!("projects/{}", project["id"].as_str().unwrap());
    let chat = turns(&app, &base).await;
    app.api(Method::PUT, "settings", Some(&json!({"fullAccess":true})))
        .await;

    fs::write(bin.join("mode"), "success").unwrap();
    app.post(
        &chat,
        json!({"requestId":"direct-success", "input":"직접 바꾸기"}),
    )
    .await;
    assert_eq!(git(&dir, &["show", "HEAD^:obsolete.txt"]), "초기 파일");
    assert_eq!(git(&dir, &["show", "HEAD:actual.txt"]), "success");
    assert_eq!(git(&dir, &["show", "HEAD:.editorconfig"]), "root = true");
    assert_eq!(
        git(&dir, &["rev-parse", "HEAD:assets/logo.bin"]),
        git(&dir, &["hash-object", "assets/logo.bin"])
    );
    assert_eq!(git(&dir, &["show", "HEAD:logo-link"]), "assets/logo.bin");
    assert!(git(&dir, &["ls-tree", "HEAD", "logo-link"]).starts_with("120000 blob "));
    assert!(git(&dir, &["ls-tree", "HEAD", "run.sh"]).starts_with("100755 blob "));
    let files = git(&dir, &["ls-tree", "-r", "--name-only", "HEAD"]);
    for excluded in ["obsolete.txt", "node_modules/cache.js", ".env"] {
        assert!(!files.lines().any(|line| line == excluded), "{files}");
    }
    let count = |dir| {
        git(dir, &["rev-list", "--count", "HEAD"])
            .parse::<usize>()
            .unwrap()
    };
    let success_count = count(&dir);
    fs::write(bin.join("mode"), "failure").unwrap();
    conflict(
        &app,
        Method::POST,
        &chat,
        &json!({"input":"중간 실패", "requestId":"direct-failure"}),
    )
    .await;
    assert_eq!(count(&dir), success_count + 1);
    assert_eq!(git(&dir, &["show", "HEAD:actual.txt"]), "failure");

    fs::write(bin.join("mode"), "cancel").unwrap();
    let request = json!({"input":"작업 중 취소", "requestId":"direct-cancel"});
    let cancel = async {
        tokio::time::timeout(Duration::from_secs(5), async {
            while fs::read(dir.join("actual.txt")).unwrap() != b"cancel\n" {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .expect("agent wrote its partial change");
        let chat_route = chat.strip_suffix("/turns").unwrap();
        app.post(
            &format!("{chat_route}/jobs/direct-cancel/cancel"),
            json!({}),
        )
        .await
    };
    let (_, cancelled) = tokio::join!(conflict(&app, Method::POST, &chat, &request), cancel);
    assert_eq!(cancelled["cancelled"], true);
    assert_eq!(count(&dir), success_count + 2);
    assert_eq!(git(&dir, &["show", "HEAD:actual.txt"]), "cancel");

    // Hold the Git ref after preflight so that the agent succeeds but Vibe
    // cannot publish its commit. Replay after a restart must finish it once.
    let mut app = app;
    fs::write(bin.join("mode"), "retry").unwrap();
    let retry = json!({"input":"이력 저장 재시도", "requestId":"direct-retry"});
    let ref_lock = dir.join(".git/refs/heads/main.lock");
    let hold_ref = async {
        tokio::time::timeout(Duration::from_secs(5), async {
            while !root.join("retry-executions").is_file() {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .expect("agent reached its last operation");
        fs::File::create_new(&ref_lock).unwrap();
        fs::write(root.join("release-retry"), "").unwrap();
    };
    tokio::join!(conflict(&app, Method::POST, &chat, &retry), hold_ref);
    assert_eq!(count(&dir), success_count + 2);
    app.child.kill().await.unwrap();
    interrupt_before_recording_outcome(root, &project);
    fs::remove_file(ref_lock).unwrap();
    let app = Service::start(root).await;
    assert_eq!(app.post(&chat, retry.clone()).await["content"], "복구 완료");
    assert_eq!(app.post(&chat, retry).await["content"], "복구 완료");
    assert_eq!(git(&dir, &["show", "HEAD:actual.txt"]), "retry");
    assert_eq!(count(&dir), success_count + 3);
    assert_eq!(
        fs::read(root.join("retry-executions")).unwrap(),
        b"called\n"
    );
    assert!(!root.join("path-git").exists());
}

#[tokio::test]
async fn persisted_document_and_new_chat_recover_before_journal_outcome() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let mut app = setup(root).await;
    let project = app.post("projects", json!({"name":"작업 결과 복구"})).await;
    let dir = Path::new(project["path"].as_str().unwrap());
    let base = format!("projects/{}", project["id"].as_str().unwrap());
    let docs = format!("{base}/documents/goal");
    let generate = format!("{docs}/generate");
    let chats = format!("{base}/chats");
    let ref_lock = dir.join(".git/refs/heads/main.lock");
    let doc_request =
        json!({"input":"목표 작성", "requestId":"doc-recovery", "revision":"missing"});
    answer(root, "# 최초 응답");

    fs::File::create_new(&ref_lock).unwrap();
    conflict(&app, Method::POST, &generate, &doc_request).await;
    let written = app.get(&docs).await;
    assert_eq!(written["content"], "# 최초 응답");
    assert_eq!(git(dir, &["rev-list", "--count", "HEAD"]), "1");
    app.child.kill().await.unwrap();
    interrupt_before_recording_outcome(root, &project);
    fs::remove_file(&ref_lock).unwrap();
    answer(root, "# 두 번째 호출");
    let mut app = Service::start(root).await;
    assert_eq!(app.post(&generate, doc_request.clone()).await, written);
    assert_eq!(app.post(&generate, doc_request).await, written);
    assert_eq!(git(dir, &["show", "HEAD:docs/goal.md"]), "# 최초 응답");
    assert_eq!(git(dir, &["rev-list", "--count", "HEAD"]), "2");

    let chat_request = json!({"name":"복구할 대화", "requestId":"create-recovery"});
    fs::File::create_new(&ref_lock).unwrap();
    conflict(&app, Method::POST, &chats, &chat_request).await;
    let created = app.get(&chats).await;
    assert_eq!(created.as_array().unwrap().len(), 2);
    assert_eq!(created[0]["name"], "복구할 대화");
    app.child.kill().await.unwrap();
    interrupt_before_recording_outcome(root, &project);
    fs::remove_file(ref_lock).unwrap();
    let app = Service::start(root).await;
    assert_eq!(app.post(&chats, chat_request).await, created[0]);
    assert_eq!(app.get(&chats).await, created);
    assert_eq!(git(dir, &["rev-list", "--count", "HEAD"]), "3");
}

#[tokio::test]
async fn external_branch_and_staged_index_survive_rejected_requests() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let app = setup(root).await;
    let project = app.post("projects", json!({"name":"사용자 브랜치"})).await;
    let dir = Path::new(project["path"].as_str().unwrap());
    let doc = format!(
        "projects/{}/documents/goal",
        project["id"].as_str().unwrap()
    );
    let edit = json!({"content":"# 목표", "revision":"missing"});
    let initial = git(dir, &["rev-parse", "HEAD"]);
    git(dir, &["switch", "-c", "external"]);
    conflict(&app, Method::PUT, &doc, &edit).await;
    assert_eq!(git(dir, &["symbolic-ref", "HEAD"]), "refs/heads/external");
    assert_eq!(git(dir, &["rev-parse", "main"]), initial);
    assert!(!dir.join("docs/goal.md").exists());

    git(dir, &["switch", "main"]);
    fs::write(dir.join("external.txt"), "staged").unwrap();
    git(dir, &["add", "external.txt"]);
    fs::write(dir.join("external.txt"), "unstaged").unwrap();
    conflict(&app, Method::PUT, &doc, &edit).await;
    assert_eq!(git(dir, &["rev-parse", "HEAD"]), initial);
    assert_eq!(git(dir, &["show", ":external.txt"]), "staged");
    assert_eq!(fs::read(dir.join("external.txt")).unwrap(), b"unstaged");
    assert!(!dir.join("docs/goal.md").exists());
}
