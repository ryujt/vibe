//! Request-local evidence. No model-supplied path is ever opened. A lookup
//! resolves only against the same snapshot that supplied the initial request.
mod design;
use crate::{history, screens, site, workspace, Result};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
    path::Path,
};

const PART: usize = 12_000;
const PAGE: usize = 10;

fn prefix(text: &str, max: usize) -> &str {
    let mut end = text.len().min(max);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

struct Entry {
    kind: &'static str,
    meta: Value,
    text: String,
    parts: Vec<Range<usize>>,
}

#[derive(Default)]
pub struct Index {
    entries: BTreeMap<String, Entry>,
    order: Vec<String>,
    read: BTreeSet<String>,
    sources: BTreeMap<String, String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Search {
    query: String,
    #[serde(default)]
    kind: Option<String>,
    #[serde(default)]
    page: usize,
}

impl Index {
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn insert(&mut self, kind: &'static str, key: String, meta: Value, text: String) -> usize {
        let mut start = 0;
        let mut parts = Vec::new();
        loop {
            let end = start + prefix(&text[start..], PART).len();
            parts.push(start..end);
            if end == text.len() {
                break;
            }
            start = end;
        }
        let count = parts.len();
        self.order.push(key.clone());
        self.entries.insert(
            key,
            Entry {
                kind,
                meta,
                text,
                parts,
            },
        );
        count
    }

    pub fn read(&mut self, id: &str, document_only: bool) -> Result<Value> {
        let err = "현재 프로젝트의 자료 구간을 찾을 수 없습니다";
        let (key, number) = id.rsplit_once('/').ok_or(err)?;
        let entry = self.entries.get(key).ok_or(err)?;
        let part = number.parse::<usize>().map_err(|_| err)?;
        if (document_only && entry.kind != "document") || part.to_string() != number {
            return Err(err.into());
        }
        let range = entry
            .parts
            .get(part.checked_sub(1).ok_or(err)?)
            .ok_or(err)?;
        self.read.insert(id.to_owned());
        Ok(json!({"id":id,"kind":entry.kind,"metadata":entry.meta,
            "part":part,"parts":entry.parts.len(),"content":&entry.text[range.clone()]}))
    }

    pub fn source_read(&self, path: &str) -> bool {
        self.sources.get(path).is_some_and(|key| {
            (1..=self.entries[key].parts.len()).all(|p| self.read.contains(&format!("{key}/{p}")))
        })
    }

    // One result per matching part. An empty query pages through the catalog.
    // Look across part boundaries so split phrases remain searchable.
    pub fn search(&self, value: &Value) -> Result<Value> {
        let search: Search =
            serde_json::from_value(value.clone()).map_err(|_| "잘못된 검색 요청입니다")?;
        if search.query.len() > 256
            || search.page > 1_000_000
            || search
                .kind
                .as_deref()
                .is_some_and(|k| !matches!(k, "document" | "chat" | "edit" | "git" | "source"))
        {
            return Err("프로젝트 자료 검색 범위를 확인해 주세요".into());
        }
        let query = search.query.to_ascii_lowercase();
        let mut results = Vec::new();
        let mut skip = search.page * PAGE;
        let mut next = None;
        'records: for key in &self.order {
            let entry = &self.entries[key];
            if search.kind.as_deref().is_some_and(|k| k != entry.kind) {
                continue;
            }
            let text = if query.is_empty() {
                String::new()
            } else {
                entry.text.to_ascii_lowercase()
            };
            let metadata_hit = !query.is_empty()
                && (key.contains(&query)
                    || entry.meta.to_string().to_ascii_lowercase().contains(&query));
            for (n, range) in entry.parts.iter().enumerate() {
                let offset = if query.is_empty() || (metadata_hit && n == 0) {
                    0
                } else {
                    let end = prefix(&text, range.end + query.len()).len();
                    let Some(start) = text[range.start..end].find(&query) else {
                        continue;
                    };
                    if start >= range.len() {
                        continue;
                    }
                    range.start + start
                };
                if skip > 0 {
                    skip -= 1;
                } else if results.len() == PAGE {
                    next = Some(search.page + 1);
                    break 'records;
                } else {
                    results.push(entry.snippet(key, n + 1, offset));
                }
                if query.is_empty() {
                    break;
                }
            }
        }
        Ok(json!({"search":value,"results":results, "nextPage":next}))
    }

    // Offer direct links to likely matches even when a provider elects to
    // answer in one round. These snippets never count as reading a file.
    fn relevant(&self, terms: &[String], history_only: bool) -> Vec<Value> {
        let mut hits = Vec::new();
        if terms.is_empty() {
            return hits;
        }
        let mut budget = 6_000;
        for key in &self.order {
            let entry = &self.entries[key];
            if history_only && matches!(entry.kind, "source" | "document") {
                continue;
            }
            let text = entry.text.to_ascii_lowercase();
            let Some(offset) = terms.iter().find_map(|term| text.find(term)) else {
                continue;
            };
            let part = entry.parts.partition_point(|r| r.end <= offset) + 1;
            let hit = entry.snippet(key, part, offset);
            if fits(&hit, &mut budget) {
                hits.push(hit);
            }
            if hits.len() == 8 || budget < 200 {
                break;
            }
        }
        hits
    }
}

impl Entry {
    fn snippet(&self, key: &str, part: usize, offset: usize) -> Value {
        self.excerpt(key, part, offset, 96, 480)
    }

    fn excerpt(&self, key: &str, part: usize, offset: usize, before: usize, size: usize) -> Value {
        let start = prefix(&self.text, offset.saturating_sub(before)).len();
        json!({"id":format!("{key}/{part}"), "kind":self.kind, "metadata":self.meta,
            "part":part, "parts":self.parts.len(), "snippet":prefix(&self.text[start..],size)})
    }
}

pub struct Prepared {
    pub body: Value,
    pub index: Index,
    pub snapshot: site::Snapshot,
    pub screen_task: Option<screens::Task>,
}

pub enum Purpose {
    Chat {
        room: String,
        full_access: bool,
    },
    Document {
        id: String,
        revision: String,
        screen: Option<String>,
        selected_text: String,
    },
}

// Account for JSON escaping and metadata in the inline budgets.
fn fits(row: &Value, budget: &mut usize) -> bool {
    let cost = row.to_string().len() + 1;
    if cost > *budget {
        return false;
    }
    *budget -= cost;
    true
}

fn documents(index: &mut Index, docs: BTreeMap<&str, Value>) -> Value {
    // Reserve room for a catalog entry for every non-empty document.
    let mut docs: Vec<_> = docs
        .into_iter()
        .filter_map(|(key, mut doc)| {
            let Value::String(text) = doc["content"].take() else {
                return None;
            };
            (!text.trim().is_empty()).then_some((key, text))
        })
        .collect();
    docs.sort_by_key(|(_, text)| text.len());
    let mut budget = 63_998;
    let mut result = json!({});
    let count = docs.len();
    for (i, (key, text)) in docs.into_iter().enumerate() {
        let available = budget - 1024 * (count - i - 1) - key.len() - 4;
        let cost = if text.len() <= available {
            serde_json::to_string(&text).unwrap().len()
        } else {
            usize::MAX
        };
        if cost <= available {
            result[key] = Value::String(text);
        } else {
            let mut preview = prefix(&text, 4000);
            while json!(preview).to_string().len() + 512 > available {
                preview = prefix(preview, preview.len() / 2);
            }
            let preview = preview.to_owned();
            // Index from byte zero so phrases spanning the preview edge are findable.
            let parts = index.insert("document", key.into(), json!({"document":key}), text);
            let continuation: Vec<_> = (1..=parts.min(8))
                .map(|p| json!({"id":format!("{key}/{p}")}))
                .collect();
            result[key] = json!({"preview":preview, "continuation":continuation, "parts":parts});
        }
        budget -= result[key].to_string().len() + key.len() + 4;
    }
    result
}

fn records(
    index: &mut Index,
    kind: &'static str,
    rows: Vec<Value>,
    active: Option<&str>,
    terms: &[String],
    mut budget: usize,
) -> Value {
    let field = if kind == "chat" { "content" } else { "input" };
    // Rank within a room, never infer a global timeline from chat IDs.
    let mut ranks = BTreeMap::new();
    let mut ranked = Vec::new();
    let group = if kind == "chat" { "chat" } else { "document" };
    for (n, row) in rows.into_iter().enumerate().rev() {
        let room = row[group].as_str().unwrap_or_default().to_owned();
        let rank = ranks.entry(room.clone()).or_insert(0usize);
        let current = active == Some(&room);
        let text = row[field].as_str().unwrap_or_default().to_ascii_lowercase();
        let hits = terms.iter().filter(|t| text.contains(*t)).count();
        let priority = (
            *rank < 2 && current,
            *rank < 2,
            hits,
            current,
            std::cmp::Reverse(*rank),
        );
        ranked.push((priority, n, row));
        *rank += 1;
    }
    ranked.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut included = Vec::new();
    let mut preview_budget = 6_000;
    for (priority, n, mut row) in ranked {
        if fits(&row, &mut budget) {
            included.push((n, row));
        } else if let Value::String(text) = row[field].take() {
            row.as_object_mut().unwrap().remove(field);
            let key = format!("{kind}/{}", n + 1);
            let recent = priority.1;
            let count = index.insert(kind, key.clone(), row, text);
            if recent && preview_budget > 0 {
                let entry = &index.entries[&key];
                let mut hint = entry.meta.clone();
                hint["preview"] = json!(prefix(&entry.text, 640));
                hint["firstPart"] = json!(format!("{key}/1"));
                hint["parts"] = json!(count);
                if fits(&hint, &mut preview_budget) {
                    included.push((n, hint));
                }
            }
        }
    }
    included.sort_by_key(|(n, _)| *n);
    Value::Array(included.into_iter().map(|(_, row)| row).collect())
}

fn sources(index: &mut Index, snapshot: &site::Snapshot, allowed: &BTreeSet<String>) -> Value {
    let mut budget: usize = 72_000;
    let mut files = json!({});
    for (name, bytes) in snapshot {
        if !site::editable(name) || !allowed.contains(name) || bytes.contains(&0) {
            continue;
        }
        let Ok(text) = std::str::from_utf8(bytes) else {
            continue;
        };
        let mut room = budget.saturating_sub(json!(name).to_string().len() + 2);
        let content = Value::String(text.to_owned());
        if text.len() <= room && fits(&content, &mut room) {
            budget = room;
            files[name] = content;
        } else if let Value::String(text) = content {
            let key = format!("source/{}", index.sources.len() + 1);
            index.sources.insert(name.clone(), key.clone());
            index.insert("source", key, json!({"path":name}), text);
        }
    }
    files
}

pub async fn prepare(
    data: &Path,
    project: &str,
    input: &str,
    purpose: Purpose,
) -> Result<Prepared> {
    let data = data.to_owned();
    let project = project.to_owned();
    let input = input.to_owned();
    tokio::task::spawn_blocking(move || build(&data, &project, &input, &purpose))
        .await
        .map_err(workspace::err)?
}

fn build(data: &Path, project: &str, input: &str, purpose: &Purpose) -> Result<Prepared> {
    let workspace::RequestData {
        root,
        path: dir,
        documents: mut docs,
        messages,
        edits,
    } = workspace::request_data(data, project)?;
    let mut index = Index::default();
    let mut body = json!({"request":input});
    let mut screen_task = None;
    let mut snapshot = site::Snapshot::new();
    let (active, document_key, chat_key) = match purpose {
        Purpose::Chat { room, full_access } => {
            body["currentChat"] = json!(room);
            if !full_access {
                snapshot = site::source_snapshot(&root)?;
                body["files"] = sources(&mut index, &snapshot, &history::context_sources(&dir)?);
            }
            (Some(room.as_str()), "documents", "conversation")
        }
        Purpose::Document {
            id,
            revision,
            screen,
            ..
        } => {
            let mut paths = history::context_sources(&dir)?;
            for key in docs.keys() {
                paths.remove(&format!("docs/{key}.md"));
            }
            let mut doc = docs.remove(id.as_str()).ok_or(workspace::MISSING)?;
            if doc["revision"] != revision.as_str() {
                return Err("문서가 변경되었습니다. 최신 본문을 확인해 주세요.".into());
            }
            body["document"] = doc["content"].take();
            if id == "screens" {
                screen_task = Some(screens::Task::prepare(
                    screen.as_deref(),
                    &mut body,
                    |i, name, html| {
                        index.insert(
                            "document",
                            format!("screen/{}", i + 1),
                            json!({"screen": name}),
                            html.to_owned(),
                        );
                    },
                )?);
            }
            if body["document"].as_str().unwrap_or_default().len() > 100_000 {
                return Err("문서가 에이전트 입력 범위를 초과합니다.".into());
            }
            body["documentName"] = doc["name"].take();
            body["documentId"] = json!(id);
            paths.retain(|path| !path.starts_with("docs/screens/") && design::eligible(path));
            let files = site::reference_snapshot(&root, &paths)?;
            body["files"] = sources(&mut index, &files, &paths);
            design::index_references(&mut index, files);
            (None, "relatedDocuments", "discussion")
        }
    };
    body[document_key] = documents(&mut index, docs);
    if let Purpose::Document {
        id, selected_text, ..
    } = purpose
    {
        body["designReferences"] = design::references(&index, id, &body, selected_text);
    }
    if input.is_empty()
        && messages.is_empty()
        && edits.is_empty()
        && body["document"]
            .as_str()
            .unwrap_or_default()
            .trim()
            .is_empty()
        && body[document_key] == json!({})
        && body["files"] == json!({})
        && index.is_empty()
    {
        return Err("무엇을 만들고 싶나요? 요구사항을 입력해 주세요.".into());
    }
    if input.is_empty() {
        body["request"] =
            json!("프로젝트의 현재 설계 문서와 대화 이력, 소스를 바탕으로 작성해 주세요.");
    }
    let terms: Vec<_> = input
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| s.chars().count() >= 2 && s.len() <= 64)
        .take(8)
        .map(str::to_ascii_lowercase)
        .collect();
    body[chat_key] = records(&mut index, "chat", messages, active, &terms, 48_000);
    body["documentRequests"] = records(
        &mut index,
        "edit",
        edits,
        body["documentId"].as_str(),
        &terms,
        12_000,
    );
    let mut git = Vec::new();
    let mut budget = 12_000;
    for (n, row) in history::context(&dir)?.into_iter().enumerate() {
        if row.starts_with("[Git 기록 생략") {
            body["gitLimit"] = json!(row);
        } else if fits(&json!(row), &mut budget) {
            git.push(row);
        } else {
            index.insert("git", format!("git/{}", n + 1), json!({"order":n+1}), row);
        }
    }
    body["gitHistory"] = json!(git);
    let mut counts = BTreeMap::new();
    for entry in index.entries.values() {
        *counts.entry(entry.kind).or_insert(0usize) += 1;
    }
    body["additionalRecords"] = json!(counts);
    let highlights = index.relevant(&terms, matches!(purpose, Purpose::Document { .. }));
    if !highlights.is_empty() {
        body["matches"] = Value::Array(highlights);
    }
    Ok(Prepared {
        body,
        index,
        snapshot,
        screen_task,
    })
}

#[cfg(test)]
mod tests;
