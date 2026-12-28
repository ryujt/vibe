use super::*;

fn prompt(root: &Path) -> Value {
    let log = fs::read_to_string(root.join("calls")).unwrap();
    serde_json::from_str(log.lines().last().unwrap()).unwrap()
}

fn check_mark(mark: &Value, number: u32, kind: &str, text: &str) {
    assert_eq!(mark["number"], number);
    assert_eq!(mark["kind"], kind);
    assert!(mark["text"].as_str().unwrap().contains(text), "{mark}");
    assert!(!mark["selector"].as_str().unwrap().is_empty(), "{mark}");
}

#[tokio::test]
#[ignore = "requires a macOS graphical session, Cocoa/WebKit, and Xcode Command Line Tools"]
async fn numbered_marks_in_webkit() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let reader = webkit::compile(root).await;
    let app = project_context::setup(root).await;
    let dir = root.join("design");
    let docs = dir.join("docs");
    fs::create_dir_all(docs.join("screens")).unwrap();
    let markdown = format!(
        "# 산책 기록\n\n{}\n\n**출발확정**\n\n대기 **임시항목**\n\n종료 **도착알림**\n\n{}",
        "여러 경유지를 선택할 수 있어요. ".repeat(10),
        "경로를 확인하세요.\n\n".repeat(32)
    );
    let html = r#"<!doctype html><html><head><style>
        body { min-height: 1400px; padding-top: 130px; }
        button { display: block; margin: auto; padding: 10px 24px; font-size: 18px; }
        svg line { stroke: none } svg path { display: none } svg rect { fill: none; stroke: none }
        </style></head><body><button id="destination">목적지변경</button>
        <script>document.body.dataset.ran = "true"</script></body></html>"#;
    let screen = docs.join("screens/01-지도.html");
    let sibling = docs.join("screens/02-도움말.html");
    fs::write(docs.join("goal.md"), &markdown).unwrap();
    fs::write(&screen, html).unwrap();
    fs::write(&sibling, "<html><body>도움말</body></html>").unwrap();
    let project = app.post("projects", json!({"path":dir})).await;
    let base = format!("/projects/{}/documents", project["id"].as_str().unwrap());
    let script = "marks-browser.js";

    let revised = "# 산책 기록 반영";
    project_context::answer(root, revised);
    webkit::run(
        root,
        &reader,
        script,
        json!({"docRoute":format!("{base}/goal"), "testMarks":false}),
    )
    .await;
    let body = prompt(root);
    assert_eq!(body["document"], markdown);
    assert_eq!(
        body["request"],
        "1번 화살표 문구와 3번 영역 색상을 바꿔 주세요."
    );
    let marks = body["marks"].as_array().unwrap();
    assert_eq!(marks.len(), 2);
    check_mark(&marks[0], 1, "arrow", "출발확정");
    assert_eq!(marks[0]["focus"], "출발확정");
    check_mark(&marks[1], 3, "area", "도착알림");
    let files = body["attachments"].as_array().unwrap();
    assert_eq!(files.len(), 2);
    for (path, content) in [("안내.txt", "출발 전에 확인"), ("참고/색상.md", "# 녹색")]
    {
        assert!(files
            .iter()
            .any(|f| f["path"] == path && f["content"] == content));
    }
    assert_eq!(fs::read_to_string(docs.join("goal.md")).unwrap(), revised);
    assert_eq!(fs::read_to_string(&screen).unwrap(), html);

    let edited = "<html><body>목적지 수정 반영</body></html>";
    project_context::answer(root, edited);
    webkit::run(
        root,
        &reader,
        script,
        json!({"docRoute":format!("{base}/screens"), "testMarks":true, "previewText":"목적지 수정 반영"}),
    )
    .await;
    let body = prompt(root);
    assert_eq!(body["screen"], "지도");
    assert_eq!(body["document"], html);
    assert_eq!(body["request"], "1번 화살표 버튼 이름을 바꿔 주세요.");
    let marks = body["marks"].as_array().unwrap();
    assert_eq!(marks.len(), 2);
    check_mark(&marks[0], 1, "arrow", "목적지변경");
    check_mark(&marks[1], 2, "area", "목적지변경");
    assert_eq!(
        fs::read_to_string(sibling).unwrap(),
        "<html><body>도움말 변경</body></html>"
    );
    assert_eq!(fs::read_to_string(screen).unwrap(), edited);
}
