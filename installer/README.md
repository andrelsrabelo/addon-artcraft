# installer/

`CraftingClaudeAddon-Setup.exe`: um executável único, com interface gráfica (egui), que instala,
atualiza ou remove os add-ons nos clones locais dos apps. As fontes dos add-ons vão embutidas no
`.exe` (`include_str!`), então ele não precisa deste repositório ao lado.

```
src/main.rs        janela (e modo --cli)
src/integrate.rs   fontes embutidas e edições ancoradas por app
src/ops.rs         detecção, backup, aplicação, build, atalhos, desinstalação
scripts/           build no Windows (MSVC) e build cruzado a partir do Linux
```

## O que a janela faz

- **Pasta da suíte**: detectada automaticamente (pasta do `.exe` e acima, pasta atual,
  `%USERPROFILE%\crafting-suite`) ou digitada. Cada app aparece como "instalado", "sem painel"
  ou "não encontrado".
- **Selecionar apps**: WordCraft, GridCraft, DeckCraft.
- **Instalar / Atualizar**, em ordem:
  1. verifica `cargo`, `git` e `claude`;
  2. opcionalmente faz `git clone` do repositório oficial que faltar;
  3. confere todas as âncoras antes de mudar qualquer coisa;
  4. faz backup;
  5. copia o crate e aplica as edições (repetir não duplica nada);
  6. roda `cargo build --release -p <app> -p <app>-cli`;
  7. cria o atalho "<App> + Claude" na Área de Trabalho.

  Se a aplicação falhar no meio, os arquivos do backup daquela execução são restaurados.
- **Desinstalar**: restaura os arquivos do backup `original`, apaga os arquivos que o add-on
  criou e, se marcado, recompila.

## Backups

`%LOCALAPPDATA%\CraftingClaudeAddon\backups\<app>\` (Linux: `~/.local/share/crafting-claude-addon`;
`CRAFT_ADDON_HOME` muda o local). Cada execução cria uma pasta com timestamp, os arquivos e um
`manifest.tsv` que diz quais existiam. A primeira instalação num repositório limpo também vira
`original`, que é a usada pela desinstalação.

## Linha de comando

```bash
CraftingClaudeAddon-Setup --cli status   --suite C:\dev\crafting-suite
CraftingClaudeAddon-Setup --cli install  --suite C:\dev\crafting-suite --apps gridcraft,wordcraft
CraftingClaudeAddon-Setup --cli uninstall --suite C:\dev\crafting-suite --apps gridcraft --no-build
```

Opções: `--apps`, `--no-build`, `--debug` (build sem `--release`), `--clone`.

## Gerar o .exe

- Windows: `installer\scripts\build-windows.ps1`
- Linux: `installer/scripts/build-windows-cross.sh`

O resultado vai para `dist/`, que o Git ignora.

## Release

O workflow `.github/workflows/installer.yml` compila o `.exe` no Windows (MSVC) a cada PR e
em execução manual (artefato `CraftingClaudeAddon-Setup`). Ao publicar uma release no GitHub
(Releases > Draft a new release, com uma tag como `v0.1.0`), ele anexa
`CraftingClaudeAddon-Setup.exe` e o `.sha256` a essa release.

## Requisitos na máquina do usuário

O instalador recompila os apps, então precisa de Rust 1.95 ou mais novo e do Visual Studio Build
Tools com C++, além de Git. A primeira compilação de cada app leva bastante tempo (pode passar de
10 minutos por app).
