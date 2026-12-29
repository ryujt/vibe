//! On-disk project catalog and conditional document writes.
mod deletion;
mod documents;
use crate::save_json;
use cap_std::{ambient_authority, fs::Dir};
pub use documents::{
    read_document, request_data, save_document_edit, save_screen, saved_document_attempt,
    RequestData,
};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    fs,
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
    sync::Mutex,
};
use uuid::Uuid;

type R<T> = Result<T, String>;
pub(crate) const MISSING: &str = "항목을 찾을 수 없습니다";
pub(crate) const INVALID: &str = "입력을 확인해 주세요";
const LOCATION: &str = "프로젝트 폴더 위치와 접근 권한을 확인해 주세요";
static LOCK: Mutex<()> = Mutex::new(());
pub(crate) fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn null_default<'de, D: Deserializer<'de>, T: Deserialize<'de> + Default>(
    d: D,
) -> Result<T, D::Error> {
    Ok(Option::<T>::deserialize(d)?.unwrap_or_default())
}
#[derive(Serialize, Deserialize)]
struct Catalog {
    root: PathBuf,
    #[serde(default, rename = "fullAccess")]
    full_access: bool,
    #[serde(default, deserialize_with = "null_default")]
    projects: Vec<Project>,
}
#[derive(Serialize, Deserialize)]
struct Project {
    id: String,
    name: String,
    path: PathBuf,
    #[serde(default)]
    identity: String,
    #[serde(default, deserialize_with = "null_default")]
    chats: Vec<Chat>,
    #[serde(default, deserialize_with = "null_default")]
    messages: BTreeMap<String, Vec<Message>>,
    #[serde(default, deserialize_with = "null_default")]
    turns: BTreeMap<String, BTreeMap<String, Turn>>,
    #[serde(default, deserialize_with = "null_default")]
    revisions: Vec<documents::Edit>,
}
#[derive(Serialize, Deserialize)]
struct Chat {
    id: String,
    name: String,
}
#[derive(Serialize, Deserialize)]
struct Message {
    role: String,
    content: String,
}
#[derive(Serialize, Deserialize)]
struct Turn {
    input: String,
    reply: String,
}

