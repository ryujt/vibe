use super::*;
use std::{process::Stdio, time::Duration};
use tokio::io::AsyncWriteExt;

pub(super) const VERSION: &str = "24.23.0";
const ARM: &str = "fceeebf57c1f4f18aa6aa92114e60e3a55fa8a31210fffac52a2886b24a957c6";
const X64: &str = "fea7684ed898b204119a840a8283e7062eb61c5a185c1965996d2ebfc36ef666";
pub(super) fn supported() -> bool {
    cfg!(target_os = "macos") && matches!(std::env::consts::ARCH, "aarch64" | "x86_64")
}
fn archive() -> String {
    format!(
        "node-v{VERSION}-darwin-{}",
        if cfg!(target_arch = "aarch64") {
            "arm64"
        } else {
            "x64"
        }
    )
}
pub(super) fn url() -> String {
    format!("https://nodejs.org/dist/v{VERSION}/{}.tar.gz", archive())
}
pub(super) async fn probe(data: &Path) -> Option<(PathBuf, String)> {
    let private = data.join("tools").join(VERSION).join("node");
    let exe = if cfg!(windows) { "node.exe" } else { "node" };
    let mut candidates = vec![private];
    if let Some(path) = std::env::var_os("PATH") {
        candidates.extend(
            std::env::split_paths(&path)
                .filter(|d| d.is_absolute())
                .map(|p| p.join(exe))
                .filter(|p| p.is_file()),
        )
    }
    for p in candidates {
        let cmd = tokio::process::Command::new(&p)
            .arg("--version")
            .env_clear()
            .env("LANG", "C")
            .kill_on_drop(true)
            .output();
        if let Ok(Ok(out)) = tokio::time::timeout(Duration::from_secs(3), cmd).await {
            let v = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if out.status.success()
                && v.trim_start_matches('v')
                    .split('.')
                    .next()
                    .and_then(|s| s.parse::<u32>().ok())
                    .unwrap_or(0)
                    >= 22
            {
                return Some((p, v));
            }
        }
    }
    None
}
pub(super) async fn check(exe: &Path, name: &str, source: &[u8]) -> R<()> {
    let mut child = tokio::process::Command::new(exe)
        .args(["--input-type=module", "--check"])
        .env_clear()
        .env("LANG", "C")
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .stdout(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(err)?;
    let mut stdin = child.stdin.take().ok_or("Node.js 입력 오류")?;
    let output = tokio::time::timeout(Duration::from_secs(15), async {
        let (write, output) = tokio::join!(
            async {
                let r = stdin.write_all(source).await;
                drop(stdin);
                r
            },
            child.wait_with_output()
        );
        let out = output.map_err(err)?;
        if !out.status.success() {
            return Err(format!(
                "{name} 문법 검사 실패: {}",
                String::from_utf8_lossy(&out.stderr)
                    .chars()
                    .take(500)
                    .collect::<String>()
            ));
        }
        write.map_err(err)
    })
    .await
    .map_err(|_| "Node.js 검사 시간 초과".to_owned())?;
    output
}
pub(super) async fn install(data: &Path) -> R<()> {
    if !supported() {
        return Err("이 운영체제에는 검증된 자동 설치 패키지가 없습니다".into());
    }
    let dir = data.join("tools").join(VERSION);
    fs::create_dir_all(&dir).map_err(err)?;
    let mut download = tempfile::NamedTempFile::new_in(&dir).map_err(err)?;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(180))
        .build()
        .map_err(err)?;
    let mut resp = client
        .get(url())
        .send()
        .await
        .map_err(err)?
        .error_for_status()
        .map_err(err)?;
    let mut h = Sha256::new();
    let mut n = 0;
    while let Some(chunk) = resp.chunk().await.map_err(err)? {
        n += chunk.len();
        if n > 128 << 20 {
            return Err("Node.js 패키지가 크기 제한을 초과합니다".into());
        }
        h.update(&chunk);
        download.write_all(&chunk).map_err(err)?;
    }
    if hex::encode(h.finalize())
        != if cfg!(target_arch = "aarch64") {
            ARM
        } else {
            X64
        }
    {
        return Err("Node.js 패키지 검증에 실패했습니다".into());
    }
    tokio::task::spawn_blocking(move || {
        let input = fs::File::open(download.path()).map_err(err)?;
        let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(input));
        let expected = PathBuf::from(archive()).join("bin/node");
        for entry in tar.entries().map_err(err)? {
            let mut entry = entry.map_err(err)?;
            if entry.path().map_err(err)?.as_ref() != expected {
                continue;
            }
            let size = entry.size();
            if !entry.header().entry_type().is_file() || size == 0 || size > 256 << 20 {
                return Err("Node.js 실행 파일 형식 오류".into());
            }
            let mut temp = tempfile::NamedTempFile::new_in(&dir).map_err(err)?;
            if std::io::copy(&mut entry, &mut temp).map_err(err)? != size {
                return Err("Node.js 패키지가 불완전합니다".into());
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                temp.as_file()
                    .set_permissions(fs::Permissions::from_mode(0o700))
                    .map_err(err)?
            }
            temp.as_file().sync_all().map_err(err)?;
            temp.persist(dir.join("node")).map_err(err)?;
            return Ok(());
        }
        Err("Node.js 실행 파일을 찾을 수 없습니다".into())
    })
    .await
    .map_err(err)?
}
