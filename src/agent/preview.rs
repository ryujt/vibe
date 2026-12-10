use serde_json::Value;

// A display-only copy may end in the middle of a JSON string or container.
// The original provider result still goes through the normal strict decoder.
fn partial_object(text: &str) -> Option<Value> {
    let mut closers = Vec::new();
    let mut in_string = false;
    let mut escaped = false;
    for byte in text.bytes() {
        if in_string {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b'"' {
                in_string = false;
            }
        } else {
            match byte {
                b'"' => in_string = true,
                b'{' => closers.push('}'),
                b'[' => closers.push(']'),
                b'}' | b']' if closers.pop() != Some(char::from(byte)) => return None,
                _ => (),
            }
        }
    }
    let mut closed = text.to_owned();
    if escaped {
        closed.pop();
    }
    if in_string {
        closed.push('"');
    }
    closed.extend(closers.into_iter().rev());
    serde_json::from_str(&closed).ok()
}

fn excerpt(text: &str) -> String {
    match text.char_indices().rev().nth(1199) {
        Some((offset, _)) if offset > 0 => format!("…{}", &text[offset..]),
        _ => text.to_owned(),
    }
}

pub(super) fn draft(text: &str) -> Option<String> {
    let trimmed = text.trim_start();
    let json = trimmed
        .strip_prefix("```json")
        .or_else(|| trimmed.strip_prefix("```\n"))
        .unwrap_or(trimmed)
        .trim();
    if !json.starts_with('{') {
        return (!trimmed.is_empty()).then(|| excerpt(trimmed));
    }
    let value = partial_object(json.trim_end_matches("```").trim_end())?;
    if let Some(file) = value["files"].as_array().and_then(|files| files.last()) {
        if let Some(path) = file["path"].as_str().filter(|s| !s.is_empty()) {
            let content = file["content"].as_str().unwrap_or("");
            return Some(format!(
                "{}\n{}",
                path.chars().take(240).collect::<String>(),
                excerpt(content)
            ));
        }
    }
    value["reply"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(excerpt)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unfinished_answer_and_file_are_readable() {
        assert_eq!(draft(r#"{"reply":"구현 중"#).as_deref(), Some("구현 중"));
        assert_eq!(
            draft(r#"{"files":[{"path":"app.jsx","content":"첫 줄\n\"둘째"#).as_deref(),
            Some("app.jsx\n첫 줄\n\"둘째")
        );
        assert_eq!(draft(r#"{"vibe_read_documents":["goal/1"]}"#), None);
        assert!(draft(&"한".repeat(2000)).unwrap().chars().count() <= 1201);
    }
}
