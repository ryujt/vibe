use std::{
    env, fs,
    path::{Path, PathBuf},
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
        source.push_str(&format!(
            "({local:?},include_bytes!({:?})),\n",
            path.canonicalize().unwrap()
        ));
    }
    source.push_str("];\n");
    fs::write(
        Path::new(&env::var_os("OUT_DIR").unwrap()).join(format!("{}.rs", name.to_lowercase())),
        source,
    )
    .unwrap();
}
fn main() {
    embed("internal/agent/skills", "SKILLS");
    embed("web", "WEB");
    if env::var("CARGO_CFG_TARGET_OS").unwrap() == "macos" {
        println!("cargo:rerun-if-changed=packaging/macos/Desktop.m");
        cc::Build::new()
            .file("packaging/macos/Desktop.m")
            .flag("-fobjc-arc")
            .compile("vibe_desktop");
        println!("cargo:rustc-link-lib=framework=Cocoa");
        println!("cargo:rustc-link-lib=framework=WebKit");
    }
}
