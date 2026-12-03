//! CraftingClaudeAddon-Setup: installs, updates or removes the Claude Assistant side panel in local
//! checkouts of WordCraft, GridCraft and DeckCraft.
//!
//! GUI by default. `--cli install|uninstall|status [--suite DIR] [--apps a,b] [--no-build]
//! [--debug] [--clone]` runs the same steps without a window and prints the log.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
#![forbid(unsafe_code)]

mod integrate;
mod ops;

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};

use eframe::egui::{self, Color32, RichText};

use integrate::App;
use ops::Options;

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--cli") {
        std::process::exit(cli(&args[1..]));
    }
    let viewport = egui::ViewportBuilder::default().with_inner_size([640.0, 600.0]).with_min_inner_size([520.0, 460.0]).with_title("Crafting Claude Add-on");
    eframe::run_native("Crafting Claude Add-on", eframe::NativeOptions { viewport, ..Default::default() }, Box::new(|_cc| Ok(Box::new(Setup::new()))))
}

fn cli(args: &[String]) -> i32 {
    let action = args.first().map(String::as_str).unwrap_or("status");
    let mut opts = default_options();
    let mut it = args.iter().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--suite" => opts.suite = it.next().map(PathBuf::from).unwrap_or_default(),
            "--apps" => opts.apps = it.next().map(|s| s.split(',').filter_map(App::from_id).collect()).unwrap_or_default(),
            "--no-build" => opts.build = false,
            "--debug" => opts.release = false,
            "--clone" => opts.clone_missing = true,
            other => {
                eprintln!("opção desconhecida: {other}");
                return 2;
            }
        }
    }
    let log = |s: String| println!("{s}");
    let r = match action {
        "install" => ops::install(&opts, &log),
        "uninstall" => ops::uninstall(&opts, &log),
        "status" => {
            for app in integrate::ALL {
                let repo = opts.suite.join(app.id());
                let state = if !integrate::is_repo(&repo, app) {
                    "repositório não encontrado"
                } else if integrate::is_integrated(&repo, app) {
                    "painel instalado"
                } else {
                    "sem painel"
                };
                println!("{:10} {state}  ({})", app.title(), repo.display());
            }
            println!("backups: {}", ops::data_dir().join("backups").display());
            Ok(())
        }
        other => Err(format!("ação desconhecida: {other} (install, uninstall, status)")),
    };
    match r {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("falhou:\n{e}");
            1
        }
    }
}

fn default_options() -> Options {
    Options {
        suite: ops::detect_suite().unwrap_or_else(|| std::env::current_dir().unwrap_or_default().join("crafting-suite")),
        apps: integrate::ALL.to_vec(),
        build: true,
        release: true,
        clone_missing: false,
        shortcuts: true,
    }
}

enum Msg {
    Line(String),
    Done(Result<(), String>),
}

struct Setup {
    suite: String,
    selected: [bool; 3],
    build: bool,
    clone_missing: bool,
    shortcuts: bool,
    log: Vec<String>,
    worker: Option<Receiver<Msg>>,
    result: Option<Result<(), String>>,
    confirm_uninstall: bool,
}

impl Setup {
    fn new() -> Self {
        let d = default_options();
        Self {
            suite: d.suite.display().to_string(),
            selected: [true; 3],
            build: true,
            clone_missing: false,
            shortcuts: true,
            log: vec!["Pronto. Escolha os apps e clique em Instalar / Atualizar.".into()],
            worker: None,
            result: None,
            confirm_uninstall: false,
        }
    }

    fn options(&self) -> Options {
        Options {
            suite: PathBuf::from(self.suite.trim()),
            apps: integrate::ALL.into_iter().zip(self.selected).filter(|(_, on)| *on).map(|(a, _)| a).collect(),
            build: self.build,
            release: true,
            clone_missing: self.clone_missing,
            shortcuts: self.shortcuts,
        }
    }

    fn start(&mut self, ctx: &egui::Context, uninstall: bool) {
        let opts = self.options();
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        self.log.clear();
        self.result = None;
        std::thread::spawn(move || {
            let send = |s: String| {
                let _ = tx.send(Msg::Line(s));
                ctx.request_repaint();
            };
            let r = if uninstall { ops::uninstall(&opts, &send) } else { ops::install(&opts, &send) };
            let _ = tx.send(Msg::Done(r));
            ctx.request_repaint();
        });
        self.worker = Some(rx);
    }

    fn poll(&mut self) {
        let Some(rx) = &self.worker else { return };
        let mut finished = None;
        for m in rx.try_iter() {
            match m {
                Msg::Line(l) => self.log.push(l),
                Msg::Done(r) => finished = Some(r),
            }
        }
        if let Some(r) = finished {
            self.log.push(match &r {
                Ok(()) => "Concluído.".into(),
                Err(_) => "Terminou com erros (veja acima).".into(),
            });
            self.result = Some(r);
            self.worker = None;
        }
        if self.log.len() > 5000 {
            self.log.drain(..self.log.len() - 5000);
        }
    }
}

