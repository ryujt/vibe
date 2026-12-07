use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Write},
    path::Path,
    sync::LazyLock,
};

include!(concat!(env!("OUT_DIR"), "/skills.rs"));

#[derive(Clone, Copy, PartialEq)]
pub(super) enum BundleAction {
    Use,
    Select,
    Install,
}

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub(super) struct Receipt {
    pub selected: String,
    pub bundles: BTreeMap<String, String>,
}

impl Receipt {
    pub fn read(base: &Path) -> Result<Self, String> {
        match fs::read(base.join("receipt.json")) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map_err(|_| "에이전트 설정을 읽을 수 없습니다".into()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e.to_string()),
        }
    }

    fn write(&self, base: &Path) -> Result<(), String> {
        let mut f = tempfile::NamedTempFile::new_in(base).map_err(display)?;
        serde_json::to_writer(&mut f, self).map_err(display)?;
        f.flush()
            .and_then(|()| f.as_file().sync_all())
            .map_err(display)?;
        f.persist(base.join("receipt.json")).map_err(display)?;
        Ok(())
    }

    pub fn load(&self, base: &Path, id: &str) -> Result<Bundle, String> {
        let generation = self
            .bundles
            .get(id)
            .filter(|name| valid_generation(name))
            .ok_or("스킬을 설치해 주세요")?;
        load(&base.join(generation))
    }

    pub fn configured(&self, id: &str) -> bool {
        self.bundles
            .get(id)
            .is_some_and(|name| valid_generation(name))
    }

    // An existing installation authorizes refreshing its app-managed files.
    // Updating a bundle for another provider must preserve the active selection.
    pub fn prepare(
        &mut self,
        base: &Path,
        id: &str,
        action: BundleAction,
    ) -> Result<Bundle, String> {
        let (bundle, staged) = match self.load(base, id) {
            Ok(bundle) => (bundle, None),
            Err(_) if action == BundleAction::Install || self.configured(id) => {
                let (dir, bundle) = stage(base)?;
                (bundle, Some(dir))
            }
            Err(e) => return Err(e),
        };
        if staged.is_none() && (action == BundleAction::Use || self.selected == id) {
            return Ok(bundle);
        }
        let mut updated = self.clone();
        let mut previous = None;
        if let Some(dir) = &staged {
            let name = dir
                .path()
                .file_name()
                .unwrap()
                .to_string_lossy()
                .into_owned();
            previous = updated.bundles.insert(id.into(), name);
        }
        if action != BundleAction::Use {
            updated.selected = id.into();
        }
        updated.write(base)?;
        *self = updated;
        if let Some(dir) = staged {
            let _ = dir.keep();
            if let Some(old) =
                previous.filter(|n| valid_generation(n) && !self.bundles.values().any(|v| v == n))
            {
                let _ = fs::remove_dir_all(base.join(old));
            }
        }
        Ok(bundle)
    }
}

fn display(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn valid_generation(s: &str) -> bool {
    s.starts_with("bundle-") && !s.contains(['/', '\\']) && Path::new(s).components().count() == 1
}

pub(super) struct Bundle {
    pub instructions: String,
    pub resources: BTreeMap<&'static str, &'static str>,
}

fn assets() -> impl Iterator<Item = (&'static str, &'static [u8])> {
    SKILLS.iter().copied().filter(|(name, _)| {
        name.starts_with("project-guides/") || name.starts_with("vibe-workflow/")
    })
}

// Compare parsed manifests so previous Go receipts remain valid across JSON encoders.
static MANIFEST: LazyLock<Value> = LazyLock::new(|| {
    let mut items = vec![];
    for (id, when, input, output) in [
        (
            "project-guides",
            "설계 및 구현 가이드가 필요할 때",
            "작업 목적과 설계 대상",
            "선택한 가이드 기준에 맞는 산출물",
        ),
        (
            "vibe-workflow",
            "Vibe 프로젝트의 대화·문서·개발 작업",
            "사용자 설명과 현재 상태",
            "질문, 문서 또는 파일 수정안, 후속 행동 후보",
        ),
    ] {
        let prefix = format!("{id}/");
        let files: BTreeMap<_, _> = SKILLS
            .iter()
            .filter_map(|(name, data)| {
                Some((
                    name.strip_prefix(&prefix)?,
                    hex::encode(Sha256::digest(data)),
                ))
            })
            .collect();
        assert!(files.contains_key("SKILL.md"), "missing built-in skill");
        items.push(
            json!({"id":id,"version":"3","when":when,"input":input,"output":output,"files":files}),
        );
    }
    Value::Array(items)
});

fn load(dir: &Path) -> Result<Bundle, String> {
    let manifest = fs::read(dir.join("manifest.json"))
        .ok()
        .and_then(|raw| serde_json::from_slice::<Value>(&raw).ok());
    if manifest.as_ref() != Some(&*MANIFEST) {
        return Err("현재 버전의 스킬 두 개를 설치해 주세요".into());
    }
    let mut instructions = String::new();
    let mut resources = BTreeMap::new();
    for (name, expected) in assets() {
        let path = dir.join(name);
        // Check the file type and expected length before reading potential damage.
        let valid = fs::symlink_metadata(&path)
            .is_ok_and(|s| s.is_file() && s.len() == expected.len() as u64)
            && fs::read(&path).is_ok_and(|actual| actual == expected);
        if !valid {
            return Err(format!("스킬의 {name} 파일을 복구해 주세요"));
        }
        if let Ok(text) = std::str::from_utf8(expected) {
            if matches!(name, "project-guides/SKILL.md" | "vibe-workflow/SKILL.md") {
                instructions.push_str(&format!("\n[{name}]\n{text}\n"));
            } else if let Some(relative) = name.strip_prefix("project-guides/") {
                if relative == "guides/diagram-output-guide.md" {
                    instructions.push_str(&format!("\n[{name}]\n{text}\n"));
                }
                if !text.contains('\0') {
                    resources.insert(relative, text);
                }
            }
        }
    }
    instructions.push_str("\nBundled project-guides resources:\n");
    for name in resources.keys() {
        instructions.push_str(name);
        instructions.push('\n');
    }
    Ok(Bundle {
        instructions,
        resources,
    })
}

fn stage(base: &Path) -> Result<(tempfile::TempDir, Bundle), String> {
    let dir = super::private_temp("bundle-", Some(base))?;
    for (name, contents) in assets() {
        let target = dir.path().join(name);
        fs::create_dir_all(target.parent().unwrap()).map_err(display)?;
        fs::write(&target, contents).map_err(display)?;
    }
    let manifest = serde_json::to_vec_pretty(&*MANIFEST).map_err(display)?;
    fs::write(dir.path().join("manifest.json"), manifest).map_err(display)?;
    let bundle = load(dir.path())?;
    Ok((dir, bundle))
}
