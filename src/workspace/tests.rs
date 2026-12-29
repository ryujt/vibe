use super::*;
use tempfile::tempdir;

#[test]
fn deletion_requires_an_explicit_choice_and_checks_the_registered_folder() {
    let temp = tempdir().unwrap();
    let data = temp.path().join("data");
    let folder = temp.path().join("project");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("keep.txt"), "original").unwrap();
    let project = registration(&data, "", folder.to_str().unwrap(), None).unwrap();
    let id = project["id"].as_str().unwrap();
    let remove = json!({"deleteFiles":true, "path":project["path"]});
    for invalid in [
        Value::Null,
        json!({"deleteFiles":"false"}),
        json!({"deleteFiles":true,"path":data}),
    ] {
        assert!(deletion::delete(&data, id, &invalid).is_err());
        assert!(folder.join("keep.txt").exists());
    }
    let nested = folder.join("nested");
    fs::create_dir(&nested).unwrap();
    let child = registration(&data, "", nested.to_str().unwrap(), None).unwrap();
    assert!(deletion::delete(&data, id, &remove).is_err());
    deletion::delete(
        &data,
        child["id"].as_str().unwrap(),
        &json!({"deleteFiles":false}),
    )
    .unwrap();
    let moved = temp.path().join("moved");
    fs::rename(&folder, &moved).unwrap();
    fs::create_dir(&folder).unwrap();
    assert!(deletion::delete(&data, id, &remove).is_err());
    fs::remove_dir(&folder).unwrap();
    deletion::delete(&data, id, &json!({"deleteFiles":false})).unwrap();
    assert!(load(&data).unwrap().projects.is_empty());
    assert_eq!(fs::read(moved.join("keep.txt")).unwrap(), b"original");
}

#[cfg(unix)]
#[test]
fn deleting_files_removes_the_tree_and_preserves_symlink_targets() {
    let temp = tempdir().unwrap();
    let data = temp.path().join("data");
    let folder = temp.path().join("project");
    fs::create_dir_all(folder.join("nested")).unwrap();
    fs::write(folder.join("nested/file"), "remove").unwrap();
    std::os::unix::fs::symlink(&data, folder.join("external")).unwrap();
    let project = registration(&data, "", folder.to_str().unwrap(), None).unwrap();
    let id = project["id"].as_str().unwrap();
    let choice = json!({"deleteFiles":true, "path":project["path"]});
    // A failure staging app records must restore the original project folder.
    fs::write(data.join("builds"), "invalid build directory").unwrap();
    assert!(deletion::delete(&data, id, &choice).is_err());
    assert_eq!(fs::read(folder.join("nested/file")).unwrap(), b"remove");
    assert!(project_path(&data, id).is_ok());
    fs::remove_file(data.join("builds")).unwrap();
    let result = deletion::delete(&data, id, &choice).unwrap();
    assert_eq!(result["remaining"], json!([]));
    assert!(!folder.exists());
    assert!(data.join("workspace.json").is_file());
    assert!(load(&data).unwrap().projects.is_empty());
}

