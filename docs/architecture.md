# Arquitetura dos add-ons ArtCraft

## O que os três apps têm em comum

Verificado nos repositórios oficiais (commits em `addons/claude-assistant/docs/integration.md`):

- Rust puro, interface em egui 0.37 (fork `storytold/egui`) sobre o framework `craft` de
  `storytold/craft-libs`. Não há `package.json`, webview nem frontend JS. O `AGENTS.md` de cada
  app proíbe JS/TS, Tauri, Electron e webview.
- Mesmo desenho em camadas: `crates/engine` (sessão, undo, registro de comandos em
  `crates/engine/src/cmd/*`), `crates/mcp`, `crates/ui-egui`, e os binários em `apps/<app>`,
  `apps/<app>-cli` e `apps/<app>-web`.
- Todo recurso é um comando registrado (`id`, `label`, `params`, `run`). A UI chama
  `app.run(id, params) -> Result<Value, String>`, e o comando `document.inspect` existe nos três.
- `<app>-cli mcp` serve MCP sobre uma sessão sem janela. O modo que se liga ao app aberto
  (`--connect`) existe no GridCraft e no DeckCraft, e é recusado no WordCraft.

## Como um add-on entra num app

Um add-on é um crate Rust que:

1. depende só do que o workspace do app já oferece (`egui`, `serde_json`...), com `workspace = true`;
2. expõe uma função chamada uma vez por quadro, que recebe o `egui::Ui` e um `Host` (o
   adaptador do app);
3. guarda o próprio estado em `egui::Context::data`, sem exigir campos novos nas structs do app.

O instalador copia o crate para `crates/<nome>/` do clone local, faz edições ancoradas
(dependência, chamada no layout, adaptador `Host`), guarda backup de tudo o que muda e recompila.

## Por que não um plugin carregado em tempo de execução

Os apps não têm API de plugins nem carregamento dinâmico. A forma suportada de estender o
comportamento é o código-fonte. Por isso o instalador trabalha sobre clones e recompila.
Consequência: uma atualização grande dos apps pode mover as âncoras, e o add-on precisa ser
ajustado e testado contra a nova versão.
