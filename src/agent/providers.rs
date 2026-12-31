use super::process::{run, run_observed, OutputLine};
use super::{preview, Update};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::Serialize;
use serde_json::{json, Value};
use std::{
    env, fs,
    path::{Path, PathBuf},
    time::Duration,
};

pub(super) const IDS: [&str; 3] = ["claude", "codex", "gemini"];
const CODEX_FEATURES: &[&str] = &[
    "shell_tool",
    "unified_exec",
    "apps",
    "plugins",
    "hooks",
    "multi_agent",
    "image_generation",
    "computer_use",
    "view_image",
    "goals",
];

#[derive(Serialize)]
pub(super) struct Agent {
    id: String,
    name: &'static str,
    installed: bool,
    pub ready: bool,
    pub selected: bool,
    pub status: &'static str,
    pub reason: String,
}

impl Agent {
    pub fn use_bundle(&mut self) {
        self.ready = true;
        self.status = "ready";
        self.reason = "사용할 수 있습니다".into()
    }
}

fn executable(id: &str) -> Option<PathBuf> {
    if !IDS.contains(&id) {
        return None;
    }
    for dir in env::split_paths(&env::var_os("PATH")?) {
        if !dir.is_absolute() {
            continue;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let path = dir.join(id);
            if fs::metadata(&path).is_ok_and(|s| s.is_file() && s.permissions().mode() & 0o111 != 0)
            {
                return Some(path);
            }
        }
        #[cfg(windows)]
        for ext in ["exe", "cmd", "bat"] {
            let path = dir.join(format!("{id}.{ext}"));
            if path.is_file() {
                return Some(path);
            }
        }
    }
    None
}

fn gemini_home() -> PathBuf {
    env::var_os("GEMINI_CLI_HOME")
        .or_else(|| env::var_os("HOME"))
        .or_else(|| env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_default()
        .join(".gemini")
}

fn gemini_auth() -> Option<&'static str> {
    let dir = gemini_home();
    let settings: Value = fs::read(dir.join("settings.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    match settings
        .pointer("/security/auth/selectedType")
        .and_then(Value::as_str)
    {
        Some("oauth-personal")
            if fs::metadata(dir.join("oauth_creds.json")).is_ok_and(|s| s.len() > 0) =>
        {
            Some("oauth-personal")
        }
        Some("vertex-ai")
            if ["GOOGLE_CLOUD_PROJECT", "GOOGLE_API_KEY"]
                .iter()
                .any(|k| env::var(k).is_ok_and(|v| !v.is_empty())) =>
        {
            Some("vertex-ai")
        }
        _ if env::var("GEMINI_API_KEY").is_ok_and(|v| !v.is_empty()) => Some("gemini-api-key"),
        _ => None,
    }
}

fn restrictions() -> Vec<&'static str> {
    CODEX_FEATURES
        .iter()
        .flat_map(|name| ["--disable", *name])
        .collect()
}

pub(super) fn name(id: &str) -> &'static str {
    match id {
        "claude" => "Claude Code",
        "codex" => "Codex CLI",
        "gemini" => "Gemini CLI",
        _ => unreachable!("validated provider"),
    }
}

pub(super) async fn probe(id: &str, dir: &Path) -> Agent {
    let (help, flags): (&[&str], &[&str]) = match id {
        "claude" => (
            &["--help"],
            &[
                "--tools",
                "--safe-mode",
                "--strict-mcp-config",
                "--no-session-persistence",
            ],
        ),
        "codex" => (
            &["exec", "--help"],
            &[
                "--ignore-user-config",
                "--ephemeral",
                "--sandbox",
                "--json",
                "--disable",
            ],
        ),
        _ => (
            &["--help"],
            &[
                "--admin-policy",
                "--approval-mode",
                "--allowed-mcp-server-names",
                "--output-format",
            ],
        ),
    };
    let mut a = Agent {
        id: id.into(),
        name: name(id),
        installed: false,
        ready: false,
        selected: false,
        status: "missing",
        reason: "CLI를 설치한 뒤 다시 확인해 주세요".into(),
    };
    let Some(path) = executable(id) else { return a };
    a.installed = true;
    a.status = "incompatible";
    a.reason = "제한 실행을 지원하는 CLI 버전이 필요합니다".into();
    let check = async {
        let text = run(&path, help, dir, "", None).await.ok()?;
        if !flags.iter().all(|flag| text.contains(flag)) {
            return None;
        }
        Some(match id {
            "codex" => {
                let mut args = restrictions();
                args.extend(["features", "list"]);
                run(&path, &args, dir, "", None).await.ok()?;
                run(&path, &["login", "status"], dir, "", None)
                    .await
                    .is_ok()
            }
            "claude" => run(&path, &["auth", "status", "--json"], dir, "", None)
                .await
                .ok()
                .and_then(|s| serde_json::from_str::<Value>(&s).ok())
                .is_some_and(|v| v["loggedIn"] == true),
            _ => gemini_auth().is_some(),
        })
    };
    match tokio::time::timeout(Duration::from_secs(8), check).await {
        Ok(Some(true)) => {
            a.status = "needs_skills";
            a.reason = "동봉 스킬을 설치해 주세요".into()
        }
        Ok(Some(false)) => {
            a.status = "auth_required";
            a.reason = "CLI에서 로그인하거나 API 키를 설정한 뒤 다시 확인해 주세요".into()
        }
        _ => (),
    }
    a
}

