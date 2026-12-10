use std::{io, path::Path, process::Stdio};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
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

#[derive(PartialEq, Eq)]
pub(super) enum OutputLine {
    Skip,
    Keep,
    Final,
}

pub(super) async fn run(
    path: &Path,
    args: &[&str],
    dir: &Path,
    input: &str,
    gemini_home: Option<&Path>,
) -> Result<String, String> {
    run_observed(path, args, dir, input, gemini_home, |_| OutputLine::Keep).await
}

pub(super) async fn run_observed(
    path: &Path,
    args: &[&str],
    dir: &Path,
    input: &str,
    gemini_home: Option<&Path>,
    mut observe: impl FnMut(&[u8]) -> OutputLine,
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
        // The provider runs in a fresh Vibe-owned temporary directory under
        // the generated deny-all tools policy, including in headless mode.
        cmd.env("GEMINI_CLI_TRUST_WORKSPACE", "true");
    }
    let mut child = cmd.spawn().map_err(|e| format!("CLI 실행 실패 ({e})"))?;
    let mut group = Group(child.id());
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let mut stdin = child.stdin.take().unwrap();
    const LIMIT: usize = 8 << 20;
    let read = async {
        let mut output = Vec::new();
        let mut line = Vec::new();
        loop {
            line.clear();
            let count = (&mut stdout)
                .take(LIMIT as u64 + 1)
                .read_until(b'\n', &mut line)
                .await?;
            if count == 0 {
                return Ok::<_, io::Error>((output, false));
            }
            if count > LIMIT {
                return Err(io::Error::other("CLI 응답 한 줄이 8 MiB를 초과했습니다"));
            }
            let action = observe(&line);
            if action != OutputLine::Skip {
                if output.len() + count > LIMIT {
                    return Err(io::Error::other("CLI 응답 크기 한도를 초과했습니다"));
                }
                output.extend_from_slice(&line);
                if action == OutputLine::Final {
                    return Ok((output, true));
                }
            }
        }
    };
    let write = async move {
        let result = stdin.write_all(input.as_bytes()).await;
        drop(stdin);
        match result {
            Err(e) if e.kind() == io::ErrorKind::BrokenPipe => Ok(()),
            result => result,
        }
    };
    let ((out, final_received), ()) = tokio::try_join!(read, write).map_err(|e| e.to_string())?;
    if final_received {
        // Claude can stay alive to monitor a background server after delivering its
        // final result. End only the CLI session, leaving the launched server alive.
        group.0 = None;
        child.kill().await.map_err(|e| e.to_string())?;
        return String::from_utf8(out).map_err(|_| "CLI 출력 인코딩을 읽을 수 없습니다".into());
    }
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
