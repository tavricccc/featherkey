# 維護規則

這份是唯一的工作規則；其他文件只描述目前的程式與待驗收項目。使用 PowerShell 7、繁體中文，遵循使用者的模組化、必要測試與介面 skill 要求。

> 涉及編譯、測試或發布的工作，先讀目前工作樹的 `docs/TESTING.md` 並列出選測計畫；未經確認不追加重型測試。

## 開始前

- 先看開啟中的 issue；動到核心或上游前讀 [UPSTREAM-CHANGES.md](UPSTREAM-CHANGES.md) 與 `UPSTREAM.json`。架構與驗證指令見 [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)。
- 查上游（優先 Nanako0129/BopoMola（原 Nanako0129/shanjie），無法讀取才改看本 repo `upstream-models` release 的 `manifest.json` 鏡像）有沒有比 `UPSTREAM.json` 新的 release，有就提醒使用者。
- 與上游不同的預設或行為（新增或改變的設定）要明確告訴使用者：預設值記在 [docs/MICROSOFT-IME-DIFFS.md](docs/MICROSOFT-IME-DIFFS.md) 的「與善解輸入法預設不同」，核心覆蓋記在 UPSTREAM-CHANGES.md。

## 程式碼品質

- 改前搜尋既有實作，確認資料所有權、呼叫端與失敗路徑。同一業務規則保留一個來源。修改限於本次需求，依職責拆分，避免預留抽象、無意義轉接、編號分檔、壓縮排版或順手全檔重排。
- 依 [架構](docs/ARCHITECTURE.md) 保持模組邊界。shared 不依賴 Win32、TSF 或 WinUI；介面與腳本不複製引擎決策。互斥狀態優先用 enum。命名交代用途，註解解釋限制與理由。
- 單檔以 300 行內為目標。函式超過 50 行、參數超過 5 個、巢狀超過 3 層就檢視能否簡化。超過 80 行、7 個參數或 5 層須拆分或在交付時說明必要性。自動門檻與適用範圍見 [品質檢查](docs/CODE-QUALITY.md)。
- 先重現並定位根因。禁止用固定延遲、無界重試、輸入特判、空白 catch 或假成功掩蓋失敗。檢查外部命令退出碼。降級須有明確觸發條件和可追查的結果。正式路徑避免 unwrap、expect 與 panic，必要時說明不變條件。
- 按鍵路徑避免新增同步磁碟存取、重讀設定、無界等待、持鎖外呼與多餘配置。輸入內容、組字、私人詞典和學習資料不得進入日誌或測試資料。
- 新增 unsafe 區塊須用 SAFETY 註解解釋前提如何成立。公開 unsafe 函式記錄呼叫者責任。明確管理 COM、指標與 Handle 的執行緒、所有權及釋放時機，避免 panic 跨越 FFI。
- 修 bug 優先確認測試能在修正前重現，修正後通過。不得複製待測演算法來產生期望值、弱化斷言或跳過失敗。變更預期行為需說明依據。
- 提交前閱讀最終 diff，檢查邊界條件、錯誤處理、隱私、死碼和無關改動。程式碼變更在 FAST 準備好核心後執行 `pwsh -File scripts/lint.ps1`。抑制警告須限於最小範圍並就地說明原因。不得放寬基準或測試來取得通過。

## 上游與核心

- `upstream/shanjie` 是固定 commit 的子模組，追蹤檔案保持乾淨；不把上游整棵 merge 進來。
- 升版時檢查上游新增或更新的詞庫、詞包與模型，決定要不要出貨、預設開或關（詞包一律預設開啟）；和上游不同的決定先告訴使用者，並記在「與善解輸入法預設不同」。內建模型（`MODEL-SOURCES.json` 列出的檔案）完整放在離線安裝檔；一般安裝檔不附這些檔，由安裝畫面照同一份清單下載並校驗。`scripts/verify-upstream-data.ps1`（CTest 的 `fast.upstream-data` 與 `full.dist-data` 會呼叫）會比對，上游新增詞包或模型時它會失敗，要同步更新它的清單。
- Windows 對核心的變更放在 `platform/` 與 `scripts/prepare-*.ps1`。`build/core` 是產生檔，不手改。這些是核心擴充，不要描述成「只改 config」。
- 升版：
  1. 本 repo 與子模組都乾淨。
  2. 子模組 fetch 並選定 commit，比較 C header、候選範圍、學習序列化、LM parser 與授權。
  3. checkout 新 commit，同步更新 `UPSTREAM.json`（`build.ps1` 拒絕不在 pin 上的子模組）。
  4. 跑 `prepare-core.ps1`；錨點失敗代表覆蓋要重新審查。
  5. 跑 `pwsh -File scripts/test.ps1 -Level FULL`；Release 前再跑 `-Level RELEASE`。
  6. 分批 commit：pin 與覆蓋、Windows 功能、文件；更新 UPSTREAM-CHANGES.md。
