#!/usr/bin/env bash
# Builds and packages CraftingClaudeAddon-Setup for Linux, in the formats and on the glibc floor
# the ArtCraft apps use (build on Ubuntu 22.04 for glibc >= 2.35; riscv64 on Ubuntu 24.04):
#
#   dist/CraftingClaudeAddon-Setup-<v>-linux-<arch>.tar.gz     any distro (bin/, share/)
#   dist/CraftingClaudeAddon-Setup-<v>-linux-<arch>.deb        Debian, Ubuntu, Mint, Pop!_OS...
#   dist/CraftingClaudeAddon-Setup-<v>-linux-<arch>.rpm        Fedora, openSUSE, RHEL...
#   dist/CraftingClaudeAddon-Setup-<v>-linux-<arch>.AppImage   any distro, single file
#
# Usage: package.sh [--formats "tar deb rpm appimage"] [--target <rust-target>] [--skip-build]
# Needs: cargo; nfpm on PATH for deb/rpm; appimagetool on PATH for the AppImage. The script does
# not download tools: CI installs them (.github/workflows/installer.yml).
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"
HERE="$ROOT/installer/packaging/linux"
FORMATS="tar deb rpm appimage"
TARGET=""
SKIP_BUILD=0
while [[ $# -gt 0 ]]; do
  case "$1" in
    --formats) FORMATS="$2"; shift 2 ;;
    --target) TARGET="$2"; shift 2 ;;
    --skip-build) SKIP_BUILD=1; shift ;;
    -h | --help) sed -n '2,13p' "$0"; exit 0 ;;
    *) echo "unknown argument: $1" >&2; exit 2 ;;
  esac
done

VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' "$ROOT/installer/Cargo.toml" | head -1)"
if [[ -n "$TARGET" ]]; then ARCH="${TARGET%%-*}"; else ARCH="$(uname -m)"; fi
case "$ARCH" in
  x86_64) DEB_ARCH=amd64; RPM_ARCH=x86_64 ;;
  aarch64 | arm64) ARCH=aarch64; DEB_ARCH=arm64; RPM_ARCH=aarch64 ;;
  riscv64 | riscv64gc) ARCH=riscv64; DEB_ARCH=riscv64; RPM_ARCH=riscv64 ;;
  *) echo "unsupported architecture $ARCH" >&2; exit 2 ;;
esac
NAME="CraftingClaudeAddon-Setup-$VERSION-linux-$ARCH"
DIST="$ROOT/dist"
mkdir -p "$DIST"

if [[ "$SKIP_BUILD" = 0 ]]; then
  (cd "$ROOT" && cargo build --release --locked -p crafting-claude-addon-setup ${TARGET:+--target "$TARGET"})
fi
BIN="$ROOT/target/${TARGET:+$TARGET/}release/CraftingClaudeAddon-Setup"
[[ -x "$BIN" ]] || { echo "missing $BIN" >&2; exit 1; }
if command -v objdump >/dev/null; then
  echo "newest glibc symbol needed: $(objdump -T "$BIN" | grep -o 'GLIBC_[0-9.]*' | sort -Vu | tail -1)"
fi

STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE" "$STAGE.AppDir" "$STAGE.nfpm.yaml"' EXIT
install -Dm755 "$BIN" "$STAGE/bin/CraftingClaudeAddon-Setup"
install -Dm644 "$HERE/craft-claude-addon-setup.desktop" "$STAGE/share/applications/craft-claude-addon-setup.desktop"
install -Dm644 "$HERE/craft-claude-addon-setup.svg" "$STAGE/share/icons/hicolor/scalable/apps/craft-claude-addon-setup.svg"
install -Dm644 "$ROOT/installer/README.md" "$STAGE/share/doc/crafting-claude-addon/README.md"

need() { command -v "$1" >/dev/null || { echo "error: $1 is not on PATH (needed for $2)" >&2; exit 1; }; }

for f in $FORMATS; do
  case "$f" in
    tar)
      tar -C "$STAGE" -czf "$DIST/$NAME.tar.gz" --transform "s,^\.,$NAME," .
      echo "wrote $DIST/$NAME.tar.gz" ;;
    deb | rpm)
      need nfpm "$f"
      sed "s|\${STAGE}|$STAGE|g" "$HERE/nfpm.yaml" > "$STAGE.nfpm.yaml"
      if [[ "$f" = deb ]]; then NFPM_ARCH=$DEB_ARCH; else NFPM_ARCH=$RPM_ARCH; fi
      VERSION="$VERSION" NFPM_ARCH="$NFPM_ARCH" nfpm package -f "$STAGE.nfpm.yaml" -p "$f" -t "$DIST/$NAME.$f" ;;
    appimage)
      need appimagetool AppImage
      APPDIR="$STAGE.AppDir"
      mkdir -p "$APPDIR/usr"
      cp -r "$STAGE/bin" "$STAGE/share" "$APPDIR/usr/"
      cp "$HERE/craft-claude-addon-setup.desktop" "$HERE/craft-claude-addon-setup.svg" "$APPDIR/"
      printf '#!/bin/sh\nHERE="$(dirname "$(readlink -f "$0")")"\nexec "$HERE/usr/bin/CraftingClaudeAddon-Setup" "$@"\n' > "$APPDIR/AppRun"
      chmod +x "$APPDIR/AppRun"
      ARCH="$ARCH" appimagetool --no-appstream "$APPDIR" "$DIST/$NAME.AppImage"
      echo "wrote $DIST/$NAME.AppImage" ;;
    *) echo "unknown format $f" >&2; exit 2 ;;
  esac
done
(cd "$DIST" && for f in "$NAME".*; do [[ "$f" == *.sha256 ]] || sha256sum "$f" > "$f.sha256"; done)
ls -la "$DIST"