fn uuid() -> String {
    Uuid::new_v4().to_string()
}
fn default_chat() -> Chat {
    Chat {
        id: uuid(),
        name: "새 채팅".into(),
    }
}
fn absolute(p: &str) -> R<PathBuf> {
    let p = p.trim();
    let path = if p == "~" || p.starts_with("~/") {
        std::env::home_dir()
            .ok_or(INVALID)?
            .join(p.trim_start_matches('~').trim_start_matches('/'))
    } else {
        PathBuf::from(p)
    };
    if !path.is_absolute() {
        return Err("절대 경로를 입력해 주세요".into());
    }
    Ok(path)
}
fn create_private_dir(path: &Path, recursive: bool) -> R<()> {
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.recursive(recursive).create(path).map_err(err)
}
fn real_dir(path: &Path) -> R<PathBuf> {
    let path = path.canonicalize().map_err(|_| LOCATION.to_owned())?;
    if !path.is_dir() {
        return Err(LOCATION.into());
    }
    Ok(path)
}
/// Device numbers can change after a reboot or remount, but a volume UUID does not.
#[cfg(target_os = "macos")]
fn volume_uuid(file: &fs::File) -> Option<Uuid> {
    use std::os::fd::AsRawFd;
    #[repr(C, packed(4))]
    struct Reply {
        length: u32,
        uuid: [u8; 16],
    }
    // SAFETY: Both calls write only to local buffers of the sizes passed to them.
    // Volume attributes must be requested through the mount point.
    unsafe {
        let mut volume: libc::statfs = std::mem::zeroed();
        if libc::fstatfs(file.as_raw_fd(), &mut volume) != 0 {
            return None;
        }
        let mut request: libc::attrlist = std::mem::zeroed();
        request.bitmapcount = libc::ATTR_BIT_MAP_COUNT;
        request.volattr = libc::ATTR_VOL_INFO | libc::ATTR_VOL_UUID;
        let mut reply: Reply = std::mem::zeroed();
        let size = std::mem::size_of::<Reply>();
        let status = libc::getattrlist(
            volume.f_mntonname.as_ptr(),
            (&raw mut request).cast(),
            (&raw mut reply).cast(),
            size,
            0,
        );
        let uuid = Uuid::from_bytes(reply.uuid);
        (status == 0 && reply.length as usize == size && !uuid.is_nil()).then_some(uuid)
    }
}
/// Match the folder at a project's registered path when only its device number changed.
/// Two different volume UUIDs never match.
fn renumbered(saved: &str, current: &str) -> bool {
    match (saved.split_once(':'), current.split_once(':')) {
        (Some((old, inode)), Some((new, current))) => {
            inode == current && !(old.contains('-') && new.contains('-'))
        }
        _ => false,
    }
}
fn identity(dir: &Dir) -> R<String> {
    let f = dir.try_clone().map_err(err)?.into_std_file();
    let m = f.metadata().map_err(err)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        #[cfg(target_os = "macos")]
        if let Some(uuid) = volume_uuid(&f) {
            return Ok(format!("{uuid}:{:x}", m.ino()));
        }
        Ok(format!("{:x}:{:x}", m.dev(), m.ino()))
    }
    #[cfg(not(unix))]
    {
        let _ = m;
        Err("이 운영체제의 프로젝트 폴더 식별은 지원되지 않습니다".into())
    }
}
fn open(path: &Path) -> R<Dir> {
    Dir::open_ambient_dir(path, ambient_authority()).map_err(|_| LOCATION.to_owned())
}
fn load(data: &Path) -> R<Catalog> {
    let path = data.join("workspace.json");
    let mut c: Catalog = match fs::read(&path) {
        Ok(raw) => serde_json::from_slice(&raw).map_err(err)?,
        Err(e) if e.kind() == ErrorKind::NotFound => {
            let c = Catalog {
                root: std::env::home_dir()
                    .ok_or(INVALID)?
                    .join("Documents/Vibe/Projects"),
                full_access: false,
                projects: vec![],
            };
            save_json(&path, &c)?;
            c
        }
        Err(e) => return Err(err(e)),
    };
    if !c.root.is_absolute() {
        return Err("저장 루트 설정을 읽을 수 없습니다".into());
    }
    let mut changed = false;
    for p in &mut c.projects {
        if p.identity.is_empty() {
            if let Ok(path) = real_dir(&p.path) {
                if let Ok(id) = open(&path).and_then(|dir| identity(&dir)) {
                    p.path = path;
                    p.identity = id;
                    changed = true;
                }
            }
        } else if !p.identity.contains('-') {
            if let Ok(id) = open(&p.path).and_then(|dir| identity(&dir)) {
                if id != p.identity && renumbered(&p.identity, &id) {
                    p.identity = id;
                    changed = true;
                }
            }
        }
        if p.chats.is_empty() && p.messages.is_empty() {
            p.chats.push(default_chat());
            changed = true
        }
    }
    if changed {
        save_json(&path, &c)?
    }
    Ok(c)
}
fn index(c: &Catalog, id: &str) -> R<usize> {
    c.projects
        .iter()
        .position(|p| p.id == id)
        .ok_or_else(|| MISSING.into())
}
fn bound(p: &Project) -> R<Dir> {
    let dir = open(&p.path)?;
    if identity(&dir)? != p.identity {
        return Err(LOCATION.into());
    }
    Ok(dir)
}
fn view(p: &Project) -> Value {
    json!({"id":p.id,"name":p.name,"path":p.path})
}
fn with<T>(data: &Path, f: impl FnOnce(&mut Catalog) -> R<T>, save: bool) -> R<T> {
    let _g = LOCK.lock().map_err(err)?;
    let mut c = load(data)?;
    let v = f(&mut c)?;
    if save {
        save_json(&data.join("workspace.json"), &c)?
    }
    Ok(v)
}
pub(crate) fn project_dir(data: &Path, id: &str) -> R<Dir> {
    with(data, |c| bound(&c.projects[index(c, id)?]), false)
}
pub fn project_path(data: &Path, id: &str) -> R<PathBuf> {
    with(
        data,
        |c| {
            let p = &c.projects[index(c, id)?];
            bound(p)?;
            Ok(p.path.clone())
        },
        false,
    )
}
pub(crate) fn read_image(data: &Path, id: &str, relative: &str) -> R<(&'static str, Vec<u8>)> {
    use std::io::Read;
    const LIMIT: u64 = 16 << 20;
    if relative.contains('\\')
        || relative
            .split('/')
            .any(|p| p.is_empty() || p.starts_with('.'))
    {
        return Err(INVALID.into());
    }
    let path = Path::new(relative);
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let mime = match ext.as_str() {
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        _ => return Err(INVALID.into()),
    };
    let root = with(data, |c| bound(&c.projects[index(c, id)?]), false)?;
    let mut options = cap_std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use cap_std::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NONBLOCK);
    }
    let file = root.open_with(path, &options).map_err(err)?;
    let meta = file.metadata().map_err(err)?;
    if !meta.is_file() || meta.len() > LIMIT {
        return Err(INVALID.into());
    }
    let mut bytes = Vec::new();
    file.take(LIMIT + 1).read_to_end(&mut bytes).map_err(err)?;
    if bytes.len() as u64 > LIMIT {
        return Err(INVALID.into());
    }
    Ok((mime, bytes))
}

