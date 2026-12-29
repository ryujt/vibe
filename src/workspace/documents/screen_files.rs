//! The numbered HTML files are authoritative. Assemble the existing design
//! document format in memory only, for agent context and revision history.
use super::*;
use crate::screens;
use unicode_normalization::UnicodeNormalization;

const FOLDER: &str = "screens";

fn number(file: &str) -> Option<u32> {
    let (prefix, title) = file.strip_suffix(".html")?.split_once('-')?;
    if title.trim().is_empty() || !prefix.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    prefix.parse().ok()
}

fn title(file: &str) -> &str {
    file.strip_suffix(".html")
        .unwrap()
        .split_once('-')
        .unwrap()
        .1
}

fn filename(index: u32, name: &str) -> R<String> {
    // Screen headings are data, never directory components supplied by the model.
    let label: String = name
        .nfc()
        .map(|ch| match ch {
            '/' => '／',
            '\\' => '＼',
            ':' => '：',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    let file = format!("{index:02}-{label}.html");
    if file.len() > 240 {
        return Err("화면 이름이 너무 깁니다. 더 짧게 작성해 주세요.".into());
    }
    Ok(file)
}

fn directory(docs: &Dir) -> R<Option<Dir>> {
    match kind(docs, FOLDER)? {
        None => Ok(None),
        Some(t) if t.is_dir() => docs.open_dir(FOLDER).map(Some).map_err(err),
        Some(_) => Err("docs/screens 위치에 실제 디렉터리가 필요합니다.".into()),
    }
}

fn list(dir: &Dir) -> R<Vec<String>> {
    let mut files = Vec::new();
    for item in dir.entries().map_err(err)? {
        let item = item.map_err(err)?;
        let Some(name) = item
            .file_name()
            .to_str()
            .map(|s| s.nfc().collect::<String>())
        else {
            continue;
        };
        if let Some(n) = number(&name) {
            if item.file_type().map_err(err)?.is_file() {
                files.push((n, name));
            }
        }
    }
    files.sort();
    Ok(files.into_iter().map(|(_, name)| name).collect())
}

fn revision(files: &[String], content: &str) -> String {
    if files.is_empty() {
        return "missing".into();
    }
    let mut digest = Sha256::new();
    for file in files {
        digest.update(file);
        digest.update([0]);
    }
    digest.update(content);
    hex::encode(digest.finalize())
}

fn append_block(content: &mut String, name: &str, html: &str) {
    if !content.is_empty() {
        content.push_str("\n\n");
    }
    content.push_str(&format!("## {name}\n```html\n{html}\n```"));
}

pub(super) fn read(docs: &Dir, doc: &mut Value, names_only: bool) -> R<bool> {
    let Some(dir) = directory(docs)? else {
        return Ok(false);
    };
    let files = list(&dir)?;
    if !names_only {
        let mut content = String::new();
        for file in &files {
            let mut html = String::new();
            dir.open(file)
                .map_err(err)?
                .take((LIMIT - content.len() + 1) as u64)
                .read_to_string(&mut html)
                .map_err(err)?;
            append_block(&mut content, title(file), &html);
            if content.len() > LIMIT {
                return Err("화면 설계 크기 제한을 초과했습니다.".into());
            }
        }
        doc["revision"] = json!(revision(&files, &content));
        doc["content"] = Value::String(content);
    }
    doc["screenFiles"] = json!(files);
    Ok(true)
}

pub(super) fn legacy(doc: &mut Value) -> R<()> {
    let items = screens::parse(doc["content"].as_str().unwrap_or_default())?;
    let files = items
        .iter()
        .enumerate()
        .map(|(i, s)| filename(i as u32 + 1, s.name))
        .collect::<R<Vec<_>>>()?;
    doc["screenFiles"] = json!(files);
    doc["legacyScreens"] = json!(!files.is_empty());
    Ok(())
}

pub(super) struct Plan {
    pub after: String,
    writes: Vec<(String, String, bool)>,
}

impl Plan {
    pub fn new(doc: &Value, input: &str) -> R<Self> {
        let old = doc["content"].as_str().unwrap_or_default();
        let previous = screens::blocks(old)?;
        let items = screens::blocks(input)?;
        let migrating = doc["legacyScreens"] == true;
        let mut files: Vec<String> = doc["screenFiles"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect();
        if items.len() < files.len() || files.len() != previous.len() {
            return Err("기존 화면 파일을 삭제할 수 없습니다.".into());
        }
        let mut content = String::new();
        let mut writes = Vec::new();
        for (i, item) in items.iter().enumerate() {
            let html = &input[item.html.clone()];
            let mut changed = true;
            if let Some(before) = previous.get(i) {
                if item.name != before.name {
                    return Err("기존 화면의 이름과 순서를 유지해 주세요.".into());
                }
                changed = migrating || old[before.html.clone()] != *html;
            } else {
                let n = files
                    .last()
                    .and_then(|f| number(f))
                    .unwrap_or(0)
                    .checked_add(1)
                    .ok_or(INVALID)?;
                files.push(filename(n, item.name)?);
            }
            if changed {
                screens::validate_html(html)?;
                writes.push((
                    files[i].clone(),
                    html.to_owned(),
                    migrating || i >= previous.len(),
                ));
            }
            append_block(&mut content, title(&files[i]), html);
        }
        screens::blocks(&content)?;
        if content.len() > LIMIT {
            return Err(INVALID.into());
        }
        // Any number of new files can be rolled back, but only one replacement can be last.
        if writes.iter().filter(|(_, _, create)| !create).count() > 1 {
            return Err("한 번에 한 화면만 수정해 주세요.".into());
        }
        Ok(Self {
            after: revision(&files, &content),
            writes,
        })
    }

    pub fn save(&self, docs: &Dir, expected: &str) -> R<()> {
        let check = || {
            if contents(Some(docs), "screens")?["revision"] != expected {
                return Err(CONFLICT.to_owned());
            }
            Ok(())
        };
        let existing = directory(docs)?;
        if let (Some(dir), [(name, html, create)]) = (&existing, self.writes.as_slice()) {
            return write_atomic(dir, name, html, *create, check);
        }
        // Publish a newly generated set together. Never replace a populated folder.
        let staging = format!(".vibe-{}", uuid());
        docs.create_dir(&staging).map_err(err)?;
        let result = (|| {
            let dir = docs.open_dir(&staging).map_err(err)?;
            for (name, html, _) in self.writes.iter().filter(|w| w.2) {
                write_atomic(&dir, name, html, true, || Ok(()))?;
            }
            check()?;
            let Some(dest) = &existing else {
                return docs.rename(&staging, docs, FOLDER).map_err(err);
            };
            // An existing directory can contain unrelated assets. Link only new
            // files, then replace the edited one. Any failure removes our own links.
            let mut linked = Vec::new();
            let published = (|| {
                for (name, _, _) in self.writes.iter().filter(|w| w.2) {
                    dir.hard_link(name, dest, name).map_err(err)?;
                    linked.push(name);
                }
                match self.writes.iter().find(|w| !w.2) {
                    Some((name, html, _)) => write_atomic(dest, name, html, false, || Ok(())),
                    None => Ok(()),
                }
            })();
            if published.is_err() {
                use cap_std::fs::MetadataExt;
                for path in linked {
                    let src = dir.metadata(path).map_err(err)?;
                    if dest
                        .symlink_metadata(path)
                        .is_ok_and(|m| m.dev() == src.dev() && m.ino() == src.ino())
                    {
                        dest.remove_file(path).map_err(err)?;
                    }
                }
            }
            published
        })();
        if existing.is_some() || result.is_err() {
            let _ = docs.remove_dir_all(&staging);
        }
        result
    }
}
