//! Vibe runs the Rust workspace service and the macOS workspace window in one process.
mod agent;
mod context;
#[cfg(target_os = "macos")]
mod desktop;
mod git_binary;
mod history;
mod jobs;
mod presence;
mod project_request;
mod screens;
mod server;
mod site;
mod turns;
mod workspace;

use serde::{Deserialize, Serialize};
use std::{
    env, fs,
    io::Write,
    net::Ipv4Addr,
    path::{Path, PathBuf},
    time::Duration,
};
use uuid::Uuid;

type Result<T> = std::result::Result<T, String>;

fn token() -> String {
    format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple())
}
pub(crate) fn save_json(path: &Path, value: &impl Serialize) -> Result<()> {
    let parent = path.parent().ok_or("저장할 경로가 없습니다.")?;
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let mut f = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
    serde_json::to_writer(&mut f, value).map_err(|e| e.to_string())?;
    f.flush()
        .and_then(|_| f.as_file().sync_all())
        .map_err(|e| e.to_string())?;
    f.persist(path).map_err(|e| e.to_string())?;
    Ok(())
}
struct Options {
    data: PathBuf,
    port: u16,
    headless: bool,
    exit_on_close: bool,
}
fn options() -> Result<Options> {
    let home = env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let config = if cfg!(target_os = "macos") {
        home.join("Library/Application Support")
    } else if cfg!(windows) {
        env::var_os("AppData").map(PathBuf::from).ok_or("AppData")?
    } else {
        env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".config"))
    };
    let mut o = Options {
        data: config.join("Vibe"),
        port: 0,
        headless: !cfg!(target_os = "macos"),
        exit_on_close: false,
    };
    let mut args = env::args_os().skip(1);
    while let Some(flag) = args.next() {
        match flag.to_str() {
            Some("--data" | "-data") => {
                o.data = args.next().ok_or("데이터 폴더가 필요합니다.")?.into()
            }
            Some("--port" | "-port") => {
                o.port = args
                    .next()
                    .and_then(|p| p.to_str()?.parse().ok())
                    .ok_or("포트 번호가 필요합니다.")?
            }
            Some("--headless" | "--no-open" | "-no-open") => o.headless = true,
            Some("--exit-on-close") => o.exit_on_close = true,
            Some("--version" | "-V") => {
                println!("Vibe {}", env!("CARGO_PKG_VERSION"));
                std::process::exit(0)
            }
            Some("--help" | "-h") => {
                println!("Vibe [--data 폴더] [--port 포트] [--headless] [--exit-on-close]\n기본 실행은 macOS에서 Vibe 작업 창을 엽니다.\n--exit-on-close: --headless 실행에서 브라우저의 Vibe 탭을 모두 닫으면 종료합니다.");
                std::process::exit(0)
            }
            Some(arg) if arg.starts_with("-psn_") => {}
            _ => return Err(format!("알 수 없는 옵션: {}", flag.to_string_lossy())),
        }
    }
    Ok(o)
}
#[derive(Serialize, Deserialize)]
struct Instance {
    #[serde(rename = "Port")]
    port: u16,
    #[serde(rename = "Key")]
    key: String,
}
impl Instance {
    fn host(&self) -> String {
        format!("vibe-{}.localhost:{}", &self.key[..20], self.port)
    }
}
async fn activate(path: &Path, headless: bool) -> Result<Option<String>> {
    let inst: Instance = serde_json::from_slice(&fs::read(path).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    if inst.key.len() != 64 || !inst.key.bytes().all(|c| c.is_ascii_hexdigit()) || inst.port == 0 {
        return Err("실행 중인 앱의 접속 정보를 확인해 주세요.".into());
    }
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(3))
        .build()
        .map_err(|e| e.to_string())?;
    let response = client
        .post(format!("http://127.0.0.1:{}/activate", inst.port))
        .header("Host", inst.host())
        .bearer_auth(&inst.key)
        .header("x-vibe-show", if headless { "0" } else { "1" })
        .send()
        .await
        .map_err(|e| e.to_string())?
        .error_for_status()
        .map_err(|e| e.to_string())?;
    let has_desktop = response
        .headers()
        .get("x-vibe-desktop")
        .is_some_and(|v| v == "1");
    let key: String = response.json().await.map_err(|e| e.to_string())?;
    let url = format!("http://{}/open/{}", inst.host(), key);
    if headless {
        println!("Vibe 열기 {url}");
    } else if !has_desktop {
        return Ok(Some(url));
    }
    Ok(None)
}
fn finder_path() {
    if !cfg!(target_os = "macos") {
        return;
    }
    let Some(home) = env::var_os("HOME").map(PathBuf::from) else {
        return;
    };
    let mut dirs: Vec<_> = env::split_paths(&env::var_os("PATH").unwrap_or_default()).collect();
    dirs.extend([
        home.join(".local/bin"),
        PathBuf::from("/opt/homebrew/bin"),
        PathBuf::from("/usr/local/bin"),
        home.join(".volta/bin"),
        home.join(".bun/bin"),
    ]);
    if let Ok(nodes) = fs::read_dir(home.join(".nvm/versions/node")) {
        let mut versions: Vec<_> = nodes.flatten().map(|p| p.path()).collect();
        versions.sort_by_key(|p| {
            p.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .trim_start_matches('v')
                .split('.')
                .filter_map(|n| n.parse::<u32>().ok())
                .collect::<Vec<_>>()
        });
        dirs.extend(versions.into_iter().rev().map(|p| p.join("bin")));
    }
    if let Ok(path) = env::join_paths(dirs) {
        env::set_var("PATH", path)
    }
}
fn run() -> Result<()> {
    let opts = options()?;
    finder_path();
    let git = git_binary::executable()?;
    let helper_dir = git
        .parent()
        .ok_or("내장 Git 폴더를 찾을 수 없습니다.")?
        .to_owned();
    let path = env::var_os("PATH").unwrap_or_default();
    let dirs = std::iter::once(helper_dir).chain(env::split_paths(&path));
    env::set_var("PATH", env::join_paths(dirs).map_err(|e| e.to_string())?);
    fs::create_dir_all(&opts.data).map_err(|e| e.to_string())?;
    let data = opts.data.canonicalize().map_err(|e| e.to_string())?;
    let lock = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(data.join("vibe.lock"))
        .map_err(|e| e.to_string())?;
    let rt = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
    let info = data.join("instance.json");
    match lock.try_lock() {
        Ok(()) => {}
        Err(std::fs::TryLockError::WouldBlock) => {
            if let Some(url) = rt.block_on(activate(&info, opts.headless))? {
                #[cfg(target_os = "macos")]
                return desktop::run(&url);
                #[cfg(not(target_os = "macos"))]
                println!("Vibe 열기 {url}");
            }
            return Ok(());
        }
        Err(e) => return Err(e.to_string()),
    }
    let listener = rt
        .block_on(tokio::net::TcpListener::bind((
            Ipv4Addr::LOCALHOST,
            opts.port,
        )))
        .map_err(|e| e.to_string())?;
    let inst = Instance {
        port: listener.local_addr().map_err(|e| e.to_string())?.port(),
        key: token(),
    };
    let grant = token();
    let url = format!("http://{}/open/{grant}", inst.host());
    let presence = (opts.headless && opts.exit_on_close).then(presence::Presence::new);
    let app = server::router(data, &inst, grant, opts.headless, presence.clone());
    save_json(&info, &inst)?;
    let (shutdown, stop) = tokio::sync::oneshot::channel::<()>();
    let service = rt.spawn(async move {
        axum::serve(listener, app)
            .with_graceful_shutdown(async {
                let _ = stop.await;
            })
            .await
    });
    let ui_result = if opts.headless {
        println!("Vibe 열기 {url}");
        let closed = async {
            match &presence {
                Some(presence) => presence.closed().await,
                None => std::future::pending().await,
            }
        };
        rt.block_on(async {
            #[cfg(unix)]
            {
                let mut term =
                    tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
                        .map_err(|e| e.to_string())?;
                tokio::select! { _=term.recv()=>{}, _=tokio::signal::ctrl_c()=>{}, _=closed=>{} }
            }
            #[cfg(not(unix))]
            tokio::select! { r=tokio::signal::ctrl_c()=>r.map_err(|e| e.to_string())?, _=closed=>{} }
            Ok(())
        })
    } else {
        #[cfg(target_os = "macos")]
        {
            desktop::run(&url)
        }
        #[cfg(not(target_os = "macos"))]
        {
            Err("데스크톱 모드는 macOS에서 지원합니다.".into())
        }
    };
    let _ = shutdown.send(());
    rt.block_on(async {
        let _ = tokio::time::timeout(Duration::from_secs(2), service).await;
    });
    rt.shutdown_timeout(Duration::from_secs(2));
    let _ = fs::remove_file(info);
    ui_result
}
fn main() {
    if let Err(e) = run() {
        eprintln!("Vibe: {e}");
        std::process::exit(1)
    }
}
