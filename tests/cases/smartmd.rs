use super::*;

#[tokio::test]
#[ignore = "requires a macOS graphical session, Cocoa/WebKit, and Xcode Command Line Tools"]
async fn create_document_uses_project_context_in_webkit() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    fixture_providers(root);
    let cli = root.join("bin/claude");
    fs::rename(&cli, root.join("bin/claude-base")).unwrap();
    fs::write(&cli, include_bytes!("../fixtures/context-claude.sh")).unwrap();
    fs::set_permissions(cli, fs::Permissions::from_mode(0o700)).unwrap();
    let reader = webkit::compile(root).await;
    let app = Service::start(root).await;
    app.post("skills", json!({"agent":"claude"})).await;
    let project = app.post("projects", json!({"name":"산책 계획"})).await;
    let base = format!("projects/{}", project["id"].as_str().unwrap());
    let doc = format!("{base}/documents/goal");
    let script = "create-document-browser.js";
    webkit::run(
        root,
        &reader,
        script,
        json!({"docRoute":format!("/{doc}"),"empty":true}),
    )
    .await;
    assert!(
        !root.join("calls").exists(),
        "empty project invoked the CLI"
    );
    assert_eq!(app.get(&doc).await["revision"], "missing");

    // Longer than the old 8,000-character client-side suffix.
    let previous = format!("공원 출발 {} 호수 도착", "walking route ".repeat(600));
    let reply = "산책로를 확인했습니다.";
    let chats = app.get(&format!("{base}/chats")).await;
    let turns = format!("{base}/chats/{}/turns", chats[0]["id"].as_str().unwrap());
    let response = root.join("response.json");
    fs::write(
        &response,
        json!({"result":json!({"reply":reply,"files":[]}).to_string()}).to_string(),
    )
    .unwrap();
    app.post(&turns, json!({"input":previous})).await;
    fs::write(&response, json!({"result":"# 공원과 호수"}).to_string()).unwrap();
    webkit::run(
        root,
        &reader,
        script,
        json!({"docRoute":format!("/{doc}"),"empty":false}),
    )
    .await;
    let instruction = "프로젝트의 현재 설계 문서와 대화 이력, 소스를 바탕으로 작성해 주세요.";
    let prompt = fs::read_to_string(root.join("calls")).unwrap();
    let body: Value = serde_json::from_str(prompt.lines().last().unwrap()).unwrap();
    assert_eq!(body["request"], instruction);
    assert_eq!(body["discussion"][0]["content"], previous);
    assert_eq!(body["discussion"][1]["content"], reply);
    assert_eq!(app.get(&doc).await["history"][0]["input"], instruction);
}

#[tokio::test]
#[ignore = "requires a macOS graphical session, Cocoa/WebKit, and Xcode Command Line Tools"]
async fn design_document_editor_in_webkit() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    fixture_providers(root);
    let reader = webkit::compile(root).await;
    let app = Service::start(root).await;
    app.post("skills", json!({"agent":"claude"})).await;
    let folder = root.join("editor");
    let path = folder.join("docs/goal.md");
    let original = "# 원본\n\n**목표** 정하기\n";
    let concurrent = "# 다른 창에서 저장한 목표\n";
    fs::create_dir_all(folder.join("docs")).unwrap();
    fs::write(&path, original).unwrap();
    let project = app.post("projects", json!({"path":folder})).await;
    let doc = format!(
        "/projects/{}/documents/goal",
        project["id"].as_str().unwrap()
    );
    webkit::run(
        root,
        &reader,
        "editor-browser.js",
        json!({"docRoute":doc, "original":original, "concurrent":concurrent}),
    )
    .await;
    assert_eq!(fs::read_to_string(path).unwrap(), concurrent);
}

