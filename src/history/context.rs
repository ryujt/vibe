use super::{err, private_env, records, Repo, EXCLUDES, MAIN, R};
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    io::{ErrorKind, Read},
    path::Path,
    process::Stdio,
};

const LOG_BYTES: usize = 4 << 20;
const RECORD_BYTES: usize = 4096;

/// Allowlist for the current source snapshot. A missing repository permits no files.
pub fn context_sources(dir: &Path) -> R<BTreeSet<String>> {
    if !dir.join(".git").try_exists().map_err(err)? {
        return Ok(BTreeSet::new());
    }
    let repo = Repo::validated(dir, false)?;
    let index = repo.git.join("index");
    // Git normally lists tracked files even after they become ignored.
    let ignored = repo.ls_files(
        &index,
        &["--cached", "--ignored", "--exclude-standard"],
        true,
    )?;
    let ignored: HashSet<_> = records(&ignored).collect();
    let paths = repo.ls_files(
        &index,
        &["--cached", "--others", "--exclude-standard"],
        true,
    )?;
    let mut names = BTreeSet::new();
    let mut shared_dirs = HashMap::new();
    for raw in records(&paths) {
        if raw.ends_with(b"/") || ignored.contains(raw) || private_env(raw) {
            continue;
        }
        let Ok(name) = std::str::from_utf8(raw) else {
            continue;
        };
        // The parent index can still track paths that later became a separate repo.
        let mut parents = Path::new(name)
            .ancestors()
            .skip(1)
            .take_while(|p| !p.as_os_str().is_empty());
        if parents.all(|p| {
            *shared_dirs.entry(p).or_insert_with(|| {
                repo.root
                    .join(p)
                    .join(".git")
                    .symlink_metadata()
                    .is_err_and(|e| e.kind() == ErrorKind::NotFound)
            })
        }) {
            names.insert(name.to_owned());
        }
    }
    Ok(names)
}

/// Reachable main history, newest first. Never initialize Git or recover an index on read.
pub fn context(dir: &Path) -> R<Vec<String>> {
    if !dir.join(".git").try_exists().map_err(err)? {
        return Ok(Vec::new());
    }
    let repo = Repo::validated(dir, false)?;
    if repo.parent()?.is_none() {
        return Ok(Vec::new());
    }
    read_log(&repo, LOG_BYTES)
}

pub(super) fn read_log(repo: &Repo, limit: usize) -> R<Vec<String>> {
    // A pathspec would drop empty requests. Filter paths after reading the log.
    let mut child = repo
        .command()
        .args([
            "--no-optional-locks",
            "log",
            "--date-order",
            "--format=%x00%H%x09%cI%x09%s",
            "-z",
            "--name-only",
            "--no-notes",
            "--no-decorate",
            "--no-show-signature",
            "--no-color",
            "--no-ext-diff",
            "--no-textconv",
            "--no-renames",
            "--encoding=UTF-8",
            "--root",
            "--diff-merges=first-parent",
            MAIN,
            "--",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(err)?;
    let mut data = Vec::new();
    let read = child
        .stdout
        .take()
        .unwrap()
        .take(limit as u64 + 1)
        .read_to_end(&mut data);
    let truncated = data.len() > limit;
    if read.is_err() || truncated {
        let _ = child.kill();
    }
    let status = child.wait().map_err(err)?;
    read.map_err(err)?;
    if !truncated && !status.success() {
        return Err("Git 기록을 읽지 못했습니다.".into());
    }
    if truncated {
        // Drop any partial field at the byte limit.
        data.truncate(data.iter().rposition(|&b| b == 0).unwrap_or(0));
    }
    let log = String::from_utf8_lossy(&data);
    let mut rows = Vec::new();
    // -z terminates each field. The extra NUL before %H separates commits,
    // including empty ones. Only the first path has a Git-supplied newline.
    for entry in log
        .trim_matches('\0')
        .split("\0\0")
        .filter(|s| !s.is_empty())
    {
        let (header, paths) = entry.split_once("\0\n").unwrap_or((entry, ""));
        let mut parts = header.splitn(3, '\t');
        let (Some(id), Some(time), Some(subject)) = (parts.next(), parts.next(), parts.next())
        else {
            return Err("Git 기록 형식 오류".into());
        };
        let mut row = format!("{id}\t{time}\t");
        for c in subject.escape_debug() {
            if row.len() >= 512 {
                row.push('…');
                break;
            }
            row.push(c);
        }
        for path in paths.split('\0').filter(|s| !s.is_empty() && !excluded(s)) {
            let path = path.escape_debug().to_string();
            if row.len() + path.len() + "\t[경로 생략]".len() >= RECORD_BYTES {
                row.push_str("\t[경로 생략]");
                break;
            }
            row.push('\t');
            row.push_str(&path);
        }
        rows.push(row);
    }
    if truncated {
        rows.push(format!("[Git 기록 생략 · {limit}바이트 초과]"));
    }
    Ok(rows)
}

fn excluded(path: &str) -> bool {
    private_env(path.as_bytes())
        || EXCLUDES.iter().any(|pattern| {
            if let Some(dir) = pattern.strip_suffix('/') {
                path.split('/').any(|name| name == dir)
            } else if let Some((prefix, suffix)) = pattern.split_once('*') {
                path.split('/')
                    .any(|name| name.starts_with(prefix) && name.ends_with(suffix))
            } else {
                Path::new(path).ends_with(pattern)
            }
        })
}
