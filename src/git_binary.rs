use std::{env, path::PathBuf};

/// Find the Git built with this copy of Vibe, including a relocated macOS app.
pub(crate) fn executable() -> Result<PathBuf, String> {
    let current = env::current_exe().map_err(|err| err.to_string())?;
    let bundle = current
        .parent()
        .filter(|dir| dir.ends_with("Contents/MacOS"))
        .and_then(|dir| dir.parent());
    let path = match bundle {
        Some(contents) => contents.join("Helpers/git"),
        None => PathBuf::from(env!("VIBE_BUNDLED_GIT")),
    };
    if path.is_file() {
        Ok(path)
    } else {
        Err(format!(
            "Vibe에 포함된 Git을 찾을 수 없습니다 ({})",
            path.display()
        ))
    }
}