- 不向上游提 PR；右側候選與平台 backend 等和作者討論 API 後再整理。

## 分支、Issue 與 Pull Request

- **不直接 push main。** 每個任務從最新的 `main` 開新分支，名稱 `type/short-name`（`feat/`、`fix/`、`docs/`、`test/`、`ci/`、`refactor/`、`chore/`），完成後開 PR 合入；不 force push 共用分支。
- 開工前先看有沒有對應的 issue 或別人的 PR；有就在 issue 留言認領，沒有就先開一個，避免兩個人做同一件事。
- PR 與 issue 的標題、內文、留言盡量用繁體中文；程式碼、檔名與專有名詞可保留原文，commit 訊息仍用英文。
- PR 的「驗證」與「檢查」勾選項之間不留空行。保留模板的 `### 驗證結果` 小標題，將結果與未執行原因寫在標題下，避免 GitHub 把勾選項和結果合併成同一份清單而拉大行距。
- PR 標題格式 `type: 說明`（`type` 保留英文），內文用 [PR 模板](.github/pull_request_template.md)，關聯 issue 寫 `Closes #N`。同一目的的連續改動可以放在同一個 PR，彼此無關的改動一定要拆開；功能與修正的 PR 不改版本號，發布另開升版 PR（見下方「版本號」）。
- PR 要先跟上最新 `main`（rebase 或 merge 都可以），並依下方「驗證」表跑過該跑的項目後再開；沒跑的在 PR 裡寫明。
- PR 的 `ci.yml` 與手動 `workflow_dispatch` 固定執行 `CI` 集合：上游資料、core overlay、shared／windows Rust 單元測試、發布防護自檢，以及設定 App（`ui/`）只編譯不測試的建置，另執行程式碼品質檢查；不依變更擴大、不建置完整產品或下載／轉換模型。維持 `ci`／`unit-tests` 名稱；一般分支 push 不觸發；只改根目錄 `*.md`、`docs/**`、`.gitignore` 或 Issue／PR 模板的 PR 會略過 `unit-tests`（略過視為通過）。`main` 要求 `unit-tests` 通過才能合入；repo 已開放自動合併，由各 PR 自行啟用（`gh pr merge --auto`，合入方式照下述規則）。完整 CTest 由本機 Windows 執行。Release workflow 只在版本號改變時建置、驗收與發布，一般合入不在 Actions 重跑；手動預設僅驗證模式保留；除錯另有 `diagnose`（失敗不中止，收集全部失敗）與 `resume`（只重跑輸入改變或未通過的案例），兩者都不產生發布憑證，用法見 [docs/diagnostic-release.md](docs/diagnostic-release.md)。`RELEASE -CiSafe` 略過的互動項目須在本機補驗，不能宣稱通過。CI artifact 附 JUnit、日誌與 JSON 報告。合入時，已是每個邏輯變更各自一個 commit 的用 merge，其餘用 squash。
- Bug 與功能建議用 [issue 模板](.github/ISSUE_TEMPLATE/)；問題要附版本、Windows 版本與重現步驟。

## Commit、push 與發布

- 一個邏輯變更一個 commit（行為連同它的測試、UI 文字、README、Changelog 各自分開），以 `git add <檔案>` 分組，訊息用英文 `type: description`。完成並測試後直接 commit，不必先問。
- push、開 PR、Release、安裝到實機、刪除使用者資料都先問。
- 完整建置與 Release 只產生兩個單檔安裝程式：`Featherkey-Windows-Setup.exe`（安裝時下載內建模型）與 `Featherkey-Windows-Setup-Offline.exe`（內含內建模型），兩者來自同一份校驗過的安裝包；要使用者測試時一併建好。輕量 CI 不建置安裝包。
- **只要求編譯或建候選包時**，不啟動 FULL／RELEASE；改到程式就跑 FAST／AFFECTED，計畫擴大到 FULL 時先列為待驗並告知。

### 本機正式發布防護

