mod screen_files;
use super::*;
use cap_std::fs::{FileType, OpenOptions};
use sha2::{Digest, Sha256};
use std::io::Read;
const LIMIT: usize = 8 << 20;
const CONFLICT: &str = "문서가 변경되었습니다. 최신 내용을 다시 확인해 주세요";
#[derive(Serialize, Deserialize)]
pub(super) struct Edit {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    attempt: Option<String>,
    #[serde(default)]
    input: String,
    document: String,
    before: String,
    after: String,
    status: String,
    #[serde(default)]
    draft: String,
}
fn hash(content: &[u8]) -> String {
    hex::encode(Sha256::digest(content))
}
pub const DESIGN_DOCUMENTS: &[(&str, &str)] = &[
    ("goal", "목표"),
    ("features", "기능 목록"),
    ("events", "이벤트 목록"),
    ("navigation", "네비게이션 다이어그램"),
    ("jobflow", "Job Flow"),
    ("screens", "화면 설계"),
];
const LEGACY_DOCUMENTS: &[(&str, &str)] = &[
    ("requirements", "요구사항"),
    ("flow", "사용자 흐름"),
    ("system", "시스템 설계"),
];

pub fn document_types() -> impl Iterator<Item = (&'static str, &'static str)> {
    DESIGN_DOCUMENTS.iter().chain(LEGACY_DOCUMENTS).copied()
}

fn name(id: &str) -> R<&str> {
    document_types()
        .find(|(key, _)| *key == id)
        .map(|(_, title)| title)
        .ok_or_else(|| MISSING.into())
}
fn kind(dir: &Dir, file: &str) -> R<Option<FileType>> {
    match dir.symlink_metadata(file) {
        Ok(info) => Ok(Some(info.file_type())),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(err(e)),
    }
}
fn folder(dir: &Dir, create: bool) -> R<Option<Dir>> {
    match kind(dir, "docs")? {
        None if !create => return Ok(None),
        None => dir.create_dir("docs").map_err(err)?,
        Some(t) if !t.is_dir() && !t.is_symlink() => {
            return Err("문서 위치에 실제 디렉터리가 필요합니다".into())
        }
        _ => {}
    }
    dir.open_dir("docs").map(Some).map_err(err)
}
fn contents(dir: Option<&Dir>, id: &str) -> R<Value> {
    load_document(dir, id, false)
}

fn load_document(dir: Option<&Dir>, id: &str, names_only: bool) -> R<Value> {
    let mut doc = json!({"id":id,"name":name(id)?,"content":"","revision":"missing"});
    let Some(dir) = dir else { return Ok(doc) };
    if id == "screens" && screen_files::read(dir, &mut doc, names_only)? {
        return Ok(doc);
    }
    let file = format!("{id}.md");
    let Some(kind) = kind(dir, &file)? else {
        return Ok(doc);
    };
    if !kind.is_file() {
        return Err("문서 위치에 일반 파일이 필요합니다".into());
    }
    let mut b = Vec::new();
    dir.open(&file)
        .map_err(err)?
        .take((LIMIT + 1) as u64)
        .read_to_end(&mut b)
        .map_err(err)?;
    if b.len() > LIMIT {
        return Err("문서 크기 제한을 초과했습니다".into());
    }
    doc["revision"] = json!(hash(&b));
    doc["content"] = json!(String::from_utf8(b).map_err(err)?);
    if id == "screens" {
        if let Err(message) = screen_files::legacy(&mut doc) {
            doc["screenError"] = json!(message);
        }
    }
    Ok(doc)
}
fn reconcile(c: &mut Catalog, i: usize, doc: &mut Value, display: bool) -> bool {
    let mut changed = false;
    if let Some(e) = c.projects[i]
        .revisions
        .iter_mut()
        .rev()
        .find(|e| e.document == doc["id"])
    {
        if e.status == "pending" {
            if doc["revision"] == e.after {
                e.status = "saved".into();
                e.draft.clear()
            } else {
                e.status = "conflict".into()
            }
            changed = true;
        }
        if display && e.status == "conflict" {
            doc["draft"] = json!(e.draft);
            doc["draftRevision"] = json!(e.before);
        }
    }
    if !display {
        return changed;
    }
    if doc["id"] == "screens" {
        let source = doc["content"].as_str().unwrap_or_default();
        match crate::screens::blocks(source) {
            Ok(items) => {
                // Draft marks belong to one file. A sibling edit must not
                // invalidate them, even though saves use the shared revision.
                let revisions = items
                    .iter()
                    .map(|s| hash(source[s.html.clone()].as_bytes()))
                    .collect::<Vec<_>>();
                doc["screens"] = json!(items.iter().map(|s| s.name).collect::<Vec<_>>());
                doc["screenRevisions"] = json!(revisions);
            }
            Err(message) => doc["screenError"] = json!(message),
        }
    }
    let history: Vec<_> = c.projects[i]
        .revisions
        .iter()
        .rev()
        .filter(|e| e.document == doc["id"] && !e.input.is_empty())
        .map(|e| json!({"input":e.input,"status":e.status,"revision":e.after}))
        .collect();
    if !history.is_empty() {
        doc["history"] = json!(history)
    }
    changed
}
pub(super) fn list_documents(data: &Path, id: &str) -> R<Value> {
    let _g = LOCK.lock().map_err(err)?;
    let c = load(data)?;
    let project = &c.projects[index(&c, id)?];
    let root = bound(project)?;
    let dir = folder(&root, false)?;
    let mut items = Vec::new();
    for (key, title) in document_types() {
        let mut doc = load_document(dir.as_ref(), key, true)?;
        let legacy = LEGACY_DOCUMENTS.iter().any(|(old, _)| *old == key);
        if legacy
            && doc["revision"] == "missing"
            && !project.revisions.iter().any(|edit| edit.document == key)
        {
            continue;
        }
        let written = !doc["content"].as_str().unwrap_or("").trim().is_empty()
            || doc["screenFiles"]
                .as_array()
                .is_some_and(|files| !files.is_empty());
        let mut item = json!({"id":key,"name":title,"written":written,"legacy":legacy});
        if written && key == "screens" {
            item["screenFiles"] = doc["screenFiles"].take();
        }
        items.push(item);
    }
    Ok(json!(items))
}

