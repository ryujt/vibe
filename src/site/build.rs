use super::*;
use serde_json::json;
use std::sync::{Arc, LazyLock, Mutex};
type JobLock = tokio::sync::Mutex<()>;
static JOBS: LazyLock<Mutex<BTreeMap<PathBuf, Arc<JobLock>>>> =
    LazyLock::new(|| Mutex::new(BTreeMap::new()));
static INSTALL: JobLock = JobLock::const_new(());
const PROFILE: &str = "static-web-v1";
#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct Receipt {
    input: String,
    output: String,
    tool: String,
    profile: String,
    phase: String,
    detail: String,
    plan: Option<Approval>,
    decisions: Option<BTreeMap<String, bool>>,
}
#[derive(Serialize, Deserialize, Clone)]
struct Approval {
    id: String,
    program: String,
    version: String,
    source: String,
    scope: PathBuf,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    recheck: bool,
}
fn script(n: &str) -> bool {
    matches!(extension(n).to_ascii_lowercase().as_str(), "js" | "mjs")
}
fn load(path: &Path) -> R<Receipt> {
    let mut r: Receipt = match fs::read(path.join("current.json")) {
        Ok(b) => serde_json::from_slice(&b).map_err(err)?,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Receipt::default()),
        Err(e) => return Err(err(e)),
    };
    if r.phase.is_empty() && !r.output.is_empty() {
        r.phase = "ready".into();
        r.profile = PROFILE.into();
    }
    if r.phase == "ready"
        && !(r.output.len() == 64 && r.output.bytes().all(|v| v.is_ascii_hexdigit()))
    {
        return Err("빌드 기록이 손상되었습니다".into());
    }
    Ok(r)
}
fn save(path: &Path, r: &Receipt) -> R<()> {
    save_json(&path.join("current.json"), r)
}
fn plan(data: &Path) -> Approval {
    Approval {
        id: Uuid::new_v4().simple().to_string(),
        program: "Node.js".into(),
        version: node::VERSION.into(),
        source: node::url(),
        scope: data.join("tools"),
        recheck: false,
    }
}
fn unavailable(detail: &str) -> Value {
    json!({"ready":false,"detail":detail})
}
fn local_packages(root: &Dir, dir: &Path) -> R<Vec<Value>> {
    let mut packages = Vec::new();
    for (name, bytes) in snapshot_root(root, Inputs::Manifests)? {
        let manifest: Value =
            serde_json::from_slice(&bytes).map_err(|e| format!("{name} 형식 오류: {e}"))?;
        let scripts = &manifest["scripts"];
        let start = ["dev", "start"]
            .into_iter()
            .find(|key| scripts[key].is_string());
        if start.is_none()
            && manifest["dependencies"]["react"].is_null()
            && manifest["devDependencies"]["react"].is_null()
        {
            continue;
        }
        let path = dir.join(&name);
        let package = json!({
            "directory": path.parent(),
            "start": start.map(|s| format!("npm run {s}")),
            "test": scripts["test"].is_string(),
            "build": scripts["build"].is_string()
        });
        if name == "package.json" && start.is_some() {
            // Prefer root scripts when a monorepo provides them.
            return Ok(vec![package]);
        }
        packages.push(package);
    }
    Ok(packages)
}
async fn status(
    data: &Path,
    build: &Path,
    r: &Receipt,
    src: &Snapshot,
    active: bool,
) -> R<(Value, Option<Snapshot>)> {
    let v = match r.phase.as_str() {
        "" => unavailable("빌드 전"),
        "ready" => {
            if r.input != digest(src) || r.profile != PROFILE {
                return Ok((
                    unavailable("입력 또는 실행 프로필 변경 · 다시 빌드해 주세요"),
                    None,
                ));
            }
            let tool = if src.keys().any(|n| script(n)) {
                node::probe(data).await.map(|(_, v)| v).unwrap_or_default()
            } else {
                "static-v1".into()
            };
            if tool != r.tool {
                return Ok((unavailable("검증 도구 변경 · 다시 빌드해 주세요"), None));
            }
            let path = build.join(&r.output);
            if fs::symlink_metadata(&path).is_ok_and(|m| m.is_dir()) {
                if let Ok(v) = snapshot(&path) {
                    if digest(&v) == r.output {
                        return Ok((json!({"ready":true,"detail":"빌드 완료"}), Some(v)));
                    }
                }
            }
            unavailable("산출물 변경 · 다시 빌드해 주세요")
        }
        "approval" | "installing" => {
            let p = r.plan.clone().ok_or("설치 계획을 읽을 수 없습니다")?;
            if r.input != digest(src)
                || r.profile != PROFILE
                || p.version != node::VERSION
                || p.source != node::url()
                || p.scope != data.join("tools")
            {
                unavailable("설치 계획이 변경되었습니다. 다시 빌드해 주세요")
            } else if active && r.phase == "installing" {
                unavailable("승인한 Node.js 설치 또는 재검사 진행 중")
            } else {
                let mut p = p;
                p.recheck = r.phase == "installing";
                json!({"ready":false,"detail":r.detail,"approval":p})
            }
        }
        "building" => unavailable(if active {
            "빌드 중"
        } else {
            "이전 빌드가 중단되었습니다. 다시 빌드해 주세요"
        }),
        "failed" | "declined" => unavailable(&r.detail),
        _ => return Err("알 수 없는 빌드 상태입니다".into()),
    };
    Ok((v, None))
}
fn publish(path: &Path, dir: &Path, src: &Snapshot, hash: &str) -> R<()> {
    let tmp = tempfile::tempdir_in(path).map_err(err)?;
    for (n, b) in src {
        let file = tmp.path().join(n);
        fs::create_dir_all(file.parent().ok_or("출력 폴더 오류")?).map_err(err)?;
        fs::write(file, b).map_err(err)?
    }
    if digest(&snapshot(dir)?) != hash {
        return Err("빌드 도중 소스가 변경되었습니다".into());
    }
    let target = path.join(hash);
    match fs::symlink_metadata(&target) {
        Ok(m) if m.is_dir() => {
            if digest(&snapshot(&target)?) == hash {
                return Ok(());
            }
            fs::remove_dir_all(&target).map_err(err)?
        }
        Ok(_) => fs::remove_file(&target).map_err(err)?,
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => return Err(err(e)),
    }
    fs::rename(tmp.path(), target).map_err(err)
}
async fn build(data: &Path, path: &Path, dir: &Path, r: Receipt) -> R<Value> {
    let mut r = Receipt {
        phase: "building".into(),
        profile: PROFILE.into(),
        detail: "빌드 중".into(),
        decisions: r.decisions,
        ..Default::default()
    };
    save(path, &r)?;
    let result=async {
        let src=snapshot(dir)?;if src.get("index.html").is_none_or(Vec::is_empty){return Err("프로젝트 루트에 웹 앱의 index.html이 필요합니다".to_owned())}
        r.input=digest(&src);r.tool="static-v1".into();
        if src.keys().any(|n|script(n)){
            if let Some((node,version))=node::probe(data).await{
                r.tool=version;for(n,b) in &src{if script(n){node::check(&node,n,b).await?}}
            }else{
                if !node::supported(){return Err("JavaScript 검증에는 Node.js 22 이상이 필요합니다. 설치 후 다시 빌드해 주세요".into())}
                r.phase="approval".into();r.detail="JavaScript 파일의 문법을 검증할 Node.js가 필요합니다. 승인 후 이 빌드를 이어갑니다.".into();r.plan=Some(plan(data));save(path,&r)?;
                return Ok(json!({"ready":false,"detail":r.detail,"approval":r.plan}))
            }
        }
        publish(path,dir,&src,&r.input)?;r.phase="ready".into();r.detail="빌드 완료".into();r.output=r.input.clone();save(path,&r)?;
        Ok(json!({"ready":true,"detail":r.detail}))
    }.await;
    if let Err(e) = &result {
        r.phase = "failed".into();
        r.detail = format!("빌드 실패 · {e}");
        save(path, &r)?
    }
    result
}
async fn decide(data: &Path, path: &Path, dir: &Path, mut r: Receipt, body: &Value) -> R<Value> {
    let request = body["id"].as_str().ok_or("설치 요청 ID가 필요합니다")?;
    let yes = body["approve"]
        .as_bool()
        .ok_or("설치 여부를 선택해 주세요")?;
    let src = snapshot(dir)?;
    let (view, _) = status(data, path, &r, &src, false).await?;
    if view["approval"]["id"] != request {
        if r.decisions
            .as_ref()
            .is_some_and(|d| d.contains_key(request))
        {
            return Ok(view);
        }
        return Err("설치 요청이 만료되었습니다. 현재 빌드 상태를 확인해 주세요".into());
    }
    let recheck = r.phase == "installing";
    if recheck && !yes {
        return Ok(view);
    }
    if !recheck {
        r.decisions
            .get_or_insert_with(Default::default)
            .insert(request.into(), yes);
        if !yes {
            r.phase = "declined".into();
            r.detail = "설치를 건너뛰었습니다. 빌드는 대기 중입니다.".into();
            r.plan = None;
            save(path, &r)?;
            return Ok(unavailable(&r.detail));
        }
        r.phase = "installing".into();
        r.detail = "승인한 설치 결과를 확인한 후 빌드를 이어갑니다.".into();
        save(path, &r)?;
    }
    let installed = {
        let _lock = INSTALL.lock().await;
        if node::probe(data).await.is_some() {
            true
        } else if recheck {
            false
        } else {
            node::install(data).await?;
            node::probe(data).await.is_some()
        }
    };
    if !installed {
        r.phase = "approval".into();
        r.plan = Some(plan(data));
        r.detail =
            "사용 가능한 Node.js를 확인하지 못했습니다. 새 설치 시도는 다시 승인해 주세요.".into();
        save(path, &r)?;
        return Ok(json!({"ready":false,"detail":r.detail,"approval":r.plan}));
    }
    if digest(&snapshot(dir)?) != r.input {
        return Err("설치 중 소스가 변경되었습니다. 다시 빌드해 주세요".into());
    }
    build(data, path, dir, r).await
}
pub(super) async fn handle(
    data: &Path,
    method: &str,
    parts: &[&str],
    body: &Value,
) -> Option<R<Value>> {
    let (id, action) = match (method, parts) {
        ("GET", ["projects", id, "build"]) => (*id, "status"),
        ("POST", ["projects", id, "build"]) => (*id, "build"),
        ("POST", ["projects", id, "build", "decision"]) => (*id, "decision"),
        ("POST", ["projects", id, "run"]) => (*id, "run"),
        _ => return None,
    };
    Some(
        async {
            let dir = crate::workspace::project_path(data, id)?;
            let packages = local_packages(&crate::workspace::project_dir(data, id)?, &dir)?;
            if !packages.is_empty() {
                if action == "run" || action == "decision" {
                    return Err("프로젝트의 로컬 실행 안내에서 npm 명령을 확인해 주세요.".into());
                }
                return Ok(json!({"ready":false,"detail":"Node.js 프로젝트 · 로컬 실행 안내","packages":packages}));
            }
            let path = data.join("builds").join(id);
            let lock = JOBS
                .lock()
                .map_err(err)?
                .entry(path.clone())
                .or_default()
                .clone();
            if action == "status" {
                let active = lock.try_lock().is_err();
                return Ok(status(data, &path, &load(&path)?, &snapshot(&dir)?, active)
                    .await?
                    .0);
            }
            let _guard = if action == "run" {
                lock.try_lock()
                    .map_err(|_| "빌드 상태가 변경되고 있습니다. 잠시 후 다시 시도해 주세요")?
            } else {
                lock.lock().await
            };
            let r = load(&path)?;
            match action {
                "run" => {
                    let (v, assets) = status(data, &path, &r, &snapshot(&dir)?, false).await?;
                    preview::serve(
                        &path,
                        &r.output,
                        assets.ok_or_else(|| {
                            v["detail"].as_str().unwrap_or("빌드 필요").to_owned()
                        })?,
                    )
                    .await
                }
                "decision" => decide(data, &path, &dir, r, body).await,
                _ => {
                    if matches!(r.phase.as_str(), "approval" | "installing") {
                        let (v, _) = status(data, &path, &r, &snapshot(&dir)?, false).await?;
                        if !v["approval"].is_null() && node::probe(data).await.is_none() {
                            return Ok(v);
                        }
                    }
                    build(data, &path, &dir, r).await
                }
            }
        }
        .await,
    )
}
