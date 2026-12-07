use super::*;

#[tokio::test]
#[ignore = "requires a macOS graphical session, Cocoa/WebKit, and Xcode Command Line Tools"]
async fn chat_and_documents_render_in_webkit() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    fixture_providers(root);
    let app_root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let tests = app_root.join("tests/fixtures");
    let reader = root.join("webkit-reader");
    let plist = app_root.join("packaging/macos/Info.plist");
    let compiled = Command::new("/usr/bin/clang")
        .args(["-fobjc-arc", "-framework", "Cocoa", "-framework", "WebKit"])
        .arg(format!(
            "-Wl,-sectcreate,__TEXT,__info_plist,{}",
            plist.display()
        ))
        .arg(tests.join("webkit-reader.m"))
        .arg("-o")
        .arg(&reader)
        .output()
        .await
        .unwrap();
    assert!(
        compiled.status.success(),
        "{}",
        String::from_utf8_lossy(&compiled.stderr)
    );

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
    let doc = format!("{base}/documents/requirements");
    let empty = app.get(&doc).await;
    app.api(
        Method::PUT,
        &doc,
        Some(&json!({"content":smart,"revision":empty["revision"]})),
    )
    .await;

    // A second invocation obtains a fresh, single-use grant from the running service.
    let activated = Command::new(env!("CARGO_BIN_EXE_vibe"))
        .env_clear()
        .env("HOME", root)
        .arg("--headless")
        .arg("--data")
        .arg(root.join("data"))
        .output()
        .await
        .unwrap();
    assert!(activated.status.success());
    let activation = String::from_utf8(activated.stdout).unwrap();
    let url = activation.split_whitespace().last().unwrap();
    let check = Command::new(reader)
        .arg(tests.join("smartmd-browser.js"))
        .arg(url)
        .arg(format!("/{chat}"))
        .arg(format!("/{doc}"))
        .arg(format!("/{base}/documents/system"))
        .kill_on_drop(true)
        .output();
    let result = tokio::time::timeout(Duration::from_secs(70), check)
        .await
        .expect("WebKit verification timed out")
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    println!("{}", String::from_utf8_lossy(&result.stdout));
    assert_eq!(
        fs::read_to_string(folder.join("docs/system.md")).unwrap(),
        legacy
    );
    assert_eq!(app.get(&doc).await["content"], smart);
    app.child.kill().await.unwrap();
}
