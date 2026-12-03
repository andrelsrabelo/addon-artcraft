//! Claude Assistant: a collapsible right-hand panel shared by WordCraft, DeckCraft and GridCraft.
//!
//! How the pieces fit:
//!
//! * The app calls [`show`] once per frame with an [`AppKind`] and a [`Host`] that runs its
//!   registered commands (`app.run(id, params)`). The panel's state lives in the egui context, so
//!   the app's own structs do not change.
//! * A chat message starts the locally installed, already signed-in `claude` CLI
//!   ([`core::claude::Turn`]) with `--print --output-format stream-json`, no built-in tools, and one MCP
//!   server: this same executable started with [`BRIDGE_FLAG`] ([`core::bridge::run`]).
//! * The bridge forwards each MCP tool call over loopback TCP, authenticated with a per-run random
//!   token, to the panel ([`core::channel::Channel`]). The panel executes it on the UI thread through the
//!   [`Host`], so edits go through the app's normal command path and undo history.
//! * [`policy`] refuses commands that would reach the file system or run code, so the agent only
//!   changes the open document.

#![forbid(unsafe_code)]

pub mod core;
pub mod ui;

pub use crate::core::{bridge, policy};

use serde_json::Value;

pub use ui::show;

/// The command-line flag that turns the app executable into the MCP bridge.
pub const BRIDGE_FLAG: &str = "--claude-mcp-bridge";

/// Which app the panel runs in. Decides the quick actions, the wording and the bridge's tool help.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppKind {
    /// WordCraft (documents).
    Word,
    /// DeckCraft (presentations).
    Deck,
    /// GridCraft (spreadsheets).
    Grid,
}

impl AppKind {
    pub fn name(self) -> &'static str {
        match self {
            AppKind::Word => "WordCraft",
            AppKind::Deck => "DeckCraft",
            AppKind::Grid => "GridCraft",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name.to_ascii_lowercase().as_str() {
            "wordcraft" | "word" => Some(AppKind::Word),
            "deckcraft" | "deck" => Some(AppKind::Deck),
            "gridcraft" | "grid" => Some(AppKind::Grid),
            _ => None,
        }
    }

    fn noun(self) -> &'static str {
        match self {
            AppKind::Word => "documento",
            AppKind::Deck => "apresentação",
            AppKind::Grid => "planilha",
        }
    }
}

/// What the panel needs from the app it is embedded in.
pub trait Host {
    /// Runs a registered command, exactly as a ribbon button or the control channel would.
    fn run(&mut self, id: &str, params: Value) -> Result<Value, String>;
    /// Every registered command as JSON objects with at least `id`, `label` and `params`.
    fn commands(&self) -> Value;
}

/// The bridge entry point for an app's `main`: returns `true` when this process was started as the
/// MCP bridge, after serving it, so `main` returns at once without opening a window.
pub fn maybe_run_bridge() -> bool {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() != Some(BRIDGE_FLAG) {
        return false;
    }
    let kind = args.next().and_then(|a| AppKind::from_name(&a)).unwrap_or(AppKind::Word);
    if let Err(e) = bridge::run(kind) {
        eprintln!("claude bridge: {e}");
    }
    true
}
