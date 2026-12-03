#!/usr/bin/env bash
# Cross-compiles CraftingClaudeAddon-Setup.exe from Linux (GNU target, MinGW-w64 linker).
#   rustup target add x86_64-pc-windows-gnu
#   sudo apt-get install gcc-mingw-w64-x86-64
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$root"
cargo test --workspace
cargo build --release --target x86_64-pc-windows-gnu -p crafting-claude-addon-setup
mkdir -p dist
cp target/x86_64-pc-windows-gnu/release/CraftingClaudeAddon-Setup.exe dist/
echo "OK: $root/dist/CraftingClaudeAddon-Setup.exe"
