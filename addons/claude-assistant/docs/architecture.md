# Arquitetura do claude-assistant

```
 app (WordCraft/GridCraft/DeckCraft)                  processos filhos
 ┌──────────────────────────────────┐
 │ ui::show(ui, AppKind, &mut Host) │  spawn   ┌─────────────────────────────┐
 │   chat, ações rápidas ───────────┼─────────▶│ claude -p --output-format   │
 │                                  │  stdin:  │   stream-json --tools ""    │
 │   eventos ◀──────────────────────┼─stdout───│   --strict-mcp-config       │
 │                                  │          └──────────┬──────────────────┘
 │ core::channel (127.0.0.1:porta,  │                     │ MCP stdio
 │   token) ◀── JSON line ──────────┼──────┐   ┌──────────▼──────────────────┐
 │                                  │      └───│ <app>.exe --claude-mcp-bridge│
 │ Host::run(id, params)            │  TCP     │   core::bridge               │
 │   = app.run(...) (undo normal)   │          └─────────────────────────────┘
 └──────────────────────────────────┘
```

## Fluxo de uma mensagem

1. `ui::panel::send` abre o canal (`core::channel::Channel::start`) na primeira mensagem: um
   `TcpListener` em `127.0.0.1:0` e um token aleatório.
2. `core::claude::start` grava a configuração MCP num arquivo temporário (permissão 0600 em Unix)
   e inicia o `claude` CLI. O prompt vai pela entrada padrão. Na mensagem seguinte usa `--resume`
   com o `session_id` recebido.
3. O CLI inicia o servidor MCP: o próprio executável do app com `--claude-mcp-bridge <app>`.
   `maybe_run_bridge()` no início do `main` do app detecta isso e serve MCP sem abrir janela.
4. Cada chamada de ferramenta vira uma linha JSON com o token, enviada ao canal. O canal entrega
   o pedido à thread da UI e acorda o egui.
5. A cada quadro, `ui::show` atende os pedidos: `policy::check`, depois `Host::run`, que é o
   `app.run(id, params)` do app. A resposta volta pelo mesmo caminho.
6. As linhas `stream-json` do CLI viram mensagens na conversa.

## Ferramentas MCP

| Ferramenta | Faz |
|---|---|
| `get_document` | `document.inspect` do documento ativo |
| `list_commands` | comandos registrados, filtrados por `search`, já sem os bloqueados |
| `execute` | um comando, por id e parâmetros |
| `execute_batch` | vários comandos em ordem; para no primeiro erro e diz quantos já foram aplicados |

## Decisões

- **Execução na thread da UI.** Usar `app.run` em vez do canal `--control` dá o mesmo caminho dos
  botões: undo, diálogos e redesenho. Também funciona no WordCraft, cujo `mcp --connect` é
  recusado pelo próprio app.
- **Sem campos novos nas structs dos apps.** O estado do painel fica em
  `egui::Context::data` (`Arc<Mutex<State>>`), o que reduz as edições nos apps a poucas linhas.
- **Sem dependências novas.** O crate usa só `egui` e `serde_json`, herdados do workspace do app.
  Assim compila contra o fork de egui de cada app.
- **Confinamento.** O `claude` roda sem ferramentas próprias (`--tools ""`), só com o servidor
  deste add-on (`--strict-mcp-config`), e a política recusa comandos de arquivo e de código.
  `ANTHROPIC_API_KEY` é removida do ambiente do filho para que ele use o login do CLI.
