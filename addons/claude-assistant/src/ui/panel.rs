//! The panel itself: a collapsed tab on the right edge, or the open assistant with the document
//! context line, quick actions for the current app, the conversation and the message box.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use egui::{Align, Color32, Key, Layout, RichText, ScrollArea, TextEdit, Ui};
use serde_json::{Value, json};

use super::actions::quick_actions;
use crate::core::channel::{Channel, Request};
use crate::core::claude::{self, Event, Turn};
use crate::core::policy;
use crate::{AppKind, Host};

#[derive(Clone)]
enum Who {
    User,
    Claude,
    Tool { error: bool },
    Notice,
}

#[derive(Clone)]
struct Msg {
    who: Who,
    text: String,
}

#[derive(Default)]
struct State {
    open: bool,
    input: String,
    messages: Vec<Msg>,
    turn: Option<Turn>,
    session: Option<String>,
    channel: Option<Channel>,
    context: Option<String>,
    context_stale: bool,
    edits: usize,
}

type Shared = Arc<Mutex<State>>;

fn state(ctx: &egui::Context) -> Shared {
    ctx.data_mut(|d| d.get_temp_mut_or_insert_with(egui::Id::unique("craft_claude_panel"), || Arc::new(Mutex::new(State { context_stale: true, ..State::default() }))).clone())
}

/// Draws the assistant on the right edge of `ui` and serves the bridge's pending requests. Call it
/// once per frame, before the app's central area, so the panel takes its width first.
pub fn show(ui: &mut Ui, kind: AppKind, host: &mut dyn Host) {
    let ctx = ui.ctx().clone();
    let shared = state(&ctx);
    let Ok(mut st) = shared.lock() else { return };
    serve(&mut st, host);
    poll(&mut st);
    if st.turn.is_some() {
        ctx.request_repaint_after(Duration::from_millis(150));
    }
    if !st.open {
        egui::Panel::right("claude_assistant_tab").resizable(false).default_size(34.0).frame(egui::Frame::NONE.fill(ui.visuals().panel_fill).inner_margin(4)).show(ui, |ui| {
            ui.add_space(6.0);
            let color = accent(ui);
            let b = sparkle(ui, 22.0, color).on_hover_text("Claude Assistant (abrir)");
            if b.clicked() {
                st.open = true;
                st.context_stale = true;
            }
        });
        return;
    }
    if st.context_stale && st.turn.is_none() {
        st.context = Some(summarize(kind, host.run("document.inspect", json!({}))));
        st.context_stale = false;
    }
    let max = (ui.available_width() / 2.0).max(320.0);
    egui::Panel::right("claude_assistant").default_size(360.0).max_size(max).resizable(true).frame(egui::Frame::NONE.fill(ui.visuals().panel_fill).inner_margin(10)).show(ui, |ui| {
        body(ui, kind, &mut st);
    });
}

fn accent(ui: &Ui) -> Color32 {
    if ui.visuals().dark_mode { Color32::from_rgb(0xE0, 0x8A, 0x6A) } else { Color32::from_rgb(0xB0, 0x52, 0x30) }
}

/// The assistant's mark, drawn rather than taken from a font (the apps' fonts may not have ✦).
fn sparkle(ui: &mut Ui, size: f32, color: Color32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::click());
    let c = rect.center();
    let (tip, waist) = (size * 0.46, size * 0.13);
    let at = |angle: f32, r: f32| c + egui::vec2(angle.cos(), angle.sin()) * r;
    for i in 0..4 {
        let a = i as f32 * std::f32::consts::FRAC_PI_2;
        let half = std::f32::consts::FRAC_PI_4;
        let kite = vec![c, at(a - half, waist), at(a, tip), at(a + half, waist)];
        ui.painter().add(egui::Shape::convex_polygon(kite, color, egui::Stroke::NONE));
    }
    resp
}

