//! The edits that wire the claude-assistant add-on into an app checkout, and the add-on's sources,
//! embedded in the installer so it needs nothing else on disk.
//!
//! Every edit anchors on a line present at the commits the add-on was written against. When an
//! anchor is missing the install stops and names it instead of guessing. A file that already has
//! its edit is left alone, so Install doubles as Update.

use std::fs;
use std::path::{Path, PathBuf};

/// The panel crate, copied to `<repo>/crates/claude-panel`.
pub const PANEL_FILES: &[(&str, &str)] = &[
    ("Cargo.toml", include_str!("../../addons/claude-assistant/Cargo.toml")),
    ("src/lib.rs", include_str!("../../addons/claude-assistant/src/lib.rs")),
    ("src/core/mod.rs", include_str!("../../addons/claude-assistant/src/core/mod.rs")),
    ("src/core/bridge.rs", include_str!("../../addons/claude-assistant/src/core/bridge.rs")),
    ("src/core/channel.rs", include_str!("../../addons/claude-assistant/src/core/channel.rs")),
    ("src/core/claude.rs", include_str!("../../addons/claude-assistant/src/core/claude.rs")),
    ("src/core/policy.rs", include_str!("../../addons/claude-assistant/src/core/policy.rs")),
    ("src/core/random.rs", include_str!("../../addons/claude-assistant/src/core/random.rs")),
    ("src/ui/mod.rs", include_str!("../../addons/claude-assistant/src/ui/mod.rs")),
    ("src/ui/panel.rs", include_str!("../../addons/claude-assistant/src/ui/panel.rs")),
    ("src/ui/actions.rs", include_str!("../../addons/claude-assistant/src/ui/actions.rs")),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum App {
    Word,
    Grid,
    Deck,
}

pub const ALL: [App; 3] = [App::Word, App::Grid, App::Deck];

struct Spec {
    ty: &'static str,
    dep_anchor: &'static str,
    main_anchor: &'static str,
    lib_anchor: &'static str,
    ui_file: &'static str,
    ui_anchor: &'static str,
    ui_call: &'static str,
    /// Insert the call after the anchor line (inside a closure) instead of before it.
    ui_after: bool,
    run: &'static str,
    commands: &'static str,
}

impl App {
    pub fn id(self) -> &'static str {
        match self {
            App::Word => "wordcraft",
            App::Grid => "gridcraft",
            App::Deck => "deckcraft",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            App::Word => "WordCraft",
            App::Grid => "GridCraft",
            App::Deck => "DeckCraft",
        }
    }

    pub fn from_id(s: &str) -> Option<App> {
        ALL.into_iter().find(|a| a.id().eq_ignore_ascii_case(s) || a.title().eq_ignore_ascii_case(s))
    }

    pub fn url(self) -> String {
        format!("https://github.com/storytold/{}", self.id())
    }

    fn spec(self) -> Spec {
        const ARRAY: &str = "        Value::Array(self.0.session.commands().into_iter().map(|c| serde_json::to_value(c).unwrap_or_default()).collect())";
        match self {
            App::Grid => Spec {
                ty: "SheetApp",
                dep_anchor: "gridcraft-math = { path = \"crates/math\" }\n",
                main_anchor: "fn main() -> eframe::Result<()> {\n",
                lib_anchor: "pub mod channel;\n",
                ui_file: "crates/ui-egui/src/app.rs",
                ui_anchor: "            pivot_pane::show(self, ui);\n",
                ui_call: "            craft_claude_panel::show(ui, craft_claude_panel::AppKind::Grid, &mut crate::claude_host::ClaudeHost(self));\n",
                ui_after: false,
                run: "        let r = self.0.run(id, params);\n        if r.is_ok() {\n            self.0.grid.ensure_visible = true;\n        }\n        r",
                commands: ARRAY,
            },
            App::Deck => Spec {
                ty: "SlideApp",
                dep_anchor: "deckcraft-media = { path = \"crates/media\" }\n",
                main_anchor: "fn main() -> eframe::Result {\n",
                lib_anchor: "pub mod canvas;\n",
                ui_file: "crates/ui-egui/src/app.rs",
                ui_anchor: "            .body(|ui, _, app| {\n",
                ui_call: "                craft_claude_panel::show(ui, craft_claude_panel::AppKind::Deck, &mut crate::claude_host::ClaudeHost(app));\n",
                ui_after: true,
                run: "        self.0.run(id, params)",
                commands: ARRAY,
            },
            App::Word => Spec {
                ty: "WordApp",
                dep_anchor: "wordcraft-zotero = { path = \"crates/zotero\" }\n",
                main_anchor: "fn main() -> eframe::Result {\n",
                lib_anchor: "pub mod a11y;\n",
                ui_file: "crates/ui-egui/src/app/frame.rs",
                ui_anchor: "                panes::show(app, ui, |ui, _cx, app| {\n",
                ui_call: "                craft_claude_panel::show(ui, craft_claude_panel::AppKind::Word, &mut crate::claude_host::ClaudeHost(app));\n",
                ui_after: false,
                run: "        self.0.run(id, params)",
                commands: "        let reg = self.0.session.registry.clone();\n        Value::Array(reg.all().iter().map(|c| serde_json::json!({\"id\": c.id, \"label\": c.label, \"params\": c.params})).collect())",
            },
        }
    }

    /// Files (relative to the repo) the install changes or creates. Backups cover exactly these.
    pub fn touched(self) -> Vec<String> {
        let s = self.spec();
        let mut v: Vec<String> = vec![
            "Cargo.toml".into(),
            "Cargo.lock".into(),
            "crates/ui-egui/Cargo.toml".into(),
            "crates/ui-egui/src/lib.rs".into(),
            "crates/ui-egui/src/claude_host.rs".into(),
            format!("apps/{}/Cargo.toml", self.id()),
            format!("apps/{}/src/main.rs", self.id()),
            s.ui_file.into(),
        ];
        v.extend(PANEL_FILES.iter().map(|(p, _)| format!("crates/claude-panel/{p}")));
        v
    }
}

