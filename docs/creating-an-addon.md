# Criar um novo add-on

1. **Pasta.** Crie `addons/<nome>/` com `Cargo.toml`, `src/`, `README.md` e `docs/`. O
   workspace da raiz pega `addons/*` sozinho.

2. **Dependências.** Use só crates que os três apps já declaram em `[workspace.dependencies]`,
   sempre com `workspace = true`. Uma dependência nova obrigaria a mexer no `Cargo.toml` de cada
   app e a passar pela política de licenças deles.

   ```toml
   [dependencies]
   egui = { workspace = true }
   serde_json = { workspace = true }
   ```

3. **Ponto de entrada.** Exponha `pub fn show(ui: &mut egui::Ui, kind: AppKind, host: &mut dyn Host)`.
   Para mudar o documento, chame comandos registrados via `Host::run`. Não acesse campos
   internos do app: assim o add-on vale para os três e respeita o undo.

4. **Estado.** Guarde em `ui.ctx().data_mut(...)` sob um `Id` próprio do add-on.

5. **Integração.** Acrescente ao `installer/src/integrate.rs` a lista de arquivos do crate e as
   âncoras de cada app. Reaproveite as do `claude-assistant` (mesma linha de layout) ou escolha
   outras. Âncoras precisam ser linhas estáveis e únicas.

6. **Código comum.** Se o novo add-on precisa de algo que está em
   `addons/claude-assistant/src/core/`, mova esse módulo para um crate em `shared/` em vez de
   copiar (veja `shared/README.md`).

7. **Verificação.** `cargo test` na raiz, depois `CraftingClaudeAddon-Setup --cli install
   --no-build --apps <app>` num clone e `cargo check -p <app>` nele.

## Convenções

- Texto visível em português, curto. Erros mostrados ao usuário dizem o que fazer.
- Nada de `unsafe` (`#![forbid(unsafe_code)]`), como nos apps.
- Recursos não suportados aparecem como erro, nunca como sucesso.
