#Requires -Version 7
param([Parameter(Mandatory)][string]$CorePath)
$ErrorActionPreference = 'Stop'
# Windows keeps settings, dictionaries and update downloads in the learning folder too. Upstream's
# folder access is not inheritable and its owner is left to the creator, so whatever an elevated
# process wrote there was closed to the same user afterwards.
$file = Join-Path $CorePath 'src/learn_store.rs'
$content = (Get-Content $file -Raw).Replace("`r`n","`n")
function Replace-StoreContract([string]$old, [string]$new) {
    if ([regex]::Matches($script:content, [regex]::Escape($old)).Count -ne 1) { throw "Upstream learning-store access changed: $old" }
    $script:content = $script:content.Replace($old, $new)
}
$plain = @'
            // No `OICI`: every store file sets its own explicit protected DACL, and `SetKernelObjectSecurity`
            // updates only the directory object itself without traversing children or hardlink peers.
            Ok(format!("D:P(A;;FA;;;{sid})(A;;FA;;;SY)"))
'@.Replace("`r`n","`n")
$inheritable = @'
            // `OICI` for the app's other files here. `SetKernelObjectSecurity` updates only the directory
            // object itself, so entries that already exist and hardlink peers keep their own access.
            Ok(format!("D:P(A;OICI;FA;;;{sid})(A;OICI;FA;;;SY)"))
'@.Replace("`r`n","`n")
Replace-StoreContract $plain $inheritable
$labelled = '            Ok(format!("D:P(A;;FA;;;{sid})(A;;FA;;;SY)S:(ML;;NRNW;;;ME)"))'
$directory = "        fn dir_sddl(&self) -> Result<String, StoreError> {`n            let sid = self.user_sid_string()?;`n"
$storeFile = "        fn file_sddl(&self) -> Result<String, StoreError> {`n            let sid = self.user_sid_string()?;`n"
Replace-StoreContract ($directory + $labelled) ($directory + '            Ok(format!("O:{sid}D:P(A;OICI;FA;;;{sid})(A;OICI;FA;;;SY)S:(ML;;NRNW;;;ME)"))')
Replace-StoreContract ($storeFile + $labelled) ($storeFile + '            Ok(format!("O:{sid}D:P(A;;FA;;;{sid})(A;;FA;;;SY)S:(ML;;NRNW;;;ME)"))')
Replace-StoreContract '                SetKernelObjectSecurity(h, DACL_SECURITY_INFORMATION | LABEL_SECURITY_INFORMATION, self.raw())' '                SetKernelObjectSecurity(h, OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION | LABEL_SECURITY_INFORMATION, self.raw())'
Set-Content $file $content -Encoding utf8NoBOM -NoNewline
