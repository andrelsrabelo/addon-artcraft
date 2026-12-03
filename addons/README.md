# addons/

Cada subpasta é um add-on independente: um crate Rust (`Cargo.toml` + `src/`), um `README.md`
e uma pasta `docs/`. O workspace da raiz inclui `addons/*` automaticamente.

| Add-on | Apps | Estado |
|---|---|---|
| [`claude-assistant`](claude-assistant/) | WordCraft, GridCraft, DeckCraft | primeira versão |

Para criar outro, siga [`docs/creating-an-addon.md`](../docs/creating-an-addon.md).
