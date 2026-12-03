# Builds CraftingClaudeAddon-Setup.exe on Windows (MSVC toolchain).
# Requires Rust 1.95+ (https://rustup.rs) and Visual Studio Build Tools (C++ workload).
$ErrorActionPreference = 'Stop'
$root = Resolve-Path (Join-Path $PSScriptRoot '..\..')
Push-Location $root
try {
  cargo test --workspace
  cargo build --release -p crafting-claude-addon-setup
  $dist = Join-Path $root 'dist'
  New-Item -ItemType Directory -Force $dist | Out-Null
  Copy-Item (Join-Path $root 'target\release\CraftingClaudeAddon-Setup.exe') $dist -Force
  Write-Host "OK: $dist\CraftingClaudeAddon-Setup.exe"
} finally { Pop-Location }