/// Does `dir` look like this app's checkout?
pub fn is_repo(dir: &Path, app: App) -> bool {
    dir.join("Cargo.toml").is_file() && dir.join("apps").join(app.id()).join("src").join("main.rs").is_file()
}

pub fn is_integrated(dir: &Path, app: App) -> bool {
    fs::read_to_string(dir.join(app.spec().ui_file)).is_ok_and(|s| s.contains("craft_claude_panel::show"))
}

fn edit(path: &Path, anchor: &str, text: &str, after: bool, marker: &str) -> Result<bool, String> {
    let s = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if s.contains(marker) {
        return Ok(false);
    }
    // Checkouts made with Git's autocrlf on Windows have CRLF line ends: match either.
    let crlf = s.contains("\r\n");
    let (anchor, text) = if crlf { (anchor.replace('\n', "\r\n"), text.replace('\n', "\r\n")) } else { (anchor.to_string(), text.to_string()) };
    let Some(at) = s.find(&anchor) else {
        return Err(format!("this version of {} is not supported: anchor not found in {}: `{}`", path.display(), path.display(), anchor.trim()));
    };
    let insert_at = if after { at + anchor.len() } else { at };
    let mut out = String::with_capacity(s.len() + text.len());
    out.push_str(&s[..insert_at]);
    out.push_str(&text);
    out.push_str(&s[insert_at..]);
    fs::write(path, out).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(true)
}

