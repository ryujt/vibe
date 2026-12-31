use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};

pub(super) async fn setup(root: &Path) -> Service {
    fixture_providers(root);
    let cli = root.join("bin/claude");
    fs::rename(&cli, root.join("bin/claude-base")).unwrap();
    fs::write(&cli, include_bytes!("../fixtures/context-claude.sh")).unwrap();
    fs::set_permissions(cli, fs::Permissions::from_mode(0o700)).unwrap();
    let app = Service::start(root).await;
    app.post("skills", json!({"agent":"claude"})).await;
    app
}

pub(super) fn answer(root: &Path, result: &str) {
    fs::write(
        root.join("response.json"),
        json!({"type":"result", "result":result}).to_string(),
    )
    .unwrap();
}

fn lookup(root: &Path, kind: &str, query: &str, id: &str) {
    let search = json!({"vibe_search_context":{"query":query, "kind":kind, "page":0}});
    let read = json!({"vibe_read_context":[id]});
    answer(root, &format!("```json\n{search}\n```"));
    fs::rename(root.join("response.json"), root.join("search.json")).unwrap();
    answer(root, &read.to_string());
    fs::rename(root.join("response.json"), root.join("read.json")).unwrap();
}

fn check_lookup(root: &Path, id: &str, hit: &str, detail: &str) {
    let initial = fs::read_to_string(root.join("before-search")).unwrap();
    assert!(initial.contains("vibe_search_context") && initial.contains("vibe_read_context"));
    assert!(!initial.contains(hit) && !initial.contains(detail));
    let results = fs::read_to_string(root.join("before-read")).unwrap();
    assert!(results.contains(id) && results.contains(hit) && !results.contains(detail));
    let final_prompt = fs::read_to_string(root.join("calls")).unwrap();
    assert!(final_prompt.contains(detail));
}

async fn project(app: &Service, dir: &Path) -> (String, String) {
    let project = app.post("projects", json!({"path":dir})).await;
    let base = format!("projects/{}", project["id"].as_str().unwrap());
    let chats = app.get(&format!("{base}/chats")).await;
    let turns = format!("{base}/chats/{}/turns", chats[0]["id"].as_str().unwrap());
    (base, turns)
}

#[tokio::test]
async fn document_can_search_and_read_old_chat_without_saving_lookup_json() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let app = setup(root).await;
    let dir = root.join("archive");
    fs::create_dir(&dir).unwrap();
    let (base, turns) = project(&app, &dir).await;
    let old = format!(
        "{}산책로 번호 W317 {} 남쪽 출구",
        "기록 ".repeat(200),
        "설명 ".repeat(500)
    );
    answer(root, r#"{"reply":"산책로 확인","files":[]}"#);
    app.post(&turns, json!({"input":old})).await;
    // Push the first exchange beyond the initial history budget.
    answer(
        root,
        &json!({"reply":"거리 ".repeat(1300),"files":[]}).to_string(),
    );
    for n in 1..=4 {
        app.post(
            &turns,
            json!({"input":format!("{n} {}", "구간 ".repeat(1300))}),
        )
        .await;
    }

    lookup(root, "chat", "산책로 번호", "chat/1/1");
    answer(root, "# 산책로 안내");
    let doc = app
        .post(
            &format!("{base}/documents/goal/generate"),
            json!({"input":"이전 대화에서 합의한 목표를 정리해 주세요","revision":"missing"}),
        )
        .await;
    check_lookup(root, "chat/1/1", "W317", "남쪽 출구");
    assert_eq!(doc["content"], "# 산책로 안내");
    assert_eq!(
        fs::read_to_string(dir.join("docs/goal.md")).unwrap(),
        "# 산책로 안내"
    );
}

