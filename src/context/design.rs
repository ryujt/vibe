//! Extra read-only project evidence for design work. Never add reference
//! formats to the editable source list or the public site build.
use super::{fits, prefix, site, Index};
use serde_json::{json, Value};
use std::{cmp::Reverse, path::Path};

const PROSE: &[&str] = &["md", "markdown", "mdx", "rst", "adoc"];
const CODE: &[&str] = &[
    "rs", "py", "go", "java", "kt", "swift", "m", "h", "c", "cpp", "cs", "rb", "php", "scala",
    "dart", "vue", "svelte", "astro", "scss", "graphql", "html", "js", "ts", "tsx", "jsx", "css",
    "sql",
];

fn extension(path: &str) -> String {
    Path::new(path)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

pub(super) fn eligible(path: &str) -> bool {
    let ext = extension(path);
    site::editable(path)
        || (path.len() <= 240
            && !path.chars().any(char::is_control)
            && !path.split('/').any(|s| s.starts_with('.') || s == "vendor")
            && (PROSE.contains(&ext.as_str()) || CODE.contains(&ext.as_str())))
}

pub(super) fn index_references(index: &mut Index, files: site::Snapshot) {
    for (n, (path, bytes)) in files.into_iter().enumerate() {
        // The standard source catalog already handles all editable files.
        if site::editable(&path) || bytes.contains(&0) {
            continue;
        }
        let Ok(text) = String::from_utf8(bytes) else {
            continue;
        };
        if text.trim().is_empty() {
            continue;
        }
        let kind = if PROSE.contains(&extension(&path).as_str()) {
            "document"
        } else {
            "source"
        };
        index.insert(
            kind,
            format!("reference/{}", n + 1),
            json!({"path":path}),
            text,
        );
    }
}

fn keywords(id: &str, body: &Value, selected_text: &str) -> Vec<String> {
    // Give automatic creation and generic updates topic words even when
    // the user hasn't supplied a search phrase.
    let topic = match id {
        "goal" => "목표 목적 소개 사용자 overview readme product",
        "features" | "requirements" => "기능 요구사항 사용자 feature requirements service",
        "events" => "이벤트 상태 변경 event dispatch handler emit",
        "navigation" | "flow" => "이동 경로 화면 route navigate link page",
        "jobflow" => "요청 응답 처리 흐름 service request workflow",
        "screens" => "화면 레이아웃 컴포넌트 page view layout component",
        _ => "시스템 구조 설계 architecture schema api",
    };
    let ignore = [
        "추가",
        "수정",
        "주세요",
        "문서",
        "프로젝트",
        "현재",
        "반영해",
        "업데이트해",
        "doctype",
        "html",
        "head",
        "body",
        "style",
        "lang",
        "ko",
        "class",
        "div",
        "meta",
        "utf",
    ];
    let mut terms = Vec::new();
    for (text, limit) in [
        (body["screen"].as_str().unwrap_or(""), 4),
        (selected_text, 8),
        (body["request"].as_str().unwrap_or(""), 12),
        (body["document"].as_str().unwrap_or(""), 5),
        (topic, 8),
        (body["relatedDocuments"]["goal"].as_str().unwrap_or(""), 3),
        (
            body["relatedDocuments"]["requirements"]
                .as_str()
                .unwrap_or(""),
            3,
        ),
        (
            body["relatedDocuments"]["features"].as_str().unwrap_or(""),
            3,
        ),
    ] {
        let mut remaining = limit;
        for word in prefix(text, 4096).split(|c: char| !c.is_alphanumeric()) {
            let mut term = word.to_ascii_lowercase();
            for suffix in [
                "에서", "으로", "은", "는", "이", "가", "을", "를", "에", "의", "도",
            ] {
                if let Some(stem) = term.strip_suffix(suffix).filter(|s| s.chars().count() >= 2) {
                    term = stem.to_owned();
                    break;
                }
            }
            if term.len() > 64
                || term.chars().count() < 2
                || terms.contains(&term)
                || ignore.contains(&term.as_str())
            {
                continue;
            }
            terms.push(term);
            remaining -= 1;
            if remaining == 0 {
                break;
            }
        }
    }
    terms
}

// Rank omitted content by matching section, not directory order. Reserve
// space for both code and prose, with read IDs for the entire original.
pub(super) fn references(index: &Index, id: &str, body: &Value, selected_text: &str) -> Value {
    let terms = keywords(id, body, selected_text);
    let mut results = Vec::new();
    for kind in ["source", "document"] {
        let mut ranked = Vec::new();
        for (key, entry) in &index.entries {
            if entry.kind != kind {
                continue;
            }
            if let Some(name) = entry.meta["screen"].as_str() {
                if body["request"].as_str().unwrap_or_default().contains(name) {
                    ranked.push((Reverse(usize::MAX), key, 0, 0));
                }
                continue;
            }
            let path = entry.meta["path"]
                .as_str()
                .unwrap_or(key)
                .to_ascii_lowercase();
            let weight = |i: usize| terms.len() - i;
            let path_score: usize = terms
                .iter()
                .enumerate()
                .filter(|(_, t)| path.contains(*t))
                .map(|(i, _)| weight(i) * 2)
                .sum();
            let text = entry.text.to_ascii_lowercase();
            let mut best = (0, 0, 0);
            for (part, range) in entry.parts.iter().enumerate() {
                let section = &text[range.start..prefix(&text, range.end + 64).len()];
                let mut first = None;
                let mut score = 0;
                for (i, term) in terms.iter().enumerate() {
                    if let Some(at) = section.find(term).filter(|&n| n < range.len()) {
                        first.get_or_insert(range.start + at);
                        score += weight(i);
                    }
                }
                if score > best.0 {
                    best = (score, part, first.unwrap_or(0));
                }
            }
            ranked.push((Reverse(best.0 + path_score), key, best.1, best.2));
        }
        ranked.sort_unstable();
        let mut budget = 8_000;
        for (i, (Reverse(score), key, part, offset)) in ranked.into_iter().take(5).enumerate() {
            if score == 0 && i > 0 {
                break;
            }
            let entry = &index.entries[key];
            let hit = entry.excerpt(key, part + 1, offset, 320, 1800);
            if fits(&hit, &mut budget) {
                results.push(hit);
            }
        }
    }
    Value::Array(results)
}
