# claude-assistant

Painel lateral retrátil "Claude Assistant" para WordCraft, GridCraft e DeckCraft. O usuário
conversa com o Claude, e o Claude lê e edita o documento aberto (texto, células ou slides) com os
mesmos comandos dos botões da ribbon. Usa o `claude` CLI já autenticado na máquina, sem chave de API.

## Estrutura

```
src/
  lib.rs           AppKind, trait Host, show(), maybe_run_bridge()
  core/            sem UI
    bridge.rs      servidor MCP stdio que o `claude` CLI inicia (o próprio .exe do app)
    channel.rs     canal loopback ponte -> painel, com token por execução
    claude.rs      roda `claude -p --output-format stream-json` e converte a saída em eventos
    policy.rs      bloqueia comandos de arquivo, janela, macro e Python
    random.rs      token de 128 bits sem dependências
  ui/              egui
    panel.rs       aba recolhida, linha de contexto, conversa, caixa de mensagem
    actions.rs     ações rápidas por app
docs/
  architecture.md  fluxo completo e decisões
  integration.md   o que o instalador muda em cada app
```

## O que o usuário vê

- Um botão ✦ na borda direita. Clicado, abre o painel (redimensionável, até metade da janela).
- Linha de contexto com nome e contagens do documento, lidas de `document.inspect`.
- Cinco ações rápidas por app. Exemplos: "Revisar texto" (WordCraft), "Notas do orador"
  (DeckCraft), "Verificar fórmulas" (GridCraft).
- A conversa, com as chamadas de ferramenta e os erros visíveis. Ctrl+Enter envia, "Parar"
  interrompe e "Nova conversa" esquece o histórico.
- Toda edição entra no Desfazer (Ctrl+Z) do app.

## Requisitos

- Claude Code instalado e autenticado (rode `claude` uma vez num terminal). O painel procura
  `claude` no PATH e em `~/.local/bin` e `~/.claude/local` (Linux), ou `claude.exe`/`claude.cmd` no
  PATH, em `%USERPROFILE%\.local\bin` e em `%APPDATA%\npm` (Windows). A
  variável `CRAFT_CLAUDE_EXE` força um caminho.
- O app recompilado com o add-on, feito pelo [instalador](../../installer/).

## Limites conhecidos

- O Claude não abre, salva nem exporta arquivos, e não roda macros nem Python (ver `core/policy.rs`).
- Os comandos disponíveis são os do registro de cada app. Um recurso que o app não expõe como
  comando não está ao alcance do Claude.
- Um comando chamado sem os parâmetros que ele exige pode abrir o diálogo correspondente no app
  (comportamento do WordCraft).

## Testes

```bash
cargo test -p craft-claude-panel
```

Cobrem o parser do stream do CLI, a política de comandos e um caminho completo
ferramenta MCP -> canal -> app simulado, incluindo token inválido.
