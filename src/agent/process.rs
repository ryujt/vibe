use std::{io, path::Path, process::Stdio};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::Command,
};

struct Group(Option<u32>);
impl Drop for Group {
    fn drop(&mut self) {
        let Some(pid) = self.0 else { return };
        #[cfg(unix)]
        // Command::process_group(0) created a fresh group owned by this child.
        unsafe {
            libc::kill(-(pid as i32), libc::SIGKILL);
        }
        #[cfg(windows)]
        {
            let _ = std::process::Command::new("taskkill")
                .args(["/T", "/F", "/PID", &pid.to_string()])
                .output();
        }
    }
}

pub(super) async fn run(
    path: &Path,
    args: &[&str],
    dir: &Path,
    input: &str,
    gemini_home: Option<&Path>,
) -> Result<String, String> {
    let mut cmd = Command::new(path);
    cmd.args(args)
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    #[cfg(unix)]
    cmd.process_group(0);
    if let Some(home) = gemini_home {
        cmd.env("GEMINI_CLI_HOME", home);
    }
    let mut child = cmd.spawn().map_err(|e| format!("CLI 실행 실패 ({e})"))?;
    let mut group = Group(child.id());
    let stdout = child.stdout.take().unwrap();
    let mut stdin = child.stdin.take().unwrap();
    const LIMIT: u64 = 8 << 20;
    let read = async {
        let mut buf = Vec::new();
        stdout.take(LIMIT + 1).read_to_end(&mut buf).await?;
        if buf.len() as u64 > LIMIT {
            return Err(io::Error::other("CLI 응답 크기 한도를 초과했습니다"));
        }
        Ok::<_, io::Error>(buf)
    };
    let write = async move {
        let result = stdin.write_all(input.as_bytes()).await;
        drop(stdin);
        match result {
            Err(e) if e.kind() == io::ErrorKind::BrokenPipe => Ok(()),
            result => result,
        }
    };
    let (out, ()) = tokio::try_join!(read, write).map_err(|e| e.to_string())?;
    let status = child.wait().await.map_err(|e| e.to_string())?;
    // Cancellation before wait completes drops the guard and terminates the tree.
    group.0 = None;
    if !status.success() {
        return Err(format!(
            "CLI 실행 실패 ({status}). CLI 인증 및 사용 한도를 확인해 주세요"
        ));
    }
    String::from_utf8(out).map_err(|_| "CLI 출력 인코딩을 읽을 수 없습니다".into())
}
