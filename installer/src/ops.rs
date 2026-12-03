//! Install, update and uninstall, with backups, builds and shortcuts. Runs on a worker thread and
//! reports progress through a callback, so the GUI and the `--cli` mode share it.

use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::integrate::{self, App};

pub type Log<'a> = &'a (dyn Fn(String) + Sync);

#[derive(Clone, Debug)]
pub struct Options {
    pub suite: PathBuf,
    pub apps: Vec<App>,
    pub build: bool,
    pub release: bool,
    pub clone_missing: bool,
    pub shortcuts: bool,
}

/// Where backups and the install record live: `%LOCALAPPDATA%\CraftingClaudeAddon` on Windows,
/// `$XDG_DATA_HOME` or `~/.local/share/crafting-claude-addon` elsewhere. `CRAFT_ADDON_HOME`
/// overrides it.
pub fn data_dir() -> PathBuf {
    #[cfg(test)]
    if let Some(p) = test_home() {
        return p;
    }
    if let Some(p) = std::env::var_os("CRAFT_ADDON_HOME") {
        return PathBuf::from(p);
    }
    if cfg!(windows) {
        if let Some(p) = std::env::var_os("LOCALAPPDATA") {
            return PathBuf::from(p).join("CraftingClaudeAddon");
        }
    }
    if let Some(p) = std::env::var_os("XDG_DATA_HOME") {
        return PathBuf::from(p).join("crafting-claude-addon");
    }
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    home.join(".local").join("share").join("crafting-claude-addon")
}

/// Candidate suite folders, most likely first: next to the installer, its parent, the current
/// folder, and `~/crafting-suite`.
pub fn detect_suite() -> Option<PathBuf> {
    let mut c: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        for a in exe.ancestors().skip(1).take(4) {
            c.push(a.to_path_buf());
            c.push(a.join("crafting-suite"));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        c.push(cwd.clone());
        c.push(cwd.join("crafting-suite"));
    }
    if let Some(h) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
        c.push(PathBuf::from(&h).join("crafting-suite"));
        c.push(PathBuf::from(&h).join("Documents").join("crafting-suite"));
    }
    c.into_iter().find(|d| integrate::ALL.iter().any(|a| integrate::is_repo(&d.join(a.id()), *a)))
}

fn stamp() -> String {
    let s = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    format!("{s}")
}

/// Copies the files the install touches into `backups/<app>/<stamp>/`, with a manifest listing
/// which of them existed. The first backup is also kept as `original`, which Uninstall restores.
fn backup(repo: &Path, app: App, log: Log) -> Result<PathBuf, String> {
    let root = data_dir().join("backups").join(app.id());
    let dir = root.join(stamp());
    let mut manifest = Vec::new();
    for rel in app.touched() {
        let src = repo.join(&rel);
        let existed = src.is_file();
        if existed {
            let dst = dir.join("files").join(&rel);
            fs::create_dir_all(dst.parent().unwrap_or(&dir)).map_err(|e| e.to_string())?;
            fs::copy(&src, &dst).map_err(|e| format!("backup of {}: {e}", src.display()))?;
        }
        manifest.push(format!("{}\t{}", if existed { "file" } else { "absent" }, rel));
    }
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    fs::write(dir.join("manifest.tsv"), format!("repo\t{}\n{}\n", repo.display(), manifest.join("\n"))).map_err(|e| e.to_string())?;
    let original = root.join("original");
    if !original.exists() && !integrate::is_integrated(repo, app) {
        copy_dir(&dir, &original)?;
        log(format!("  backup original: {}", original.display()));
    }
    log(format!("  backup: {}", dir.display()));
    Ok(dir)
}