pub fn read_document(data: &Path, id: &str, doc_id: &str) -> R<Value> {
    let _g = LOCK.lock().map_err(err)?;
    let mut c = load(data)?;
    let i = index(&c, id)?;
    let root = bound(&c.projects[i])?;
    let dir = folder(&root, false)?;
    let mut doc = contents(dir.as_ref(), doc_id)?;
    if reconcile(&mut c, i, &mut doc, true) {
        save_json(&data.join("workspace.json"), &c)?
    }
    Ok(doc)
}
/// One catalog read for a request. Only persisted messages and revision metadata
/// leave the workspace, never pending drafts, job logs or cached HTTP responses.
pub struct RequestData {
    pub root: Dir,
    pub path: PathBuf,
    pub documents: BTreeMap<&'static str, Value>,
    pub messages: Vec<Value>,
    pub edits: Vec<Value>,
}

pub fn request_data(data: &Path, id: &str) -> R<RequestData> {
    let _g = LOCK.lock().map_err(err)?;
    let mut c = load(data)?;
    let i = index(&c, id)?;
    let root = bound(&c.projects[i])?;
    let dir = folder(&root, false)?;
    let mut documents = BTreeMap::new();
    let mut changed = false;
    for (key, _) in document_types() {
        let mut doc = contents(dir.as_ref(), key)?;
        changed |= reconcile(&mut c, i, &mut doc, false);
        documents.insert(key, doc);
    }
    if changed {
        save_json(&data.join("workspace.json"), &c)?;
    }
    let mut project = c.projects.swap_remove(i);
    let mut messages = Vec::new();
    for room in project.chats {
        if let Some(items) = project.messages.remove(&room.id) {
            let count = items.len();
            for (n, message) in items.into_iter().enumerate() {
                let mut row = json!({"chat":room.id,"sequence":n + 1,"role":message.role});
                if n + 1 == count {
                    row["chatName"] = json!(room.name.chars().take(80).collect::<String>());
                }
                row["content"] = Value::String(message.content);
                messages.push(row);
            }
        }
    }
    let edits = project
        .revisions
        .into_iter()
        .enumerate()
        .map(|(n, e)| {
            let mut row =
                json!({"sequence":n+1,"document":e.document,"status":e.status,"revision":e.after});
            row["input"] = Value::String(e.input);
            row
        })
        .collect();
    Ok(RequestData {
        root,
        path: project.path,
        documents,
        messages,
        edits,
    })
}

