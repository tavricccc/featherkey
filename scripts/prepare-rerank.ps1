#Requires -Version 7
param([Parameter(Mandatory)][string]$CorePath)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
# Upstream computes every candidate of the sentence again on each key; keep the rows the last calls computed (platform/rerank_tree_windows.rs).
New-Item -ItemType Directory -Path "$CorePath/src/tinylm" -Force | Out-Null
Copy-Item "$root/platform/rerank_tree_windows.rs" "$CorePath/src/tinylm/rerank_tree.rs" -Force
$file = "$CorePath/src/tinylm.rs"
$source = [IO.File]::ReadAllText($file).Replace("`r`n", "`n")
$edits = @(
    @("use std::path::Path;`n`nconst MAGIC:", "use std::path::Path;`n`nmod rerank_tree;`n`nconst MAGIC:"),
    @("    pred: Option<PredCache>,`n}", "    pred: Option<PredCache>,`n    /// The rows the last rerank calls computed; in the rerank jobs' scratch only.`n    tree: Option<rerank_tree::RerankTree>,`n}"),
    # The kept rows leave few to compute: the scratch grows to what a call needs instead of committing its largest size (about 40 MB) up front.
    @("            Self::with_heap_capacity(cap)`n        }`n    }`n`n    fn grow_to(&mut self, need: usize) {`n        match &mut self.storage {`n            #[cfg(unix)]`n            ScratchStorage::Anon", "            let _ = cap;`n            Self::with_heap_capacity(None)`n        }`n    }`n`n    fn grow_to(&mut self, need: usize) {`n        match &mut self.storage {`n            #[cfg(unix)]`n            ScratchStorage::Anon"),
    @("            pred: None,`n", "            pred: None,`n            tree: None,`n"),
    @("fn sync_pred(g: &mut Option<Scratch>, now: u64) {`n", "fn sync_pred(g: &mut Option<Scratch>, now: u64) {`n    if let Some(t) = g.as_mut().and_then(|s| s.tree.as_mut()) {`n        t.sync(now);`n    }`n"),
    @("    held();`n    drop(g);`n", "    if let Some(t) = g.as_mut().and_then(|s| s.tree.as_mut()) {`n        t.sync(epoch.load(std::sync::atomic::Ordering::SeqCst));`n    }`n    held();`n    drop(g);`n"),
    @("        forget_pred_in(&self.pred_scratch, &self.pred_epoch);`n    }", "        forget_pred_in(&self.pred_scratch, &self.pred_epoch);`n        self.forget_rerank_tree();`n    }"),
    @("    pred_epoch: std::sync::atomic::AtomicU64,`n", "    pred_epoch: std::sync::atomic::AtomicU64,`n    /// The same for the rerank jobs' kept rows; moves as well when a job made before the text was cleared has run after it.`n    tree_epoch: std::sync::atomic::AtomicU64,`n"),
    @("            pred_epoch: std::sync::atomic::AtomicU64::new(0),`n", "            pred_epoch: std::sync::atomic::AtomicU64::new(0),`n            tree_epoch: std::sync::atomic::AtomicU64::new(0),`n"),
    @("        self.rerank_ll_with(Backend::DEFAULT, cands, k).map(Some)", "        if Backend::DEFAULT == Backend::Plain {`n            return self.rerank_ll_kept(cands, k).map(Some);`n        }`n        self.rerank_ll_with(Backend::DEFAULT, cands, k).map(Some)"),
    @("    held: std::sync::atomic::AtomicBool,`n}", "    held: std::sync::atomic::AtomicBool,`n    /// The model's ``pred_epoch`` when the job was made: what a job outliving the left text computed is not kept.`n    epoch: u64,`n}"),
    @("held: std::sync::atomic::AtomicBool::new(true) }", "held: std::sync::atomic::AtomicBool::new(true), epoch: model.pred_epoch() }"),
    @("            self.model.rerank_pending.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);`n", "            self.model.rerank_pending.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);`n            if self.epoch != self.model.pred_epoch() {`n                self.model.forget_rerank_tree();`n            }`n")
)
foreach ($edit in $edits) {
    if ($source.Split($edit[0]).Count -ne 2) { throw "Upstream semantic correction contract changed: $($edit[0])" }
    $source = $source.Replace($edit[0], $edit[1])
}
# Both loans of the rerank jobs' scratch forget the tree on return when the left text was cleared meanwhile.
$loan = 'ScratchLoan::Locked { slot: &self.scratch, guard: Some(g), pred_epoch: None }'
if ($source.Split($loan).Count -ne 3) { throw 'Upstream rerank scratch loan contract changed.' }
$source = $source.Replace($loan, 'ScratchLoan::Locked { slot: &self.scratch, guard: Some(g), pred_epoch: Some(&self.tree_epoch) }')
[IO.File]::WriteAllText($file, $source)
