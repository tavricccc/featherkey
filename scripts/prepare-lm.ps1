#Requires -Version 7
param([Parameter(Mandatory)][string]$CorePath)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
# Upstream maps the model files read-only on Windows too (core/src/mmap.rs); add the data image builders.
Copy-Item "$root/platform/map_lexicon.rs" "$CorePath/src/map_lexicon.rs" -Force
Add-Content "$CorePath/Cargo.toml" "`n[[bin]]`nname = `"map-lexicon`"`npath = `"src/map_lexicon.rs`"`n"
Copy-Item "$root/platform/map_predidx.rs" "$CorePath/src/map_predidx.rs" -Force
Add-Content "$CorePath/Cargo.toml" "`n[[bin]]`nname = `"map-predidx`"`npath = `"src/map_predidx.rs`"`n"
Copy-Item "$root/platform/map_english.rs" "$CorePath/src/map_english.rs" -Force
Add-Content "$CorePath/Cargo.toml" "`n[[bin]]`nname = `"map-english`"`npath = `"src/map_english.rs`"`n"
# Mapped files keep their handle open. Without delete sharing an update could not rename or replace them while the core runs.
$mmap = "$CorePath/src/mmap.rs"
$source = [IO.File]::ReadAllText($mmap).Replace("`r`n", "`n")
$shareImport = 'use windows_sys::Win32::Storage::FileSystem::{GetFileType, FILE_SHARE_READ, FILE_TYPE_DISK};'
$shareOpen = '.share_mode(FILE_SHARE_READ).open(path)'
foreach ($anchor in $shareImport, $shareOpen) {
    if ($source.Split($anchor).Count -ne 2) { throw "Upstream mmap contract changed: $anchor" }
}
$source = $source.Replace($shareImport, 'use windows_sys::Win32::Storage::FileSystem::{GetFileType, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_TYPE_DISK};').Replace($shareOpen, '.share_mode(FILE_SHARE_READ | FILE_SHARE_DELETE).open(path)')
[IO.File]::WriteAllText($mmap, $source)