fn body(ui: &mut Ui, kind: AppKind, st: &mut State) {
    let ctx = ui.ctx().clone();
    ui.horizontal(|ui| {
        let color = accent(ui);
        sparkle(ui, 16.0, color);
        ui.label(RichText::new("Claude Assistant").strong().size(15.0));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.small_button("✕").on_hover_text("Recolher painel").clicked() {
                st.open = false;
            }
            if ui.small_button("Nova conversa").on_hover_text("Esquece o histórico desta conversa").clicked() && st.turn.is_none() {
                st.messages.clear();
                st.session = None;
                st.context_stale = true;
            }
        });
    });
    ui.label(RichText::new(format!("{} · {}", kind.name(), st.context.as_deref().unwrap_or("sem documento"))).small().weak());
    ui.separator();

    // Quick actions for this app.
    ui.label(RichText::new("Ações rápidas").small().strong());
    let mut quick: Option<&str> = None;
    ui.horizontal_wrapped(|ui| {
        for (label, prompt) in quick_actions(kind) {
            if ui.add_enabled(st.turn.is_none(), egui::Button::new(*label).small()).on_hover_text(*prompt).clicked() {
                quick = Some(prompt);
            }
        }
    });
    if let Some(p) = quick {
        send(st, kind, p.to_string(), &ctx);
    }
    ui.separator();

    // The composer sits at the bottom; the conversation fills what is left.
    let composer_h = 110.0;
    let convo_h = (ui.available_height() - composer_h).max(80.0);
    ScrollArea::vertical().max_height(convo_h).auto_shrink([false, false]).stick_to_bottom(true).show(ui, |ui| {
        if st.messages.is_empty() {
            ui.label(RichText::new(format!("Peça para ler, explicar ou editar a {} aberta. As alterações entram no Desfazer (Ctrl+Z).", kind.noun())).weak().italics());
        }
        for m in &st.messages {
            bubble(ui, m);
        }
        if st.turn.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new("Claude está trabalhando…").weak());
            });
        }
    });
    ui.separator();
    let busy = st.turn.is_some();
    let edit = ui.add_enabled(!busy, TextEdit::multiline(&mut st.input).desired_rows(3).desired_width(f32::INFINITY).hint_text("Mensagem para o Claude (Ctrl+Enter envia)"));
    let ctrl_enter = edit.has_focus() && ui.input(|i| i.key_pressed(Key::Enter) && i.modifiers.command);
    ui.horizontal(|ui| {
        if busy {
            if ui.button("Parar").clicked() {
                if let Some(t) = st.turn.as_mut() {
                    t.cancel();
                }
                st.turn = None;
                st.messages.push(Msg { who: Who::Notice, text: "Interrompido.".into() });
                st.context_stale = true;
            }
        } else {
            let can = !st.input.trim().is_empty();
            if (ui.add_enabled(can, egui::Button::new("Enviar")).clicked() || ctrl_enter) && can {
                let text = std::mem::take(&mut st.input).trim().to_string();
                send(st, kind, text, &ctx);
            }
        }
        if st.edits > 0 {
            ui.label(RichText::new(format!("{} edição(ões) aplicada(s)", st.edits)).small().weak());
        }
    });
}

fn bubble(ui: &mut Ui, m: &Msg) {
    let v = ui.visuals().clone();
    let (fill, label) = match m.who {
        Who::User => (v.extreme_bg_color, "Você"),
        Who::Claude => (v.faint_bg_color, "Claude"),
        Who::Tool { error: false } => (Color32::TRANSPARENT, "ferramenta"),
        Who::Tool { error: true } => (Color32::TRANSPARENT, "ferramenta (erro)"),
        Who::Notice => (Color32::TRANSPARENT, "aviso"),
    };
    egui::Frame::NONE.fill(fill).corner_radius(6.0).inner_margin(8.0).stroke(egui::Stroke::new(1.0, v.widgets.noninteractive.bg_stroke.color)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new(label).small().strong());
        match m.who {
            Who::Tool { error } => {
                let mut t = RichText::new(&m.text).small().monospace();
                if error {
                    t = t.color(v.error_fg_color);
                }
                ui.label(t);
            }
            Who::Notice => {
                ui.label(RichText::new(&m.text).color(v.warn_fg_color));
            }
            _ => {
                ui.label(&m.text);
            }
        }
    });
    ui.add_space(4.0);
}

fn send(st: &mut State, kind: AppKind, text: String, ctx: &egui::Context) {
    if st.channel.is_none() {
        match Channel::start(ctx.clone()) {
            Ok(c) => st.channel = Some(c),
            Err(e) => {
                st.messages.push(Msg { who: Who::Notice, text: format!("Não foi possível abrir o canal local: {e}") });
                return;
            }
        }
    }
    let Some(ch) = st.channel.as_ref() else { return };
    st.messages.push(Msg { who: Who::User, text: text.clone() });
    match claude::start(claude::Start { kind, prompt: &text, resume: st.session.as_deref(), addr: &ch.addr, token: &ch.token, wake: ctx.clone() }) {
        Ok(t) => st.turn = Some(t),
        Err(e) => st.messages.push(Msg { who: Who::Notice, text: e }),
    }
}

