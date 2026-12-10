use super::*;
use tempfile::TempDir;

// Keep each rename on the original volume. Until the catalog is saved, all
// staged items can be put back without copying or erasing their contents.
struct Staged {
    original: PathBuf,
    temp: TempDir,
}

impl Staged {
    fn move_aside(path: &Path) -> R<Self> {
        let temp = tempfile::Builder::new()
            .prefix(".vibe-delete-")
            .tempdir_in(path.parent().ok_or(LOCATION)?)
            .map_err(err)?;
        fs::rename(path, temp.path().join("item")).map_err(err)?;
        Ok(Self {
            original: path.into(),
            temp,
        })
    }

    fn restore(self) -> R<()> {
        let saved = self.temp.path().join("item");
        if matches!(fs::symlink_metadata(&self.original), Err(e) if e.kind() == ErrorKind::NotFound)
            && fs::rename(&saved, &self.original).is_ok()
        {
            return Ok(());
        }
        let kept = self.temp.keep().join("item");
        Err(format!(
            "{} 복원 실패. 보관 위치: {}",
            self.original.display(),
            kept.display()
        ))
    }
}

pub(super) fn delete(data: &Path, id: &str, body: &Value) -> R<Value> {
    let delete_files = body["deleteFiles"].as_bool().ok_or(INVALID)?;
    let _guard = LOCK.lock().map_err(err)?;
    let mut catalog = load(data)?;
    let i = index(&catalog, id)?;
    let mut staged = Vec::new();
    let result = (|| {
        if delete_files {
            let project = &catalog.projects[i];
            let path = &project.path;
            if body["path"].as_str().map(Path::new) != Some(path) || real_dir(path)? != *path {
                return Err(LOCATION.into());
            }
            bound(project)?;
            let app_data = real_dir(data)?;
            if app_data.starts_with(path)
                || [
                    "agent",
                    "tools",
                    "jobs",
                    "events",
                    "builds",
                    "transactions",
                    "request-history",
                ]
                .iter()
                .any(|name| path.starts_with(app_data.join(name)))
                || path.parent().is_none()
                || std::env::home_dir().is_some_and(|home| home.starts_with(path))
                || catalog.root.starts_with(path)
                || catalog
                    .projects
                    .iter()
                    .any(|p| p.id != id && p.path.starts_with(path))
            {
                return Err("이 폴더에는 홈, 앱 데이터, 프로젝트 저장 위치 또는 다른 프로젝트가 포함되어 있어요. 파일을 보존하고 프로젝트만 삭제해 주세요.".into());
            }
            staged.push(Staged::move_aside(path)?);
            let moved = staged.last().unwrap().temp.path().join("item");
            if !fs::symlink_metadata(&moved).map_err(err)?.is_dir()
                || identity(&open(&moved)?)? != project.identity
            {
                return Err(LOCATION.into());
            }
        }
        for path in [
            data.join("jobs").join(id),
            data.join("request-history").join(id),
            data.join("events").join(format!("{id}.jsonl")),
            data.join("builds").join(id),
            data.join("transactions").join(format!("{id}.json")),
        ] {
            match fs::symlink_metadata(path.parent().unwrap()) {
                Ok(meta) if meta.is_dir() => {}
                Ok(_) => return Err("앱 데이터 폴더의 위치를 확인해 주세요.".into()),
                Err(e) if e.kind() == ErrorKind::NotFound => continue,
                Err(e) => return Err(err(e)),
            }
            match fs::symlink_metadata(&path) {
                Ok(_) => staged.push(Staged::move_aside(&path)?),
                Err(e) if e.kind() == ErrorKind::NotFound => {}
                Err(e) => return Err(err(e)),
            }
        }
        catalog.projects.remove(i);
        save_json(&data.join("workspace.json"), &catalog)
    })();
    if let Err(mut message) = result {
        for item in staged.into_iter().rev() {
            if let Err(e) = item.restore() {
                message.push_str(&format!("\n{e}"));
            }
        }
        return Err(message);
    }
    drop(_guard);
    let mut remaining = Vec::new();
    for item in staged {
        let path = item.temp.path().to_path_buf();
        if item.temp.close().is_err() {
            remaining.push(path);
        }
    }
    Ok(json!({"remaining": remaining}))
}
