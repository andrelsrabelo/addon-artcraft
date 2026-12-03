# addon-artcraft

Add-ons locais para a suíte ArtCraft: [WordCraft](https://github.com/storytold/wordcraft) (texto),
[GridCraft](https://github.com/storytold/gridcraft) (planilhas) e
[DeckCraft](https://github.com/storytold/deckcraft) (apresentações).

Os apps são Rust puro com interface egui. Um add-on aqui é um crate Rust que o instalador copia
para dentro de um clone local do app e liga ao código com edições pequenas e ancoradas. Depois o
instalador recompila o app. Nada é enviado aos repositórios oficiais.

| Pasta | Conteúdo |
|---|---|
| [`addons/`](addons/) | Um add-on por subpasta, cada um com seu crate, README e docs. |
| [`addons/claude-assistant/`](addons/claude-assistant/) | Painel lateral do Claude nos três editores. |
| [`shared/`](shared/) | Código reaproveitável entre add-ons (vazio por enquanto). |
| [`installer/`](installer/) | `CraftingClaudeAddon-Setup` para Windows e Linux (x86_64, aarch64, riscv64): instala, atualiza e desinstala, com backup. |
| [`docs/`](docs/) | Arquitetura geral e guia para criar um novo add-on. |

## Começo rápido

```bash
cargo test
```

Gerar o instalador (Windows `.exe`; Linux `.tar.gz`, `.deb`, `.rpm`, AppImage): veja [`installer/README.md`](installer/README.md).
