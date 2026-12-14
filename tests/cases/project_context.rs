use super::*;

async fn setup(root: &Path) -> Service {
    fixture_providers(root);
    let cli = root.join("bin/claude");
    fs::rename(&cli, root.join("bin/claude-base")).unwrap();
    fs::write(&cli, include_bytes!("../fixtures/context-claude.sh")).unwrap();
    fs::set_permissions(cli, fs::Permissions::from_mode(0o700)).unwrap();
    let app = Service::start(root).await;
    app.post("skills", json!({"agent":"claude"})).await;
    app
}

fn answer(root: &Path, result: &str) {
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