- 本機發布入口是 `pwsh -File scripts/release.ps1`：只重用同 commit、同版本、乾淨工作樹、雙架構 RELEASE 全部通過且產物雜湊未變的紀錄，否則重新建置並跑 RELEASE。
- 候選包在 `build/release-candidates/<id>/`，只有 `package.ps1 -Promote -ReportPath <report.json>` 能提升到 `dist/`。CiSafe、跳過、不完整或過期的紀錄都不能授權；不得繞過這個入口，也不把候選包當成發布完成。

### 版本號

- 版本號在 `windows/Cargo.toml`、`windows/Cargo.lock`、`ui/Shanjie.UI.csproj`、`RELEASE-CHANNEL.json`，四處與 tag 必須一致。
- **發布走升版 PR**：功能 PR 都合入 main 後，另開一個只含版本號、`docs/releases/RELEASE-NOTES-<版本>.md` 與 `Changelog.md` 的 PR；它合入 main 時 Actions 建立 Release。其他 PR 不碰版本號與版本說明，使用者看得到的變更在 `Changelog.md` 的「未發布」加一行，結尾附 PR 編號（`（#N）`）；開發版的 Release 說明直接取這一段，升版 PR 再把它收成該版的摘要。既有 Release 不會被重跑改寫，要改說明或 pre-release 狀態用 `gh release edit`。
- **不發布測試版（beta）。** 每次發布都是正式版 `X.Y.Z`（tag `vX.Y.Z`），`RELEASE-CHANNEL.json` 的 `prerelease` 保持 `false`，`recommended_stable` 改成該版。要先給人試用就用開發版（nightly）。
- **開發版（nightly）不 commit 版本號。** `nightly.yml` 只在 Actions 的 checkout 用 `scripts/set-nightly-version.ps1` 蓋成 `X.Y.Z-Nightly.N-<sha6>`（`X.Y.Z` 是正式版的下一個次版本，例如 0.18.0 之後為 0.19.0，`N` 在正式版升版後重置為 1 並隨 `main` 提交遞增，`<sha6>` 為 commit SHA 前 6 碼），發布成 pre-release `vX.Y.Z-Nightly.N-<sha6>` 並刪掉舊的開發版 Release 與 tag；App 只在「開發版」更新通道提供它。

## 文件

- 文件只寫目前狀態並保持精簡。各版變更寫在 `Changelog.md` 與 `docs/releases/`；待辦與需要實機確認的項目開 issue，能用腳本測的先自己測。
- 每次回報列出這輪改了哪些文件及改了什麼。
- 背景 harness、離屏 render 與擷取不是前景 App、高對比、多螢幕、讀屏或實際安裝的驗收，不要這樣描述。

## 資料與實機

- 私人詞典不進內建詞庫、模型、安裝包或 Git。
- 會動到實機的測試先說明並取得同意。不控制目前使用者的核心、不廣播測試設定、不清除真實學習資料；測試用獨立的 `LOCALAPPDATA` 與 `SHANJIE_TEST_PROFILE`。
- 測試啟動的核心與加詞輔助程式（路徑在 `build/` 或 `dist/` 下）跑完要停掉，不碰 `Program Files` 裡的。
- WinUI 驗證須在建立子程序前設定獨立 `LOCALAPPDATA`、`SHANJIE_TEST_PROFILE` 與行程內核心，不能等 XAML 啟動後才隔離；不得掃描工作副本外的核心作為清理對象。

## 驗證：做多少

**常駐測試只守使用者看得到的行為**：打錯字或候選錯、提交遺失或重複、隱私、當機與卡住、資料遺失、設定沒生效、舊設定遷移，以及發布防護。其他檢查（外觀、動畫、像素、耗時、「這次改動有沒有接好」、測試框架自己的規則）寫成放在 ignored `build/` 的一次性腳本，跑完把結果貼在 PR，不 commit、不登記 CTest。修正使用者回報的錯誤時，把重現步驟加進最適合的既有 harness。

| 時機 | 跑 |
| --- | --- |
| 日常修改 | `pwsh -File scripts/test.ps1 -Level FAST`；過程中只跑改到那一處的單一案例 |
| 功能完成 | `pwsh -File scripts/test.ps1 -Level AFFECTED -ChangeScope Worktree`（先 `-PlanOnly` 看範圍） |
| PR 或整合前 | `pwsh -File scripts/test.ps1 -Level FULL` |
| 正式版 Release 前 | `pwsh -File scripts/test.ps1 -Level RELEASE` |

