//! Source snapshots, recoverable multi-file edits, and the static web build profile.
mod build;
mod node;
mod preview;
use crate::{
    save_json,
    workspace::{err, turn_result},
};
use base64::{engine::general_purpose::STANDARD, Engine};
use cap_std::{
    ambient_authority,
    fs::{Dir, OpenOptions},
};
pub(crate) use preview::stop_preview;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{ErrorKind, Read, Write},
    path::{Path, PathBuf},
};
use uuid::Uuid;

type R<T> = Result<T, String>;
pub type Snapshot = BTreeMap<String, Vec<u8>>;
const MAX_SITE: usize = 32 << 20;
const MAX_TEXT: usize = 256 << 10;
fn extension(n: &str) -> &str {
    Path::new(n)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
}
fn excluded(n: &str) -> bool {
    n.starts_with('.') || matches!(n, "node_modules" | "docs" | "dist" | "vendor")
}
fn project_script(path: &str) -> bool {
    matches!(path, "run.sh" | "stop.sh")
}
pub fn editable(n: &str) -> bool {
    let (parents, file) = n.rsplit_once('/').map_or((None, n), |(p, f)| (Some(p), f));
    n.len() <= 240
        && !n.contains(['\\', ':'])
        && !n.chars().any(char::is_control)
        && !matches!(file, "package-lock.json" | "npm-shrinkwrap.json")
        && parents.is_none_or(|p| p.split('/').all(|s| !s.is_empty() && !excluded(s)))
        && (project_script(n)
            || matches!(file, ".gitignore" | ".env.example" | "README.md")
            || (!excluded(file)
                && matches!(
                    extension(file),
                    "html"
                        | "css"
                        | "js"
                        | "mjs"
                        | "cjs"
                        | "jsx"
                        | "ts"
                        | "tsx"
                        | "json"
                        | "sql"
                        | "svg"
                )))
}
fn public(n: &str) -> bool {
    matches!(
        extension(n).to_ascii_lowercase().as_str(),
        "html"
            | "css"
            | "js"
            | "mjs"
            | "svg"
            | "png"
            | "jpg"
            | "jpeg"
            | "gif"
            | "webp"
            | "ico"
            | "woff"
            | "woff2"
            | "avif"
            | "wasm"
            | "webmanifest"
    )
}
#[derive(Clone, Copy)]
enum Inputs<'a> {
    References(&'a BTreeSet<String>),
    Public,
    Source,
    Manifests,
}

