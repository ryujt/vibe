use super::*;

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
    let doc = format!("{base}/documents/requirements");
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
