#Requires -Version 7
param([Parameter(Mandatory)][string]$CorePath)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
# Upstream maps the model files read-only on Windows too (core/src/mmap.rs); add the two data image builders.
Copy-Item "$root/platform/map_lexicon.rs" "$CorePath/src/map_lexicon.rs" -Force
Add-Content "$CorePath/Cargo.toml" "`n[[bin]]`nname = `"map-lexicon`"`npath = `"src/map_lexicon.rs`"`n"
Copy-Item "$root/platform/map_predidx.rs" "$CorePath/src/map_predidx.rs" -Force
Add-Content "$CorePath/Cargo.toml" "`n[[bin]]`nname = `"map-predidx`"`npath = `"src/map_predidx.rs`"`n"