fn registration(data: &Path, name: &str, path: &str, reconnect: Option<&str>) -> R<Value> {
    let _g = LOCK.lock().map_err(err)?;
    let mut c = load(data)?;
    let new = path.is_empty() && reconnect.is_none();
    let id = uuid();
    let path = if new {
        if name.trim().is_empty() {
            return Err(INVALID.into());
        }
        create_private_dir(&c.root, true)?;
        let p = real_dir(&c.root)?.join(&id);
        create_private_dir(&p, false)?;
        p
    } else {
        real_dir(&absolute(path)?)?
    };
    let dir = open(&path)?;
    let result = (|| {
        let signature = identity(&dir)?;
        if c.projects
            .iter()
            .any(|p| p.path == path && p.identity != signature)
        {
            return Err(LOCATION.into());
        }
        if let Some(id) = reconnect {
            if c.projects[index(&c, id)?].identity != signature {
                return Err(LOCATION.into());
            }
        }
        if new {
            crate::history::initialize(&path)?;
        }
        let v = if let Some(p) = c.projects.iter_mut().find(|p| p.identity == signature) {
            p.path = path.clone();
            view(p)
        } else {
            let name = if name.trim().is_empty() {
                path.file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_string()
            } else {
                name.trim().into()
            };
            let p = Project {
                id,
                name,
                path: path.clone(),
                identity: signature,
                chats: vec![default_chat()],
                messages: Default::default(),
                turns: Default::default(),
                revisions: vec![],
            };
            let v = view(&p);
            c.projects.push(p);
            v
        };
        save_json(&data.join("workspace.json"), &c)?;
        Ok(v)
    })();
    if new && result.is_err() {
        // This UUID directory was created exclusively for the failed registration.
        let _ = dir.remove_dir_all(".git");
        if open(&path).and_then(|current| identity(&current)).ok() == identity(&dir).ok() {
            let _ = fs::remove_dir(path);
        }
    }
    result
}
fn conversation<'a>(c: &'a mut Catalog, id: &str, chat: &str) -> R<&'a mut Project> {
    let i = index(c, id)?;
    let p = &mut c.projects[i];
    if !p.chats.iter().any(|x| x.id == chat) {
        return Err(MISSING.into());
    }
    Ok(p)
}
pub fn create_chat(data: &Path, id: &str, name: &str, attempt: &str) -> R<Value> {
    with(
        data,
        |c| {
            let i = index(c, id)?;
            let p = &mut c.projects[i];
            bound(p)?;
            let mut chat = Chat {
                id: attempt.into(),
                name: "새 채팅".into(),
            };
            if !name.trim().is_empty() {
                chat.name = name.trim().into()
            }
            let v = json!(chat);
            p.chats.insert(0, chat);
            Ok(v)
        },
        true,
    )
}
pub fn chats(data: &Path, id: &str) -> R<Value> {
    with(data, |c| Ok(json!(c.projects[index(c, id)?].chats)), false)
}
pub fn messages(data: &Path, id: &str, chat: &str) -> R<Value> {
    with(
        data,
        |c| {
            let p = conversation(c, id, chat)?;
            Ok(json!(p
                .messages
                .get(chat)
                .map(Vec::as_slice)
                .unwrap_or_default()))
        },
        false,
    )
}
pub fn turn_result(
    data: &Path,
    id: &str,
    chat: &str,
    request: &str,
) -> R<Option<(String, String)>> {
    with(
        data,
        |c| {
            Ok(conversation(c, id, chat)?
                .turns
                .get(chat)
                .and_then(|m| m.get(request))
                .map(|t| (t.input.clone(), t.reply.clone())))
        },
        false,
    )
}
pub fn add_turn(
    data: &Path,
    id: &str,
    chat: &str,
    request: &str,
    input: &str,
    reply: &str,
) -> R<()> {
    if [request, input, reply].iter().any(|s| s.trim().is_empty()) {
        return Err(INVALID.into());
    }
    with(
        data,
        |c| {
            let p = conversation(c, id, chat)?;
            let turns = p.turns.entry(chat.into()).or_default();
            if let Some(t) = turns.get(request) {
                if t.input != input {
                    return Err(INVALID.into());
                }
                return Ok(());
            }
            turns.insert(
                request.into(),
                Turn {
                    input: input.into(),
                    reply: reply.into(),
                },
            );
            let history = p.messages.entry(chat.into()).or_default();
            if history.is_empty() {
                if let Some(c) = p
                    .chats
                    .iter_mut()
                    .find(|c| c.id == chat && c.name == "새 채팅")
                {
                    c.name = input
                        .split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" ")
                        .chars()
                        .take(40)
                        .collect();
                }
            }
            history.push(Message {
                role: "user".into(),
                content: input.into(),
            });
            history.push(Message {
                role: "assistant".into(),
                content: reply.into(),
            });
            Ok(())
        },
        true,
    )
}
pub fn full_access(data: &Path) -> R<bool> {
    with(data, |c| Ok(c.full_access), false)
}

