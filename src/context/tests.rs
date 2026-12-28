use super::*;

impl Index {
    pub(crate) fn transport_fixture() -> Self {
        let mut index = Self::default();
        let text = format!("TransitMarker {} FinalEvidence7824", "data ".repeat(160));
        index.insert("chat", "chat/1".into(), json!({"role":"user"}), text);
        index
    }
}

#[test]
fn design_catalog_is_bounded_and_long_markdown_is_complete() {
    let mut index = Index::default();
    let mut text = format!("{}한글경계", "x".repeat(3998));
    text.push_str(&"찾기🌿".repeat(25_000));
    text.push_str("마지막 결정");
    let docs = BTreeMap::from([
        ("requirements", json!({"content":"첫 설계"})),
        ("goal", json!({"content":text})),
        ("features", json!({"content":"\u{1}".repeat(60_000)})),
    ]);
    let initial = documents(&mut index, docs);
    assert!(initial.to_string().len() <= 64_000);
    assert_eq!(initial["requirements"], "첫 설계");
    let hits = index.search(&json!({"query":"한글경계"})).unwrap();
    assert_eq!(hits["results"][0]["id"], "goal/1");
    let tail = index.relevant(&["마지막".to_string()], false);
    assert!(tail[0]["snippet"].as_str().unwrap().contains("마지막 결정"));
    let lookup = json!({"query":"찾기", "kind":"document", "page":0});
    let matches = index.search(&lookup).unwrap();
    assert_eq!(matches["search"], lookup);
    assert_eq!(matches["nextPage"], 1);
    let second = index.search(&json!({"query":"찾기","page":1})).unwrap();
    assert_eq!(second["results"][0]["id"], "goal/11");
    let parts = initial["goal"]["parts"].as_u64().unwrap();
    let mut rebuilt = String::new();
    for n in 1..=parts {
        let section = index.read(&format!("goal/{n}"), true).unwrap();
        rebuilt.push_str(section["content"].as_str().unwrap());
    }
    assert_eq!(rebuilt, text);
}

#[test]
fn part_lookup_is_scoped_and_snippets_do_not_authorize_writes() {
    let mut index = Index::default();
    let text = format!("{}야간Cycle", "a".repeat(PART - 3));
    index.insert("source", "source/1".into(), json!({"path":"a.js"}), text);
    index.sources.insert("a.js".into(), "source/1".into());
    let hit = index.search(&json!({"query":"야간cycle"})).unwrap();
    assert_eq!(hit["results"][0]["id"], "source/1/1");
    assert!(index
        .search(&json!({"query":"test","kind":"unknown"}))
        .is_err());
    assert!(index
        .search(&json!({"query":"test","path":"../project"}))
        .is_err());
    assert!(index.search(&json!({"query":"test","page":-1})).is_err());
    for id in [
        "../.env",
        "source/1/0",
        "source/1/01",
        "source/1/3",
        "source/2/1",
    ] {
        assert!(index.read(id, false).is_err());
    }
    assert!(index.read("source/1/1", true).is_err());
    assert!(!index.source_read("a.js"));
    index.read("source/1/1", false).unwrap();
    assert!(!index.source_read("a.js"));
    index.read("source/1/2", false).unwrap();
    assert!(index.source_read("a.js"));
    assert!(!index.source_read("b.js"));
}

#[test]
fn latest_exchange_and_selected_document_survive_large_histories() {
    let mut index = Index::default();
    let mut rows: Vec<_> = (1..25)
        .map(|n| json!({"chat":"other","sequence":n,"content":"이전".repeat(400)}))
        .collect();
    rows.insert(
        0,
        json!({"chat":"active","sequence":1,"content":"계속합니다"}),
    );
    rows.insert(
        1,
        json!({"chat":"active","sequence":2,"content":"긴 결과".repeat(6000)}),
    );
    let chat = records(&mut index, "chat", rows, Some("active"), &[], 48_000);
    assert_eq!(chat[0]["content"], "계속합니다");
    assert_eq!(chat[1]["firstPart"], "chat/2/1");
    assert!(chat[1]["preview"].as_str().unwrap().starts_with("긴 결과"));
    let edits = vec![
        json!({"document":"goal","input":"선택한 항목".repeat(1300),"status":"unchanged"}),
        json!({"document":"system","input":"다른 항목","status":"saved"}),
    ];
    let selected = records(&mut index, "edit", edits, Some("goal"), &[], 12_000);
    assert_eq!(selected[0]["firstPart"], "edit/1/1");
    assert_eq!(selected[0]["status"], "unchanged");
    let old = index.search(&json!({"kind":"chat","query":""})).unwrap();
    assert_eq!(old["results"][0]["id"], "chat/2/1");
}