fn copy_dir(from: &Path, to: &Path) -> Result<(), String> {
    for entry in fs::read_dir(from).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            fs::create_dir_all(to).map_err(|e| e.to_string())?;
            fs::copy(entry.path(), &target).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// Puts back every file from the `original` backup and deletes those it records as absent.
fn restore(repo: &Path, app: App, log: Log) -> Result<(), String> {
    let original = data_dir().join("backups").join(app.id()).join("original");
    let manifest = fs::read_to_string(original.join("manifest.tsv")).map_err(|_| format!("no original backup for {} in {}", app.title(), original.display()))?;
    for line in manifest.lines().skip(1) {
        let Some((kind, rel)) = line.split_once('\t') else { continue };
        let dst = repo.join(rel);
        match kind {
            "file" => {
                fs::copy(original.join("files").join(rel), &dst).map_err(|e| format!("restore {rel}: {e}"))?;
            }
            _ => {
                if dst.is_file() {
                    fs::remove_file(&dst).map_err(|e| format!("remove {rel}: {e}"))?;
                }
            }
        }
    }
    let panel = repo.join("crates").join("claude-panel");
    if panel.exists() {
        fs::remove_dir_all(&panel).map_err(|e| e.to_string())?;
    }
    log(format!("  restaurado a partir de {}", original.display()));
    Ok(())
}

fn quiet(cmd: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd
}

/// Runs a command, streaming its output lines into the log.
fn run(mut cmd: Command, log: Log) -> Result<(), String> {
    quiet(&mut cmd);
    log(format!("  $ {cmd:?}"));
    let mut child = cmd.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| format!("could not start {cmd:?}: {e}"))?;
    let err = child.stderr.take();
    let out = child.stdout.take();
    std::thread::scope(|s| {
        if let Some(err) = err {
            s.spawn(|| {
                for l in BufReader::new(err).lines().map_while(Result::ok) {
                    log(format!("    {l}"));
                }
            });
        }
        if let Some(out) = out {
            for l in BufReader::new(out).lines().map_while(Result::ok) {
                log(format!("    {l}"));
            }
        }
    });
    let status = child.wait().map_err(|e| e.to_string())?;
    if status.success() { Ok(()) } else { Err(format!("{cmd:?} failed ({status})")) }
}

