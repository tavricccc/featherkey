#Requires -Version 7
param([Parameter(Mandatory)][string]$CorePath)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
# Upstream maps the model files read-only on Windows too (core/src/mmap.rs); only the SJLX image builder is added.
Copy-Item "$root/platform/map_lexicon.rs" "$CorePath/src/map_lexicon.rs" -Force
Add-Content "$CorePath/Cargo.toml" "`n[[bin]]`nname = `"map-lexicon`"`npath = `"src/map_lexicon.rs`"`n"
