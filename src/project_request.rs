//! Serialize the handoff from a project operation to its local Git commit.
//! Callers hold the project's async lock until finish returns.
use crate::{history, save_json, site, workspace, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

#[derive(Serialize, Deserialize)]
enum Recovery {
    Turn { chat: String, request_id: String },
    Document { doc: String },
    NewChat,
    Other,
}

impl Recovery {
    fn for_route(route: &[&str], request: &str) -> Self {
        match route {
            ["chats", chat, "turns"] => Self::Turn {
                chat: (*chat).into(),
                request_id: request.into(),
            },
            ["documents", doc] | ["documents", doc, "generate"] => {
                Self::Document { doc: (*doc).into() }
            }
            ["chats"] => Self::NewChat,
            _ => Self::Other,
        }
    }
    fn saved_result(&self, data: &Path, id: &str, attempt: &str) -> Result<Option<Value>> {
        match self {
            Self::Turn { chat, request_id } => {
                match workspace::turn_result(data, id, chat, request_id) {
                    Ok(saved) => Ok(saved.map(|(_, content)| json!({"content":content}))),
                    Err(e) if e == workspace::MISSING => Ok(None),
                    Err(e) => Err(e),
                }
            }
            Self::Document { doc } => workspace::saved_document_attempt(data, id, doc, attempt),
            Self::NewChat => Ok(workspace::chats(data, id)?
                .as_array()
                .and_then(|v| v.iter().find(|c| c["id"] == attempt))
                .cloned()),
            Self::Other => Ok(None),
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Record {
    key: String,
    fingerprint: String,
    title: String,
    replayable: bool,
    attempt: String,
    recovery: Recovery,
    outcome: Option<Result<Value>>,
}

pub struct Request {
    records: PathBuf,
    dir: PathBuf,
    record: Record,
}

fn read(path: &Path) -> Result<Option<Record>> {
    match fs::File::open(path) {
        Ok(f) => serde_json::from_reader(f).map(Some).map_err(workspace::err),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

fn commit_record(records: &Path, dir: &Path, record: &Record) -> Result<()> {
    let (key, title) = match &record.outcome {
        Some(Ok(_)) => (record.key.clone(), record.title.clone()),
        Some(Err(_)) => (
            record.attempt.clone(),
            format!("{} · 실패 또는 취소", record.title),
        ),
        None => (
            record.attempt.clone(),
            format!("{} · 앱 종료로 중단", record.title),
        ),
    };
    history::checkpoint(dir, &key, &title)?;
    let pending = records.join("pending.json");
    if record.replayable && matches!(record.outcome, Some(Ok(_))) {
        fs::rename(pending, records.join(format!("{}.json", record.key))).map_err(workspace::err)
    } else {
        fs::remove_file(pending).map_err(workspace::err)
    }
}

impl Request {
    pub fn prepare(
        app: &crate::server::App,
        method: &str,
        route: &str,
        title: &str,
        body: &Value,
        request_id: &str,
    ) -> Result<(Self, Option<Value>)> {
        let data = &app.data;
        let parts: Vec<_> = route.split('/').collect();
        let id = parts[0];
        let dir = workspace::project_path(data, id)?;
        if data.starts_with(&dir) || std::env::home_dir().is_some_and(|home| home.starts_with(&dir))
        {
            return Err("홈 또는 Vibe 앱 데이터가 포함된 폴더입니다. 소스가 있는 프로젝트 폴더를 연결해 주세요.".into());
        }
        site::recover(data, id, &dir)?;
        let records = data.join("request-history").join(id);
        let journal = records.join("pending.json");
        if let Some(mut pending) = read(&journal)? {
            if pending.outcome.is_none() {
                if let Some(value) = pending.recovery.saved_result(data, id, &pending.attempt)? {
                    pending.outcome = Some(Ok(value));
                    save_json(&journal, &pending)?;
                }
            }
            commit_record(&records, &dir, &pending)?;
            if let Recovery::Turn { chat, request_id } = &pending.recovery {
                if matches!(pending.outcome, Some(Ok(_))) {
                    app.jobs.reconcile_committed(data, id, chat, request_id)?;
                }
            }
        }
        let key = hex::encode(Sha256::digest(
            format!("{method} {route}\n{request_id}").as_bytes(),
        ));
        let fingerprint = hex::encode(Sha256::digest(
            serde_json::to_vec(body).map_err(workspace::err)?,
        ));
        let cached = match read(&records.join(format!("{key}.json")))? {
            Some(old) if old.fingerprint != fingerprint => {
                return Err("같은 요청 ID의 입력이 다릅니다.".into())
            }
            Some(old) => Some(old.outcome.ok_or("요청 이력에 결과가 없습니다.")??),
            None => None,
        };
        if cached.is_none() {
            history::initialize(&dir)?;
        }
        let record = Record {
            key,
            fingerprint,
            title: format!("{title} [{}]", &request_id[..request_id.len().min(12)]),
            attempt: uuid::Uuid::new_v4().to_string(),
            recovery: Recovery::for_route(&parts[1..], request_id),
            replayable: body.get("requestId").is_some(),
            outcome: None,
        };
        Ok((
            Self {
                records,
                dir,
                record,
            },
            cached,
        ))
    }

    pub fn attempt(&self) -> &str {
        &self.record.attempt
    }

    pub fn begin(&self) -> Result<()> {
        save_json(&self.records.join("pending.json"), &self.record)
    }

    pub fn finish(
        mut self,
        data: &Path,
        id: &str,
        result: Result<Value>,
        record_failure: bool,
    ) -> Result<Value> {
        if result.is_err() && !record_failure {
            fs::remove_file(self.records.join("pending.json")).map_err(workspace::err)?;
            return result;
        }
        self.record.outcome = Some(result);
        save_json(&self.records.join("pending.json"), &self.record)?;
        if workspace::project_path(data, id)? != self.dir {
            return Err("이력 저장 중 프로젝트 위치가 바뀌었습니다.".into());
        }
        commit_record(&self.records, &self.dir, &self.record).map_err(|e| {
            format!("Git 이력을 저장하지 못했습니다. 다음 프로젝트 요청에서 다시 저장합니다. {e}")
        })?;
        self.record.outcome.unwrap()
    }
}