fn version_of(tool: &str) -> Option<String> {
    let mut c = Command::new(tool);
    quiet(&mut c);
    let out = c.arg("--version").output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Reports the tools the install needs. cargo and git are required; claude only to use the panel.
pub fn prerequisites(opts: &Options, log: Log) -> Result<(), String> {
    let cargo = version_of("cargo");
    let git = version_of("git");
    let claude = version_of("claude").or_else(|| cfg!(windows).then(|| version_of("claude.cmd")).flatten());
    log(format!("cargo: {}", cargo.as_deref().unwrap_or("NÃO ENCONTRADO (instale Rust 1.95+ em https://rustup.rs)")));
    log(format!("git: {}", git.as_deref().unwrap_or("NÃO ENCONTRADO")));
    log(format!("claude: {}", claude.as_deref().unwrap_or("não encontrado no PATH (o painel avisará; instale o Claude Code e rode `claude` uma vez para entrar)")));
    if opts.build && cargo.is_none() {
        return Err("cargo é necessário para compilar os apps".into());
    }
    if opts.clone_missing && git.is_none() {
        return Err("git é necessário para baixar os repositórios".into());
    }
    Ok(())
}

pub fn install(opts: &Options, log: Log) -> Result<(), String> {
    prerequisites(opts, log)?;
    let mut failures = Vec::new();
    for &app in &opts.apps {
        log(format!("== {} ==", app.title()));
        if let Err(e) = install_one(opts, app, log) {
            log(format!("  ERRO: {e}"));
            failures.push(format!("{}: {e}", app.title()));
        }
    }
    if failures.is_empty() { Ok(()) } else { Err(failures.join("\n")) }
}

fn install_one(opts: &Options, app: App, log: Log) -> Result<(), String> {
    let repo = opts.suite.join(app.id());
    if !integrate::is_repo(&repo, app) {
        if !opts.clone_missing {
            return Err(format!("repositório não encontrado em {}", repo.display()));
        }
        fs::create_dir_all(&opts.suite).map_err(|e| e.to_string())?;
        let mut c = Command::new("git");
        c.arg("clone").arg(app.url()).arg(&repo);
        run(c, log)?;
    }
    integrate::preflight(&repo, app)?;
    let backup_dir = backup(&repo, app, log)?;
    match integrate::apply(&repo, app) {
        Ok(changed) => log(format!("  painel injetado ({} arquivos)", changed.len())),
        Err(e) => {
            // Put back what the failed apply may have half-written.
            let _ = restore_from(&repo, &backup_dir);
            return Err(e);
        }
    }
    if opts.build {
        build(&repo, app, opts.release, log)?;
        if opts.shortcuts {
            shortcut(&repo, app, opts.release, log);
        }
    }
    log(format!("  {} pronto", app.title()));
    Ok(())
}

fn restore_from(repo: &Path, dir: &Path) -> Result<(), String> {
    let manifest = fs::read_to_string(dir.join("manifest.tsv")).map_err(|e| e.to_string())?;
    for line in manifest.lines().skip(1) {
        let Some((kind, rel)) = line.split_once('\t') else { continue };
        let dst = repo.join(rel);
        if kind == "file" {
            fs::copy(dir.join("files").join(rel), &dst).map_err(|e| e.to_string())?;
        } else if dst.is_file() {
            let _ = fs::remove_file(&dst);
        }
    }
    Ok(())
}

pub fn uninstall(opts: &Options, log: Log) -> Result<(), String> {
    let mut failures = Vec::new();
    for &app in &opts.apps {
        log(format!("== {} ==", app.title()));
        let repo = opts.suite.join(app.id());
        let r = (|| {
            if !integrate::is_integrated(&repo, app) && !repo.join("crates/claude-panel").exists() {
                log("  o painel não está instalado neste repositório".into());
                return Ok(());
            }
            backup(&repo, app, log)?;
            restore(&repo, app, log)?;
            if !cfg!(windows) {
                remove_shortcut(app, log);
            }
            if opts.build {
                build(&repo, app, opts.release, log)?;
            }
            Ok::<(), String>(())
        })();
        if let Err(e) = r {
            log(format!("  ERRO: {e}"));
            failures.push(format!("{}: {e}", app.title()));
        }
    }
    if failures.is_empty() { Ok(()) } else { Err(failures.join("\n")) }
}

fn build(repo: &Path, app: App, release: bool, log: Log) -> Result<(), String> {
    log(format!("  compilando {} (a primeira vez pode levar dezenas de minutos)…", app.title()));
    let mut c = Command::new("cargo");
    c.current_dir(repo).arg("build");
    if release {
        c.arg("--release");
    }
    c.arg("-p").arg(app.id()).arg("-p").arg(format!("{}-cli", app.id()));
    run(c, log)
}

pub fn exe_path(repo: &Path, app: App, release: bool) -> PathBuf {
    let name = if cfg!(windows) { format!("{}.exe", app.id()) } else { app.id().to_string() };
    repo.join("target").join(if release { "release" } else { "debug" }).join(name)
}

/// A shortcut "<App> + Claude" to the built executable: a `.lnk` on the Windows desktop (through
/// PowerShell), or a `.desktop` entry in `~/.local/share/applications` on Linux and the BSDs.
fn shortcut(repo: &Path, app: App, release: bool, log: Log) {
    let exe = exe_path(repo, app, release);
    if cfg!(windows) {
        let script = format!(
            "$s=(New-Object -ComObject WScript.Shell).CreateShortcut([Environment]::GetFolderPath('Desktop')+'\\{title} + Claude.lnk');$s.TargetPath='{exe}';$s.WorkingDirectory='{dir}';$s.Save()",
            title = app.title(),
            exe = exe.display().to_string().replace('\'', "''"),
            dir = repo.display().to_string().replace('\'', "''")
        );
        let mut c = Command::new("powershell");
        c.args(["-NoProfile", "-NonInteractive", "-Command", &script]);
        match run(c, log) {
            Ok(()) => log(format!("  atalho criado na Área de Trabalho: {} + Claude", app.title())),
            Err(e) => log(format!("  atalho não criado: {e}")),
        }
        return;
    }
    if cfg!(target_os = "macos") {
        log(format!("  executável: {}", exe.display()));
        return;
    }
    match desktop_entry(repo, app, &exe) {
        Ok(path) => log(format!("  atalho criado no menu de aplicativos: {}", path.display())),
        Err(e) => log(format!("  atalho não criado: {e} (executável: {})", exe.display())),
    }
}

/// Where per-user `.desktop` entries go: `$XDG_DATA_HOME/applications` or `~/.local/share/applications`.
fn applications_dir() -> Option<PathBuf> {
    std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local").join("share"))).map(|d| d.join("applications"))
}

fn desktop_entry_path(app: App) -> Option<PathBuf> {
    applications_dir().map(|d| d.join(format!("craft-claude-{}.desktop", app.id())))
}

fn desktop_entry(repo: &Path, app: App, exe: &Path) -> Result<PathBuf, String> {
    let path = desktop_entry_path(app).ok_or("HOME is not set")?;
    fs::create_dir_all(path.parent().unwrap_or(Path::new("."))).map_err(|e| e.to_string())?;
    // Exec and Path values are quoted per the Desktop Entry spec; the app's own icon is used when
    // the checkout has it.
    let quote = |p: &Path| format!("\"{}\"", p.display().to_string().replace('\\', "\\\\").replace('"', "\\\"").replace('`', "\\`").replace('$', "\\$"));
    let icon = repo.join("assets").join("icons").join(format!("{}.svg", app.id()));
    let text = format!(
        "[Desktop Entry]\nType=Application\nName={title} + Claude\nComment={title} com o painel Claude Assistant\nExec={exe} %F\nPath={dir}\nIcon={icon}\nTerminal=false\nCategories=Office;\n",
        title = app.title(),
        exe = quote(exe),
        dir = repo.display(),
        icon = if icon.is_file() { icon.display().to_string() } else { format!("ai.storyteller.{}", app.id()) },
    );
    fs::write(&path, text).map_err(|e| e.to_string())?;
    Ok(path)
}

/// Removes the `.desktop` entry Install created, if any.
fn remove_shortcut(app: App, log: Log) {
    if let Some(p) = desktop_entry_path(app).filter(|p| p.is_file()) {
        if fs::remove_file(&p).is_ok() {
            log(format!("  atalho removido: {}", p.display()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Install then uninstall on a fake checkout: the panel goes in, and the original files come
    /// back byte for byte, with the files the install created removed.
    #[test]
    fn install_and_uninstall_round_trip() {
        let base = std::env::temp_dir().join(format!("craft-addon-test-{}", stamp()));
        let home = base.join("home");
        set_test_home(&home);
        let repo = base.join("suite").join("gridcraft");
        let files = [
            ("Cargo.toml", "[workspace.dependencies]\ngridcraft-math = { path = \"crates/math\" }\n"),
            ("crates/ui-egui/Cargo.toml", "[package]\nname = \"x\"\n\n[dependencies]\nserde_json = \"1\"\n"),
            ("apps/gridcraft/Cargo.toml", "[package]\nname = \"gridcraft\"\n\n[dependencies]\n"),
            ("apps/gridcraft/src/main.rs", "fn main() -> eframe::Result<()> {\n    run()\n}\n"),
            ("crates/ui-egui/src/lib.rs", "pub mod channel;\n"),
            ("crates/ui-egui/src/app.rs", "fn ui() {\n            pivot_pane::show(self, ui);\n}\n"),
        ];
        for (rel, text) in files {
            let p = repo.join(rel);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, text).unwrap();
        }
        let opts = Options { suite: base.join("suite"), apps: vec![App::Grid], build: false, release: false, clone_missing: false, shortcuts: false };
        let log = |_s: String| {};
        install(&opts, &log).unwrap();
        assert!(integrate::is_integrated(&repo, App::Grid));
        assert!(repo.join("crates/claude-panel/src/ui/panel.rs").is_file());
        assert!(fs::read_to_string(repo.join("apps/gridcraft/src/main.rs")).unwrap().contains("maybe_run_bridge"));
        // Update is idempotent.
        install(&opts, &log).unwrap();
        assert_eq!(fs::read_to_string(repo.join("apps/gridcraft/src/main.rs")).unwrap().matches("maybe_run_bridge").count(), 1);
        uninstall(&opts, &log).unwrap();
        for (rel, text) in files {
            assert_eq!(fs::read_to_string(repo.join(rel)).unwrap(), text, "{rel} restored");
        }
        assert!(!repo.join("crates/claude-panel").exists());
        assert!(!repo.join("crates/ui-egui/src/claude_host.rs").exists());
        let _ = fs::remove_dir_all(&base);
    }

    /// Points `data_dir` at a scratch folder for this thread (`set_var` is unsafe in edition 2024).
    fn set_test_home(p: &Path) {
        TEST_HOME.with(|h| *h.borrow_mut() = Some(p.to_path_buf()));
    }

    thread_local! {
        pub static TEST_HOME: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
    }
}

#[cfg(test)]
pub fn test_home() -> Option<PathBuf> {
    tests::TEST_HOME.with(|h| h.borrow().clone())
}