fn settings(c: &Catalog) -> Value {
    json!({"root":c.root, "fullAccess":c.full_access})
}

pub async fn handle(data: &Path, method: &str, parts: &[&str], body: &Value) -> Option<R<Value>> {
    let field = |s: &str| body[s].as_str().unwrap_or("");
    Some(match (method, parts) {
        ("GET", ["settings"]) => with(data, |c| Ok(settings(c)), false),
        ("PUT", ["settings"]) => with(
            data,
            |c| {
                if let Some(value) = body.get("fullAccess") {
                    c.full_access = value.as_bool().ok_or(INVALID)?;
                }
                if body.get("root").is_some() {
                    let p = absolute(field("root"))?;
                    create_private_dir(&p, true)?;
                    c.root = real_dir(&p)?;
                } else if body.get("fullAccess").is_none() {
                    return Err(INVALID.into());
                }
                Ok(settings(c))
            },
            true,
        ),
        ("GET", ["projects"]) => with(
            data,
            |c| Ok(json!(c.projects.iter().map(view).collect::<Vec<_>>())),
            false,
        ),
        ("POST", ["projects"]) => registration(data, field("name"), field("path"), None),
        ("DELETE", ["projects", id]) => deletion::delete(data, id, body),
        ("POST", ["projects", id, "reconnect"]) => registration(data, "", field("path"), Some(id)),
        ("GET", ["projects", id, "chats"]) => project_path(data, id).and_then(|_| chats(data, id)),
        ("GET", ["projects", id, "chats", chat, "messages"]) => messages(data, id, chat),
        ("GET", ["projects", id, "documents"]) => documents::list_documents(data, id),
        ("GET", ["projects", id, "documents", doc]) => read_document(data, id, doc),
        _ => return None,
    })
}

#[cfg(test)]
mod tests;
