# shared/

Destino dos módulos reutilizáveis por mais de um add-on, como crates Rust próprios
(por exemplo `shared/craft-addon-core`).

Ainda está vazio de propósito. O instalador copia hoje um único crate para dentro de cada app, e
só existe um add-on. Os candidatos a vir para cá quando o segundo add-on precisar deles estão em
`addons/claude-assistant/src/core/`:

- `channel.rs`: canal loopback autenticado por token entre um processo auxiliar e a UI do app.
- `random.rs`: geração de token sem dependências extras.
- O enquadramento MCP stdio de `bridge.rs` (initialize, tools/list, tools/call).
- `claude.rs`: execução do `claude` CLI com `--output-format stream-json`.
- `policy.rs`: bloqueio de comandos que tocam arquivos ou executam código.

Ao mover um módulo para cá, o instalador também precisa copiar o crate compartilhado para
`crates/` do app e acrescentá-lo ao `[workspace.dependencies]` (veja `installer/src/integrate.rs`).