pub fn saved_document_attempt(
    data: &Path,
    id: &str,
    doc_id: &str,
    attempt: &str,
) -> R<Option<Value>> {
    let saved = with(
        data,
        |c| {
            Ok(c.projects[index(c, id)?]
                .revisions
                .iter()
                .rev()
                .find(|r| {
                    r.attempt.as_deref() == Some(attempt)
                        && r.document == doc_id
                        && r.status != "conflict"
                })
                .map(|r| r.after.clone()))
        },
        false,
    )?;
    match saved {
        Some(revision) => {
            let doc = read_document(data, id, doc_id)?;
            Ok((doc["revision"] == revision).then_some(doc))
        }
        None => Ok(None),
    }
}
pub fn save_screen(data: &Path, id: &str, body: &Value, attempt: &str) -> R<Value> {
    let revision = body["revision"].as_str().ok_or(INVALID)?;
    let mut doc = read_document(data, id, "screens")?;
    if doc["revision"] != revision {
        return Err(CONFLICT.into());
    }
    let screen = body["screen"].as_str().ok_or(INVALID)?;
    let mut input = json!({"document":doc["content"].take()});
    let task = crate::screens::Task::prepare(Some(screen), &mut input, |_, _, _| {})?;
    let html = body["content"].as_str().ok_or(INVALID)?;
    let new;
    let answer = if screen.is_empty() {
        let name = body["name"].as_str().ok_or(INVALID)?.trim();
        if name.is_empty() || name.chars().any(char::is_control) {
            return Err("화면 이름을 입력해 주세요.".into());
        }
        new = format!("## {name}\n```html\n{html}\n```");
        &new
    } else {
        html
    };
    let (content, _) = task.apply(answer, "")?;
    save_document_edit(data, id, "screens", &content, revision, "", Some(attempt))
}

pub fn save_document_edit(
    data: &Path,
    id: &str,
    doc_id: &str,
    content: &str,
    revision: &str,
    input: &str,
    attempt: Option<&str>,
) -> R<Value> {
    name(doc_id)?;
    if content.trim().is_empty() || content.len() > LIMIT || revision.is_empty() {
        return Err(INVALID.into());
    }
    let path = data.join("workspace.json");
    let _g = LOCK.lock().map_err(err)?;
    let mut c = load(data)?;
    let i = index(&c, id)?;
    let root = bound(&c.projects[i])?;
    let dir = folder(&root, false)?;
    let mut doc = contents(dir.as_ref(), doc_id)?;
    if reconcile(&mut c, i, &mut doc, true) {
        save_json(&path, &c)?
    }
    let plan = if doc_id == "screens" && doc["revision"] == revision {
        Some(screen_files::Plan::new(&doc, content)?)
    } else {
        None
    };
    let after = plan
        .as_ref()
        .map_or_else(|| hash(content.as_bytes()), |p| p.after.clone());
    let status = if doc["revision"] != revision {
        "conflict"
    } else if doc["revision"] == after {
        "unchanged"
    } else {
        "pending"
    };
    if status == "unchanged" && input.is_empty() && attempt.is_none() {
        return Ok(doc);
    }
    let e = Edit {
        attempt: attempt.map(str::to_owned),
        input: input.into(),
        document: doc_id.into(),
        before: revision.into(),
        after: after.clone(),
        status: status.into(),
        draft: if status == "unchanged" {
            String::new()
        } else {
            content.into()
        },
    };
    c.projects[i].revisions.push(e);
    save_json(&path, &c)?;
    match status {
        "conflict" => return Err(CONFLICT.into()),
        "unchanged" => {
            reconcile(&mut c, i, &mut doc, true);
            return Ok(doc);
        }
        _ => {}
    }
    let dir = match dir {
        Some(d) => d,
        None => folder(&root, true)?.ok_or(LOCATION)?,
    };
    if let Some(plan) = plan {
        plan.save(&dir, revision)?;
        doc = contents(Some(&dir), doc_id)?;
        if doc["revision"] != after {
            return Err(CONFLICT.into());
        }
    } else {
        write_atomic(
            &dir,
            &format!("{doc_id}.md"),
            content,
            revision == "missing",
            || {
                if contents(Some(&dir), doc_id)?["revision"] != revision {
                    return Err(CONFLICT.to_owned());
                }
                Ok(())
            },
        )?;
        doc = json!({"id":doc_id,"name":self::name(doc_id)?,"content":content,"revision":after});
    }
    reconcile(&mut c, i, &mut doc, true);
    save_json(&path, &c)?;
    Ok(doc)
}

fn write_atomic(
    dir: &Dir,
    name: &str,
    content: &str,
    create: bool,
    check: impl FnOnce() -> R<()>,
) -> R<()> {
    let temp = format!(".vibe-{}.tmp", uuid());
    let mut opts = OpenOptions::new();
    opts.create_new(true).write(true);
    #[cfg(unix)]
    {
        use cap_std::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut f = dir.open_with(&temp, &opts).map_err(err)?;
    let result = (|| {
        if !create {
            let meta = dir.symlink_metadata(name).map_err(err)?;
            if !meta.is_file() {
                return Err(CONFLICT.into());
            }
            f.set_permissions(meta.permissions()).map_err(err)?;
        }
        f.write_all(content.as_bytes())
            .and_then(|_| f.sync_all())
            .map_err(err)?;
        check()?;
        if create {
            dir.hard_link(&temp, dir, name).map_err(err)?
        } else {
            dir.rename(&temp, dir, name).map_err(err)?
        }
        Ok(())
    })();
    drop(f);
    let _ = dir.remove_file(&temp);
    result
}
