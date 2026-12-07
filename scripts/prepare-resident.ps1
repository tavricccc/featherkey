#Requires -Version 7
param([Parameter(Mandatory)][string]$CorePath)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$engine = Join-Path $CorePath 'src/engine.rs'
$content = Get-Content $engine -Raw
foreach ($contract in @('pub fn new_with_personal(', 'pub fn load_lm(', 'pub fn load_tinylm(', 'pub fn load_colloquial(')) {
    if ([regex]::Matches($content,[regex]::Escape($contract)).Count -ne 1) { throw "Resident contract changed: $contract" }
}
$content = $content.Replace('pub fn new_with_personal(', 'fn new_with_personal_uncached(').Replace('pub fn load_lm(', 'fn load_lm_uncached(').Replace('pub fn load_tinylm(', 'fn load_tinylm_uncached(').Replace('pub fn load_colloquial(', 'fn load_colloquial_uncached(')
$install = '    fn install_lm(&mut self, lm: Arc<Lm>, shared: Option<&Shared>) -> Result<(), EngineError> {'
$attach = '                if let Err(e) = attach_predidx(&view, &core, dir, &lm) {'
$dataDir = '    data_dir: Option<PathBuf>,'
$dataDirInit = '            data_dir: None,'
foreach ($contract in @($install,$attach,$dataDir,$dataDirInit)) {
    if ([regex]::Matches($content,[regex]::Escape($contract)).Count -ne 1) { throw "Prediction index contract changed: $contract" }
}
$content = $content.Replace($dataDir, "$dataDir`n    windows_personal_lexicon: bool,").Replace($dataDirInit, "$dataDirInit`n            windows_personal_lexicon: false,")
$content = $content.Replace($install, @'
    fn install_lm(&mut self, lm: Arc<Lm>, shared: Option<&Shared>) -> Result<(), EngineError> {
        self.install_lm_with_index(lm, shared, None)
    }

    fn install_lm_with_index(&mut self, lm: Arc<Lm>, shared: Option<&Shared>, index_dir: Option<&Path>) -> Result<(), EngineError> {
'@.TrimEnd())
$content = $content.Replace($attach, @'
                // A personal core has different word IDs and scores; build its index in memory.
                let mapped = if !self.windows_personal_lexicon {
                    attach_predidx(&view, &core, index_dir.unwrap_or(dir), &lm)
                } else { Ok(()) };
                if let Err(e) = mapped {
'@.TrimEnd())
$content += "`n" + (Get-Content "$root/platform/resident_windows.rs" -Raw)
Set-Content $engine $content -Encoding utf8NoBOM
Add-Content (Join-Path $CorePath 'src/ffi.rs') @'

#[no_mangle]
pub extern "C" fn shanjie_windows_resource_loads(model: u32) -> u64 {
    crate::engine::windows_resource_loads(model != 0)
}
'@
Add-Content $engine @'

pub fn windows_resource_loads(model: bool) -> u64 {
    if model { WINDOWS_MODEL_LOADS.load(Ordering::Relaxed) } else { WINDOWS_LEX_LOADS.load(Ordering::Relaxed) }
}
'@
