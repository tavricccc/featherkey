# Windows 驗收流程

## 原則

常駐測試只守使用者看得到的行為：打錯字或候選錯、提交遺失或重複、隱私、當機與卡住、資料遺失、設定沒生效、舊設定遷移，以及發布防護。外觀、動畫、像素、耗時與「這次改動有沒有接好」之類的檢查，寫成放在 ignored `build/` 的一次性腳本，結果貼在 PR，不 commit。

上游的核心測試照原樣整套執行，不改寫它的斷言。

## 指令

[程式碼品質檢查](CODE-QUALITY.md) 獨立於 CTest。CI 在固定集合完成後執行 `scripts/lint.ps1`，沿用已準備的核心。

```powershell
pwsh -File scripts/test.ps1 -Level FAST
pwsh -File scripts/test.ps1 -Level AFFECTED -ChangeScope Worktree   # 加 -PlanOnly 只看計畫
pwsh -File scripts/test.ps1 -Level FULL
pwsh -File scripts/test.ps1 -Level RELEASE
ctest --preset windows-x64 -R <名稱> --output-on-failure            # 單跑一項
```

| 層級 | 內容 | 時機 |
| --- | --- | --- |
| CI | 上游資料、core overlay、shared／windows Rust 單元測試、發布防護自檢 | PR 自動；固定集合，不建置產品 |
| FAST | 同 CI，本機執行；純文件不跑 | 日常修改 |
| AFFECTED | 依 `scripts/test-plan.psm1` 選出的相關回歸與 fixture；判斷不了就擴大到 FULL | 功能完成 |
| FULL | x64 全部 `full` 案例：上游核心、混打、TSF、英文鍵、提交、私人桌面 | PR／整合前 |
| RELEASE | FULL＋WinUI（`release.ui.*` 10 項）＋x86 TSF smoke＋安裝包 | 正式版發布前 |

`-ChangeScope` 可選 `Branch`（預設，相對 `origin/main`）、`Commit`、`Worktree`。

x86 只確認 32 位元 DLL 能經 TSF 載入並打字（`release.tsf-smoke.{standard,cold}.x86`）；行為與架構無關，由 x64 覆蓋。

上游核心測試（`full.core-suite`）在 AFFECTED 與 FULL 沿用同一份測試程式、資料與模型已通過的結果，報告會註明沿用；只改 TSF、UI 或文件時核心不變，不必重跑。RELEASE 一律重跑。

每輪結果在 `build/reports/<run>/report.json`，含選中與未選的理由、JUnit 與日誌。只有登記、PlanOnly、跳過或 CiSafe 略過都不算通過。`-RetryFailures` 只重跑失敗項目一次並保留首次失敗紀錄。

## 隔離

- 測試不註冊輸入法、不碰使用者資料、不停止使用者的核心；各自用獨立的 `LOCALAPPDATA`、`SHANJIE_TEST_PROFILE` 與私人桌面。
- WinUI 子程序建立前就設好隔離 profile 與行程內核心。
- 私人桌面或離屏執行不等於前景 App、高對比、多螢幕、讀屏或實際安裝的驗收。

## 手動工具

不在任何層級自動執行，條件符合時才跑：

| 工具 | 何時跑 |
| --- | --- |
| `scripts/measure-engine.ps1` | 改到按鍵路徑或核心請求 |
| `ctest --test-dir build/cmake/windows-x64 -C Release -R '^full[.]core[.]rowstats$'` | 改到上游核心、CLI、模型或詞包 overlay；約 14 分鐘 |
| `scripts/measure-tinylm-compare.ps1` | 換模型或改模型配套 |
| `scripts/verify-profile-coexistence.ps1 -OldPackage <舊安裝包>` | 改 profile 格式；沒有舊套件就是未驗 |
| `scripts/verify-core-recovery.ps1`、`verify-dictionary-store.ps1`、`verify-profile-refresh.ps1`、`verify-update.ps1` | 改到對應的核心復原、詞典儲存、profile 通知或 Caps Lock 路徑 |

## 本機發布

```powershell
pwsh -File scripts/release.ps1
```

它重用同 commit、同版本、乾淨工作樹且雙架構 RELEASE 全部通過的紀錄；沒有就重新建置並跑 RELEASE。RELEASE 把產物封成唯讀快照，兩架構都通過才封裝候選包到 `build/release-candidates/<id>/`，再由 `package.ps1 -Promote -ReportPath <report.json>` 提升到 `dist/`。快照、候選包或 JUnit 雜湊一變，紀錄就失效。