fn walk(
    dir: &Dir,
    prefix: &str,
    files: &mut Snapshot,
    total: &mut usize,
    inputs: Inputs<'_>,
) -> R<()> {
    for entry in dir.entries().map_err(err)? {
        let entry = entry.map_err(err)?;
        let raw = entry.file_name();
        let Some(name) = raw.to_str() else { continue };
        let path = format!("{prefix}{name}");
        let kind = entry.file_type().map_err(err)?;
        if kind.is_dir() {
            // Design references may include docs/, but never descend into an
            // ignored tree or one without an eligible file.
            if let Inputs::References(paths) = inputs {
                let child = format!("{path}/");
                if !paths
                    .range(child.clone()..)
                    .next()
                    .is_some_and(|p| p.starts_with(&child))
                {
                    continue;
                }
            } else if excluded(name)
                || (matches!(inputs, Inputs::Manifests) && matches!(name, "build" | "coverage"))
            {
                continue;
            }
            walk(
                &dir.open_dir(name).map_err(err)?,
                &format!("{path}/"),
                files,
                total,
                inputs,
            )?;
        } else if kind.is_file()
            && match inputs {
                Inputs::References(paths) => paths.contains(&path),
                Inputs::Public => !excluded(name) && public(name),
                Inputs::Source => (!excluded(name) && public(name)) || editable(&path),
                Inputs::Manifests => name == "package.json",
            }
        {
            if files.len() >= 2048 {
                return Err("웹 파일 수가 2048개를 넘습니다".into());
            }
            let mut bytes = vec![];
            dir.open(name)
                .map_err(err)?
                .take((MAX_SITE - *total + 1) as u64)
                .read_to_end(&mut bytes)
                .map_err(err)?;
            *total += bytes.len();
            if *total > MAX_SITE {
                return Err("웹 파일 크기 합계가 32 MiB를 넘습니다".into());
            }
            files.insert(path, bytes);
        }
    }
    Ok(())
}
pub fn snapshot(dir: &Path) -> R<Snapshot> {
    let root = Dir::open_ambient_dir(dir, ambient_authority()).map_err(err)?;
    snapshot_root(&root, Inputs::Public)
}
pub fn reference_snapshot(root: &Dir, paths: &BTreeSet<String>) -> R<Snapshot> {
    snapshot_root(root, Inputs::References(paths))
}
pub fn source_snapshot(root: &Dir) -> R<Snapshot> {
    snapshot_root(root, Inputs::Source)
}
fn snapshot_root(root: &Dir, inputs: Inputs<'_>) -> R<Snapshot> {
    let mut files = BTreeMap::new();
    walk(root, "", &mut files, &mut 0, inputs)?;
    Ok(files)
}
fn digest(s: &Snapshot) -> String {
    let mut h = Sha256::new();
    for (n, b) in s {
        h.update(format!("{}:{}:{}:", n.len(), n, b.len()));
        h.update(b)
    }
    hex::encode(h.finalize())
}
#[derive(Serialize, Deserialize, Debug)]
pub struct Change {
    pub path: String,
    pub content: String,
}
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Entry {
    path: String,
    before: Option<String>,
    after: String,
    existed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    before_mode: Option<u32>,
}
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Journal {
    project_path: PathBuf,
    chat: String,
    request: String,
    entries: Vec<Entry>,
}
fn txn(data: &Path, id: &str) -> PathBuf {
    data.join("transactions").join(format!("{id}.json"))
}
fn parent(root: &Dir, name: &str, create: bool) -> R<Option<(Dir, String)>> {
    if !editable(name) {
        return Err("파일 경로를 확인해 주세요".into());
    }
    let mut parts = name.split('/').peekable();
    let mut dir = root.try_clone().map_err(err)?;
    while let Some(p) = parts.next() {
        if parts.peek().is_none() {
            return Ok(Some((dir, p.into())));
        }
        match dir.symlink_metadata(p) {
            Ok(m) if m.is_dir() => {}
            Err(e) if e.kind() == ErrorKind::NotFound => {
                if !create {
                    return Ok(None);
                }
                dir.create_dir(p).map_err(err)?
            }
            _ => return Err(format!("웹 파일 상위 경로가 실제 디렉터리가 아닙니다: {p}")),
        }
        dir = dir.open_dir(p).map_err(err)?;
        match dir.symlink_metadata(".git") {
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(err(e)),
            Ok(_) => return Err(format!("별도 Git 프로젝트에는 저장할 수 없습니다: {name}")),
        }
    }
    Err("잘못된 파일 이름입니다".into())
}
fn source_file(root: &Dir, path: &str) -> R<Option<Vec<u8>>> {
    let Some((dir, name)) = parent(root, path, false)? else {
        return Ok(None);
    };
    match dir.symlink_metadata(&name) {
        Ok(m) if m.is_file() => {
            let mut b = vec![];
            dir.open(name)
                .map_err(err)?
                .take(MAX_SITE as u64 + 1)
                .read_to_end(&mut b)
                .map_err(err)?;
            if b.len() > MAX_SITE {
                return Err("파일 크기 제한을 초과했습니다".into());
            }
            Ok(Some(b))
        }
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        _ => Err(format!("파일 위치를 확인해 주세요: {path}")),
    }
}
fn launcher_mode(root: &Dir, path: &str) -> R<Option<u32>> {
    #[cfg(unix)]
    if project_script(path) {
        use cap_std::fs::PermissionsExt;
        return match root.symlink_metadata(path) {
            Ok(meta) if meta.is_file() => Ok(Some(meta.permissions().mode() & 0o777)),
            Ok(_) => Err(format!("파일 위치를 확인해 주세요: {path}")),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(e) => Err(err(e)),
        };
    }
    Ok(None)
}

