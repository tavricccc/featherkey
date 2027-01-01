<div align="center">

<img src="assets/mode/featherkey.png" width="96" height="96" alt="輕羽注音圖示">

# 輕羽注音

**輕巧、聰明、打得順手的 Windows 注音輸入法**

基於[善解輸入法（BopoMola）](https://github.com/Nanako0129/BopoMola)的語言模型與詞庫，以原生 Rust TSF 打造，保留微軟注音的手感。原名輕羽注音。

[![正式版](https://img.shields.io/github/v/release/tavricccc/featherkey?label=%E6%AD%A3%E5%BC%8F%E7%89%88&color=2f6feb)](https://github.com/tavricccc/featherkey/releases/latest)
[![開發版](https://img.shields.io/github/v/release/tavricccc/featherkey?include_prereleases&filter=*nightly*&label=%E9%96%8B%E7%99%BC%E7%89%88&color=8250df)](https://github.com/tavricccc/featherkey/releases)
[![建置](https://img.shields.io/github/actions/workflow/status/tavricccc/featherkey/nightly.yml?branch=main&label=%E5%BB%BA%E7%BD%AE)](https://github.com/tavricccc/featherkey/actions/workflows/nightly.yml)
[![下載次數](https://img.shields.io/github/downloads/tavricccc/featherkey/total?label=%E4%B8%8B%E8%BC%89)](https://github.com/tavricccc/featherkey/releases)
<br>
[![Windows x64](https://img.shields.io/badge/Windows-x64-0078d4?logo=windows)](#安裝)
[![核心](https://img.shields.io/badge/%E6%A0%B8%E5%BF%83-%E5%96%84%E8%A7%A3%20v1.4.0-b83a2e)](UPSTREAM-CHANGES.md)
[![授權](https://img.shields.io/github/license/tavricccc/featherkey?label=%E6%8E%88%E6%AC%8A)](#授權)

[**下載安裝程式**](https://github.com/tavricccc/featherkey/releases/latest) · [版本歷程](Changelog.md) · [回報問題](https://github.com/tavricccc/featherkey/issues)

</div>

> [!NOTE]
> 問題請回報到[本專案](https://github.com/tavricccc/featherkey/issues)，不要回報給上游。

## 特色

- **整句選字更準**：輸入核心、詞庫與模型配套全部來自上游善解輸入法 v1.4.0，出貨完整詞庫、詞包與上游指定的模型（含通語 SJ-LM-8-18M 與會意 SJ-SR-11-31M）。
- **微軟注音的手感**：預設 Windows 範本照微軟注音按鍵習慣，↓ 開候選、Enter 只提交游標前、單按 Shift 切換中英；也可一鍵改用上游範本。對照見[微軟注音差異與設定索引](docs/MICROSOFT-IME-DIFFS.md)。
- **中英混打**：上游判斷或原鍵混打二選一，按住 Shift 打英文、放開直接接中文，英文段可補全。
- **會學你的選字**：選字立即記住、改選或取消會撤回；常改選的詞會變成預設。
- **加詞很快**：反白 1–32 個漢字後雙按 Ctrl，在詞旁確認讀音就加入個人詞庫。
- **詞包可選**：動漫與遊戲、資訊與 AI、美妝與保養、迷因與直播、醫學與藥品、經典台詞，各自開關。
- **注重隱私**：密碼與隱私欄位、已知密碼管理器會暫停學習與讀取前文；檢查更新只查詢 GitHub，不傳送輸入內容。
- **好看的設定程式**：WinUI 3，跟隨 Windows 淺色／深色與高對比，第一次開啟有初始設定，帶著認識功能、挑選習慣並當場試打。

## 安裝

1. 從 [Releases](https://github.com/tavricccc/featherkey/releases/latest) 下載 `Featherkey-Windows-Setup.exe` 並執行。安裝時會下載約 205 MB 的內建模型；沒有網路的電腦請改用 `Featherkey-Windows-Setup-Offline.exe`。
2. 按「安裝」並同意 UAC。
3. 登出再登入，在輸入法清單選「輕羽注音」。

支援 x64 Windows（含 32 位元 App），尚不支援 ARM。安裝只把它加到輸入法清單最後（沒有中文（台灣）時一併加入），不改動其他語言與輸入法；所有 App 共用一個登入時啟動的常駐核心。

### 更新

輕羽注音預設在登入時與之後每天檢查新版，有新版時在螢幕右下角通知，不會自動下載；可在設定的「關於」關閉「自動檢查更新」。在「關於」按「檢查更新」會開啟更新視窗，有新版時可看更新說明，按「下載並安裝」會下載、核對後自動安裝並重新開啟設定，也可以直接執行新版安裝程式。個人詞庫、學習、設定與下載的模型都會沿用，沒有改版的內建模型也不會重新下載；已開啟的 App 要重新開啟才會用到新版，任何一步失敗都會嘗試完整回復。

### 開發版（nightly）

main 每次合入程式變更後自動建置，版本號是 `X.Y.Z-nightly.N`，只做過封裝完整性檢查，沒有經過發布驗收，可能不穩定。可從 [Releases](https://github.com/tavricccc/featherkey/releases) 最新的開發版，或[固定連結](https://nightly.link/tavricccc/featherkey/workflows/nightly/main/Featherkey-Windows-Nightly.zip)下載。裝了開發版後，「關於」的「更新通道」會自動跟隨開發版；0.17.0 之後的版本也可以手動把通道改成「開發版」。

開發版發布頁只列當版變更。更新成功後，安裝程式會按版本分段顯示這次跨過的變更，離線也能查看。

### 解除安裝

從「已安裝的應用程式」移除，或在設定的「關於」頁按「解除安裝輕羽注音…」。仍被 App 載入的檔案在重新登入或重新開機後刪除。個人資料可以選：

- **保留個人詞庫與選字學習**（預設）：移除程式與設定，詞庫與學習供重新安裝使用。
- **一併移除個人詞庫、學習與設定**：直接刪除，無法復原。

命令列可用安裝目錄的 `uninstall.cmd`，或 `tools/featherkey-manager.exe --elevate uninstall --keep-user-data`／`--delete-user-data`。

## 使用與設定

安裝完成畫面可直接開啟設定；之後可在開始選單的應用程式清單或系統搜尋開啟「輕羽注音設定」，在輸入法的中英模式按鈕按右鍵開啟快捷選單（切換中英、全半形、輸出模式、中英混打與字根提示，開啟符號面板、新增字詞、檢查更新或點「輕羽注音設定…」），或執行安裝目錄的 `settings.cmd`。設定視窗的修改按「儲存」才套用，不需要管理員權限。

| 項目 | Windows 範本（預設） | 上游範本 |
| --- | --- | --- |
| 按鍵習慣 | 微軟注音（上游方案 1） | 空白選字（上游方案 0） |
| 開啟候選 | ↓，從游標往右列詞 | ↓／空白，列游標左側 |
| 移動候選 | ↑↓ 逐項並循環，Tab／→ 展開三欄 | 照上游 |
| Enter 提交範圍 | 只提交游標前，固定詞不拆開 | 整句（可另開游標前提交） |
| 空白鍵 | 插入空格；候選中換頁 | 開候選、候選中換頁 |
| Shift＋符號 | 半形符號 | 中文標點 |
| 單按 Shift | 切換中英 | 切換中英 |
| Caps Lock | 照打注音 | 暫時輸入英文 |
| Shift＋空白／Ctrl＋標點 | 全半形／全形標點 | 關閉 |
| 即時讀音預測 | 關閉 | 開啟，Tab 進入、Shift＋Tab 退出 |

<details>
<summary><b>更多功能說明</b></summary>

- **候選窗**：可選由上往下或由左到右，每頁九項，以 `1`～`9` 選取；打出的注音排在最後一項，可關閉。滑鼠滾輪可逐項移動，在同一候選上按下並放開左鍵即選取。候選字級 14–32 DIP，主題可跟隨 Windows、淺色或深色，高對比模式優先用系統色。
- **中英混打**：「中英文」頁三選一：關閉、原鍵混打或上游判斷，預設原鍵混打。原鍵混打先顯示原始按鍵（如 `gj`），聲調完成後轉中文，Enter 保留尚未轉換的原文。組字中按 Shift＋字母只插入一個大寫字母，Shift＋Enter 提交而不換行；組字達 128 個單元時逐段送出最前面的詞。
- **符號與表情面板**：Ctrl＋Alt＋逗號 開符號，Win＋句號 開表情，直接打注音就能搜尋，例如 `5p` 找到珍珠奶茶（ㄓㄋ）、`vul4n3` 找到 😂（ㄒㄧㄠˋㄙˇ），也可以打英文 `dog`。兩個快捷鍵都能在設定中關閉。
- **中英提示**：切換中英時游標旁顯示「中／英」；換視窗或停打 30 秒後的第一個按鍵也會再提示一次。
- **選字學習**：數字鍵、Enter 或滑鼠確認候選就建立暫存記憶，組字提交時保存；改選、刪字或取消會撤回。「Enter 只提交游標前」也保留完整詞組的選字記錄，例如把「風之谷」改成「楓之谷」，分段送出仍記得整個詞。
- **可省略韻母**與**單一注音打錯**：預設關閉，例如 ㄇ ㄊ 選「明天」。
- **組字面板**：預設關閉，開啟後在候選窗位置顯示整句組字。
- **純注音輸出**：預設關閉，開啟後逐鍵輸出注音符號與聲調，例如 `su3cl3` 得到「ㄋㄧˇㄏㄠˇ」。
- **模型**：可在設定中下載其他相容模型，有新配套時標示「已下載・可更新」。
- **詞包**：變更後仍可用目前的引擎繼續打字，新引擎準備好且組字結束才切換；建置失敗時沿用目前引擎。
- **隱私**：學習暫時無法儲存時，候選窗與輸入指示器會提示，仍可繼續輸入。保護範圍取決於宿主提供的 Windows scope，詳見[架構說明](docs/ARCHITECTURE.md)。

個人設定在 `%LOCALAPPDATA%\Featherkey\profile.ini`。直接改檔後，按設定頁的「重新啟動輸入法」或重新啟用輕羽注音才會讀取；這個按鈕不會終止 App，也換不掉 App 已載入的舊版 DLL。

</details>

## 疑難排解

| 紀錄 | 位置 |
| --- | --- |
| 安裝錯誤原因 | `%ProgramFiles%\Featherkey\.installer-recovery\<識別碼>\error.txt` |
| 安裝階段與回復結果 | 同目錄 `events.jsonl` |
| 檔案清單校驗 | 同目錄 `validation.json` |
| 早期失敗 | `%LOCALAPPDATA%\Featherkey\installer-logs\<識別碼>\` |

錯誤對話框會附上紀錄位置。

### 防毒軟體誤報

輕羽注音的程式目前沒有數位簽章，卡巴斯基等防毒軟體可能會誤報並攔截，而且不一定會跳出通知。我們已向卡巴斯基回報，對方表示會處理；在那之前，安裝後如果不能打字，或一直出現「核心暫時無法回應」：

1. 把 `C:\Program Files\Featherkey` 整個資料夾（含子資料夾）加入防毒軟體的排除清單。更新後程式路徑會變，不要只排除單一檔案。
2. 檢查防毒軟體的隔離區，還原輕羽注音的檔案。
3. 重新執行安裝程式，再重新開機。

## 開發

<details>
<summary><b>建置與測試</b></summary>

需要 PowerShell 7、Git、Rust MSVC、CMake 4.2 以上、Visual Studio 2026（MSVC、Windows SDK resource compiler）與 .NET 10 SDK。

```powershell
pwsh -File scripts/sync-upstream.ps1
pwsh -File scripts/package.ps1      # 建置測試用候選包，位於 build/release-candidates/
pwsh -File scripts/release.ps1      # 完整 RELEASE 或重用有效紀錄，再產出正式安裝包
pwsh -File scripts/build.ps1        # 只編譯；-Architecture x64|x86 只建單一架構
pwsh -File scripts/test.ps1 -Level FAST       # 日常快速檢查
pwsh -File scripts/test.ps1 -Level AFFECTED   # 依變更範圍跑相關回歸
pwsh -File scripts/test.ps1 -Level FULL       # x64 完整回歸
pwsh -File scripts/test.ps1 -Level RELEASE    # x64/x86、UI 與安裝包驗收
```

推送到 main 且 `windows/Cargo.toml` 的版本號變更時，GitHub Actions 會建立 Release 並附上 Windows 的一般與離線安裝程式；手動執行 workflow 預設只建置驗證，不覆寫既有 Release。

`build.ps1` 的 `-UseExistingCore` 略過 prepare，`-SkipSettings` 重用已發佈的設定程式；`package.ps1 -UseExistingBuild` 只把現有 `dist/` 封裝為候選包。正式本機安裝包由 `release.ps1` 核對乾淨 commit、四處版本、完整雙架構 CTest／JUnit 與產物雜湊後提升至 `dist/Featherkey-Windows-Setup.exe` 與 `dist/Featherkey-Windows-Setup-Offline.exe`；CI-safe 或失效紀錄不能代替。一般 PR CI 固定執行必要輕量基線，不擴大成完整驗收。

</details>

- [架構](docs/ARCHITECTURE.md)：模組、候選窗規格、設定程式、驗證指令。
- [核心整合](UPSTREAM-CHANGES.md)：固定的善解輸入法提交（[UPSTREAM.json](UPSTREAM.json)）、核心覆蓋與平台差異。
- [微軟注音對照與設定索引](docs/MICROSOFT-IME-DIFFS.md)：按鍵規則、每個設定的預設值，以及和善解輸入法不同的預設。
- [Windows 驗收流程](docs/TESTING.md)：CTest 分類、案例清冊、報告與基準比較。
- [設計系統](docs/DESIGN.md)、[延遲與資源](docs/PERFORMANCE.md)、[維護規則](AGENTS.md)。
- 此分支的原始碼版本見 [RELEASE-CHANNEL.json](RELEASE-CHANNEL.json)，各版說明在 [docs/releases/](docs/releases/)。Linux 版不再維護。

## 致謝

- [善解輸入法（BopoMola）](https://github.com/Nanako0129/BopoMola)（Nanako0129，Apache-2.0）：輸入核心、詞庫與模型，本專案基於它。
- [Pane](https://github.com/LBEILC/Pane)（LBEILC）：介面的視覺風格參考了它。
- [Lucide](https://lucide.dev)：圖示。其他詞庫與演算法的授權見 `LICENSES/`。
- 所有[貢獻者](docs/CONTRIBUTORS.md)，設定的「關於」頁也會顯示。

## 授權

程式碼採 Apache-2.0。詞庫、模型與圖示各有資料授權（見 `LICENSES/`），Rust 相依套件的授權全文隨安裝包放在 `LICENSES/windows-rust/`，所以整包不能視為單一 Apache 授權。