#[tokio::test]
#[ignore = "requires a macOS graphical session, Cocoa/WebKit, and Xcode Command Line Tools"]
async fn composer_progress_and_node_react_files_in_webkit() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    fixture_providers(root);
    let reader = webkit::compile(root).await;
    let app = Service::start(root).await;
    app.post("skills", json!({"agent":"claude"})).await;
    let folder = root.join("fixture");
    fs::create_dir(&folder).unwrap();
    let project = app.post("projects", json!({"path":folder})).await;
    let base = format!("projects/{}", project["id"].as_str().unwrap());
    let chat = app.get(&format!("{base}/chats")).await;
    let chat = format!("{base}/chats/{}", chat[0]["id"].as_str().unwrap());
    let files = json!([
        {"path":"package.json","content":r#"{"scripts":{"dev":"node server.mjs","test":"node --test"},"dependencies":{"react":"^19.0.0"}}"#},
        {"path":"server.mjs","content":"import http from 'node:http'; http.createServer((req,res)=>res.end('ok')).listen(0,'127.0.0.1');"},
        {"path":"src/App.jsx","content":"export default function App() { return <h1>Local</h1>; }"},
        {"path":"README.md","content":"npm install, npm run dev, npm test"}
    ]);
    let answer = json!({"type":"result","result":json!({"reply":"프로젝트를 작성했습니다. [로컬 서버](http://127.0.0.1:5173/) · [웹 링크](https://example.com/result)","files":files}).to_string()});
    fs::write(root.join("bin/answer.json"), answer.to_string()).unwrap();
    let attachments = [root.join("설계 문서.md"), root.join("두 번째.png")];
    for path in &attachments {
        fs::write(path, "attachment fixture").unwrap();
    }
    webkit::run(
        root,
        &reader,
        "composer-browser.js",
        json!({"chatRoute":format!("/{chat}"),"docRoute":format!("/{base}/documents/goal"),"externalURLs":["http://127.0.0.1:5173/", "https://example.com/result"],"dropPaths":attachments}),
    )
    .await;
    for file in files.as_array().unwrap() {
        assert_eq!(
            fs::read_to_string(folder.join(file["path"].as_str().unwrap())).unwrap(),
            file["content"]
        );
    }
    let history = app.get(&format!("{chat}/messages")).await;
    assert_eq!(history.as_array().unwrap().len(), 2);
    let mut lines = history[0]["content"].as_str().unwrap().lines();
    assert_eq!(lines.next(), Some("composer progress fixture"));
    assert_eq!(lines.next(), Some("두 번째 줄"));
    use std::os::unix::fs::MetadataExt;
    for original in attachments {
        let received = Path::new(lines.next().unwrap());
        assert!(received.is_absolute());
        assert_eq!(
            fs::metadata(received).unwrap().ino(),
            fs::metadata(original).unwrap().ino()
        );
    }
    assert!(lines.next().is_none());
    assert_eq!(
        app.get(&format!("{base}/documents/goal")).await["content"],
        "# 수정된 설계"
    );
}

#[tokio::test]
#[ignore = "requires a macOS graphical session, Cocoa/WebKit, and Xcode Command Line Tools"]
async fn chat_and_documents_render_in_webkit() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    fixture_providers(root);
    let reader = webkit::compile(root).await;

    let smart = include_str!("../fixtures/smartmd.md");
    let legacy =
        "# Archive fixture\n\n**original** Markdown\n\n- first\n- second\n\n```text\na < b\n```\n";
    let proposal = json!({"reply":smart,"files":[]});
    fs::write(
        root.join("bin/answer.json"),
        json!({"result":proposal.to_string(),"is_error":false}).to_string(),
    )
    .unwrap();
    let mut app = Service::start(root).await;
    app.post("skills", json!({"agent":"claude"})).await;
    let folder = root.join("archive");
    for (relative, width) in [("assets", 11), ("docs/assets", 17)] {
        let directory = folder.join(relative);
        fs::create_dir_all(&directory).unwrap();
        fs::write(directory.join("marker.svg"),format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="8"><rect width="{width}" height="8" fill="blue"/></svg>"#)).unwrap();
    }
    fs::write(folder.join("docs/system.md"), legacy).unwrap();
    let project = app
        .post("projects", json!({"name":"Reader fixture","path":folder}))
        .await;
    let base = format!("projects/{}", project["id"].as_str().unwrap());
    let chat = app.get(&format!("{base}/chats")).await;
    let chat = format!("{base}/chats/{}", chat[0]["id"].as_str().unwrap());
    let reply = app
        .post(
            &format!("{chat}/turns"),
            json!({"requestId":"render-fixture","input":"### Reader request\n\nRender **Atlas**."}),
        )
        .await;
    assert_eq!(reply["content"], smart);
    let doc = format!("{base}/documents/navigation");
    let empty = app.get(&doc).await;
    app.api(
        Method::PUT,
        &doc,
        Some(&json!({"content":smart,"revision":empty["revision"]})),
    )
    .await;

    webkit::run(root,&reader,"smartmd-browser.js",json!({
        "chatRoute":format!("/{chat}"),"docRoute":format!("/{doc}"),"legacyRoute":format!("/{base}/documents/system")
    })).await;
    assert_eq!(
        fs::read_to_string(folder.join("docs/system.md")).unwrap(),
        legacy
    );
    assert_eq!(app.get(&doc).await["content"], smart);
    app.child.kill().await.unwrap();
}

