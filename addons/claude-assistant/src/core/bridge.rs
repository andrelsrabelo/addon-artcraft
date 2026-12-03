//! The MCP bridge: a minimal Model Context Protocol server on stdio (newline-delimited JSON-RPC),
//! started by the `claude` CLI as `<app-exe> --claude-mcp-bridge <app>`. Each tool call is sent to
//! the panel in the running app over loopback ([`crate::core::channel`]), addressed by the
//! `CRAFT_CLAUDE_ADDR` and `CRAFT_CLAUDE_TOKEN` environment variables the panel set.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::time::Duration;

use serde_json::{Value, json};

use crate::AppKind;

pub const ENV_ADDR: &str = "CRAFT_CLAUDE_ADDR";
pub const ENV_TOKEN: &str = "CRAFT_CLAUDE_TOKEN";

/// Serves MCP on stdin/stdout until stdin closes.
pub fn run(kind: AppKind) -> Result<(), String> {
    let addr = std::env::var(ENV_ADDR).map_err(|_| format!("{ENV_ADDR} is not set: the bridge is started by the Claude Assistant panel"))?;
    let token = std::env::var(ENV_TOKEN).map_err(|_| format!("{ENV_TOKEN} is not set"))?;
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let line = line.map_err(|e| e.to_string())?;
        if line.trim().is_empty() {
            continue;
        }
        let msg: Value = match serde_json::from_str(&line) {
            Ok(v) => v,
            Err(e) => {
                writeln!(stdout, "{}", json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": e.to_string()}})).map_err(|e| e.to_string())?;
                stdout.flush().map_err(|e| e.to_string())?;
                continue;
            }
        };
        // Notifications (no id) get no reply.
        let Some(id) = msg.get("id").cloned() else { continue };
        let method = msg["method"].as_str().unwrap_or("");
        let reply = match method {
            "initialize" => {
                let version = msg["params"]["protocolVersion"].as_str().unwrap_or("2025-06-18").to_string();
                ok(id, json!({
                    "protocolVersion": version,
                    "capabilities": {"tools": {"listChanged": false}},
                    "serverInfo": {"name": format!("{}-claude-bridge", kind.name().to_ascii_lowercase()), "version": env!("CARGO_PKG_VERSION")},
                    "instructions": instructions(kind),
                }))
            }
            "ping" => ok(id, json!({})),
            "tools/list" => ok(id, json!({"tools": tools(kind)})),
            "tools/call" => {
                let name = msg["params"]["name"].as_str().unwrap_or("");
                let args = msg["params"].get("arguments").cloned().unwrap_or(json!({}));
                ok(id, call_tool(&addr, &token, name, &args))
            }
            "resources/list" => ok(id, json!({"resources": []})),
            "prompts/list" => ok(id, json!({"prompts": []})),
            _ => json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": format!("method not found: {method}")}}),
        };
        writeln!(stdout, "{reply}").map_err(|e| e.to_string())?;
        stdout.flush().map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn ok(id: Value, result: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}

fn instructions(kind: AppKind) -> String {
    format!(
        "Tools that read and edit the {noun} open in the user's {app} window. Call get_document first, \
         find command ids and their parameter docs with list_commands, then change the {noun} with execute. \
         Every change goes into the app's undo history.",
        noun = kind.noun(),
        app = kind.name()
    )
}

fn tools(kind: AppKind) -> Value {
    let examples = match kind {
        AppKind::Word => "e.g. select.text {text}, text.insert {text}, format.bold, style.apply {name}",
        AppKind::Deck => "e.g. slide.new, text.edit {id}, shape.text {id, text}, shape.connect {from, to}",
        AppKind::Grid => "e.g. cell.set {cell, value}, range.setValues {range, values}, home.bold {range}, insert.table {range}",
    };
    json!([
        {
            "name": "get_document",
            "title": "Read the open document",
            "description": format!("Inspect the {} open in {} (structure, selection, content as the app reports it).", kind.noun(), kind.name()),
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false},
            "annotations": {"readOnlyHint": true, "openWorldHint": false}
        },
        {
            "name": "list_commands",
            "title": "Find commands",
            "description": "List the app's registered commands with their ids, labels and parameter docs. Filter with `search` (matches id or label).",
            "inputSchema": {"type": "object", "properties": {"search": {"type": "string"}, "limit": {"type": "integer"}}, "additionalProperties": false},
            "annotations": {"readOnlyHint": true, "openWorldHint": false}
        },
        {
            "name": "execute",
            "title": "Run a command",
            "description": format!("Run one registered command on the open {} ({examples}). Commands touching files, windows, macros or code are refused.", kind.noun()),
            "inputSchema": {"type": "object", "properties": {"command": {"type": "string"}, "params": {"type": "object"}}, "required": ["command"], "additionalProperties": false},
            "annotations": {"readOnlyHint": false, "destructiveHint": false, "openWorldHint": false}
        },
        {
            "name": "execute_batch",
            "title": "Run several commands",
            "description": "Run commands in order; stops at the first error and reports how far it got.",
            "inputSchema": {"type": "object", "properties": {"steps": {"type": "array", "items": {"type": "object", "properties": {"command": {"type": "string"}, "params": {"type": "object"}}, "required": ["command"]}}}, "required": ["steps"], "additionalProperties": false},
            "annotations": {"readOnlyHint": false, "destructiveHint": false, "openWorldHint": false}
        }
    ])
}

fn call_tool(addr: &str, token: &str, name: &str, args: &Value) -> Value {
    let result = match name {
        "get_document" => send(addr, token, "inspect", json!({})),
        "list_commands" => send(addr, token, "commands", args.clone()),
        "execute" => send(addr, token, "execute", json!({"command": args["command"], "params": args.get("params").cloned().unwrap_or(json!({}))})),
        "execute_batch" => {
            let steps = args["steps"].as_array().cloned().unwrap_or_default();
            let mut done = Vec::new();
            let mut failure = None;
            for (i, step) in steps.iter().enumerate() {
                match send(addr, token, "execute", json!({"command": step["command"], "params": step.get("params").cloned().unwrap_or(json!({}))})) {
                    Ok(v) => done.push(v),
                    Err(e) => {
                        failure = Some(format!("step {} ({}) failed: {e}; {} earlier step(s) were applied", i + 1, step["command"], done.len()));
                        break;
                    }
                }
            }
            match failure {
                Some(e) => Err(e),
                None => Ok(json!({"results": done})),
            }
        }
        _ => Err(format!("unknown tool `{name}`")),
    };
    match result {
        Ok(v) => json!({"content": [{"type": "text", "text": truncate(serde_json::to_string_pretty(&v).unwrap_or_default())}], "isError": false}),
        Err(e) => json!({"content": [{"type": "text", "text": e}], "isError": true}),
    }
}

/// Keeps tool results inside a reasonable context budget.
fn truncate(mut s: String) -> String {
    const MAX: usize = 60_000;
    if s.len() > MAX {
        let mut cut = MAX;
        while !s.is_char_boundary(cut) {
            cut -= 1;
        }
        s.truncate(cut);
        s.push_str("\n… (truncated; ask for a narrower range or use list_commands with a search)");
    }
    s
}

fn send(addr: &str, token: &str, method: &str, params: Value) -> Result<Value, String> {
    let stream = TcpStream::connect(addr).map_err(|e| format!("the {addr} assistant panel is not reachable: {e}"))?;
    stream.set_read_timeout(Some(Duration::from_secs(150))).map_err(|e| e.to_string())?;
    let mut w = stream.try_clone().map_err(|e| e.to_string())?;
    writeln!(w, "{}", json!({"token": token, "method": method, "params": params})).map_err(|e| e.to_string())?;
    w.flush().map_err(|e| e.to_string())?;
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line).map_err(|e| format!("no reply from the app (outcome unknown, inspect before retrying): {e}"))?;
    let v: Value = serde_json::from_str(&line).map_err(|e| format!("bad reply from the app: {e}"))?;
    match v.get("error").and_then(Value::as_str) {
        Some(e) => Err(e.to_string()),
        None => Ok(v.get("ok").cloned().unwrap_or(Value::Null)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tool call travels bridge → loopback → panel channel → (fake) app and back, the token is
    /// required, and the policy is applied on the panel side.
    #[test]
    fn tool_calls_reach_the_app_through_the_channel() {
        let ch = crate::core::channel::Channel::start(egui::Context::default()).expect("listener");
        let (addr, token) = (ch.addr.clone(), ch.token.clone());
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let stop2 = stop.clone();
        let server = std::thread::spawn(move || {
            while !stop2.load(std::sync::atomic::Ordering::Relaxed) {
                for r in ch.drain() {
                    let result = match r.method.as_str() {
                        "inspect" => Ok(json!({"name": "book.xlsx"})),
                        "execute" => {
                            let id = r.params["command"].as_str().unwrap_or("").to_string();
                            crate::core::policy::check(&id, &r.params["params"]).map(|()| json!({"ran": id}))
                        }
                        _ => Err("no".into()),
                    };
                    r.answer(result);
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        });
        let doc = call_tool(&addr, &token, "get_document", &json!({}));
        assert_eq!(doc["isError"], false);
        assert!(doc["content"][0]["text"].as_str().unwrap_or("").contains("book.xlsx"));
        let ran = call_tool(&addr, &token, "execute", &json!({"command": "cell.set", "params": {"cell": "A1", "value": 1}}));
        assert!(ran["content"][0]["text"].as_str().unwrap_or("").contains("cell.set"));
        let refused = call_tool(&addr, &token, "execute", &json!({"command": "file.saveAs", "params": {}}));
        assert_eq!(refused["isError"], true);
        let batch = call_tool(&addr, &token, "execute_batch", &json!({"steps": [{"command": "a.b"}, {"command": "file.open"}, {"command": "c.d"}]}));
        assert!(batch["content"][0]["text"].as_str().unwrap_or("").contains("1 earlier step"));
        let bad = call_tool(&addr, "wrong-token", "get_document", &json!({}));
        assert!(bad["content"][0]["text"].as_str().unwrap_or("").contains("unauthorized"));
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        let _ = server.join();
    }
}
