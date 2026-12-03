# Integração em cada app

O instalador (`installer/src/integrate.rs`) faz estas mudanças num clone local. Cada uma se apoia
numa linha que existe nos commits testados. Se a linha sumir numa versão futura, a instalação para
antes de alterar qualquer arquivo e diz qual âncora faltou.

| Mudança | WordCraft | GridCraft | DeckCraft |
|---|---|---|---|
| Crate copiado para | `crates/claude-panel/` | idem | idem |
| `[workspace.dependencies]` | após `wordcraft-zotero` | após `gridcraft-math` | após `deckcraft-media` |
| Dependência em | `crates/ui-egui`, `apps/wordcraft` | `crates/ui-egui`, `apps/gridcraft` | `crates/ui-egui`, `apps/deckcraft` |
| Ponte no início de `main` | `apps/wordcraft/src/main.rs` | `apps/gridcraft/src/main.rs` | `apps/deckcraft/src/main.rs` |
| Chamada do painel | `crates/ui-egui/src/app/frame.rs`, antes de `panes::show` | `crates/ui-egui/src/app.rs`, antes de `pivot_pane::show` | `crates/ui-egui/src/app.rs`, início do `.body(...)` |
| Host criado | `crates/ui-egui/src/claude_host.rs` | idem | idem |

## Onde cada app renderiza a área de trabalho

- **WordCraft**: o shell do `craft` monta ribbon, status e corpo em `app/frame.rs`. O corpo chama
  `panes::show(app, ui, |..| canvas::show(app, ui))`. O painel entra antes, para pegar a borda direita.
- **GridCraft**: `SheetApp::ui` em `app.rs` desenha ribbon, barra de fórmulas, abas, painéis
  laterais e por fim o `CentralPanel` com `grid::show`.
- **DeckCraft**: `app.rs` usa o mesmo shell. O `.body` escolhe entre classificador, página de
  notas e editor (`panels::show_editor`).

## Commits testados

| App | Commit |
|---|---|
| wordcraft | `d885a9d9` |
| deckcraft | `577ada30` |
| gridcraft | `a4d025e7` |

`cargo check -p <app>` passou nos três com o add-on integrado (Linux, Rust 1.97).
