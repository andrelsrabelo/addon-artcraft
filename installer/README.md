# installer/

`CraftingClaudeAddon-Setup` (`.exe` no Windows): um executável único, com interface gráfica (egui), que instala,
atualiza ou remove os add-ons nos clones locais dos apps. As fontes dos add-ons vão embutidas no
`.exe` (`include_str!`), então ele não precisa deste repositório ao lado.

```
src/main.rs        janela (e modo --cli)
src/integrate.rs   fontes embutidas e edições ancoradas por app
src/ops.rs         detecção, backup, aplicação, build, atalhos, desinstalação
scripts/           build no Windows (MSVC) e build cruzado a partir do Linux
packaging/linux/   tar.gz, .deb, .rpm e AppImage (package.sh, nfpm.yaml, .desktop, ícone)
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
  7. cria o atalho "<App> + Claude": na Área de Trabalho no Windows, e no menu de aplicativos no
     Linux (`~/.local/share/applications/craft-claude-<app>.desktop`, removido ao desinstalar).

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

## Plataformas

As mesmas em que o ArtCraft publica os apps (verificado em `packaging/linux/package.sh` e
`docs/releasing.md` dos repositórios storytold):

| Plataforma | Arquivos | Compilado em | Roda em |
|---|---|---|---|
| Windows x86_64 | `.exe` | `windows-latest` (MSVC) | Windows 10/11 |
| Linux x86_64 | `.tar.gz`, `.deb`, `.rpm`, `.AppImage` | `ubuntu-22.04` | glibc 2.35 ou mais nova: Ubuntu 22.04+, Debian 12+, Fedora, RHEL/Rocky/Alma 10, openSUSE, Arch |
| Linux aarch64 | `.tar.gz`, `.deb`, `.rpm`, `.AppImage` | `ubuntu-22.04-arm` | idem, em ARM64 |
| Linux riscv64 | `.tar.gz` | `ubuntu-24.04` (compilação cruzada) | glibc 2.39 ou mais nova |

Sem Flatpak: o instalador precisa rodar `cargo` e `git` e alterar clones na pasta do usuário, o
que a sandbox do Flatpak impede. Sem pacote próprio do Arch: o `.tar.gz` e o AppImage servem.

## Gerar

- Linux: `installer/packaging/linux/package.sh` (formatos com `--formats "tar deb rpm appimage"`;
  `.deb`/`.rpm` precisam do `nfpm` no PATH e o AppImage do `appimagetool`).

- Windows: `installer\scripts\build-windows.ps1`
- `.exe` a partir do Linux: `installer/scripts/build-windows-cross.sh`

O resultado vai para `dist/`, que o Git ignora.

## Release

O workflow `.github/workflows/installer.yml` compila todas as plataformas acima a cada PR e em
execução manual (artefatos `CraftingClaudeAddon-Setup-<plataforma>`), testando no Linux o
binário do `.tar.gz`, o `.deb` instalado com apt e o AppImage. Ao publicar uma release no GitHub
(Releases > Draft a new release, com uma tag como `v0.1.0`), ele anexa
todos os pacotes e seus `.sha256` a essa release.

## Requisitos na máquina do usuário

O instalador recompila os apps, então precisa de Rust 1.95 ou mais novo (https://rustup.rs) e de
Git. No Windows, também do Visual Studio Build Tools com C++. No Linux, de um compilador C e do
`pkg-config` (Ubuntu/Debian: `sudo apt install build-essential pkg-config`); o DeckCraft também
pede os cabeçalhos do ALSA (`libasound2-dev`; Fedora: `alsa-lib-devel`). A primeira compilação de cada app leva bastante tempo (pode passar de
10 minutos por app).