- 選測規則只在 `scripts/test-plan.psm1`；判斷不了就擴大到 FULL。層級內容、x86 範圍與手動工具見 [docs/TESTING.md](docs/TESTING.md)。
- 改到按鍵路徑或核心請求，另跑 `pwsh -File scripts/measure-engine.ps1`；沒改到就不量。
- 回報列出實際跑過與沒跑的測試及原因。只有登記、PlanOnly、跳過、CiSafe 略過或失敗都不算通過；`status=passed` 只代表選中的項目通過。
- 失敗修完只重跑失敗的案例（`-RetryFailures` 或 `ctest -R`），整輪結束才跑一次完整驗證。已通過的不重跑，也不因腳本名稱不同再跑一次。
- 不要在使用者安裝或使用輸入法時跑驗證。

### 建置與 Rust

- `build.ps1`、Cargo、NuGet／dotnet、模型與資料準備都有內容驗證過的增量快取；不要只因產物存在就跳過驗證。
- 不在 repo 設 `target-dir`，腳本依賴 `windows/target`。全域 Cargo 設定由各台電腦管理。使用 mbx 時以 `mbx stats` 確認列管範圍，`mbx gc --dry-run` 預覽清理。

## 工作副本、快取與產物清理

- **集中管理、減少副本：** 專案相關工作副本及產物集中在本專案內；額外工作副本放在 ignored 的 `build/worktrees/`。優先重用現有開發與整合工作副本，只為必要的隔離、版本比較或並行工作新增副本。不要為每個任務複製整包 `build/`、`target/`、`dist/`。
- **簽章安裝檔只留最新一份：** 保留最新且完整驗證通過的單檔安裝程式，以及對應的 GPG 簽章、SHA-256、公鑰／公開憑證與必要建置資訊。新版完成完整性與驗章檢查後，才清掉舊版和重複包。個人簽章產物仍與上游 PR／CI 產物分開；私人金鑰不進專案。
- **任務結束主動整理：** 在使用者已授權的範圍內，清理確定不再使用且可重建的舊 `target`、`ui/bin`／`ui/obj`、舊 `dist`、`.deleted_files`、測試用 runtime／payload、模型測試副本、重複候選包／解壓副本，以及舊快取封裝。保留必要的 JSON、JUnit 與日誌；用途不明、仍在使用或使用者指定保留的檔案先留下，不對整個 `build/` 一次刪除。

## 多餘的驗證（不要做）

過去做過、後來刪掉的：

- **驗證紀錄與證據文件**（`VERIFICATION.md`、`docs/releases/VERIFICATION-*.md`、「record … evidence」commit）。結果在回報或 PR 裡說，未驗的開 issue。
- **常駐的外觀、動畫、效能與像素測試**：截圖、對比度、動畫影格、毫秒門檻、與舊繪製比對，都在改版時失效或因字型、機器不同而誤報。
- **測試框架的自我測試**：選測規則、CTest 登記、路徑分類的自檢比被測的東西還大。只保留發布交易、工具隔離，以及 Resume 不誤跳過案例的判斷。
- **以版本號命名或只為一次改動寫的測試**、沒人讀的 fixture、同一行為在兩個 harness 各測一次。
- **相同行為的排列組合全跑**：Local／Named Pipe、x64／x86 只在行為真的不同時各測一次。
- **每改一小處就重跑整套、重跑已通過的套件求心安、只改文件也建置、替上游寫 Windows 測試。**

## GitHub 專案

- 正式 repo：https://github.com/tavricccc/featherkey （GitHub repository ID：1418506561），協作與發佈以此為準。
- 主要分支為 main。

## CodeGraph

- 有 `.codegraph/` 索引時，結構、符號與靜態呼叫關係優先使用 CodeGraph；明確傳入 `git rev-parse --show-toplevel` 得到的專案根目錄，不使用其他開發者的工作目錄。
- 先檢查索引／watcher 狀態，必要時增量 sync，不反覆 init／完整 index。沒有索引時直接讀原始碼，不為一般驗收自動建索引。
- CLI 從 PATH 尋找，執行時設定 `CODEGRAPH_TELEMETRY=0` 與 `CODEGRAPH_NO_UPDATE_CHECK=1`。PowerShell、XAML 等不受支援內容直接檢查原始碼；靜態關係不等於執行期行為。
- 工具鏈以 PATH、vswhere、CMake 偵測或明確環境設定取得。個人驗收腳本可留在 ignored build/，正式腳本、CMake 與 Actions 不得引用個人路徑。