#[tokio::test]
async fn reading_one_source_chunk_does_not_authorize_a_whole_file_replacement() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let app = setup(root).await;
    let dir = root.join("partial");
    fs::create_dir(&dir).unwrap();
    let path = dir.join("routes.js");
    let content = format!(
        "/*{}RouteIndex A317 {}east-gate*/",
        "a".repeat(75000),
        "b".repeat(4000)
    );
    fs::write(&path, &content).unwrap();
    let (_, turns) = project(&app, &dir).await;
    lookup(root, "source", "RouteIndex", "source/1/7");
    answer(
        root,
        r#"{"reply":"수정","files":[{"path":"routes.js","content":"// incomplete"}]}"#,
    );
    let error = rejected(
        &app,
        Method::POST,
        &turns,
        json!({"input":"경로 파일 수정"}),
    )
    .await;
    check_lookup(root, "source/1/7", "A317", "east-gate");
    assert!(error.contains("routes.js"), "{error}");
    assert_eq!(fs::read_to_string(&path).unwrap(), content);
    let chat = turns.strip_suffix("/turns").unwrap();
    assert_eq!(app.get(&format!("{chat}/messages")).await, json!([]));

    // Once all seven chunks have been delivered, a complete replacement is allowed.
    for (file, ids) in [("search.json", 1..=4), ("read.json", 5..=7)] {
        let chunks: Vec<_> = ids.map(|n| format!("source/1/{n}")).collect();
        answer(root, &json!({"vibe_read_context":chunks}).to_string());
        fs::rename(root.join("response.json"), root.join(file)).unwrap();
    }
    answer(
        root,
        r#"{"reply":"수정","files":[{"path":"routes.js","content":"// complete"}]}"#,
    );
    app.post(&turns, json!({"input":"전체를 읽고 변경"})).await;
    assert_eq!(fs::read_to_string(path).unwrap(), "// complete");
}