#[tokio::test]
#[ignore = "requires a macOS graphical session, Cocoa/WebKit, and Xcode Command Line Tools"]
async fn screen_design_in_webkit() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    fixture_providers(root);
    let reader = webkit::compile(root).await;
    let app = Service::start(root).await;
    app.post("skills", json!({"agent":"claude"})).await;
    let folder = root.join("design");
    fs::create_dir_all(folder.join("docs")).unwrap();
    let original = "## 홈\n```html\n<html><body>처음</body></html>\n```\n\n## 지도\n```html\n<html><body>지도 원본</body></html>\n```";
    let path = folder.join("docs/screens");
    let project = app.post("projects", json!({"path":folder})).await;
    let route = format!(
        "/projects/{}/documents/screens",
        project["id"].as_str().unwrap()
    );
    for (n, result) in original.split("\n\n").enumerate() {
        fs::write(
            root.join("bin/answer.json"),
            json!({"result":result}).to_string(),
        )
        .unwrap();
        webkit::run(
            root,
            &reader,
            "screens-browser.js",
            json!({"docRoute":route, "step": n}),
        )
        .await;
    }
    assert!(!folder.join("docs/screens.md").exists());
    let first = path.join("01-홈.html");
    let second = path.join("02-지도.html");
    assert_eq!(
        fs::read_to_string(&first).unwrap(),
        "<html><body>처음</body></html>"
    );
    assert_eq!(
        fs::read_to_string(&second).unwrap(),
        "<html><body>지도 원본</body></html>"
    );
    let unchanged = first.metadata().unwrap().modified().unwrap();
    let revised = "<html><body><h1>산책 경로 표시</h1></body></html>";
    fs::write(
        root.join("bin/answer.json"),
        json!({"result":revised}).to_string(),
    )
    .unwrap();
    webkit::run(
        root,
        &reader,
        "screens-browser.js",
        json!({"docRoute":route,"step":2,"previewText":"산책 경로 표시"}),
    )
    .await;
    assert_eq!(fs::read_to_string(&second).unwrap(), revised);
    assert_eq!(first.metadata().unwrap().modified().unwrap(), unchanged);
    webkit::run(
        root,
        &reader,
        "screens-browser.js",
        json!({"docRoute":route,"step":3, "previewText":"알림 내용"}),
    )
    .await;
    assert_eq!(
        fs::read_to_string(path.join("03-알림.html")).unwrap(),
        "<html><body>알림 내용</body></html>"
    );
    assert_eq!(fs::read_to_string(&second).unwrap(), revised);
    fs::write(
        root.join("bin/answer.json"),
        json!({"result":"## 설정\n```html\n<html><body>설정 내용</body></html>\n```"}).to_string(),
    )
    .unwrap();
    webkit::run(
        root,
        &reader,
        "screens-browser.js",
        json!({"docRoute":route,"step":5,"previewText":"설정 내용"}),
    )
    .await;
    assert_eq!(fs::read_to_string(&second).unwrap(), revised);
    assert!(path.join("04-설정.html").exists());
    let old = root.join("legacy");
    fs::create_dir_all(old.join("docs")).unwrap();
    fs::write(old.join("docs/screens.md"), original).unwrap();
    let other = app.post("projects", json!({"path":old})).await;
    let other_route = format!(
        "/projects/{}/documents/screens",
        other["id"].as_str().unwrap()
    );
    webkit::run(
        root,
        &reader,
        "screens-browser.js",
        json!({"docRoute":other_route,"step":4,"previewText":"지도 원본"}),
    )
    .await;
    assert_eq!(
        fs::read_to_string(old.join("docs/screens.md")).unwrap(),
        original
    );
    assert_eq!(
        fs::read_to_string(old.join("docs/screens/02-지도.html")).unwrap(),
        "<html><body>지도 원본</body></html>"
    );
}