fn gemini_profile(dir: &Path) -> Result<tempfile::TempDir, String> {
    let typ = gemini_auth().ok_or("Gemini 인증이 필요합니다")?;
    let home = super::private_temp("gemini-profile-", Some(dir))?;
    let config = home.path().join(".gemini");
    fs::create_dir(&config).map_err(|e| e.to_string())?;
    if typ == "oauth-personal" {
        for filename in ["oauth_creds.json", "google_accounts.json"] {
            let src = gemini_home().join(filename);
            if filename == "google_accounts.json" && !src.exists() {
                continue;
            }
            #[cfg(unix)]
            std::os::unix::fs::symlink(src, config.join(filename)).map_err(|e| e.to_string())?;
            #[cfg(windows)]
            std::os::windows::fs::symlink_file(src, config.join(filename))
                .map_err(|e| e.to_string())?;
        }
    }
    let settings = json!({"tools":{"core":[]},"security":{"auth":{"selectedType":typ}},"hooksConfig":{"enabled":false},"mcp":{"allowed":["vibe-no-servers"]}});
    fs::write(config.join("settings.json"), settings.to_string()).map_err(|e| e.to_string())?;
    fs::write(
        home.path().join("policy.toml"),
        "[[rule]]\ntoolName = \"*\"\ndecision = \"deny\"\npriority = 999\n",
    )
    .map_err(|e| e.to_string())?;
    Ok(home)
}

// Attach pictures to the request itself. A restricted agent has no tool to
// open a file, and a path alone would leave it unable to see them.
fn claude_message(input: &str, images: &[PathBuf]) -> Result<String, String> {
    let mut content = vec![json!({"type":"text", "text":input})];
    for path in images {
        let data = STANDARD.encode(fs::read(path).map_err(|e| e.to_string())?);
        content.push(json!({"type":"image", "source":{"type":"base64", "media_type":"image/png", "data":data}}));
    }
    let message = json!({"type":"user", "message":{"role":"user", "content":content}});
    Ok(format!("{message}\n"))
}

fn image_args(id: &str, images: &[PathBuf]) -> Result<Vec<String>, String> {
    let mut args = Vec::new();
    let mut prompt = "Read the request supplied on standard input.".to_owned();
    for path in images {
        let path = path.to_str().ok_or("이미지 경로를 읽을 수 없습니다")?;
        match id {
            "codex" => args.push(format!("--image={path}")),
            "gemini" => prompt.push_str(&format!(" @{path}")),
            _ => (),
        }
    }
    match (id, images.first().and_then(|path| path.parent())) {
        ("claude", Some(_)) => args.extend(["--input-format", "stream-json"].map(str::to_owned)),
        ("gemini", folder) => {
            if let Some(folder) = folder.and_then(Path::to_str) {
                args.extend(["--include-directories".into(), folder.into()]);
            }
            args.extend(["-p".into(), prompt]);
        }
        _ => (),
    }
    Ok(args)
}