impl eframe::App for Setup {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.poll();
        let ctx = ui.ctx().clone();
        let busy = self.worker.is_some();
        let accent = Color32::from_rgb(0xB0, 0x52, 0x30);
        egui::CentralPanel::default().show(ui, |ui| {
            ui.horizontal(|ui| {
                sparkle(ui, 30.0, accent);
                ui.vertical(|ui| {
                    ui.label(RichText::new("Crafting Claude Add-on").size(20.0).strong());
                    ui.label(RichText::new("Painel Claude Assistant para WordCraft, GridCraft e DeckCraft").weak());
                });
            });
            ui.separator();

            ui.label(RichText::new("Pasta da suíte (contém wordcraft, gridcraft, deckcraft)").strong());
            ui.horizontal(|ui| {
                ui.add_enabled(!busy, egui::TextEdit::singleline(&mut self.suite).desired_width(ui.available_width() - 90.0));
                if ui.add_enabled(!busy, egui::Button::new("Detectar")).clicked() {
                    if let Some(p) = ops::detect_suite() {
                        self.suite = p.display().to_string();
                    }
                }
            });
            ui.add_space(6.0);
            ui.label(RichText::new("Selecionar apps").strong());
            ui.horizontal(|ui| {
                for (i, app) in integrate::ALL.into_iter().enumerate() {
                    let repo = PathBuf::from(self.suite.trim()).join(app.id());
                    let status = if !integrate::is_repo(&repo, app) {
                        ("não encontrado", Color32::GRAY)
                    } else if integrate::is_integrated(&repo, app) {
                        ("instalado", Color32::from_rgb(0x2E, 0x8B, 0x57))
                    } else {
                        ("sem painel", Color32::GRAY)
                    };
                    ui.vertical(|ui| {
                        ui.add_enabled(!busy, egui::Checkbox::new(&mut self.selected[i], app.title()));
                        ui.label(RichText::new(status.0).small().color(status.1));
                    });
                    ui.add_space(18.0);
                }
            });
            ui.add_space(6.0);
            ui.add_enabled(!busy, egui::Checkbox::new(&mut self.build, "Compilar os apps depois de alterar (cargo build --release)"));
            ui.add_enabled(!busy, egui::Checkbox::new(&mut self.shortcuts, "Criar atalhos na Área de Trabalho"));
            ui.add_enabled(!busy, egui::Checkbox::new(&mut self.clone_missing, "Baixar (git clone) os repositórios que faltarem"));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let any = self.selected.iter().any(|s| *s);
                if ui.add_enabled(!busy && any, egui::Button::new(RichText::new("Instalar / Atualizar").strong()).min_size(egui::vec2(160.0, 30.0))).clicked() {
                    self.start(&ctx, false);
                }
                if ui.add_enabled(!busy && any, egui::Button::new("Desinstalar").min_size(egui::vec2(120.0, 30.0))).clicked() {
                    self.confirm_uninstall = true;
                }
                if busy {
                    ui.spinner();
                    ui.label("Trabalhando…");
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("Abrir backups").clicked() {
                        let dir = ops::data_dir().join("backups");
                        let _ = std::fs::create_dir_all(&dir);
                        let opener = if cfg!(windows) { "explorer" } else { "xdg-open" };
                        let _ = std::process::Command::new(opener).arg(dir).spawn();
                    }
                });
            });
            ui.add_space(4.0);
            ui.label(RichText::new(format!("Backups em {}", ops::data_dir().join("backups").display())).small().weak());
            ui.separator();
            egui::ScrollArea::vertical().stick_to_bottom(true).auto_shrink([false, false]).show(ui, |ui| {
                for l in &self.log {
                    let color = if l.contains("ERRO") || l.contains("erros") { ui.visuals().error_fg_color } else { ui.visuals().text_color() };
                    ui.label(RichText::new(l).monospace().size(11.5).color(color));
                }
            });
        });
        if self.confirm_uninstall {
            egui::Window::new("Desinstalar o painel?").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO).show(&ctx, |ui| {
                ui.label("Os arquivos originais serão restaurados a partir do backup feito na primeira instalação.");
                ui.horizontal(|ui| {
                    if ui.button("Desinstalar").clicked() {
                        self.confirm_uninstall = false;
                        self.start(&ctx, true);
                    }
                    if ui.button("Cancelar").clicked() {
                        self.confirm_uninstall = false;
                    }
                });
            });
        }
    }
}

/// The add-on's mark, drawn (the default font has no ✦).
fn sparkle(ui: &mut egui::Ui, size: f32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
    let c = rect.center();
    let (tip, waist) = (size * 0.46, size * 0.13);
    let at = |angle: f32, r: f32| c + egui::vec2(angle.cos(), angle.sin()) * r;
    for i in 0..4 {
        let a = i as f32 * std::f32::consts::FRAC_PI_2;
        let half = std::f32::consts::FRAC_PI_4;
        let kite = vec![c, at(a - half, waist), at(a, tip), at(a + half, waist)];
        ui.painter().add(egui::Shape::convex_polygon(kite, color, egui::Stroke::NONE));
    }
}
