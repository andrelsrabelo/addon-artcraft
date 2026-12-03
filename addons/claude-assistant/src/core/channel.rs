//! The panel's side of the bridge: a loopback listener that hands each authenticated request to
//! the UI thread and writes back the reply. One JSON line in, one JSON line out, per connection.
//!
//! Request:  `{"token": "...", "method": "inspect" | "commands" | "execute", "params": {...}}`
//! Reply:    `{"ok": <value>}` or `{"error": "<message>"}`

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use serde_json::{Value, json};

/// Largest request line accepted (the bridge never sends more than a command and its params).
const MAX_LINE: u64 = 4 * 1024 * 1024;
/// How long a request waits for the UI thread before the bridge is told to try again.
const UI_TIMEOUT: Duration = Duration::from_secs(120);

pub struct Request {
    pub method: String,
    pub params: Value,
    reply: Sender<Value>,
}

impl Request {
    pub fn answer(self, result: Result<Value, String>) {
        let line = match result {
            Ok(v) => json!({"ok": v}),
            Err(e) => json!({"error": e}),
        };
        let _ = self.reply.send(line);
    }
}

pub struct Channel {
    pub addr: String,
    pub token: String,
    rx: Receiver<Request>,
}

impl Channel {
    pub fn start(wake: egui::Context) -> std::io::Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let addr = listener.local_addr()?.to_string();
        let token = crate::core::random::token();
        let (tx, rx) = mpsc::channel();
        let expected = token.clone();
        std::thread::Builder::new().name("claude-panel-channel".into()).spawn(move || {
            for stream in listener.incoming().flatten() {
                let tx = tx.clone();
                let expected = expected.clone();
                let wake = wake.clone();
                let _ = std::thread::Builder::new().name("claude-panel-conn".into()).spawn(move || serve(stream, &expected, &tx, &wake));
            }
        })?;
        Ok(Self { addr, token, rx })
    }

    /// Requests waiting for the UI thread.
    pub fn drain(&self) -> Vec<Request> {
        self.rx.try_iter().collect()
    }
}

fn serve(stream: TcpStream, expected: &str, tx: &Sender<Request>, wake: &egui::Context) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
    let Ok(mut out) = stream.try_clone() else { return };
    let mut line = String::new();
    if BufReader::new(stream.take(MAX_LINE)).read_line(&mut line).is_err() {
        return;
    }
    let reply = match serde_json::from_str::<Value>(&line) {
        Err(e) => json!({"error": format!("bad request: {e}")}),
        Ok(req) if !crate::core::random::same(req["token"].as_str().unwrap_or(""), expected) => json!({"error": "unauthorized"}),
        Ok(req) => {
            let (rtx, rrx) = mpsc::channel();
            let r = Request { method: req["method"].as_str().unwrap_or("").to_string(), params: req.get("params").cloned().unwrap_or(json!({})), reply: rtx };
            if tx.send(r).is_err() {
                json!({"error": "the assistant panel is closed"})
            } else {
                wake.request_repaint();
                rrx.recv_timeout(UI_TIMEOUT).unwrap_or_else(|_| json!({"error": "the app did not answer in time (is a dialog open?)"}))
            }
        }
    };
    let _ = writeln!(out, "{reply}");
    let _ = out.flush();
}
