//! Local Git history for project sources and completed requests.
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    fs::{self, File},
    io::{ErrorKind, Seek, Write},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

mod context;
pub use context::{context, context_sources};

type R<T> = Result<T, String>;
const MAIN: &str = "refs/heads/main";
const SEPARATE: &str = "독립적인 일반 Git 프로젝트 폴더를 선택해 주세요. 연결된 작업 트리와 서브모듈은 지원하지 않습니다.";
const STAGED: &str = "이미 스테이징된 변경이 있습니다. Git에서 해당 변경을 먼저 커밋하거나 스테이징을 해제한 뒤 다시 시도해 주세요.";
const EXCLUDES: &[&str] = &[
    "node_modules/",
    "dist/",
    "build/",
    "target/",
    ".next/",
    ".nuxt/",
    ".cache/",
    "coverage/",
    ".venv/",
    "__pycache__/",
    ".DS_Store",
    ".vibe-*",
    "*.log",
    ".env",
    ".npmrc",
    ".netrc",
    ".git-credentials",
    ".pypirc",
    ".direnv/",
    ".docker/config.json",
    ".aws/",
    ".ssh/",
    "*.pem",
    "*.key",
    "*.p12",
    "*.pfx",
    "id_rsa",
    "id_dsa",
    "id_ecdsa",
    "id_ed25519",
];

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn checked(output: Output) -> R<Vec<u8>> {
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err(format!(
            "Git 기록 저장 오류: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

fn records(bytes: &[u8]) -> impl Iterator<Item = &[u8]> {
    bytes.split(|b| *b == 0).filter(|s| !s.is_empty())
}

// A project can also explicitly ignore its sample files in .gitignore.
fn private_env(path: &[u8]) -> bool {
    path.split(|b| *b == b'/')
        .any(|name| name.starts_with(b".env.") && name != b".env.example" && name != b".env.sample")
}

struct Repo {
    root: PathBuf,
    git: PathBuf,
    binary: PathBuf,
    _lock: File,
}

impl Repo {
    fn open(dir: &Path) -> R<Self> {
        let repo = Self::validated(dir, true)?;
        repo.recover_index()?;
        Ok(repo)
    }

    fn validated(dir: &Path, initialize: bool) -> R<Self> {
        let root = dir.canonicalize().map_err(err)?;
        if !root.is_dir()
            || root
                .components()
                .any(|c| c.as_os_str().eq_ignore_ascii_case(".git"))
        {
            return Err(SEPARATE.into());
        }
        // Serialize Vibe processes without creating a lock file in project sources.
        let lock = File::open(&root).map_err(err)?;
        lock.lock().map_err(err)?;
        let repo = Self {
            git: root.join(".git"),
            root,
            binary: crate::git_binary::executable()?,
            _lock: lock,
        };
        match fs::symlink_metadata(&repo.git) {
            Ok(meta) if meta.is_dir() => {}
            Ok(_) => return Err(SEPARATE.into()),
            Err(e) if initialize && e.kind() == ErrorKind::NotFound => {
                if repo.root.join("HEAD").is_file() && repo.root.join("objects").is_dir() {
                    return Err(SEPARATE.into());
                }
                repo.run(&["init", "--initial-branch=main", "--template="])?;
            }
            Err(e) => return Err(err(e)),
        }
        // A .git directory can also refer to an external common directory. Check
        // metadata before running commands that write references, logs or objects.
        for name in ["commondir", "gitdir", "objects/info/alternates"] {
            if repo.git.join(name).symlink_metadata().is_ok() {
                return Err(SEPARATE.into());
            }
        }
        for name in [
            "config",
            "HEAD",
            "index",
            "objects",
            "objects/info",
            "objects/pack",
            "refs",
            "refs/heads",
            MAIN,
            "logs",
            "logs/HEAD",
            "logs/refs",
            "logs/refs/heads",
            "logs/refs/heads/main",
            "packed-refs",
            "reftable",
            "reftable/tables.list",
        ] {
            if repo
                .git
                .join(name)
                .symlink_metadata()
                .is_ok_and(|m| m.is_symlink())
            {
                return Err(SEPARATE.into());
            }
        }
        for entry in repo.git.join("objects").read_dir().map_err(err)? {
            if entry.map_err(err)?.file_type().map_err(err)?.is_symlink() {
                return Err(SEPARATE.into());
            }
        }
        let config = repo.run(&["config", "--local", "--no-includes", "-z", "--list"])?;
        for record in records(&config) {
            let mut fields = record.splitn(2, |b| *b == b'\n');
            let key = std::str::from_utf8(fields.next().unwrap()).map_err(err)?;
            let value = fields
                .next()
                .and_then(|v| std::str::from_utf8(v).ok())
                .unwrap_or("true");
            let enabled = !matches!(
                value.to_ascii_lowercase().as_str(),
                "false" | "no" | "off" | "0" | ""
            );
            if key.starts_with("filter.")
                || key.starts_with("include.")
                || key.starts_with("includeif.")
                || matches!(key, "extensions.partialclone" | "core.worktree")
                || (enabled
                    && (matches!(
                        key,
                        "extensions.worktreeconfig"
                            | "core.sparsecheckout"
                            | "core.splitindex"
                            | "core.bare"
                    ) || key.ends_with(".promisor")))
            {
                return Err(format!("이 저장소의 Git 설정을 확인해 주세요 ({key})"));
            }
        }
        repo.check_main()?;
        Ok(repo)
    }

    fn check_main(&self) -> R<()> {
        if self
            .run(&["symbolic-ref", "--quiet", "HEAD"])
            .ok()
            .as_deref()
            != Some(b"refs/heads/main\n")
        {
            return Err("프로젝트에서 main 브랜치를 체크아웃한 뒤 다시 시도해 주세요.".into());
        }
        for name in [
            "MERGE_HEAD",
            "CHERRY_PICK_HEAD",
            "REVERT_HEAD",
            "REBASE_HEAD",
            "BISECT_START",
            "rebase-merge",
            "rebase-apply",
            "sequencer",
        ] {
            if self.git.join(name).exists() {
                return Err(
                    "진행 중인 Git 병합, 리베이스 또는 기타 작업을 먼저 마쳐 주세요.".into(),
                );
            }
        }
        Ok(())
    }

    fn command(&self) -> Command {
        let mut cmd = Command::new(&self.binary);
        cmd.current_dir(&self.root)
            .env_clear()
            .env("PATH", "/dev/null")
            .env("LC_ALL", "C")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_ATTR_NOSYSTEM", "1")
            .env("GIT_NO_REPLACE_OBJECTS", "1")
            .env("GIT_NO_LAZY_FETCH", "1")
            .env("GIT_DIR", &self.git)
            .env("GIT_WORK_TREE", &self.root)
            .env("GIT_AUTHOR_NAME", "Vibe")
            .env("GIT_COMMITTER_NAME", "Vibe")
            .env("GIT_AUTHOR_EMAIL", "vibe@localhost")
            .env("GIT_COMMITTER_EMAIL", "vibe@localhost")
            .args([
                "-c",
                "core.hooksPath=/dev/null",
                "-c",
                "core.fsmonitor=false",
                "-c",
                "core.attributesFile=/dev/null",
                "-c",
                "core.excludesFile=/dev/null",
                "-c",
                "gc.auto=0",
                "-c",
                "maintenance.auto=false",
                "-c",
                "commit.gpgSign=false",
            ]);
        cmd
    }

    fn run(&self, args: &[&str]) -> R<Vec<u8>> {
        checked(self.command().args(args).output().map_err(err)?)
    }

    fn parent(&self) -> R<Option<String>> {
        let out = self
            .command()
            .args(["rev-parse", "--verify", "--quiet", MAIN])
            .output()
            .map_err(err)?;
        match out.status.code() {
            Some(1) => Ok(None),
            _ => Ok(Some(
                String::from_utf8(checked(out)?).map_err(err)?.trim().into(),
            )),
        }
    }

    fn clean_index(&self) -> R<()> {
        let output = self
            .command()
            .args([
                "diff",
                "--cached",
                "--quiet",
                "--ita-visible-in-index",
                "--no-ext-diff",
                "--no-textconv",
                "--ignore-submodules=dirty",
                "--",
            ])
            .output()
            .map_err(err)?;
        match output.status.code() {
            Some(1) => Err(STAGED.into()),
            _ => checked(output).map(|_| ()),
        }
    }

    fn ls_files(&self, index: &Path, args: &[&str], defaults: bool) -> R<Vec<u8>> {
        let mut cmd = self.command();
        cmd.env("GIT_INDEX_FILE", index)
            .args(["ls-files", "-z"])
            .args(args);
        if defaults {
            cmd.args(EXCLUDES.iter().map(|p| format!("--exclude={p}")));
        }
        checked(cmd.output().map_err(err)?)
    }

    fn stage(&self, index: &Path) -> R<()> {
        let ignored = self.ls_files(index, &["--cached", "--ignored"], true)?;
        let ignored: HashSet<_> = records(&ignored).collect();
        let tracked = self.ls_files(index, &["--stage", "-v"], false)?;
        let others = self.ls_files(index, &["--others", "--exclude-standard"], true)?;
        // update-index consumes literal single paths, including deletions. Keep
        // nested repositories, gitlinks and skip-worktree entries as Git found them.
        let mut list = tempfile::tempfile().map_err(err)?;
        for entry in records(&tracked) {
            if entry.starts_with(b"H 100") || entry.starts_with(b"H 120000 ") {
                let (_, path) = entry.split_at(
                    entry
                        .iter()
                        .position(|b| *b == b'\t')
                        .ok_or("Git 인덱스 형식 오류")?
                        + 1,
                );
                if !ignored.contains(path) && !private_env(path) {
                    list.write_all(path)
                        .and_then(|_| list.write_all(&[0]))
                        .map_err(err)?;
                }
            }
        }
        for path in records(&others).filter(|p| !p.ends_with(b"/") && !private_env(p)) {
            list.write_all(path)
                .and_then(|_| list.write_all(&[0]))
                .map_err(err)?;
        }
        list.rewind().map_err(err)?;
        checked(
            self.command()
                .env("GIT_INDEX_FILE", index)
                .args(["update-index", "--add", "--remove", "-z", "--stdin"])
                .stdin(Stdio::from(list))
                .output()
                .map_err(err)?,
        )?;
        Ok(())
    }

    // The lock is a hard link to our private transaction's owner file. An
    // interrupted ordinary Git operation has a different inode and is left alone.
    fn begin_index(&self) -> R<PathBuf> {
        let tx = tempfile::Builder::new()
            .prefix("vibe-index-")
            .tempdir_in(&self.git)
            .map_err(err)?;
        let owner = tx.path().join("owner");
        let name = tx.path().file_name().unwrap().to_str().unwrap();
        fs::write(&owner, name).map_err(err)?;
        fs::hard_link(&owner, self.git.join("index.lock")).map_err(|e| {
            format!("Git 인덱스를 잠글 수 없습니다. 진행 중인 Git 작업을 확인해 주세요. ({e})")
        })?;
        Ok(tx.keep())
    }

    fn recover_index(&self) -> R<()> {
        let lock = self.git.join("index.lock");
        let meta = match lock.symlink_metadata() {
            Ok(meta) => meta,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(err(e)),
        };
        let busy = "다른 Git 작업이 진행 중입니다. 작업을 마친 뒤 다시 시도해 주세요.";
        if !meta.is_file() || meta.len() > 64 {
            return Err(busy.into());
        }
        let name = fs::read_to_string(&lock).map_err(|_| busy)?;
        if !name
            .strip_prefix("vibe-index-")
            .is_some_and(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric()))
        {
            return Err(busy.into());
        }
        let tx = self.git.join(name);
        if !tx.symlink_metadata().is_ok_and(|m| m.is_dir())
            || !tx
                .join("owner")
                .symlink_metadata()
                .is_ok_and(|m| m.is_file() && m.dev() == meta.dev() && m.ino() == meta.ino())
        {
            return Err(busy.into());
        }
        let index = tx.join("index");
        match fs::read_to_string(tx.join("publish")) {
            Ok(expected)
                if self.parent()?.as_deref() == Some(expected.as_str())
                    && index.try_exists().map_err(err)? =>
            {
                if !index.symlink_metadata().map_err(err)?.is_file() {
                    return Err(SEPARATE.into());
                }
                fs::rename(index, self.git.join("index")).map_err(err)?;
            }
            Ok(_) => {}
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(err(e)),
        }
        // Release Git's conventional lock last, after publishing the new index.
        fs::remove_file(lock).map_err(err)?;
        fs::remove_dir_all(tx).map_err(err)
    }

    fn save(&self, parent: Option<&str>, subject: &str, marker: Option<&str>) -> R<()> {
        let tx = self.begin_index()?;
        let result = self.write_commit(&tx, parent, subject, marker);
        self.recover_index()?;
        result
    }

    fn write_commit(
        &self,
        tx: &Path,
        parent: Option<&str>,
        subject: &str,
        marker: Option<&str>,
    ) -> R<()> {
        // A user may have checked out another branch between validation and locking.
        self.check_main()?;
        self.clean_index()?;
        let index = tx.join("index");
        match fs::copy(self.git.join("index"), &index) {
            Ok(_) => {}
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(err(e)),
        }
        self.stage(&index)?;
        let tree = checked(
            self.command()
                .env("GIT_INDEX_FILE", &index)
                .arg("write-tree")
                .output()
                .map_err(err)?,
        )?;
        let tree = std::str::from_utf8(&tree).map_err(err)?.trim();
        let mut cmd = self.command();
        cmd.args(["commit-tree", tree]);
        if let Some(parent) = parent {
            cmd.args(["-p", parent]);
        }
        cmd.args(["-m", subject]);
        if let Some(marker) = marker {
            cmd.args(["-m", marker]);
        }
        let oid = checked(cmd.output().map_err(err)?)?;
        let oid = std::str::from_utf8(&oid).map_err(err)?.trim();
        fs::write(tx.join("prepared"), oid).map_err(err)?;
        fs::rename(tx.join("prepared"), tx.join("publish")).map_err(err)?;
        self.run(&["update-ref", "-m", subject, MAIN, oid, parent.unwrap_or("")])?;
        Ok(())
    }
}

/// Create an initial snapshot before a project can be changed. Existing history
/// starts from its current main tip, with no new commit until a request succeeds.
pub fn initialize(dir: &Path) -> R<()> {
    let repo = Repo::open(dir)?;
    if repo.parent()?.is_none() {
        repo.save(None, "프로젝트 시작", None)
    } else {
        repo.clean_index()
    }
}

pub fn checkpoint(dir: &Path, key: &str, summary: &str) -> R<()> {
    if key.is_empty() {
        return Err("요청 ID가 필요합니다.".into());
    }
    let repo = Repo::open(dir)?;
    let parent = repo.parent()?;
    let marker = format!(
        "Vibe-Request: {}",
        hex::encode(Sha256::digest(key.as_bytes()))
    );
    if let Some(parent) = &parent {
        let found = repo.run(&[
            "log",
            "-1",
            "--format=%H",
            "--basic-regexp",
            "--no-show-signature",
            "--no-notes",
            &format!("--grep=^{marker}$"),
            parent,
            "--",
        ])?;
        if !found.is_empty() {
            return Ok(());
        }
    }
    let mut subject = summary
        .lines()
        .next()
        .unwrap_or_default()
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(120)
        .collect::<String>();
    if subject.is_empty() {
        subject = "요청 완료".into();
    }
    repo.save(parent.as_deref(), &subject, Some(&marker))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{symlink, PermissionsExt};
    use tempfile::tempdir;

    fn git(dir: &Path, args: &[&str]) -> String {
        let output = Command::new(crate::git_binary::executable().unwrap())
            .current_dir(dir)
            .env_clear()
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .args([
                "-c",
                "user.name=Local",
                "-c",
                "user.email=local@example.com",
            ])
            .args(args)
            .output()
            .unwrap();
        String::from_utf8(checked(output).unwrap()).unwrap()
    }

    #[test]
    fn context_reads_committed_metadata_without_touching_the_index() {
        let project = tempdir().unwrap();
        let dir = project.path();
        assert!(context(dir).unwrap().is_empty());
        assert!(!dir.join(".git").exists());
        git(dir, &["init", "-b", "main", "--template="]);
        assert!(context(dir).unwrap().is_empty());
        fs::create_dir(dir.join(".ssh")).unwrap();
        for name in [
            "\n새\t파일.md",
            ".env.local",
            ".ssh/secret",
            "private.pem",
            "app.js",
        ] {
            fs::write(dir.join(name), "private file body").unwrap();
        }
        git(dir, &["add", "."]);
        git(
            dir,
            &["commit", "-m", "프로젝트 시작", "-m", "private commit body"],
        );
        fs::remove_file(dir.join("app.js")).unwrap();
        git(dir, &["commit", "-am", "파일 삭제"]);
        checkpoint(dir, "empty", "빈 요청").unwrap();
        let tip = git(dir, &["rev-parse", "main"]);
        fs::write(dir.join("staged.txt"), "staged").unwrap();
        git(dir, &["add", "."]);
        let index = fs::read(dir.join(".git/index")).unwrap();
        let lock = dir.join(".git/index.lock");
        fs::write(&lock, "user lock").unwrap();
        let rows = context(dir).unwrap();
        assert_eq!(rows.len(), 3);
        let fields: Vec<_> = rows[0].split('\t').collect();
        assert_eq!(fields.len(), 3);
        assert_eq!(fields[0], tip.trim());
        assert!(chrono::DateTime::parse_from_rfc3339(fields[1]).is_ok());
        assert_eq!(fields[2], "빈 요청");
        assert!(rows[1].ends_with("\t파일 삭제\tapp.js"));
        assert!(rows[2].ends_with("\t프로젝트 시작\t\\n새\\t파일.md\tapp.js"));
        assert_eq!(fs::read(dir.join(".git/index")).unwrap(), index);
        assert_eq!(fs::read(lock).unwrap(), b"user lock");
        assert_eq!(git(dir, &["rev-parse", "main"]), tip);
    }

    #[test]
    fn context_follows_merged_commits_and_marks_truncation() {
        let project = tempdir().unwrap();
        let dir = project.path();
        initialize(dir).unwrap();
        git(dir, &["checkout", "-b", "feature"]);
        fs::write(dir.join("feature.js"), "file").unwrap();
        git(dir, &["add", "."]);
        git(dir, &["commit", "-m", "feature"]);
        git(dir, &["checkout", "main"]);
        git(dir, &["merge", "--no-ff", "feature", "-m", "merge"]);
        let rows = context(dir).unwrap();
        assert_eq!(rows.len(), 3);
        assert!(rows[0].ends_with("\tmerge\tfeature.js"));
        assert!(rows[1].ends_with("\tfeature\tfeature.js"));
        assert!(rows[2].ends_with("\t프로젝트 시작"));
        let repo = Repo::validated(dir, false).unwrap();
        let sample = context::read_log(&repo, 100).unwrap();
        assert_eq!(sample[0], rows[0]);
        assert!(sample.last().unwrap().starts_with("[Git 기록 생략"));
    }

    #[test]
    fn context_sources_excludes_private_ignored_and_nested_files() {
        let project = tempdir().unwrap();
        let dir = project.path();
        assert!(context_sources(dir).unwrap().is_empty());
        assert!(!dir.join(".git").exists());
        git(dir, &["init", "-b", "main", "--template="]);
        let nested = dir.join("nested");
        fs::create_dir(&nested).unwrap();
        fs::write(nested.join("tracked.js"), "in parent index").unwrap();
        for name in ["tracked.js", "ignored.json", ".env.local", "private.pem"] {
            fs::write(dir.join(name), "existing").unwrap();
        }
        git(dir, &["add", "."]);
        git(dir, &["commit", "-m", "initial"]);
        fs::write(dir.join(".gitignore"), "*.json\n").unwrap();
        for name in [
            "new.js",
            "new.json",
            ".env.example",
            ".env.secret",
            ".vibe-hidden",
        ] {
            fs::write(dir.join(name), "new").unwrap();
        }
        initialize(&nested).unwrap();
        fs::write(nested.join("nested.js"), "separate").unwrap();
        let allowed = context_sources(dir).unwrap();
        assert_eq!(
            allowed.into_iter().collect::<Vec<_>>(),
            [".env.example", ".gitignore", "new.js", "tracked.js"]
        );
    }

    #[test]
    fn snapshots_capture_sources_deletions_and_empty_requests() {
        let project = tempdir().unwrap();
        let dir = project.path();
        for folder in ["docs", "nested/node_modules/tool", "dist", ".ssh"] {
            fs::create_dir_all(dir.join(folder)).unwrap();
        }
        for file in [
            "docs/설계.md",
            "nested/node_modules/tool/a.js",
            "dist/app.js",
            ".ssh/config",
            ".env.local",
            "docs/.env",
            "key.pem",
            ".env.example",
            "docs/.env.example",
            "skip",
            "old.js",
            "-특수\n파일.js",
        ] {
            fs::write(dir.join(file), "initial").unwrap();
        }
        fs::write(dir.join(".gitignore"), "skip\ndocs/.env.example\n").unwrap();
        initialize(dir).unwrap();
        assert_eq!(git(dir, &["branch", "--show-current"]), "main\n");
        let saved = git(dir, &["ls-tree", "-r", "--name-only", "-z", "HEAD"]);
        let saved: HashSet<_> = saved.split_terminator('\0').collect();
        assert_eq!(
            saved,
            HashSet::from([
                "docs/설계.md",
                ".env.example",
                ".gitignore",
                "old.js",
                "-특수\n파일.js"
            ])
        );
        fs::remove_file(dir.join("old.js")).unwrap();
        fs::write(dir.join("docs/설계.md"), "modified").unwrap();
        fs::create_dir(dir.join("new")).unwrap();
        fs::rename(dir.join("-특수\n파일.js"), dir.join("new/.moved")).unwrap();
        initialize(dir).unwrap();
        checkpoint(dir, "chat.1", "문서 수정\nbody").unwrap();
        checkpoint(dir, "chat.2", "답변").unwrap();
        checkpoint(dir, "chat.1", "재시도").unwrap();
        assert_eq!(git(dir, &["show", "HEAD:docs/설계.md"]), "modified");
        assert!(!git(dir, &["ls-files"]).contains("old.js"));
        assert_eq!(git(dir, &["show", "HEAD:new/.moved"]), "initial");
        assert_eq!(git(dir, &["rev-list", "--count", "HEAD"]), "3\n");
        assert_eq!(
            git(dir, &["rev-parse", "HEAD^{tree}"]),
            git(dir, &["rev-parse", "HEAD~1^{tree}"])
        );
        assert_eq!(git(dir, &["diff", "--cached", "--name-only"]), "");
    }

    #[test]
    fn staged_and_in_progress_or_non_main_projects_are_preserved() {
        let project = tempdir().unwrap();
        let dir = project.path();
        git(dir, &["init", "-b", "main", "--template="]);
        let path = dir.join("user.txt");
        fs::write(&path, "first").unwrap();
        git(dir, &["add", "."]);
        assert!(initialize(dir).unwrap_err().contains("스테이징"));
        git(dir, &["commit", "-m", "user"]);
        let tip = git(dir, &["rev-parse", "HEAD"]);
        initialize(dir).unwrap();
        fs::write(&path, "staged").unwrap();
        git(dir, &["add", "."]);
        fs::write(&path, "unsaved").unwrap();
        assert!(checkpoint(dir, "retry", "저장")
            .unwrap_err()
            .contains("스테이징"));
        assert_eq!(git(dir, &["show", ":user.txt"]), "staged");
        assert_eq!(fs::read_to_string(&path).unwrap(), "unsaved");
        git(dir, &["reset", "--quiet", "HEAD", "--", "user.txt"]);
        git(dir, &["checkout", "-b", "work"]);
        assert!(initialize(dir).unwrap_err().contains("main"));
        assert_eq!(git(dir, &["branch", "--show-current"]), "work\n");
        git(dir, &["checkout", "main"]);
        fs::write(dir.join(".git/MERGE_HEAD"), &tip).unwrap();
        assert!(checkpoint(dir, "retry", "저장")
            .unwrap_err()
            .contains("병합"));
        assert_eq!(git(dir, &["rev-parse", "main"]), tip);
    }

    #[test]
    fn nested_project_is_independent_and_linked_git_is_rejected() {
        let project = tempdir().unwrap();
        let outer = project.path();
        initialize(outer).unwrap();
        let tip = git(outer, &["rev-parse", "HEAD"]);
        let inner = outer.join("inner");
        fs::create_dir(&inner).unwrap();
        fs::write(inner.join("app.js"), "ok").unwrap();
        initialize(&inner).unwrap();
        checkpoint(&inner, "1", "완료").unwrap();
        assert_eq!(git(outer, &["rev-parse", "HEAD"]), tip);
        checkpoint(outer, "outer", "완료").unwrap();
        assert_eq!(git(outer, &["ls-files"]), "");
        let linked = outer.join("linked");
        fs::create_dir(&linked).unwrap();
        fs::write(
            linked.join(".git"),
            format!("gitdir: {}", inner.join(".git").display()),
        )
        .unwrap();
        assert!(initialize(&linked).unwrap_err().contains("작업 트리"));
        fs::remove_file(linked.join(".git")).unwrap();
        symlink(inner.join(".git"), linked.join(".git")).unwrap();
        assert!(checkpoint(&linked, "2", "완료")
            .unwrap_err()
            .contains("작업 트리"));
        assert_eq!(git(&inner, &["rev-list", "--count", "HEAD"]), "2\n");
    }

    #[test]
    fn interrupted_index_publication_recovers_and_foreign_locks_survive() {
        let project = tempdir().unwrap();
        let dir = project.path();
        initialize(dir).unwrap();
        fs::write(dir.join("app.js"), "updated").unwrap();
        let marker = format!(
            "Vibe-Request: {}",
            hex::encode(Sha256::digest(b"interrupted"))
        );
        {
            let repo = Repo::open(dir).unwrap();
            let tx = repo.begin_index().unwrap();
            // Stop after the reference update, before the index is published.
            repo.write_commit(
                &tx,
                repo.parent().unwrap().as_deref(),
                "완료",
                Some(&marker),
            )
            .unwrap();
        }
        checkpoint(dir, "interrupted", "완료").unwrap();
        assert_eq!(git(dir, &["show", ":app.js"]), "updated");
        assert_eq!(git(dir, &["rev-list", "--count", "main"]), "2\n");
        // A crash before publication is also safe to retry.
        {
            let repo = Repo::open(dir).unwrap();
            repo.begin_index().unwrap();
        }
        initialize(dir).unwrap();
        let lock = dir.join(".git/index.lock");
        fs::write(&lock, b"user lock").unwrap();
        assert!(initialize(dir).is_err());
        assert_eq!(fs::read(lock).unwrap(), b"user lock");
    }

    #[test]
    fn checkout_before_index_lock_is_revalidated() {
        let project = tempdir().unwrap();
        let dir = project.path();
        initialize(dir).unwrap();
        let repo = Repo::open(dir).unwrap();
        let parent = repo.parent().unwrap();
        git(dir, &["checkout", "-b", "topic"]);
        fs::write(dir.join("different"), "topic work").unwrap();
        assert!(repo
            .save(parent.as_deref(), "저장", None)
            .unwrap_err()
            .contains("main"));
        assert_eq!(git(dir, &["branch", "--show-current"]), "topic\n");
        assert_eq!(git(dir, &["rev-parse", "main"]).trim(), parent.unwrap());
        assert!(!dir.join(".git/index.lock").exists());
    }

    #[test]
    fn user_hooks_and_filters_cannot_execute_and_concurrent_retries_commit_once() {
        let project = tempdir().unwrap();
        let dir = project.path();
        initialize(dir).unwrap();
        let hooks = dir.join(".git/custom-hooks");
        fs::create_dir(&hooks).unwrap();
        let hook = hooks.join("reference-transaction");
        fs::write(&hook, "#!/bin/sh\ntouch INVOKED\nexit 1\n").unwrap();
        fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
        git(dir, &["config", "core.hooksPath", hooks.to_str().unwrap()]);
        git(dir, &["config", "commit.gpgSign", "true"]);
        git(dir, &["config", "grep.patternType", "fixed"]);
        git(dir, &["config", "core.sparseCheckout", "false"]);
        git(dir, &["config", "filter.local.clean", "touch INVOKED"]);
        assert!(initialize(dir).unwrap_err().contains("filter.local.clean"));
        git(dir, &["config", "--unset", "filter.local.clean"]);
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| checkpoint(dir, "same", "작업").unwrap());
            }
        });
        assert!(!dir.join("INVOKED").exists());
        assert_eq!(git(dir, &["rev-list", "--count", "main"]), "2\n");
        assert_eq!(
            git(dir, &["log", "-1", "--format=%an <%ae>"]),
            "Vibe <vibe@localhost>\n"
        );
    }
}
