//! Exchange format for the independent HTML files under docs/screens/.
//! Keep byte ranges so a scoped edit cannot rewrite neighboring screens.
use crate::Result;
use serde_json::{json, Value};
use std::ops::Range;

const FORMAT: &str = "각 화면은 '## 화면 이름' 한 줄과 바로 아래의 ```html 코드 블록 한 개로 작성해 주세요. 앱이 번호와 .html 확장자를 자동으로 붙이므로 이름은 번호나 확장자 없이 짧고 고유하게 작성하고 다른 설명은 생략하세요.";
const HTML: &str = "각 화면은 한국어로 실제 사용 예시와 반응형 레이아웃을 갖춘 독립된 바닐라 HTML 문서로 만드세요. 반드시 <!doctype html>, html, head, body 태그를 포함하고 닫는 태그까지 작성하세요. CSS는 style 태그로 포함하세요. 프레임워크, 외부 리소스, 스크립트, 페이지 이동 없이 렌더링되어야 합니다.";
const INVALID: &str =
    "화면마다 ‘## 화면 이름’과 그 아래에 완전한 HTML을 담은 ```html 코드 블록을 작성해 주세요.";

pub struct Screen<'a> {
    pub name: &'a str,
    pub html: Range<usize>,
}

pub fn validate_html(html: &str) -> Result<()> {
    let lower = html.trim().to_ascii_lowercase();
    if !(lower.starts_with("<!doctype html>") || lower.starts_with("<html"))
        || lower.matches("<html").count() != 1
        || lower.matches("</html>").count() != 1
        || !lower.contains("<body")
        || !lower.contains("</body>")
        || !lower.ends_with("</html>")
        || html.lines().any(|line| line.trim() == "```")
    {
        return Err(
            "화면 하나의 HTML 원문을 <html>과 <body> 시작·종료 태그까지 작성해 주세요.".into(),
        );
    }
    Ok(())
}

pub fn parse(source: &str) -> Result<Vec<Screen<'_>>> {
    let items = blocks(source)?;
    for item in &items {
        validate_html(&source[item.html.clone()])?;
    }
    Ok(items)
}

// Existing files can be edited outside Vibe. A partial HTML document must
// not prevent other screens from opening or the user from fixing the file.
pub fn blocks(source: &str) -> Result<Vec<Screen<'_>>> {
    let mut screens = Vec::new();
    let mut names = std::collections::HashSet::new();
    let mut rest = source.trim_start();
    while !rest.is_empty() {
        let (heading, tail) = rest.split_once('\n').ok_or(INVALID)?;
        let name = heading.strip_prefix("## ").ok_or(INVALID)?.trim();
        if name.is_empty() || !names.insert(name) {
            return Err("화면마다 서로 다른 이름을 입력해 주세요.".into());
        }
        let (fence, tail) = tail.trim_start().split_once('\n').ok_or(INVALID)?;
        if !fence.trim().eq_ignore_ascii_case("```html") {
            return Err(INVALID.into());
        }
        let start = source.len() - tail.len();
        let (html, tail) = tail.split_once("\n```").ok_or(INVALID)?;
        if !tail.lines().next().unwrap_or_default().trim().is_empty() {
            return Err(INVALID.into());
        }
        screens.push(Screen {
            name,
            html: start..start + html.strip_suffix('\r').unwrap_or(html).len(),
        });
        rest = tail.trim_start();
    }
    Ok(screens)
}

pub enum Task {
    Create,
    Add(String),
    Edit {
        source: String,
        name: String,
        html: Range<usize>,
    },
}

impl Task {
    pub fn prepare(
        name: Option<&str>,
        body: &mut Value,
        mut reference: impl FnMut(usize, &str, &str),
    ) -> Result<Self> {
        let Value::String(source) = body["document"].take() else {
            return Err(INVALID.into());
        };
        let items = blocks(&source)?;
        body["screenNames"] = json!(items.iter().map(|s| s.name).collect::<Vec<_>>());
        // An instruction may refer to a sibling's layout. Keep that markup
        // available as evidence, separate from the editable HTML range.
        for (i, item) in items.iter().enumerate() {
            if Some(item.name) != name && !(name == Some("") && i == 0) {
                reference(i, item.name, &source[item.html.clone()]);
            }
        }
        let task = match name {
            None if items.is_empty() => Self::Create,
            None => return Err("수정할 화면을 선택해 주세요.".into()),
            // The add form sends an empty name. The agent chooses a unique heading.
            Some("") => {
                body["document"] =
                    json!(items.first().map(|s| &source[s.html.clone()]).unwrap_or(""));
                Self::Add(source)
            }
            Some(name) => {
                let screen = items
                    .into_iter()
                    .find(|s| s.name == name)
                    .ok_or("수정할 화면을 찾을 수 없습니다.")?;
                let html = screen.html;
                body["screen"] = json!(name);
                body["document"] = json!(&source[html.clone()]);
                Self::Edit {
                    source,
                    name: name.into(),
                    html,
                }
            }
        };
        Ok(task)
    }

    pub fn prompt(&self) -> String {
        let instruction = match self {
            Self::Create => format!("프로젝트의 기능과 네비게이션, 요청에 맞춰 필요한 화면 목록과 각 화면을 설계하세요. {FORMAT}"),
            Self::Add(_) => format!("screenNames에 없는 새 화면 하나만 만드세요. document는 스타일 참조용입니다. {FORMAT}"),
            Self::Edit { .. } => "screen에 지정된 화면의 document만 수정하세요. 제목과 코드 펜스 없이 수정된 HTML 전체만 반환하세요.".into(),
        };
        format!("{instruction} {HTML}")
    }

    pub fn apply(self, answer: &str, input: &str) -> Result<(String, String)> {
        match self {
            Self::Create => Ok((answer.to_owned(), input.to_owned())),
            Self::Add(source) => {
                let items = parse(answer)?;
                if items.len() != 1 {
                    return Err("추가할 화면은 한 개여야 합니다.".into());
                }
                Ok((
                    format!("{source}\n\n{answer}"),
                    format!("[{}] {input}", items[0].name),
                ))
            }
            Self::Edit {
                mut source,
                name,
                html,
            } => {
                validate_html(answer)?;
                source.replace_range(html, answer);
                Ok((source, format!("[{name}] {input}")))
            }
        }
    }
}