fn put(root: &Dir, path: &str, b: &[u8], absent: bool, mode: u32) -> R<()> {
    let (dir, name) = parent(root, path, true)?.ok_or("상위 폴더 없음")?;
    let temp = format!(".vibe-{}", Uuid::new_v4());
    let mut opts = OpenOptions::new();
    opts.create_new(true).write(true);
    #[cfg(unix)]
    {
        use cap_std::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut f = dir.open_with(&temp, &opts).map_err(err)?;
    let result = (|| {
        f.write_all(b).map_err(err)?;
        #[cfg(unix)]
        if project_script(path) {
            use cap_std::fs::{Permissions, PermissionsExt};
            f.set_permissions(Permissions::from_mode(mode))
                .map_err(err)?;
        }
        f.sync_all().map_err(err)?;
        if absent {
            dir.hard_link(&temp, &dir, &name).map_err(err)
        } else {
            dir.rename(&temp, &dir, &name).map_err(err)
        }
    })();
    drop(f);
    let _ = dir.remove_file(&temp);
    result
}
pub fn recover(data: &Path, id: &str, dir: &Path) -> R<()> {
    let path = txn(data, id);
    let j: Journal = match fs::read(&path) {
        Ok(b) => serde_json::from_slice(&b).map_err(err)?,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(err(e)),
    };
    if turn_result(data, id, &j.chat, &j.request)?.is_none() {
        if j.project_path != dir {
            return Err("프로젝트 경로가 바뀌어 파일 복구를 보류했습니다".into());
        }
        let root = crate::workspace::project_dir(data, id)?;
        for e in &j.entries {
            let before = if e.existed {
                Some(
                    STANDARD
                        .decode(e.before.as_deref().unwrap_or(""))
                        .map_err(err)?,
                )
            } else {
                None
            };
            let actual = source_file(&root, &e.path)?;
            let mode = launcher_mode(&root, &e.path)?;
            if actual == before && mode == e.before_mode {
                continue;
            }
            if actual != Some(STANDARD.decode(&e.after).map_err(err)?)
                || mode.is_some_and(|m| m != (e.before_mode.unwrap_or(0o600) | 0o100))
            {
                return Err(format!("외부 수정으로 복구를 보류했습니다: {}", e.path));
            }
            if let Some(b) = before {
                put(&root, &e.path, &b, false, e.before_mode.unwrap_or(0o600))?
            } else {
                let (p, n) = parent(&root, &e.path, false)?.ok_or("파일 경로 변경")?;
                p.remove_file(n).map_err(err)?
            }
        }
    }
    fs::remove_file(path).map_err(err)
}
pub fn apply(
    data: &Path,
    id: &str,
    dir: &Path,
    (chat, request): (&str, &str),
    base: &Snapshot,
    changes: &[Change],
    commit: impl FnOnce() -> R<()>,
) -> R<()> {
    recover(data, id, dir)?;
    if changes.is_empty() {
        return commit();
    }
    if changes.len() > 24 {
        return Err(format!(
            "한 요청에서 파일 {}개를 제안했습니다. 24개 이하로 나누어 주세요.",
            changes.len()
        ));
    }
    let root = crate::workspace::project_dir(data, id)?;
    let mut seen = BTreeSet::new();
    let mut entries = vec![];
    for c in changes {
        if !editable(&c.path) {
            return Err(format!("저장할 수 없는 파일 경로나 형식입니다: {}", c.path));
        }
        if c.content.len() > MAX_TEXT {
            return Err(format!(
                "{} 파일이 256 KiB를 초과했습니다 ({}바이트).",
                c.path,
                c.content.len()
            ));
        }
        if !seen.insert(&c.path) {
            return Err(format!(
                "한 응답에서 파일 경로가 중복되었습니다: {}",
                c.path
            ));
        }
        let before = base.get(&c.path);
        if source_file(&root, &c.path)?.as_ref() != before {
            return Err(format!("파일 경로 충돌: {}", c.path));
        }
        entries.push(Entry {
            before_mode: launcher_mode(&root, &c.path)?,
            path: c.path.clone(),
            before: before.map(|b| STANDARD.encode(b)),
            after: STANDARD.encode(&c.content),
            existed: before.is_some(),
        });
    }
    if digest(base) != digest(&source_snapshot(&root)?) {
        return Err("응답 작성 중 프로젝트 파일이 변경되었습니다".into());
    }
    let journal = Journal {
        project_path: dir.into(),
        chat: chat.into(),
        request: request.into(),
        entries,
    };
    let path = txn(data, id);
    save_json(&path, &journal)?;
    let result = (|| {
        for (c, entry) in changes.iter().zip(&journal.entries) {
            if source_file(&root, &c.path)?.as_ref() != base.get(&c.path)
                || launcher_mode(&root, &c.path)? != entry.before_mode
            {
                return Err(format!("외부 파일 변경: {}", c.path));
            }
            put(
                &root,
                &c.path,
                c.content.as_bytes(),
                !base.contains_key(&c.path),
                entry.before_mode.unwrap_or(0o600) | 0o100,
            )?;
        }
        commit()
    })();
    if let Err(e) = result {
        if let Err(recovery) = recover(data, id, dir) {
            return Err(format!("{e}; {recovery}"));
        }
        return Err(e);
    }
    fs::remove_file(path).map_err(err)
}
pub async fn handle(data: &Path, method: &str, parts: &[&str], body: &Value) -> Option<R<Value>> {
    build::handle(data, method, parts, body).await
}

#[cfg(test)]
mod tests;
