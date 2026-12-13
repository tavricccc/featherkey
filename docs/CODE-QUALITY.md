# 程式碼品質檢查

工作規則見 [AGENTS.md](../AGENTS.md)。本頁列出工具實際檢查的範圍。

```powershell
pwsh -File scripts/lint.ps1 -StaticOnly
pwsh -File scripts/lint.ps1
dotnet build ui/Shanjie.UI.csproj -c Release -p:Platform=x64 --nologo -p:EnableNETAnalyzers=true -p:WarningsAsErrors=nullable
```

使用 PowerShell 7、Python 3、Rust 的 rustfmt 與 Clippy、.NET 10 SDK。完整 lint 需要已準備的 `build/core`，可沿用 FAST 的輸出。靜態模式省略 Clippy。WinUI 編譯獨立執行。

本機預設比較 HEAD 與 `origin/main` 的共同祖先和目前工作樹，包含未提交與未追蹤但未忽略的檔案。可用 `-Base <commit>` 指定基準。CI 使用 `HEAD^1`，PR 比較合併結果與目標分支，手動執行比較當次提交與第一個父提交。缺少基準或工具時檢查會失敗。

## 檔案行數

| 類別 | 超過時提醒 | 上限 |
| --- | ---: | ---: |
| Rust、XAML、C++（.cpp、.h） | 400 | 600 |
| C#、PowerShell（.ps1、.psm1）、Python | 400 | 500 |
| 上述語言的 `tests/`、檔名主體為 `test_*` 或 `*_regression` | 600 | 800 |

計入空白與註解。超過上限的舊檔不能再增長。搬移或改名視為新增。子模組、忽略的建置產物不在比較內。超標時依職責拆分，檢查器沒有行內豁免。

## 語言檢查

- PowerShell 解析整個工作樹中 Git 列出的腳本，Python 編譯變更檔的語法，兩者都不執行被檢查的程式。
- 新 Rust 檔與基準已符合 rustfmt 的檔案須維持格式。編輯其他舊檔時避免整檔重排。新 C# 檔由 `dotnet format whitespace` 驗證。WinUI 建置啟用 .NET 分析器，nullable、CA2012 和 CA2200 視為錯誤。
- Clippy 使用 x64 MSVC、預設功能、`--locked --no-deps --all-targets` 檢查 shared 和 windows。編譯錯誤一律失敗。警告的主要位置與新增或改寫的行重疊時也會失敗，包括函式過長、認知複雜度、缺少 unsafe 說明及除錯巨集。整段函式的舊警告可能因編輯內文而出現。刪除造成的其他行警告、未啟用的功能和合併到核心的 platform 片段不在這項差異檢查內。
- 模組相依、錯誤語意、隱私及測試是否合理仍由審查確認。Lint 結果不取代 [行為驗證](TESTING.md)。