#[test]
fn registration_turns_and_moved_directory() {
    let t = tempdir().unwrap();
    let data = t.path().join("data");
    let original = t.path().join("프로젝트");
    fs::create_dir(&original).unwrap();
    let p = registration(&data, "지도", original.to_str().unwrap(), None).unwrap();
    let id = p["id"].as_str().unwrap();
    let chatlist = chats(&data, id).unwrap();
    let chat = chatlist[0]["id"].as_str().unwrap();
    std::thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| add_turn(&data, id, chat, "request", "만들기", "결과").unwrap());
        }
    });
    assert_eq!(
        messages(&data, id, chat).unwrap().as_array().unwrap().len(),
        2
    );
    assert_eq!(
        turn_result(&data, id, chat, "request").unwrap(),
        Some(("만들기".into(), "결과".into()))
    );
    assert!(add_turn(&data, id, chat, "request", "변경", "결과").is_err());
    let renamed = t.path().join("이동");
    fs::rename(&original, &renamed).unwrap();
    fs::create_dir(&original).unwrap();
    assert!(project_path(&data, id).is_err());
    assert!(registration(&data, "", original.to_str().unwrap(), Some(id)).is_err());
    let same = registration(&data, "", renamed.to_str().unwrap(), Some(id)).unwrap();
    assert_eq!(same["id"], id);
    assert_eq!(
        registration(&data, "새 이름", renamed.to_str().unwrap(), None).unwrap(),
        same
    );
    assert_eq!(messages(&data, id, chat).unwrap()[1]["content"], "결과");
}
#[test]
fn disk_document_conflict_and_recovery() {
    let t = tempdir().unwrap();
    let dir = t.path().join("src");
    fs::create_dir(&dir).unwrap();
    let data = t.path().join("state");
    let p = registration(&data, "docs", dir.to_str().unwrap(), None).unwrap();
    let id = p["id"].as_str().unwrap();
    assert_eq!(
        read_document(&data, id, "flow").unwrap()["revision"],
        "missing"
    );
    assert!(!dir.join("docs").exists());
    let doc = save_document_edit(&data, id, "flow", "초안", "missing", "작성", None).unwrap();
    fs::write(dir.join("docs/flow.md"), "외부 교정").unwrap();
    assert!(save_document_edit(
        &data,
        id,
        "flow",
        "수정",
        doc["revision"].as_str().unwrap(),
        "수정 요청",
        None
    )
    .is_err());
    let current = read_document(&data, id, "flow").unwrap();
    assert_eq!(current["content"], "외부 교정");
    assert_eq!(current["draft"], "수정");
    assert_eq!(current["history"][0]["status"], "conflict");
    let mut catalog: Value =
        serde_json::from_slice(&fs::read(data.join("workspace.json")).unwrap()).unwrap();
    let e = &mut catalog["projects"][0]["revisions"][1];
    e["after"] = current["revision"].clone();
    e["status"] = json!("pending");
    save_json(&data.join("workspace.json"), &catalog).unwrap();
    let current = read_document(&data, id, "flow").unwrap();
    assert!(current["draft"].is_null());
    assert_eq!(current["history"][0]["status"], "saved");
    #[cfg(unix)]
    {
        let external = t.path().join("external");
        fs::create_dir(&external).unwrap();
        fs::remove_dir_all(dir.join("docs")).unwrap();
        std::os::unix::fs::symlink(&external, dir.join("docs")).unwrap();
        assert!(read_document(&data, id, "flow").is_err());
        assert!(save_document_edit(&data, id, "flow", "변경", "missing", "test", None).is_err());
        assert!(!external.join("flow.md").exists());
    }
}

#[cfg(unix)]
#[tokio::test]
async fn private_creation_and_internal_document_alias() {
    use std::os::unix::fs::{symlink, PermissionsExt};
    let t = tempdir().unwrap();
    let data = t.path().join("data");
    handle(
        &data,
        "PUT",
        &["settings"],
        &json!({"root":t.path().join("root")}),
    )
    .await
    .unwrap()
    .unwrap();
    let p = registration(&data, "개인 프로젝트", "", None).unwrap();
    let id = p["id"].as_str().unwrap();
    let root = project_path(&data, id).unwrap();
    assert_eq!(root.metadata().unwrap().permissions().mode() & 0o077, 0);
    fs::create_dir(root.join("design")).unwrap();
    symlink("design", root.join("docs")).unwrap();
    save_document_edit(&data, id, "system", "기존 연결 보존", "missing", "", None).unwrap();
    assert_eq!(
        fs::read_to_string(root.join("design/system.md")).unwrap(),
        "기존 연결 보존"
    );
}