/// Moves the CLI's streamed events into the conversation.
fn poll(st: &mut State) {
    let Some(turn) = st.turn.as_mut() else { return };
    let mut done = false;
    let events: Vec<Event> = turn.events.try_iter().collect();
    for e in events {
        match e {
            Event::Session(id) => st.session = Some(id),
            Event::Text(t) if !t.trim().is_empty() => st.messages.push(Msg { who: Who::Claude, text: t }),
            Event::Text(_) => {}
            Event::Tool { name, input } => st.messages.push(Msg { who: Who::Tool { error: false }, text: format!("{name} {}", short(&input, 160)) }),
            Event::ToolResult { error: true, text } => st.messages.push(Msg { who: Who::Tool { error: true }, text: short(&text, 400) }),
            Event::ToolResult { .. } => {}
            Event::Done { error } => {
                if let Some(e) = error {
                    // The CLI often sends its final error both as text and as the result: show it once.
                    if st.messages.last().is_some_and(|m| matches!(m.who, Who::Claude) && m.text.trim() == e.trim()) {
                        st.messages.pop();
                    }
                    st.messages.push(Msg { who: Who::Notice, text: e });
                }
                done = true;
            }
        }
    }
    if done {
        st.turn = None;
        st.context_stale = true;
    }
}

/// Answers the bridge's requests on the UI thread.
fn serve(st: &mut State, host: &mut dyn Host) {
    let Some(ch) = st.channel.as_ref() else { return };
    let requests: Vec<Request> = ch.drain();
    for r in requests {
        let result = match r.method.as_str() {
            "inspect" => host.run("document.inspect", json!({})),
            "commands" => Ok(filter_commands(host.commands(), &r.params)),
            "execute" => {
                let id = r.params["command"].as_str().unwrap_or("").to_string();
                let params = r.params.get("params").cloned().filter(|v| !v.is_null()).unwrap_or(json!({}));
                if id.is_empty() {
                    Err("missing `command`".to_string())
                } else {
                    policy::check(&id, &params).and_then(|()| host.run(&id, params)).inspect(|_| st.edits += 1)
                }
            }
            other => Err(format!("unknown request `{other}`")),
        };
        r.answer(result);
    }
}

fn filter_commands(all: Value, params: &Value) -> Value {
    let search = params["search"].as_str().map(str::to_lowercase);
    let limit = params["limit"].as_u64().unwrap_or(150) as usize;
    let list = all.as_array().cloned().unwrap_or_default();
    let total = list.len();
    let picked: Vec<Value> = list
        .into_iter()
        .filter(|c| {
            let id = c["id"].as_str().unwrap_or("");
            policy::check(id, &json!({})).is_ok()
                && search.as_ref().is_none_or(|s| id.to_lowercase().contains(s) || c["label"].as_str().unwrap_or("").to_lowercase().contains(s))
        })
        .map(|c| json!({"id": c["id"], "label": c["label"], "params": c["params"]}))
        .take(limit)
        .collect();
    json!({"total": total, "shown": picked.len(), "commands": picked})
}

/// A one-line description of the open document from whatever `document.inspect` reports.
fn summarize(kind: AppKind, r: Result<Value, String>) -> String {
    let Ok(v) = r else { return "sem documento aberto".into() };
    let mut parts = Vec::new();
    for key in ["name", "title", "file", "path"] {
        if let Some(s) = v[key].as_str().filter(|s| !s.is_empty()) {
            let s = s.rsplit(['/', '\\']).next().unwrap_or(s);
            parts.push(s.to_string());
            break;
        }
    }
    let counts: &[(&str, &str)] = match kind {
        AppKind::Word => &[("pages", "páginas"), ("words", "palavras"), ("paragraphs", "parágrafos")],
        AppKind::Deck => &[("slides", "slides"), ("current", "slide atual")],
        AppKind::Grid => &[("sheets", "planilhas"), ("selection", "seleção")],
    };
    for (key, word) in counts {
        match &v[*key] {
            Value::Number(n) => parts.push(format!("{n} {word}")),
            Value::Array(a) => parts.push(format!("{} {word}", a.len())),
            Value::String(s) if !s.is_empty() => parts.push(format!("{word}: {s}")),
            _ => {}
        }
    }
    if parts.is_empty() { format!("{} aberta", kind.noun()) } else { parts.join(" · ") }
}

fn short(s: &str, n: usize) -> String {
    if s.chars().count() <= n { s.to_string() } else { format!("{}…", s.chars().take(n).collect::<String>()) }
}
