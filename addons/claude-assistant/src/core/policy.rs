//! What the agent may run. The panel confines Claude to the open document: anything that reads or
//! writes files, opens or closes windows, installs things, or runs code (macros, Python) is refused
//! with a message Claude can read and explain to the user.

use serde_json::Value;

/// Command id prefixes the agent may not run.
const DENIED_PREFIXES: &[&str] = &["file.", "app.", "font.", "macro.", "macros.", "developer.", "ui.dialog", "window.", "view.switchWindows"];

/// Words that mark a command as running code or installing something.
const DENIED_WORDS: &[&str] = &["python", "macro", "script", "installpack", "removepack", "checkforupdates", "quit", "hyperlink.follow"];

/// Parameter names that carry file system paths or URLs.
const PATH_KEYS: &[&str] = &["path", "file", "files", "folder", "dir", "directory", "original", "url", "dictionariesFolder", "userTemplatesFolder", "src", "href"];

pub fn check(id: &str, params: &Value) -> Result<(), String> {
    let lower = id.to_ascii_lowercase();
    if let Some(p) = DENIED_PREFIXES.iter().find(|p| lower.starts_with(&p.to_ascii_lowercase())) {
        return Err(format!("`{id}` is blocked by the Claude Assistant policy (commands starting with `{p}` touch files, windows or the app itself). Ask the user to do it from the ribbon."));
    }
    if let Some(w) = DENIED_WORDS.iter().find(|w| lower.contains(*w)) {
        return Err(format!("`{id}` is blocked by the Claude Assistant policy (it runs code or installs something: `{w}`)."));
    }
    if let Some(k) = find_path_key(params) {
        return Err(format!("`{id}` was refused: parameter `{k}` names a file or URL, and the assistant may only change the open document."));
    }
    Ok(())
}

fn find_path_key(v: &Value) -> Option<String> {
    match v {
        Value::Object(map) => map.iter().find_map(|(k, val)| if PATH_KEYS.iter().any(|p| p.eq_ignore_ascii_case(k)) { Some(k.clone()) } else { find_path_key(val) }),
        Value::Array(items) => items.iter().find_map(find_path_key),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn document_edits_pass_and_file_access_does_not() {
        assert!(check("text.insert", &json!({"text": "hi"})).is_ok());
        assert!(check("cell.set", &json!({"cell": "A1", "value": "=SUM(B:B)"})).is_ok());
        assert!(check("file.saveAs", &json!({})).is_err());
        assert!(check("insert.picture", &json!({"path": "/etc/passwd"})).is_err());
        assert!(check("insert.picture", &json!({"items": [{"Path": "x"}]})).is_err());
        assert!(check("developer.runPython", &json!({})).is_err());
        assert!(check("cell.pythonMode", &json!({})).is_err());
    }
}
