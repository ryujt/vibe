use super::*;

#[cfg(target_os = "macos")]
#[tokio::test]
#[ignore = "requires a macOS graphical session, Cocoa/WebKit, and Xcode Command Line Tools"]
async fn microphone_recording_in_webkit() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let reader = webkit::compile(root).await;
    let app = project_context::setup(root).await;
    let dir = root.join("design");
    fs::create_dir_all(dir.join("docs")).unwrap();
    fs::write(dir.join("docs/goal.md"), "# 여행 계획").unwrap();
    let project = app.post("projects", json!({"path":dir})).await;
    let goal = format!(
        "projects/{}/documents/goal",
        project["id"].as_str().unwrap()
    );
    let request = "녹음을 참고해 이동 시간을 포함해 주세요.";
    let revised = "# 이동 시간 포함";
    project_context::answer(root, revised);

    // Inspect the file as the CLI sees it, while the request still owns it.
    fs::write(
        root.join("bin/claude"),
        r#"#!/bin/sh
set -eu
if [ "$1" != "-p" ]; then exec "${0%/*}/claude-base" "$@"; fi
/bin/cat > "$VIBE_FIXTURE_LOG"
clip=$(/usr/bin/tail -n 1 "$VIBE_FIXTURE_LOG" | /usr/bin/plutil -extract recording.path raw -o - -)
if [ ! -f "$HOME/first-clip" ]; then
    /bin/cat "$clip" > "$HOME/first-clip"
    printf '%s' "$clip" > "$HOME/first-path"
    exit 1
fi
/usr/bin/stat -f '%Lp' "$clip" > "$HOME/clip-mode"
/bin/cat "$clip" > "$HOME/clip-bytes"
/bin/cat "$HOME/response.json"
"#,
    )
    .unwrap();
    webkit::run(
        root,
        &reader,
        "recording-browser.js",
        json!({"docRoute":format!("/{goal}"), "request":request}),
    )
    .await;

    let log = fs::read_to_string(root.join("calls")).unwrap();
    let prompt: Value = serde_json::from_str(log.lines().last().unwrap()).unwrap();
    assert_eq!(prompt["request"], request);
    let recording = &prompt["recording"];
    let path = Path::new(recording["path"].as_str().unwrap());
    assert!(path.is_absolute() && !path.starts_with(&dir));
    let first = fs::read_to_string(root.join("first-path")).unwrap();
    assert!(
        !Path::new(&first).try_exists().unwrap(),
        "실패한 요청의 파일이 남음"
    );
    assert!(!path.try_exists().unwrap(), "녹음 임시 파일이 남음");
    assert_eq!(
        fs::read_to_string(root.join("clip-mode")).unwrap().trim(),
        "600"
    );
    let bytes = fs::read(root.join("clip-bytes")).unwrap();
    assert!(bytes.len() > 256);
    assert!(
        fs::read(root.join("first-clip")).unwrap() == bytes,
        "재시도 시 녹음 변경"
    );
    match recording["mimeType"].as_str().unwrap() {
        "audio/mp4" => {
            assert_eq!(&bytes[4..8], b"ftyp");
            assert!(bytes.windows(4).any(|w| w == b"mdat"));
        }
        "audio/webm" => assert!(bytes.starts_with(&[0x1a, 0x45, 0xdf, 0xa3])),
        other => panic!("Unexpected recording type {other}"),
    }
    assert!(recording["durationMs"].as_u64().unwrap() >= 500);
    assert!(recording.get("data").is_none() && recording.get("base64").is_none());
    let doc = app.get(&goal).await;
    assert_eq!(doc["content"], revised);
    assert_eq!(doc["history"][0]["input"], request);
    assert!(!doc.to_string().contains(path.to_str().unwrap()));
}

#[tokio::test]
async fn recording_with_text_is_available_only_in_the_requested_chat_or_screen() {
    use base64::{engine::general_purpose::STANDARD, Engine};
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let app = project_context::setup(root).await;
    let dir = root.join("voice");
    fs::create_dir_all(dir.join("docs/screens")).unwrap();
    fs::write(dir.join("map.js"), "// map").unwrap();
    let file = dir.join("docs/screens/01-홈.html");
    fs::write(&file, "<html><body>홈</body></html>").unwrap();
    let project = app.post("projects", json!({"path":dir})).await;
    let id = project["id"].as_str().unwrap();
    let base = format!("projects/{id}");
    let chats = app.get(&format!("{base}/chats")).await;
    let room = format!("{base}/chats/{}", chats[0]["id"].as_str().unwrap());
    let turns = format!("{room}/turns");

    // Deliberately untranscribable. Exercise the text-only fallback on all hosts.
    let data = STANDARD.encode(b"OggS\0\0OpusHead....fixture.....no speech here");
    let clip = json!({"mimeType":"audio/ogg", "durationMs":420, "data":data});
    let input = "첨부와 1번 화살표를 확인해 주세요.";
    let request = json!({"input":input, "recording":clip,
        "attachments":[{"path":"memo.md","content":"전송 메모"}],
        "marks":[{"kind":"arrow","number":1,"selector":"body","text":"홈","point":{"x":0.1,"y":0.5}}]});
    let clean = |text: &str| {
        assert!(!text.contains(&data) && !text.contains("vibe-recording-"));
    };
    let inspect = || {
        let log = fs::read_to_string(root.join("calls")).unwrap();
        assert!(!log.contains(&data));
        let body: Value = serde_json::from_str(log.lines().last().unwrap()).unwrap();
        let path = Path::new(body["recording"]["path"].as_str().unwrap());
        assert!(!path.try_exists().unwrap());
        assert_eq!(body["request"], input);
        assert_eq!(body["recording"]["durationMs"], 420);
        assert_eq!(body["marks"][0]["number"], 1);
        assert_eq!(body["attachments"][0]["content"], "전송 메모");
    };

    let mut send = request.clone();
    for full in [false, true] {
        app.api(Method::PUT, "settings", Some(&json!({"fullAccess":full})))
            .await;
        send["requestId"] = json!(format!("audio-{full}"));
        project_context::answer(
            root,
            if full {
                "완료"
            } else {
                r#"{"reply":"완료","files":[]}"#
            },
        );
        let result = app.post(&turns, send.clone()).await;
        assert_eq!(result["recordingTranscribed"], false);
        inspect();
        fs::remove_file(root.join("calls")).unwrap();
        assert_eq!(app.post(&turns, send.clone()).await, result);
        assert!(!root.join("calls").exists());
        clean(&app.get(&format!("{room}/messages")).await.to_string());
        clean(&app.get(&format!("{room}/jobs")).await.to_string());
        app.post(&turns, json!({"input":"다음 요청"})).await;
        clean(&fs::read_to_string(root.join("calls")).unwrap());
    }

    let screens = format!("{base}/documents/screens");
    let mut edit = request;
    edit["screen"] = json!("홈");
    edit["revision"] = app.get(&screens).await["revision"].clone();
    edit["requestId"] = json!("screen-voice");
    let html = "<html><body>새 홈</body></html>";
    project_context::answer(root, html);
    let result = app.post(&format!("{screens}/generate"), edit).await;
    inspect();
    assert_eq!(result["recordingTranscribed"], false);
    assert_eq!(fs::read_to_string(file).unwrap(), html);
    clean(&result.to_string());
    for record in fs::read_dir(root.join("data/request-history").join(id)).unwrap() {
        clean(&fs::read_to_string(record.unwrap().path()).unwrap());
    }
}
