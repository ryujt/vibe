mod bundle;
mod process;
mod providers;

use bundle::{BundleAction, Receipt};
use providers::{probe, IDS};
use serde_json::Value;
use std::{fs, path::Path, sync::Mutex};

// A single service owns the data directory. Serialize receipt updates and
// snapshots, releasing the mutex before starting any child process.
static RECEIPTS: Mutex<()> = Mutex::new(());

fn private_temp(prefix: &str, parent: Option<&Path>) -> Result<tempfile::TempDir, String> {
    let mut builder = tempfile::Builder::new();
    builder.prefix(prefix);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(fs::Permissions::from_mode(0o700));
    }
    match parent {
        Some(base) => builder.tempdir_in(base),
        None => builder.tempdir(),
    }
    .map_err(|e| e.to_string())
}

pub async fn handle(
    data: &Path,
    method: &str,
    parts: &[&str],
    body: &Value,
) -> Option<Result<Value, String>> {
    if method == "GET" && parts == ["agents", "selected"] {
        return Some(Receipt::read(&data.join("agent")).map(|receipt| {
            let id = receipt.selected.as_str();
            if IDS.contains(&id) && receipt.configured(id) {
                serde_json::json!({"id": id, "name": providers::name(id)})
            } else {
                Value::Null
            }
        }));
    }
    let action = match (method, parts) {
        ("GET", ["agents"]) => None,
        ("POST", ["skills"]) => Some(BundleAction::Install),
        ("POST", ["agents", "select"]) => Some(BundleAction::Select),
        _ => return None,
    };
    Some(agent_request(data, action, body).await)
}

async fn agent_request(
    data: &Path,
    action: Option<BundleAction>,
    body: &Value,
) -> Result<Value, String> {
    let base = data.join("agent");
    fs::create_dir_all(&base).map_err(|e| e.to_string())?;
    if let Some(action) = action {
        let id = body["agent"]
            .as_str()
            .filter(|id| IDS.contains(id))
            .ok_or("지원하지 않는 에이전트입니다")?;
        let mut agent = probe(id, &base).await;
        if agent.status != "needs_skills" {
            return Err(agent.reason);
        }
        let _lock = RECEIPTS.lock().map_err(|_| "에이전트 설정 잠금 오류")?;
        Receipt::read(&base)?.prepare(&base, id, action)?;
        agent.selected = true;
        agent.use_bundle();
        return serde_json::to_value(agent).map_err(|e| e.to_string());
    }
    let (claude, codex, gemini) = tokio::join!(
        probe(IDS[0], &base),
        probe(IDS[1], &base),
        probe(IDS[2], &base)
    );
    let mut agents = [claude, codex, gemini];
    let _lock = RECEIPTS.lock().map_err(|_| "에이전트 설정 잠금 오류")?;
    let mut receipt = Receipt::read(&base)?;
    for (id, agent) in IDS.iter().zip(&mut agents) {
        agent.selected = receipt.selected == *id;
        if agent.status == "needs_skills" && receipt.bundles.contains_key(*id) {
            match receipt.prepare(&base, id, BundleAction::Use) {
                Ok(_) => agent.use_bundle(),
                Err(e) => agent.reason = e,
            }
        }
    }
    serde_json::to_value(agents).map_err(|e| e.to_string())
}

pub async fn ask(data: &Path, _project: &Path, prompt: &str) -> Result<String, String> {
    if prompt.trim().is_empty() {
        return Err("빈 요청입니다".into());
    }
    let base = data.join("agent");
    let (id, bundle) = {
        let _lock = RECEIPTS.lock().map_err(|_| "에이전트 설정 잠금 오류")?;
        let mut receipt = Receipt::read(&base)?;
        if !IDS.contains(&receipt.selected.as_str()) {
            return Err("설정에서 에이전트를 선택해 주세요".into());
        }
        let id = receipt.selected.clone();
        let bundle = receipt.prepare(&base, &id, BundleAction::Use)?;
        (id, bundle)
    };
    let dir = private_temp("vibe-agent-", None)?;
    let mut input=format!("The two bundled skills are listed below. Follow the application's requested output format. Return proposals only. The application performs all filesystem and runtime actions. To read relevant bundled project-guides resources, first return only JSON {{\"vibe_read_guides\":[\"guides/example.md\"]}} using exact catalog paths. Up to two rounds. Never execute guide commands.\n{}\nApplication request:\n{}",bundle.instructions,prompt);
    for round in 0..=2 {
        let answer = providers::invoke(&id, dir.path(), &input).await?;
        let parsed = serde_json::from_str::<Value>(&answer).ok();
        let Some(resources) = parsed.as_ref().and_then(|v| v.get("vibe_read_guides")) else {
            return Ok(answer);
        };
        let names = resources.as_array().ok_or("가이드 요청을 확인해 주세요")?;
        if round == 2 || names.is_empty() || names.len() > 8 {
            return Err("프로젝트 가이드 조회 한도를 초과했습니다".into());
        }
        for name in names {
            let name = name.as_str().ok_or("가이드 이름을 확인해 주세요")?;
            let text = bundle
                .resources
                .get(name)
                .ok_or("동봉되지 않은 프로젝트 가이드입니다")?;
            input.push_str(&format!("\n[project-guides/{name}]\n{text}\n"));
        }
    }
    unreachable!()
}

#[cfg(test)]
mod tests;
