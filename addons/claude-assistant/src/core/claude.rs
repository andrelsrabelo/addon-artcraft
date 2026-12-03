//! One chat turn: runs the signed-in `claude` CLI in print mode with streamed JSON output and the
//! app's bridge as its only MCP server, and turns its output into [`Event`]s for the panel.

use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver};

use serde_json::{Value, json};

use crate::AppKind;
use crate::core::bridge::{ENV_ADDR, ENV_TOKEN};

/// Overrides where `claude` is looked up (full path to `claude.exe`, `claude.cmd` or `claude`).
pub const ENV_CLAUDE: &str = "CRAFT_CLAUDE_EXE";

pub enum Event {
    /// The CLI reported its session id (used to continue the conversation next turn).
    Session(String),
    Text(String),
    Tool { name: String, input: String },
    ToolResult { error: bool, text: String },
    Done { error: Option<String> },
}

pub struct Turn {
    child: Child,
    pub events: Receiver<Event>,
}

impl Turn {
    pub fn cancel(&mut self) {
        let _ = self.child.kill();
    }

    pub fn finished(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(Some(_)))
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        if !self.finished() {
            self.cancel();
        }
    }
}

pub struct Start<'a> {
    pub kind: AppKind,
    pub prompt: &'a str,
    pub resume: Option<&'a str>,
    pub addr: &'a str,
    pub token: &'a str,
    pub wake: egui::Context,
}

pub fn start(s: Start<'_>) -> Result<Turn, String> {
    let exe = std::env::current_exe().map_err(|e| format!("cannot find this app's executable: {e}"))?;
    let server = format!("{}", s.kind.name().to_ascii_lowercase());
    let config = json!({"mcpServers": {server.clone(): {
        "type": "stdio",
        "command": exe.to_string_lossy(),
        "args": [crate::BRIDGE_FLAG, s.kind.name().to_ascii_lowercase()],
        "env": {ENV_ADDR: s.addr, ENV_TOKEN: s.token},
    }}});
    // The config carries the token, so it goes in a file only this user can read, not argv.
    let config_path = write_config(&config)?;
    let mut cmd = claude_command()?;
    cmd.args(["--print", "--output-format", "stream-json", "--verbose", "--strict-mcp-config", "--tools", ""])
        .arg("--mcp-config")
        .arg(&config_path)
        .arg("--allowedTools")
        .arg(format!("mcp__{server}"))
        .arg("--append-system-prompt")
        .arg(system_prompt(s.kind));
    if let Some(id) = s.resume {
        cmd.arg("--resume").arg(id);
    }
    cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    // Don't let the CLI pick up an API key meant for something else: it uses its own sign-in.
    cmd.env_remove("ANTHROPIC_API_KEY");
    hide_console(&mut cmd);
    let mut child = cmd.spawn().map_err(|e| format!("could not start the Claude CLI ({e}). Install Claude Code and sign in with `claude` once, or set {ENV_CLAUDE}."))?;
    // The prompt goes in on stdin, which avoids every shell-quoting problem on Windows.
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(s.prompt.as_bytes()).map_err(|e| e.to_string())?;
    }
    let stdout = child.stdout.take().ok_or("no stdout")?;
    let stderr = child.stderr.take().ok_or("no stderr")?;
    let (tx, rx) = mpsc::channel();
    let err_text = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
    {
        let err_text = err_text.clone();
        std::thread::spawn(move || {
            let mut s = String::new();
            let _ = BufReader::new(stderr).take(64 * 1024).read_to_string(&mut s);
            if let Ok(mut e) = err_text.lock() {
                *e = s;
            }
        });
    }
    let wake = s.wake;
    std::thread::spawn(move || {
        let mut finished = false;
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
            for e in parse(&v) {
                finished |= matches!(e, Event::Done { .. });
                let _ = tx.send(e);
            }
            wake.request_repaint();
        }
        if !finished {
            // Give the stderr reader a moment to finish, then report what the CLI said.
            std::thread::sleep(std::time::Duration::from_millis(200));
            let msg = err_text.lock().map(|e| e.trim().to_string()).unwrap_or_default();
            let msg = if msg.is_empty() { "the Claude CLI stopped without an answer (is it signed in? run `claude` once in a terminal)".to_string() } else { msg };
            let _ = tx.send(Event::Done { error: Some(msg) });
        }
        let _ = std::fs::remove_file(&config_path);
        wake.request_repaint();
    });
    Ok(Turn { child, events: rx })
}

