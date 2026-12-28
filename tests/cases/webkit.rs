use super::*;
use std::path::PathBuf;

pub(super) async fn compile(root: &Path) -> PathBuf {
    let source = Path::new(env!("CARGO_MANIFEST_DIR"));
    let reader = root.join("webkit-reader");
    let plist = source.join("packaging/macos/Info.plist");
    let result = Command::new("/usr/bin/clang")
        .args(["-fobjc-arc", "-framework", "Cocoa", "-framework", "WebKit"])
        .arg(format!(
            "-Wl,-sectcreate,__TEXT,__info_plist,{}",
            plist.display()
        ))
        .arg(source.join("tests/fixtures/webkit-reader.m"))
        .arg("-o")
        .arg(&reader)
        .output()
        .await
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    reader
}

pub(super) async fn run(root: &Path, reader: &Path, script: &str, mut arguments: Value) {
    // A second invocation obtains a new single-use grant for an empty browser session.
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
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(script);
    if arguments["testMarks"] == true {
        arguments["frameScript"] =
            json!(fs::read_to_string(fixture.with_file_name("marks-frame.js")).unwrap());
    }
    let check = Command::new(reader)
        .arg(fixture)
        .arg(url)
        .arg(arguments.to_string())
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
}