#[tokio::test]
async fn chat_and_document_requests_share_only_their_projects_context() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let app = setup(root).await;
    let other = root.join("other");
    fs::create_dir_all(other.join("docs")).unwrap();
    fs::write(other.join("docs/features.md"), "# FOREIGN_DESIGN").unwrap();
    fs::write(other.join("app.js"), "/* FOREIGN_SOURCE */").unwrap();
    let (_, foreign) = project(&app, &other).await;
    answer(root, r#"{"reply":"FOREIGN_REPLY","files":[]}"#);
    app.post(&foreign, json!({"input":"FOREIGN_REQUEST"})).await;

    let dir = root.join("walks");
    fs::create_dir_all(dir.join("docs")).unwrap();
    fs::write(dir.join("docs/requirements.md"), "# 산책 기록 앱 요구사항").unwrap();
    fs::write(dir.join("old-map.js"), "// legacy").unwrap();
    fs::write(dir.join(".env"), "TOKEN=PRIVATE_FIXTURE").unwrap();
    fs::write(dir.join(".gitignore"), "route-cache.json\n").unwrap();
    fs::write(dir.join("route-cache.json"), r#"{"key":"PRIVATE_FIXTURE"}"#).unwrap();
    let (base, first) = project(&app, &dir).await;
    let goal = format!(
        "# 산책 목표\n{}\n야간 산책도 기록",
        "산책 시간과 거리\n".repeat(220)
    );
    answer(root, &goal);
    app.post(
        &format!("{base}/documents/goal/generate"),
        json!({"input":"목표에 저녁 산책을 추가해 주세요", "revision":"missing"}),
    )
    .await;

    // Both ends of this turn must remain available after 20 newer messages.
    let input = format!("지도 초기 요청 {} 마지막 경유지", "공원 ".repeat(320));
    let reply = format!("지도 구현 완료 {} 경로 검증 성공", "확인 ".repeat(320));
    answer(
        root,
        &json!({"reply":reply,"files":[{"path":"map.js","content":"// initial"}]}).to_string(),
    );
    app.post(&first, json!({"input":input})).await;
    answer(root, r#"{"reply":"거리 단위 확인","files":[]}"#);
    for n in 1..=10 {
        app.post(&first, json!({"input":format!("구간 {n}의 거리는?")}))
            .await;
    }
    // This path is discoverable only in Git, and the new source is not committed yet.
    fs::remove_file(dir.join("old-map.js")).unwrap();
    let room = app
        .post(&format!("{base}/chats"), json!({"requestId":"map-change"}))
        .await;
    let second = format!("{base}/chats/{}/turns", room["id"].as_str().unwrap());
    let source = "export const distance = 1289;";
    fs::write(dir.join("map.js"), source).unwrap();

    let mut missing = Vec::new();
    let mut inspect = |request: &str, extra: &[&str]| {
        let prompt = fs::read_to_string(root.join("calls")).unwrap();
        assert!(
            !prompt.contains("FOREIGN_") && !prompt.contains("PRIVATE_FIXTURE"),
            "{request}"
        );
        for marker in [
            request,
            "산책 기록 앱 요구사항",
            "산책 목표",
            "야간 산책도 기록",
            "목표에 저녁 산책을 추가해 주세요",
            "지도 초기 요청",
            "마지막 경유지",
            "지도 구현 완료",
            "경로 검증 성공",
            "구간 10의 거리는?",
            "거리 단위 확인",
            "[map-change]",
            "old-map.js",
        ]
        .into_iter()
        .chain(extra.iter().copied())
        {
            if !prompt.contains(marker) {
                missing.push(format!("{request} — {marker}"));
            }
        }
    };
    answer(root, r#"{"reply":"경로 내보내기 지원","files":[]}"#);
    app.post(&second, json!({"input":"새 대화에서 내보내기 확인"}))
        .await;
    inspect("새 대화에서 내보내기 확인", &[source]);
    let cross_room = ["새 대화에서 내보내기 확인", "경로 내보내기 지원"];
    answer(root, r#"{"reply":"경로 가져오기 지원","files":[]}"#);
    app.post(&first, json!({"input":"기존 대화에서 가져오기 확인"}))
        .await;
    inspect(
        "기존 대화에서 가져오기 확인",
        &[cross_room[0], cross_room[1], source],
    );
    app.api(Method::PUT, "settings", Some(&json!({"fullAccess":true})))
        .await;
    answer(root, "지도 테스트 통과");
    app.post(&first, json!({"input":"직접 지도 테스트 실행"}))
        .await;
    assert_eq!(
        fs::read_to_string(root.join("direct-source")).unwrap(),
        source
    );
    inspect("직접 지도 테스트 실행", &cross_room);

    let generate = format!("{base}/documents/events/generate");
    let new_doc = "프로젝트 설계 문서를 바탕으로 작성해 주세요.";
    let update = "프로젝트의 현재 상태와 요구사항을 반영해 이 문서를 업데이트해 주세요.";
    let mut revision = json!("missing");
    for (request, result) in [
        (new_doc, "# 산책 시작 이벤트"),
        (update, "# 산책 종료 이벤트"),
        ("사진 촬영 이벤트 추가", "# 산책 사진 이벤트"),
    ] {
        answer(root, result);
        let saved = app
            .post(&generate, json!({"input":request,"revision":revision}))
            .await;
        assert_eq!(saved["content"], result);
        revision = saved["revision"].clone();
        let mut expected = vec![cross_room[0], cross_room[1], "지도 테스트 통과", source];
        if request == update {
            expected.extend([new_doc, "산책 시작 이벤트"]);
        } else if request != new_doc {
            expected.extend([update, "산책 종료 이벤트"]);
        }
        inspect(request, &expected);
    }
    assert!(
        missing.is_empty(),
        "Missing CLI context:\n{}",
        missing.join("\n")
    );
}

async fn rejected(app: &Service, method: Method, path: &str, body: Value) -> String {
    let response = app
        .http
        .request(method, format!("{}/api/{path}", app.origin))
        .header("Cookie", &app.cookie)
        .header("Origin", &app.origin)
        .json(&body)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CONFLICT);
    response.json::<Value>().await.unwrap()["error"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[tokio::test]
async fn source_only_creation_omits_conflict_drafts_and_rejects_bad_lookups() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let app = setup(root).await;
    let dir = root.join("source-only");
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("app.js"), "export const baseRoute = 'north';").unwrap();
    let (base, turns) = project(&app, &dir).await;
    let doc = format!("{base}/documents/goal");
    let generate = format!("{doc}/generate");
    answer(root, "# 첫 목표");
    let saved = app
        .post(&generate, json!({"revision":"missing","input":""}))
        .await;
    let initial = fs::read_to_string(root.join("calls")).unwrap();
    assert!(initial.contains("baseRoute"));
    let revision = &saved["revision"];
    assert!(rejected(
        &app,
        Method::PUT,
        &doc,
        json!({"revision":"missing","content":"UNSAVED_DRAFT"})
    )
    .await
    .contains("변경"));
    answer(root, "# 첫 목표");
    app.post(
        &generate,
        json!({"revision":revision,"input":"중복 저장 여부 확인"}),
    )
    .await;
    let after_conflict = fs::read_to_string(root.join("calls")).unwrap();
    assert!(after_conflict.contains(r#""status":"conflict""#));
    assert!(!after_conflict.contains("UNSAVED_DRAFT"));

    for response in [
        r#"{"vibe_read_context":["../../outside"]}"#,
        "```json\n{\"vibe_search_context\":",
    ] {
        answer(root, response);
        let why = rejected(
            &app,
            Method::POST,
            &generate,
            json!({"revision":revision,"input":"검토"}),
        )
        .await;
        assert!(why.contains("자료"), "{why}");
        assert_eq!(app.get(&doc).await["content"], "# 첫 목표");
    }
    let prompt = fs::read_to_string(root.join("calls")).unwrap();
    assert!(prompt.contains(r#""status":"unchanged""#) && prompt.contains("중복 저장 여부 확인"));
    let nested = dir.join("nested");
    fs::create_dir(&nested).unwrap();
    project(&app, &nested).await;
    // Existing nested content and new writes must both stay out of this project.
    fs::create_dir_all(nested.join(".git")).unwrap();
    fs::write(nested.join("other.js"), "OTHER_PROJECT_FILE").unwrap();
    answer(
        root,
        r#"{"reply":"change","files":[{"path":"nested/new.js","content":"oops"}]}"#,
    );
    let why = rejected(
        &app,
        Method::POST,
        &turns,
        json!({"input":"경로 경계 확인"}),
    )
    .await;
    assert!(why.contains("별도 Git"), "{why}");
    assert!(!nested.join("new.js").exists());
    assert!(!fs::read_to_string(root.join("calls"))
        .unwrap()
        .contains("OTHER_PROJECT_FILE"));
}

#[tokio::test]
async fn screen_edits_are_scoped_and_revision_checked() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let app = setup(root).await;
    let dir = root.join("screens");
    fs::create_dir(&dir).unwrap();
    let (base, _) = project(&app, &dir).await;
    let doc = format!("{base}/documents/screens");
    let generate = format!("{doc}/generate");
    let first = "## 홈\n```html\n<html><body>HOME_ONLY</body></html>\n```";
    let second = "## 상세\n```html\n<html><body>DETAIL_ONLY</body></html>\n```";
    answer(root, first);
    let created = app
        .post(&generate, json!({"revision":"missing","input":"홈 화면"}))
        .await;
    answer(root, second);
    let added = app
        .post(
            &generate,
            json!({"revision":created["revision"],"input":"상세 화면","screen":""}),
        )
        .await;
    let both = app.get(&doc).await;
    assert_eq!(both["screens"], json!(["홈", "상세"]));
    assert_eq!(both["screenRevisions"].as_array().unwrap().len(), 2);
    let revision = added["revision"].as_str().unwrap();
    let preview = format!("{}/api/{doc}/{revision}/1/screen-preview", app.origin);
    let fetch = || app.http.get(&preview).header("Cookie", &app.cookie).send();
    let response = fetch().await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let csp = response.headers()["content-security-policy"]
        .to_str()
        .unwrap();
    assert!(csp.contains("default-src 'none'") && csp.ends_with("sandbox"));
    assert_eq!(
        response.text().await.unwrap(),
        "<html><body>DETAIL_ONLY</body></html>"
    );
    let mut nonces = std::collections::HashSet::new();
    for _ in 0..2 {
        let response = app
            .http
            .get(format!("{preview}?marks"))
            .header("Cookie", &app.cookie)
            .send()
            .await
            .unwrap();
        let policy = response.headers()["content-security-policy"]
            .to_str()
            .unwrap()
            .to_owned();
        assert!(policy.contains("default-src 'none'") && policy.ends_with("sandbox allow-scripts"));
        assert!(
            !policy.contains("allow-same-origin") && !policy.contains("script-src 'unsafe-inline'")
        );
        let nonce = policy
            .split("script-src 'nonce-")
            .nth(1)
            .unwrap()
            .split("'")
            .next()
            .unwrap();
        assert!(!nonce.is_empty() && nonces.insert(nonce.to_owned()));
        let body = response.text().await.unwrap();
        assert!(body.contains(&format!(r#"<script nonce="{nonce}">"#)));
        assert!(body.ends_with("<html><body>DETAIL_ONLY</body></html>"));
    }
    for (name, invalid) in [
        ("누락", first),
        ("상세", first),
        ("상세", "<html><body>잘린 결과"),
        (
            "상세",
            "<html><body>1</body></html><html><body>2</body></html>",
        ),
        ("", first),
    ] {
        answer(root, invalid);
        rejected(
            &app,
            Method::POST,
            &generate,
            json!({"revision":revision,"screen":name,"input":"오류 확인"}),
        )
        .await;
        assert_eq!(app.get(&doc).await["revision"], revision);
    }
    answer(root, "```html\n<html><body>경로</body></html>\n```");
    let edited = app
        .post(
            &generate,
            json!({"revision":revision,"screen":"상세","input":"홈처럼 경로 표시"}),
        )
        .await;
    let prompt = fs::read_to_string(root.join("calls")).unwrap();
    let payload: Value = serde_json::from_str(prompt.lines().last().unwrap()).unwrap();
    assert_eq!(payload["screen"], "상세");
    assert_eq!(payload["document"], "<html><body>DETAIL_ONLY</body></html>");
    assert_eq!(
        edited["content"],
        format!("{first}\n\n{}", second.replace("DETAIL_ONLY", "경로"))
    );
    assert_eq!(payload["designReferences"][0]["metadata"]["screen"], "홈");
    assert!(payload["designReferences"][0]["snippet"]
        .as_str()
        .unwrap()
        .contains("HOME_ONLY"));
    assert_eq!(edited["history"][0]["input"], "[상세] 홈처럼 경로 표시");
    assert_eq!(edited["screenRevisions"][0], both["screenRevisions"][0]);
    assert_ne!(edited["screenRevisions"][1], both["screenRevisions"][1]);
    assert_eq!(fetch().await.unwrap().status(), StatusCode::CONFLICT);
    assert!(rejected(
        &app,
        Method::POST,
        &generate,
        json!({"revision":revision,"screen":"홈","input":"다시 수정"})
    )
    .await
    .contains("변경"));
    assert_eq!(app.get(&doc).await["content"], edited["content"]);

    // A request for another screen becomes its own file, even from an open screen.
    let start = "## 시작\n```html\n<html><body>START</body></html>\n```";
    answer(root, start);
    let added = app
        .post(
            &generate,
            json!({"revision":edited["revision"],"screen":"상세","input":"시작 화면을 추가해줘"}),
        )
        .await;
    let files = json!(["01-홈.html", "02-상세.html", "03-시작.html"]);
    assert_eq!(added["screenFiles"], files);
    assert_eq!(
        added["content"],
        format!("{}\n\n{start}", edited["content"].as_str().unwrap())
    );
    assert_eq!(added["history"][0]["input"], "[시작] 시작 화면을 추가해줘");
    let listed = app.get(&format!("{base}/documents")).await;
    assert_eq!(listed[5]["screenFiles"], files);

    // The open screen may change in the same answer, but its siblings may not.
    let linked = "## 상세\n```html\n<html><body>LINKED</body></html>\n```";
    let end = "## 결과\n```html\n<html><body>END</body></html>\n```";
    answer(root, &format!("{linked}\n\n{end}\n\n{first}"));
    let request = json!({"revision":added["revision"],"screen":"상세","input":"결과 화면 추가"});
    let message = rejected(&app, Method::POST, &generate, request.clone()).await;
    assert!(message.contains("보류"), "{message}");
    answer(root, &format!("{linked}\n\n{end}"));
    let both = app.post(&generate, request).await;
    assert_eq!(
        both["content"],
        format!("{first}\n\n{linked}\n\n{start}\n\n{end}")
    );
}

#[tokio::test]
async fn all_design_requests_include_relevant_code_and_document_excerpts() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let app = setup(root).await;
    let dir = root.join("design-context");
    fs::create_dir_all(dir.join("docs/notes")).unwrap();
    fs::create_dir_all(dir.join("backend")).unwrap();
    fs::write(dir.join(".gitignore"), "ignored.md\n").unwrap();
    fs::write(dir.join("docs/ignored.md"), "환불 PRIVATE_REFERENCE").unwrap();
    fs::write(dir.join("backend/.hidden.py"), "환불 PRIVATE_REFERENCE").unwrap();
    fs::write(root.join("outside.md"), "환불 PRIVATE_REFERENCE").unwrap();
    std::os::unix::fs::symlink(root.join("outside.md"), dir.join("docs/link.md")).unwrap();
    for n in 0..8 {
        fs::write(dir.join(format!("docs/a{n}.md")), "기타 설명").unwrap();
    }
    fs::write(
        dir.join("docs/notes/policy.md"),
        format!("{}환불 POLICY_317", "가".repeat(27000)),
    )
    .unwrap();
    fs::write(
        dir.join("backend/orders.py"),
        format!("{}# 환불 IMPLEMENT_451", " ".repeat(80000)),
    )
    .unwrap();
    fs::write(dir.join("ui.js"), "const amount = 3200;").unwrap();
    fs::write(dir.join("docs/requirements.md"), "환불은 관리자만 승인").unwrap();
    let (base, _) = project(&app, &dir).await;
    let tree = app.get(&format!("{base}/documents")).await;
    for item in tree.as_array().unwrap() {
        let id = item["id"].as_str().unwrap();
        let path = format!("{base}/documents/{id}");
        let mut revision = app.get(&path).await["revision"].clone();
        for edit in [false, true] {
            let mut request = json!({"revision":revision,"input":"환불을 반영해 주세요"});
            if id == "goal" && !edit {
                request["input"] = json!("");
            } else if id == "features" && edit {
                request["input"] =
                    json!("프로젝트의 현재 상태와 요구사항을 반영해 이 문서를 업데이트해 주세요.");
            }
            let html = "<html><body>승인</body></html>";
            if id == "screens" && edit {
                request["screen"] = json!("환불");
                request["input"] = json!("버튼 색상 변경");
                answer(root, html);
            } else if id == "screens" {
                answer(root, &format!("## 환불\n```html\n{html}\n```"));
            } else {
                answer(root, "# 환불 안내");
            }
            let response = app.post(&format!("{path}/generate"), request).await;
            revision = response["revision"].clone();
            let prompt = fs::read_to_string(root.join("calls")).unwrap();
            assert!(prompt.contains("관련 코드와 문서를 먼저 확인"), "{id}");
            assert!(!prompt.contains("PRIVATE_REFERENCE"));
            let body: Value = serde_json::from_str(prompt.lines().last().unwrap()).unwrap();
            let refs = body["designReferences"].to_string();
            for evidence in [
                "POLICY_317",
                "docs/notes/policy.md",
                "IMPLEMENT_451",
                "backend/orders.py",
            ] {
                assert!(refs.contains(evidence), "{id} {edit} {evidence} {refs}");
            }
            assert_eq!(body["files"]["ui.js"], "const amount = 3200;");
            assert!(body["relatedDocuments"].get(id).is_none());
            assert!(!refs.contains(&format!("docs/{id}.md")));
        }
    }
}

#[tokio::test]
async fn screen_files_follow_numeric_order_and_preserve_existing_paths() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let app = setup(root).await;
    let dir = root.join("numbered");
    let files = dir.join("docs/screens");
    fs::create_dir_all(&files).unwrap();
    let html = "<!doctype html>\r\n<html><body>원문</body></html>\r\n";
    for file in [
        "100-끝.html",
        "10-목록.html",
        "02-첫 화면.html",
        "notes.html",
    ] {
        fs::write(files.join(file), html).unwrap();
    }
    let outside = root.join("outside.html");
    fs::write(&outside, "외부 파일").unwrap();
    std::os::unix::fs::symlink(&outside, files.join("01-외부.html")).unwrap();
    let (base, _) = project(&app, &dir).await;
    let docs = format!("{base}/documents");
    let path = format!("{docs}/screens");
    let order = json!(["02-첫 화면.html", "10-목록.html", "100-끝.html"]);
    assert_eq!(app.get(&docs).await[5]["screenFiles"], order);
    let doc = app.get(&path).await;
    assert_eq!(doc["screenFiles"], order);
    let new_html = "<html><body>추가</body></html>";
    let added = app
        .api(
            Method::PUT,
            &path,
            Some(&json!({
                "screen":"","name":"내역/상세","content":new_html,"revision":doc["revision"]
            })),
        )
        .await;
    assert_eq!(added["screenFiles"][3], "101-내역／상세.html");
    assert_eq!(
        fs::read_to_string(files.join("101-내역／상세.html")).unwrap(),
        new_html
    );
    assert_eq!(
        fs::read_to_string(files.join("02-첫 화면.html")).unwrap(),
        html
    );
    assert_eq!(fs::read_to_string(files.join("notes.html")).unwrap(), html);
    assert_eq!(fs::read_to_string(&outside).unwrap(), "외부 파일");
    let modified = "<html><body>외부 수정</body></html>";
    fs::write(files.join("10-목록.html"), modified).unwrap();
    let stale = json!({"screen":"목록","content":new_html,"revision":added["revision"]});
    assert!(rejected(&app, Method::PUT, &path, stale)
        .await
        .contains("변경"));
    let refreshed = app.get(&path).await;
    assert!(refreshed["content"].as_str().unwrap().contains(modified));
    assert_eq!(refreshed["screenFiles"], added["screenFiles"]);

    // An unrelated screen may be mid-edit in an external editor.
    fs::write(files.join("02-첫 화면.html"), "<html>").unwrap();
    let partial = app.get(&path).await;
    let fixed = app
        .api(
            Method::PUT,
            &path,
            Some(&json!({
                "screen":"목록","content":new_html,"revision":partial["revision"]
            })),
        )
        .await;
    assert_eq!(fixed["screenFiles"], added["screenFiles"]);
    assert_eq!(
        fs::read_to_string(files.join("02-첫 화면.html")).unwrap(),
        "<html>"
    );
    assert_eq!(
        fs::read_to_string(files.join("10-목록.html")).unwrap(),
        new_html
    );
}

#[tokio::test]
async fn marks_and_attachments_exist_only_in_the_current_prompt() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let app = setup(root).await;
    let dir = root.join("references");
    fs::create_dir(&dir).unwrap();
    let (base, turns) = project(&app, &dir).await;
    let chat = turns.strip_suffix("/turns").unwrap();
    let target = format!("{base}/documents/goal");
    let create = format!("{target}/generate");
    let attachment = json!({"path":"자료/화면.txt","content":"PRIVATE_ATTACHMENT_SAMPLE"});
    let mark = json!({"number":3,"kind":"arrow","text":"MARK_TEXT_SAMPLE", "selector":"body > button","point":{"x":0.2,"y":0.6}});
    let picture = STANDARD.encode(include_bytes!("../fixtures/mark.png"));
    let image =
        json!({"data":picture,"width":240,"height":120,"marks":[{"number":3,"x":180,"y":60}]});
    let read_prompt = || {
        let log = fs::read_to_string(root.join("calls")).unwrap();
        serde_json::from_str::<Value>(log.lines().last().unwrap()).unwrap()
    };
    let check_clean = |value: Value| {
        let text = value.to_string();
        for value in [
            "MARK_TEXT_SAMPLE",
            "PRIVATE_ATTACHMENT_SAMPLE",
            "자료/화면.txt",
            "markImages",
            &picture,
        ] {
            assert!(
                !text.contains(value),
                "Unexpected reference in stored or subsequent data: {value}"
            );
        }
    };
    answer(root, "# 첨부를 참고한 설계");
    let saved = app
        .post(
            &create,
            json!({"input":"","revision":"missing","attachments":[attachment]}),
        )
        .await;
    assert_eq!(read_prompt()["attachments"][0], attachment);
    check_clean(saved.clone());
    assert_eq!(
        fs::read_to_string(dir.join("docs/goal.md")).unwrap(),
        "# 첨부를 참고한 설계"
    );
    assert!(!dir.join("자료").exists());
    let original = fs::read_to_string(root.join("calls")).unwrap();
    let bad = json!({"input":"거절", "marks":[mark,mark], "revision":saved["revision"]});
    assert!(rejected(&app, Method::POST, &create, bad)
        .await
        .contains("번호"));
    let mut unknown = image.clone();
    unknown["marks"][0]["number"] = json!(4);
    let bad = json!({"input":"거절", "marks":[mark], "markImages":[unknown], "revision":saved["revision"]});
    assert!(rejected(&app, Method::POST, &create, bad)
        .await
        .contains("이미지"));
    assert_eq!(fs::read_to_string(root.join("calls")).unwrap(), original);
    assert_eq!(app.get(&target).await["revision"], saved["revision"]);
    // Only the marked passage identifies the relevant source. Avoid relying
    // on file order, the document title or the beginning of the document.
    fs::write(dir.join("a.py"), "# other").unwrap();
    fs::write(dir.join("z.py"), "# 접수시간 SELECTED_IMPLEMENTATION").unwrap();
    let original = format!(
        "# 신청\n\n{} 접수시간",
        "접수 조건 신청 대상 등급 지역 ".repeat(80)
    );
    fs::write(dir.join("docs/goal.md"), &original).unwrap();
    let revision = app.get(&target).await["revision"].clone();
    let mut selected = mark.clone();
    selected["text"] = json!("접수시간");
    answer(root, &original.replace("접수시간", "Submission time"));
    app.post(
        &create,
        json!({"input":"3번 화살표의 문구를 번역해줘", "marks":[selected], "revision":revision}),
    )
    .await;
    let prompt = read_prompt();
    assert_eq!(prompt["request"], "3번 화살표의 문구를 번역해줘");
    assert!(prompt["designReferences"]
        .to_string()
        .contains("SELECTED_IMPLEMENTATION"));
    fs::write(dir.join("map.js"), "// source").unwrap();
    for full in [false, true] {
        app.api(Method::PUT, "settings", Some(&json!({"fullAccess":full})))
            .await;
        answer(
            root,
            if full {
                "직접 응답"
            } else {
                r#"{"reply":"응답","files":[]}"#
            },
        );
        let input = "화살표가 가리키는 곳을 알려줘";
        let request_id = if full {
            "with-full"
        } else {
            "with-restrictions"
        };
        app.post(
            &turns,
            json!({"input":input,"marks":[mark],"markImages":[image],"attachments":[attachment],"requestId":request_id}),
        )
        .await;
        // Pictures are attached to the message itself, even without any tools.
        let content = read_prompt()["message"]["content"].clone();
        assert_eq!(content[1]["source"]["data"], picture);
        let text = content[0]["text"].as_str().unwrap();
        let payload: Value = serde_json::from_str(text.lines().last().unwrap()).unwrap();
        assert_eq!(payload["markImages"][0]["marks"], image["marks"]);
        assert_eq!(payload["request"], input);
        assert_eq!(payload["attachments"][0], attachment);
        assert_eq!(payload["marks"][0], mark);
        check_clean(app.get(&format!("{chat}/jobs")).await);
        check_clean(app.get(&format!("{chat}/messages")).await);
        app.post(&turns, json!({"input":"다음 질문"})).await;
        check_clean(read_prompt());
    }
    for record in fs::read_dir(
        root.join("data/request-history")
            .join(base.strip_prefix("projects/").unwrap()),
    )
    .unwrap()
    {
        let bytes = fs::read(record.unwrap().path()).unwrap();
        check_clean(serde_json::from_slice(&bytes).unwrap());
    }
}
