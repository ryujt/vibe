use crate::{agent::Update, save_json, server::App, workspace, Result};
use axum::response::{
    sse::{Event, KeepAlive, Sse},
    IntoResponse, Response,
};
use chrono::Utc;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    convert::Infallible,
    fs,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio_util::sync::CancellationToken;

#[derive(Default)]
pub struct Jobs {
    active: Mutex<HashMap<(String, String, String), CancellationToken>>,
    events: Mutex<HashMap<String, (u64, tokio::sync::watch::Sender<u64>)>>,
}
fn path(data: &Path, id: &str, chat: &str, request: &str) -> PathBuf {
    data.join("jobs")
        .join(id)
        .join(chat)
        .join(format!("{request}.json"))
}
fn event_path(data: &Path, id: &str) -> PathBuf {
    data.join("events").join(format!("{id}.jsonl"))
}
fn events_after(data: &Path, id: &str, seq: u64) -> Result<Vec<Value>> {
    let f = match fs::File::open(event_path(data, id)) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(e.to_string()),
    };
    let mut rows = Vec::new();
    for line in BufReader::new(f).lines() {
        let line = line.map_err(|e| e.to_string())?;
        if let Ok(event) = serde_json::from_str::<Value>(&line) {
            if event["seq"].as_u64().is_some_and(|n| n > seq) {
                rows.push(event)
            }
        }
    }
    Ok(rows)
}
impl Jobs {
    pub fn close_events(&self, id: &str) {
        self.events.lock().unwrap().remove(id);
    }
    fn sender(&self, data: &Path, id: &str) -> tokio::sync::watch::Receiver<u64> {
        let mut streams = self.events.lock().unwrap();
        streams
            .entry(id.into())
            .or_insert_with(|| {
                let seq = events_after(data, id, 0)
                    .unwrap_or_default()
                    .last()
                    .and_then(|e| e["seq"].as_u64())
                    .unwrap_or(0);
                (seq, tokio::sync::watch::channel(seq).0)
            })
            .1
            .subscribe()
    }
    pub fn publish(&self, data: &Path, id: &str, kind: &str, job: &str) {
        self.event(data, id, kind, job, "");
    }
    pub fn report(&self, data: &Path, id: &str, chat: Option<&str>, key: &str, update: Update<'_>) {
        let (kind, message) = match update {
            Update::Step(message) => ("progress", message),
            Update::Draft(text) => ("draft", text),
        };
        if let Some(chat) = chat {
            let file = path(data, id, chat, key);
            let record = || -> Result<()> {
                let mut job: Value =
                    serde_json::from_reader(fs::File::open(&file).map_err(workspace::err)?)
                        .map_err(workspace::err)?;
                match update {
                    Update::Step(step) => job["progress"]
                        .as_array_mut()
                        .ok_or("작업 기록 형식 오류")?
                        .push(json!(step)),
                    Update::Draft(text) => job["draft"] = json!(text),
                }
                job["progressAt"] = json!(Utc::now());
                save_json(&file, &job)
            };
            if let Err(e) = record() {
                eprintln!("Vibe: 진행 기록 저장 실패: {e}");
            }
        }
        // Chat readers fetch the latest draft from the job. Keep the project
        // event journal from retaining another copy of every chat snapshot.
        let event_message = if chat.is_some() && matches!(update, Update::Draft(_)) {
            ""
        } else {
            message
        };
        self.event(data, id, kind, key, event_message);
    }
    fn event(&self, data: &Path, id: &str, kind: &str, job: &str, message: &str) {
        let _ = self.sender(data, id);
        let mut streams = self.events.lock().unwrap();
        let (seq, tx) = streams.get_mut(id).unwrap();
        let file = event_path(data, id);
        let event = json!({"seq":*seq+1,"type":kind,"job":job,"time":Utc::now(),"message":message});
        let persist = || -> std::io::Result<()> {
            fs::create_dir_all(file.parent().unwrap())?;
            let mut f = fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&file)?;
            writeln!(f, "{event}")?;
            f.sync_data()
        };
        if let Err(e) = persist() {
            eprintln!("Vibe: 사건 저장 실패 ({id}): {e}");
            return;
        }
        *seq += 1;
        tx.send_replace(*seq);
    }
    pub fn start(
        &self,
        data: &Path,
        id: &str,
        chat: &str,
        key: &str,
        input: &str,
    ) -> Result<CancellationToken> {
        let file = path(data, id, chat, key);
        let mut active = self.active.lock().unwrap();
        match fs::read(&file) {
            Ok(bytes) => {
                let old: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
                if old["input"] != input {
                    return Err("같은 요청 ID의 입력이 다릅니다.".into());
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.to_string()),
        }
        save_json(
            &file,
            &json!({"id":key,"input":input,"chat":chat,"status":"running","progress":[],"started":Utc::now(),"updated":Utc::now()}),
        )?;
        let cancel = CancellationToken::new();
        active.insert((id.into(), chat.into(), key.into()), cancel.clone());
        drop(active);
        self.publish(data, id, "turn.started", key);
        Ok(cancel)
    }
    pub fn finish(
        &self,
        data: &Path,
        id: &str,
        chat: &str,
        key: &str,
        result: &Result<Value>,
        cancelled: bool,
    ) -> Result<()> {
        let mut active = self.active.lock().unwrap();
        let file = path(data, id, chat, key);
        let mut j: Value = serde_json::from_slice(&fs::read(&file).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        let status = if result.is_ok() {
            "completed"
        } else if cancelled {
            "cancelled"
        } else {
            "failed"
        };
        j["status"] = json!(status);
        j["updated"] = json!(Utc::now());
        if let Err(e) = result {
            j["error"] = json!(e)
        } else if let Some(object) = j.as_object_mut() {
            object.remove("error");
        }
        let written = save_json(&file, &j);
        active.remove(&(id.into(), chat.into(), key.into()));
        drop(active);
        written?;
        self.publish(data, id, &format!("turn.{status}"), key);
        Ok(())
    }
    pub fn reconcile_committed(&self, data: &Path, id: &str, chat: &str, key: &str) -> Result<()> {
        let file = path(data, id, chat, key);
        let file = match fs::File::open(file) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e.to_string()),
        };
        let job: Value = serde_json::from_reader(file).map_err(workspace::err)?;
        if job["status"] != "completed" {
            self.finish(data, id, chat, key, &Ok(Value::Null), false)?;
        }
        Ok(())
    }
    pub fn cancel(&self, id: &str, chat: &str, key: &str) -> Result<Value> {
        if let Some(job) = self
            .active
            .lock()
            .unwrap()
            .get(&(id.into(), chat.into(), key.into()))
        {
            job.cancel();
            Ok(json!({"cancelled":true}))
        } else {
            Err("이미 끝났거나 취소할 수 없는 작업입니다.".into())
        }
    }
    pub fn list(&self, data: &Path, id: &str, chat: &str) -> Result<Value> {
        workspace::messages(data, id, chat)?;
        let active = self.active.lock().unwrap();
        let dir = data.join("jobs").join(id).join(chat);
        let entries = match fs::read_dir(dir) {
            Ok(v) => v,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(json!([])),
            Err(e) => return Err(e.to_string()),
        };
        let mut jobs = Vec::new();
        for e in entries {
            let path = e.map_err(|e| e.to_string())?.path();
            if path.extension().is_none_or(|e| e != "json") {
                continue;
            }
            let mut j: Value = serde_json::from_slice(&fs::read(&path).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
            let key = j["id"].as_str().ok_or("잘못된 작업 기록입니다.")?;
            if j["status"] == "running"
                && !active.contains_key(&(id.into(), chat.into(), key.into()))
            {
                if workspace::turn_result(data, id, chat, key)?.is_some() {
                    j["status"] = json!("completed")
                } else {
                    j["status"] = json!("interrupted");
                    j["error"] = json!("앱 종료로 작업이 중단되었습니다. 다시 시도해 주세요.")
                }
                save_json(&path, &j)?;
            }
            jobs.push(j)
        }
        jobs.sort_by(|a, b| b["updated"].as_str().cmp(&a["updated"].as_str()));
        Ok(Value::Array(jobs))
    }
}
pub fn stream(app: Arc<App>, id: String, mut cursor: u64) -> Response {
    let mut changes = app.jobs.sender(&app.data, &id);
    let stream = async_stream::stream! {
        while let Ok(events) = events_after(&app.data, &id, cursor) {
            for row in events {
                cursor = row["seq"].as_u64().unwrap_or(cursor);
                let event = Event::default().event("project").id(cursor.to_string()).data(row.to_string());
                yield Ok::<Event, Infallible>(event);
            }
            if changes.changed().await.is_err() { break }
        }
    };
    Sse::new(stream)
        .keep_alive(KeepAlive::new().interval(Duration::from_secs(15)))
        .into_response()
}
