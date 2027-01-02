#Requires -Version 7
param([Parameter(Mandatory)][string]$CorePath)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$engine = Join-Path $CorePath 'src/engine.rs'
$content = Get-Content $engine -Raw
foreach ($contract in @('pub fn new_with_personal(', 'pub fn load_lm(', 'pub fn load_tinylm(', 'pub fn load_colloquial(', 'fn check_word_boost_rows(')) {
    if ([regex]::Matches($content,[regex]::Escape($contract)).Count -ne 1) { throw "Resident contract changed: $contract" }
}
$content = $content.Replace('pub fn new_with_personal(', 'fn new_with_personal_uncached(').Replace('pub fn load_lm(', 'fn load_lm_uncached(').Replace('pub fn load_tinylm(', 'fn load_tinylm_uncached(').Replace('pub fn load_colloquial(', 'fn load_colloquial_uncached(').Replace('fn check_word_boost_rows(', 'fn check_word_boost_rows_uncached(')
$install = '    fn install_lm(&mut self, lm: Arc<Lm>, shared: Option<&Shared>) -> Result<(), EngineError> {'
$attach = '            None => match load_capped_core_mode(&self.lex.core_view(), dir, &lm, Some(&demote), self.asset_mode) {'
$reading = '            None => capped.with_reading(load_reading_decode(&self.lex, dir).map_err(|_| EngineError::LoadFailed)?),'
$dataDir = '    data_dir: Option<PathBuf>,'
$dataDirInit = '            data_dir: None,'
foreach ($contract in @($install,$attach,$reading,$dataDir,$dataDirInit)) {
    if ([regex]::Matches($content,[regex]::Escape($contract)).Count -ne 1) { throw "Prediction index contract changed: $contract" }
}
$content = $content.Replace($dataDir, "$dataDir`n    windows_personal_lexicon: bool,`n    windows_resident: bool,").Replace($dataDirInit, "$dataDirInit`n            windows_personal_lexicon: false,`n            windows_resident: false,")
$content = $content.Replace($install, @'
    fn install_lm(&mut self, lm: Arc<Lm>, shared: Option<&Shared>) -> Result<(), EngineError> {
        self.install_lm_with_index(lm, shared, None)
    }

    fn install_lm_with_index(&mut self, lm: Arc<Lm>, shared: Option<&Shared>, index_dir: Option<&Path>) -> Result<(), EngineError> {
        let reading_ahead = shared.is_none().then(|| ReadingAhead::start(&self.lex, self.data_dir.as_deref()));
'@.TrimEnd())
$content = $content.Replace($reading, '            None => capped.with_reading(reading_ahead.unwrap_or(ReadingAhead(None)).finish(&self.lex, dir).map_err(|_| EngineError::LoadFailed)?),')
$content = $content.Replace($attach, '            None => match self.windows_load_capped_core(dir, index_dir, &lm, Some(&demote)) {')
$content += "`n" + (Get-Content "$root/platform/resident_predidx_windows.rs" -Raw)
$content += "`n" + (Get-Content "$root/platform/resident_files_windows.rs" -Raw)
$content += "`n" + (Get-Content "$root/platform/word_boost_windows.rs" -Raw)
$content += "`n" + (Get-Content "$root/platform/resident_windows.rs" -Raw)
$content += "`n" + (Get-Content "$root/platform/resident_tests_windows.rs" -Raw)
$content += "`n" + (Get-Content "$root/platform/resident_image_tests_windows.rs" -Raw)
$content += "`n" + (Get-Content "$root/platform/resident_rerank_windows.rs" -Raw)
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