#[test]
fn markdown_images_stay_inside_the_project() {
    let temp = tempdir().unwrap();
    let project = temp.path().join("project");
    fs::create_dir_all(project.join("docs/그림")).unwrap();
    let data = temp.path().join("data");
    let registered = registration(&data, "문서", project.to_str().unwrap(), None).unwrap();
    let id = registered["id"].as_str().unwrap();
    let image = b"<svg xmlns='http://www.w3.org/2000/svg'/>";
    fs::write(project.join("docs/그림/흐름.svg"), image).unwrap();
    assert_eq!(
        read_image(&data, id, "docs/그림/흐름.svg").unwrap(),
        ("image/svg+xml", image.to_vec())
    );
    for path in [
        "../other.svg",
        "/etc/test.svg",
        "docs/private.md",
        ".git/image.png",
    ] {
        assert!(read_image(&data, id, path).is_err());
    }
    #[cfg(unix)]
    {
        let outside = temp.path().join("outside.png");
        fs::write(&outside, b"external").unwrap();
        std::os::unix::fs::symlink(outside, project.join("docs/link.png")).unwrap();
        assert!(read_image(&data, id, "docs/link.png").is_err());
    }
}

#[test]
fn numbered_screen_creation_preserves_unmanaged_files_and_rejects_collisions() {
    let temp = tempdir().unwrap();
    let data = temp.path().join("data");
    let project = temp.path().join("app");
    let folder = project.join("docs/screens");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("notes.html"), "unmanaged").unwrap();
    let registered = registration(&data, "", project.to_str().unwrap(), None).unwrap();
    let id = registered["id"].as_str().unwrap();
    let home = "## 홈\n```html\n<html><body>첫 화면</body></html>\n```";
    let second = "## 목록\n```html\n<html><body>두 번째</body></html>\n```";
    let content = format!("{home}\n\n{second}");
    let occupied = folder.join("02-목록.html");
    fs::create_dir(&occupied).unwrap();
    assert!(save_document_edit(&data, id, "screens", &content, "missing", "", None).is_err());
    assert!(!folder.join("01-홈.html").exists());
    assert!(occupied.is_dir());
    fs::remove_dir(&occupied).unwrap();
    let current = save_document_edit(&data, id, "screens", &content, "missing", "", None).unwrap();
    assert_eq!(
        current["screenFiles"],
        json!(["01-홈.html", "02-목록.html"])
    );
    assert_eq!(
        fs::read_to_string(folder.join("notes.html")).unwrap(),
        "unmanaged"
    );
    assert_eq!(
        fs::read_to_string(folder.join("02-목록.html")).unwrap(),
        "<html><body>두 번째</body></html>"
    );
    assert!(!project.join("docs/screens.md").exists());
}

#[test]
fn project_survives_a_changed_device_number_but_not_a_replaced_folder() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let folder = tmp.path().join("project");
    fs::create_dir_all(&data).unwrap();
    fs::create_dir(&folder).unwrap();
    let project = registration(&data, "Test", folder.to_str().unwrap(), None).unwrap();
    let id = project["id"].as_str().unwrap();
    let file = data.join("workspace.json");
    let read = || -> Value { serde_json::from_slice(&fs::read(&file).unwrap()).unwrap() };
    let current = read()["projects"][0]["identity"].clone();
    let inode = current
        .as_str()
        .unwrap()
        .split_once(':')
        .unwrap()
        .1
        .to_owned();
    #[cfg(target_os = "macos")]
    assert!(current.as_str().unwrap().contains('-'), "no volume UUID");

    let replace_identity = |value: String| {
        let mut catalog = read();
        catalog["projects"][0]["identity"] = json!(value);
        save_json(&file, &catalog).unwrap();
    };
    replace_identity(format!("fffffff:{inode}"));
    assert!(project_path(&data, id).is_ok());
    assert_eq!(read()["projects"][0]["identity"], current);

    replace_identity("fffffff:1".into());
    assert_eq!(project_path(&data, id).unwrap_err(), LOCATION);
    #[cfg(target_os = "macos")]
    {
        replace_identity(format!("{}:{inode}", Uuid::new_v4()));
        assert_eq!(project_path(&data, id).unwrap_err(), LOCATION);
    }
}