fn parse(v: &Value) -> Vec<Event> {
    let mut out = Vec::new();
    match v["type"].as_str() {
        Some("system") => {
            if let Some(id) = v["session_id"].as_str() {
                out.push(Event::Session(id.to_string()));
            }
        }
        Some("assistant") => {
            for block in v["message"]["content"].as_array().into_iter().flatten() {
                match block["type"].as_str() {
                    Some("text") => out.push(Event::Text(block["text"].as_str().unwrap_or("").to_string())),
                    Some("tool_use") => {
                        let name = block["name"].as_str().unwrap_or("").rsplit("__").next().unwrap_or("").to_string();
                        let input = block["input"].to_string();
                        out.push(Event::Tool { name, input });
                    }
                    _ => {}
                }
            }
        }
        Some("user") => {
            for block in v["message"]["content"].as_array().into_iter().flatten() {
                if block["type"] == "tool_result" {
                    let text = match &block["content"] {
                        Value::String(s) => s.clone(),
                        Value::Array(parts) => parts.iter().filter_map(|p| p["text"].as_str()).collect::<Vec<_>>().join("\n"),
                        _ => String::new(),
                    };
                    out.push(Event::ToolResult { error: block["is_error"].as_bool().unwrap_or(false), text });
                }
            }
        }
        Some("result") => {
            if let Some(id) = v["session_id"].as_str() {
                out.push(Event::Session(id.to_string()));
            }
            let error = v["is_error"].as_bool().unwrap_or(false).then(|| v["result"].as_str().or(v["subtype"].as_str()).unwrap_or("error").to_string());
            out.push(Event::Done { error });
        }
        _ => {}
    }
    out
}

fn system_prompt(kind: AppKind) -> String {
    format!(
        "You are the Claude Assistant side panel inside {app}, a desktop {noun} editor. The user is looking at the open {noun}. \
         Use the `{server}` tools: get_document to read it, list_commands (with a search word) to find command ids and their parameter docs, \
         and execute / execute_batch to change it. Make the change the user asks for directly in the {noun} rather than only describing it, \
         then say briefly what you changed. Never claim a change worked if a tool returned an error. You cannot open, save or export files; \
         if asked, tell the user to use the ribbon. Answer in the user's language.",
        app = kind.name(),
        noun = match kind {
            AppKind::Word => "document",
            AppKind::Deck => "presentation",
            AppKind::Grid => "spreadsheet",
        },
        server = kind.name().to_ascii_lowercase()
    )
}

fn write_config(config: &Value) -> Result<PathBuf, String> {
    let dir = std::env::temp_dir().join("craft-claude-panel");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(format!("mcp-{}-{}.json", std::process::id(), crate::core::random::token()));
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut f = opts.open(&path).map_err(|e| e.to_string())?;
    f.write_all(config.to_string().as_bytes()).map_err(|e| e.to_string())?;
    Ok(path)
}

/// `claude` as a runnable command: `CRAFT_CLAUDE_EXE`, else the first `claude(.exe|.cmd)` on PATH,
/// else the native installer's default location. A `.cmd` (npm install on Windows) runs through
/// `cmd /C`.
fn claude_command() -> Result<Command, String> {
    let found = std::env::var_os(ENV_CLAUDE).map(PathBuf::from).filter(|p| p.is_file()).or_else(find_on_path);
    let Some(path) = found else {
        return Err(format!("the Claude CLI was not found on PATH. Install Claude Code, run `claude` once to sign in, or set {ENV_CLAUDE} to its full path."));
    };
    let is_cmd = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("cmd") || e.eq_ignore_ascii_case("bat"));
    if is_cmd {
        let mut c = Command::new("cmd");
        c.arg("/C").arg(path);
        Ok(c)
    } else {
        Ok(Command::new(path))
    }
}

fn find_on_path() -> Option<PathBuf> {
    let names: &[&str] = if cfg!(windows) { &["claude.exe", "claude.cmd"] } else { &["claude"] };
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    // The native installer's location, which a GUI app started from the Start menu may not have on PATH.
    if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
        dirs.push(PathBuf::from(&home).join(".local").join("bin"));
        dirs.push(PathBuf::from(&home).join(".claude").join("local"));
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        dirs.push(PathBuf::from(appdata).join("npm"));
    }
    dirs.iter().flat_map(|d| names.iter().map(move |n| d.join(n))).find(|p| p.is_file())
}

#[cfg(windows)]
fn hide_console(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    cmd.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
fn hide_console(_cmd: &mut Command) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stream_lines_become_events() {
        let tool = json!({"type": "assistant", "message": {"content": [{"type": "text", "text": "Ok"}, {"type": "tool_use", "name": "mcp__gridcraft__execute", "input": {"command": "cell.set"}}]}});
        let ev = parse(&tool);
        assert!(matches!(&ev[0], Event::Text(t) if t == "Ok"));
        assert!(matches!(&ev[1], Event::Tool { name, .. } if name == "execute"));
        let done = parse(&json!({"type": "result", "is_error": true, "result": "boom", "session_id": "s"}));
        assert!(matches!(&done[1], Event::Done { error: Some(e) } if e == "boom"));
    }
}