/// Checks every anchor before changing anything, so a refused install leaves the repo untouched.
pub fn preflight(repo: &Path, app: App) -> Result<(), String> {
    let s = app.spec();
    let checks: Vec<(PathBuf, &str, &str)> = vec![
        (repo.join("Cargo.toml"), s.dep_anchor, "craft-claude-panel"),
        (repo.join("crates/ui-egui/Cargo.toml"), "[dependencies]\n", "craft-claude-panel"),
        (repo.join("apps").join(app.id()).join("Cargo.toml"), "[dependencies]\n", "craft-claude-panel"),
        (repo.join("apps").join(app.id()).join("src/main.rs"), s.main_anchor, "craft_claude_panel"),
        (repo.join("crates/ui-egui/src/lib.rs"), s.lib_anchor, "mod claude_host;"),
        (repo.join(s.ui_file), s.ui_anchor, "craft_claude_panel"),
    ];
    for (path, anchor, marker) in checks {
        let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?.replace("\r\n", "\n");
        if !text.contains(marker) && !text.contains(anchor) {
            return Err(format!("{} changed upstream and is not supported by this add-on version (missing `{}`)", path.display(), anchor.trim()));
        }
    }
    Ok(())
}

/// Copies the panel in and applies the edits. Returns the files it changed or wrote.
pub fn apply(repo: &Path, app: App) -> Result<Vec<String>, String> {
    preflight(repo, app)?;
    let s = app.spec();
    let mut changed = Vec::new();
    let panel = repo.join("crates").join("claude-panel");
    if panel.exists() {
        fs::remove_dir_all(&panel).map_err(|e| e.to_string())?;
    }
    for (rel, text) in PANEL_FILES {
        let p = panel.join(rel);
        if let Some(d) = p.parent() {
            fs::create_dir_all(d).map_err(|e| e.to_string())?;
        }
        fs::write(&p, text).map_err(|e| format!("{}: {e}", p.display()))?;
        changed.push(format!("crates/claude-panel/{rel}"));
    }
    let bridge = "    // Claude Assistant: started by the `claude` CLI as this app's MCP bridge, with no window.\n    if craft_claude_panel::maybe_run_bridge() {\n        return Ok(());\n    }\n";
    let main_rs = format!("apps/{}/src/main.rs", app.id());
    let app_toml = format!("apps/{}/Cargo.toml", app.id());
    let edits: Vec<(&str, &str, String, bool, &str)> = vec![
        ("Cargo.toml", s.dep_anchor, "craft-claude-panel = { path = \"crates/claude-panel\" }\n".into(), true, "craft-claude-panel"),
        ("crates/ui-egui/Cargo.toml", "[dependencies]\n", "craft-claude-panel = { workspace = true }\n".into(), true, "craft-claude-panel"),
        (&app_toml, "[dependencies]\n", "craft-claude-panel = { workspace = true }\n".into(), true, "craft-claude-panel"),
        (&main_rs, s.main_anchor, bridge.into(), true, "craft_claude_panel"),
        ("crates/ui-egui/src/lib.rs", s.lib_anchor, "mod claude_host;\n".into(), true, "mod claude_host;"),
        (s.ui_file, s.ui_anchor, s.ui_call.into(), s.ui_after, "craft_claude_panel"),
    ];
    for (rel, anchor, text, after, marker) in edits {
        if edit(&repo.join(rel), anchor, &text, after, marker)? {
            changed.push(rel.to_string());
        }
    }
    let host = format!(
        "//! Claude Assistant: lets the shared panel run {title}'s commands like a ribbon button does.\n\n\
         use serde_json::Value;\n\nuse crate::{ty};\n\npub struct ClaudeHost<'a>(pub &'a mut {ty});\n\n\
         impl craft_claude_panel::Host for ClaudeHost<'_> {{\n    fn run(&mut self, id: &str, params: Value) -> Result<Value, String> {{\n{run}\n    }}\n\n    \
         fn commands(&self) -> Value {{\n{commands}\n    }}\n}}\n",
        title = app.title(),
        ty = s.ty,
        run = s.run,
        commands = s.commands
    );
    fs::write(repo.join("crates/ui-egui/src/claude_host.rs"), host).map_err(|e| e.to_string())?;
    changed.push("crates/ui-egui/src/claude_host.rs".into());
    Ok(changed)
}
