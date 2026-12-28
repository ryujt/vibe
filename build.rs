use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

fn collect(dir: &Path, files: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).expect("read embedded resource directory") {
        let entry = entry.expect("read embedded resource");
        let kind = entry.file_type().unwrap();
        if kind.is_dir() {
            collect(&entry.path(), files)
        } else if kind.is_file() {
            files.push(entry.path())
        }
    }
}
fn embed(root: &str, name: &str) {
    println!("cargo:rerun-if-changed={root}");
    let base = Path::new(root);
    let mut files = Vec::new();
    collect(base, &mut files);
    files.sort();
    let mut source = format!("pub static {name}: &[(&str, &[u8])] = &[\n");
    for path in files {
        let local = path
            .strip_prefix(base)
            .unwrap()
            .to_str()
            .unwrap()
            .replace('\\', "/");
        if name == "WEB"
            && matches!(
                local.as_str(),
                "smartmd/vendor/mermaid.min.js" | "smartmd/diagram-runner.js"
            )
        {
            continue;
        }
        source.push_str(&format!(
            "({local:?},include_bytes!({:?})),\n",
            path.canonicalize().unwrap()
        ));
    }
    if name == "WEB" {
        let scripts = ["smartmd/vendor/mermaid.min.js", "smartmd/diagram-runner.js"]
            .iter()
            .map(|path| fs::read_to_string(base.join(path)).expect("read offline diagram script"))
            .collect::<Vec<_>>()
            .join("\n;\n");
        let page = format!("<!doctype html><html lang=\"ko\"><meta charset=\"utf-8\"><title>다이어그램</title><body><script>{}</script></body></html>", scripts.replace("</script", "<\\/script"));
        let frame = Path::new(&env::var_os("OUT_DIR").unwrap()).join("diagram-frame.html");
        fs::write(&frame, page).expect("write isolated diagram renderer");
        source.push_str(&format!(
            "(\"smartmd/diagram-frame.html\",include_bytes!({:?})),\n",
            frame
        ));
    }
    source.push_str("];\n");
    fs::write(
        Path::new(&env::var_os("OUT_DIR").unwrap()).join(format!("{}.rs", name.to_lowercase())),
        source,
    )
    .unwrap();
}
fn bundle_git() {
    println!("cargo:rerun-if-changed=packaging/git");
    let output = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("bundled-git");
    let compiler = cc::Build::new()
        .opt_level(2)
        .debug(false)
        .warnings(false)
        .get_compiler();
    let status = Command::new("python3")
        .arg("packaging/git/build.py")
        .arg(&output)
        .arg(compiler.path())
        .args(compiler.args())
        .status()
        .expect("run bundled Git build");
    assert!(status.success(), "failed to build bundled Git");
    println!(
        "cargo:rustc-env=VIBE_BUNDLED_GIT={}",
        output.join("Helpers/git").display()
    );
}

// The app and its normal CLI attachments still run on macOS 12. Build the
// optional offline speech adapter when the SDK exposes SpeechTranscriber.
fn build_transcriber() {
    let source = "packaging/macos/Transcribe.swift";
    println!("cargo:rerun-if-changed={source}");
    let helper =
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("bundled-git/Helpers/vibe-transcribe");
    let sdk = Command::new("xcrun")
        .args(["--sdk", "macosx", "--show-sdk-version"])
        .output()
        .expect("read macOS SDK version");
    let major = String::from_utf8_lossy(&sdk.stdout)
        .split('.')
        .next()
        .and_then(|s| s.trim().parse::<u32>().ok())
        .unwrap_or(0);
    if major < 26 {
        if helper.exists() {
            fs::remove_file(helper).unwrap();
        }
        println!("cargo:warning=On-device speech transcription requires the macOS 26 SDK");
        return;
    }
    let arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap();
    let arch = if arch == "aarch64" { "arm64" } else { &arch };
    let status = Command::new("xcrun")
        .args([
            "swiftc",
            "-parse-as-library",
            "-O",
            "-target",
            &format!("{arch}-apple-macosx12.0"),
            source,
            "-o",
        ])
        .arg(helper)
        .status()
        .expect("compile local speech adapter");
    assert!(status.success(), "failed to compile local speech adapter");
}
fn main() {
    bundle_git();
    embed("internal/agent/skills", "SKILLS");
    embed("web", "WEB");
    if env::var("CARGO_CFG_TARGET_OS").unwrap() == "macos" {
        build_transcriber();
        // Source builds launched outside an app bundle also need a microphone
        // usage description before WebKit can request access.
        let plist = fs::canonicalize("packaging/macos/Info.plist").unwrap();
        println!("cargo:rerun-if-changed=packaging/macos/Info.plist");
        println!(
            "cargo:rustc-link-arg-bin=vibe=-Wl,-sectcreate,__TEXT,__info_plist,{}",
            plist.display()
        );
        println!("cargo:rerun-if-changed=packaging/macos/Desktop.m");
        cc::Build::new()
            .file("packaging/macos/Desktop.m")
            .flag("-fobjc-arc")
            .compile("vibe_desktop");
        println!("cargo:rustc-link-lib=framework=Cocoa");
        println!("cargo:rustc-link-lib=framework=WebKit");
    }
}