pub(super) async fn invoke(
    id: &str,
    dir: &Path,
    full_access: bool,
    input: &str,
    images: &[PathBuf],
    progress: impl Fn(Update<'_>),
) -> Result<String, String> {
    let path = executable(id).ok_or("지원하는 CLI를 찾지 못했습니다")?;
    let extra = image_args(id, images)?;
    let extra = extra.iter().map(String::as_str);
    let message;
    let input = if id == "claude" && !images.is_empty() {
        message = claude_message(input, images)?;
        &message
    } else {
        input
    };
    let public_text = std::sync::Mutex::new(String::new());
    let mut rendered_bytes = 0;
    let mut last_preview = String::new();
    let mut flush = || {
        let text = public_text.lock().unwrap();
        if text.len() == rendered_bytes {
            return;
        }
        rendered_bytes = text.len();
        let Some(draft) = preview::draft(&text) else {
            return;
        };
        if draft != last_preview {
            progress(Update::Draft(&draft));
            last_preview = draft;
        }
    };
    let mut last_prepare_signal: Option<std::time::Instant> = None;
    let observe = |line: &[u8]| {
        let Ok(event) = serde_json::from_slice::<Value>(line) else {
            return OutputLine::Keep;
        };
        let wire = &event["event"];
        let preparing = id == "claude"
            && event["type"] == "stream_event"
            && ((wire["type"] == "content_block_start"
                && matches!(
                    wire["content_block"]["type"].as_str(),
                    Some("thinking" | "redacted_thinking")
                ))
                || wire["delta"]["type"] == "thinking_delta");
        let stage = match (id, event["type"].as_str()) {
            ("claude", Some("system")) if event["subtype"] == "init" => {
                Some("Claude Code 세션 시작 · 모델 응답 대기")
            }
            ("claude", Some("stream_event")) if wire["type"] == "message_start" => {
                Some("Claude 응답 스트림 연결됨 · 첫 문장 대기")
            }
            _ if preparing
                && last_prepare_signal.is_none_or(|t| t.elapsed() >= Duration::from_secs(10)) =>
            {
                last_prepare_signal = Some(std::time::Instant::now());
                Some("Claude가 답변을 준비하는 중 · 공개 초안 대기")
            }
            ("claude", Some("stream_event")) if wire["content_block"]["type"] == "tool_use" => {
                Some("Claude Code가 도구를 실행하는 중")
            }
            ("codex", Some("item.started")) if event["item"]["type"] == "command_execution" => {
                Some("Codex가 명령을 실행하는 중")
            }
            ("gemini", Some("tool_use")) => Some("Gemini가 도구를 실행하는 중"),
            ("codex", Some("turn.started")) => Some("Codex 응답 시작 · 공개 메시지 대기"),
            ("gemini", Some("init")) => Some("Gemini 세션 시작 · 첫 문장 대기"),
            _ => None,
        };
        if let Some(message) = stage {
            progress(Update::Step(message));
        }
        let text = match (id, event["type"].as_str()) {
            ("claude", Some("stream_event")) if event["event"]["delta"]["type"] == "text_delta" => {
                event["event"]["delta"]["text"].as_str()
            }
            ("codex", Some("item.completed")) if event["item"]["type"] == "agent_message" => {
                event["item"]["text"].as_str()
            }
            ("gemini", Some("message")) if event["role"] == "assistant" => {
                event["content"].as_str()
            }
            _ => None,
        };
        if let Some(text) = text {
            let mut buffer = public_text.lock().unwrap();
            if buffer.len() + text.len() <= 8 << 20 {
                buffer.push_str(text);
            }
        }
        // Claude repeats its full answer in the terminal result. Discard wire
        // deltas after updating the preview so large proposals fit the response limit.
        if id == "claude"
            && full_access
            && event["type"] == "result"
            && event["subtype"].is_string()
        {
            OutputLine::Final
        } else if id != "claude"
            || !event["result"].is_null()
            || event["is_error"] == true
            || !event["error"].is_null()
        {
            OutputLine::Keep
        } else {
            OutputLine::Skip
        }
    };
    let run = async {
        if full_access {
            let args: &[&str] = match id {
                "claude" => &[
                    "-p",
                    "--dangerously-skip-permissions",
                    "--no-session-persistence",
                    "--verbose",
                    "--include-partial-messages",
                    "--output-format",
                    "stream-json",
                ],
                "codex" => &[
                    "exec",
                    "--dangerously-bypass-approvals-and-sandbox",
                    "--ephemeral",
                    "--skip-git-repo-check",
                    "--json",
                ],
                "gemini" => &["--approval-mode", "yolo", "--output-format", "stream-json"],
                _ => return Err("지원하지 않는 CLI입니다".into()),
            };
            let mut args = args.to_vec();
            args.extend(extra);
            if id == "codex" {
                args.push("-");
            }
            return run_observed(&path, &args, dir, input, None, observe).await;
        }
        match id {
            "codex" => {
                let mut args = vec![
                    "exec",
                    "--ignore-user-config",
                    "--ignore-rules",
                    "--ephemeral",
                    "--sandbox",
                    "read-only",
                    "-c",
                    r#"approval_policy="never""#,
                    "-c",
                    r#"web_search="disabled""#,
                ];
                args.extend(restrictions());
                args.extend(["--skip-git-repo-check", "--json"]);
                args.extend(extra);
                args.push("-");
                run_observed(&path, &args, dir, input, None, observe).await
            }
            "claude" => {
                let mut args = vec![
                    "-p",
                    "--safe-mode",
                    "--tools",
                    "",
                    "--strict-mcp-config",
                    "--mcp-config",
                    r#"{"mcpServers":{}}"#,
                    "--no-session-persistence",
                    "--verbose",
                    "--include-partial-messages",
                    "--output-format",
                    "stream-json",
                ];
                args.extend(extra);
                run_observed(&path, &args, dir, input, None, observe).await
            }
            "gemini" => {
                let home = gemini_profile(dir)?;
                let policy = home.path().join("policy.toml");
                let policy = policy.to_str().ok_or("정책 경로를 읽을 수 없습니다")?;
                let mut args = vec![
                    "--approval-mode",
                    "plan",
                    "--admin-policy",
                    policy,
                    "--allowed-mcp-server-names",
                    "vibe-no-servers",
                    "--extensions",
                    "vibe-no-extensions",
                    "--output-format",
                    "stream-json",
                ];
                args.extend(extra);
                run_observed(&path, &args, dir, input, Some(home.path()), observe).await
            }
            _ => Err("지원하지 않는 CLI입니다".into()),
        }
    };
    tokio::pin!(run);
    let mut ticks = tokio::time::interval(Duration::from_millis(750));
    ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let output = loop {
        tokio::select! {
            result = &mut run => break result?,
            _ = ticks.tick() => flush(),
        }
    };
    flush();
    answer(id, &output)
}

pub(super) fn answer(id: &str, output: &str) -> Result<String, String> {
    let mut text = String::new();
    if id == "codex" {
        let mut complete = false;
        for line in output.trim().lines() {
            let event: Value =
                serde_json::from_str(line).map_err(|_| "Codex 사건을 읽을 수 없습니다")?;
            match event["type"].as_str() {
                Some("turn.failed" | "error") => return Err("Codex 요청이 실패했습니다".into()),
                Some("turn.completed") => complete = true,
                Some("item.completed") if event["item"]["type"] == "agent_message" => {
                    text = event["item"]["text"].as_str().unwrap_or_default().into()
                }
                _ => (),
            }
        }
        if !complete {
            return Err("Codex 응답이 중단되었습니다".into());
        }
    } else if id == "gemini" {
        let mut complete = false;
        for line in output.trim().lines() {
            let event: Value =
                serde_json::from_str(line).map_err(|_| "Gemini 사건을 읽을 수 없습니다")?;
            match event["type"].as_str() {
                Some("message") if event["role"] == "assistant" => {
                    text.push_str(event["content"].as_str().unwrap_or(""));
                }
                Some("result") => complete = event["status"] == "success",
                _ => (),
            }
        }
        if !complete {
            return Err("Gemini 요청이 실패했거나 중단되었습니다".into());
        }
    } else {
        let output = output.trim_end().lines().last().unwrap_or("");
        let result: Value =
            serde_json::from_str(output).map_err(|_| "CLI가 정상 응답을 반환하지 않았습니다")?;
        if result["is_error"] == true
            || !result["error"].is_null()
            || result["subtype"]
                .as_str()
                .is_some_and(|s| s.starts_with("error"))
        {
            return Err("CLI가 정상 응답을 반환하지 않았습니다".into());
        }
        text = result["result"].as_str().unwrap_or_default().into();
    }
    if text.trim().is_empty() {
        return Err("CLI 응답이 비어 있습니다".into());
    }
    Ok(text)
}
