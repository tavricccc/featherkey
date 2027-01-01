# 核心整合

給維護者：輕羽注音怎麼使用善解輸入法的核心與資料。按鍵規則與預設值和善解的差異見 [微軟注音對照與設定索引](docs/MICROSOFT-IME-DIFFS.md)。

核心、詞庫、詞包與模型取自 [善解輸入法](https://github.com/Nanako0129/BopoMola)（Nanako0129）v1.4.0（`fe5ddf80`），固定提交以 `UPSTREAM.json` 為準。子模組與模型清單優先讀官方倉庫，讀不到才改用本 repo 的[鏡像](https://github.com/tavricccc/featherkey/releases/tag/upstream-models)（含原始碼歷史 bundle）；附件大小與 SHA-256 照常核對，既有收據的來源與 ID 不改寫。各版變更見 [Changelog](Changelog.md)。

`upstream/shanjie` 的追蹤檔案保持原樣。`scripts/prepare-core.ps1` 每次把上游 core 複製到 `build/core`，再套用下表的覆蓋。**子模組沒改，不代表建出來的核心等於上游**：原鍵混打、選字學習預覽與讀音項都是核心行為變更，不是改設定就能做到。

Windows 在準備出貨資料時，將 `data/packs/` 的 139 句《海綿寶寶》台配用語附加到經典台詞（「蟹堡王」與其餘 4 句已由上游 v1.4.0 收錄）。保留上游原始詞條、開關與預設值。來源見 [台配語錄說明](LICENSES/spongebob-quotes.md)。

## Windows Email 補全

TSF 在中文原鍵混打與半形英文模式分別提供可選的信箱候選。中文沿用核心的字面輸入和組字重設，英文核對應用程式回報的文字及游標後只插入剩餘字串。兩種模式共用本機清單，不更動上游詞庫或學習格式。

## 直接採用上游

固定點已提供的功能一律改用上游版本，移除 Windows 自己的實作：

- SJLX 主詞庫映像、模型與詞類表的唯讀映射（`core/src/mmap.rs`）。內建配套直接出貨上游的 `bigram.sjlm`，不再轉成 `.winmap`。映射中的檔案可以用改名替換，不能截斷。上游映射後會留著檔案控制代碼，`prepare-lm.ps1` 讓它允許刪除共用，更新才能替換使用中的檔案。
- 學習儲存（`core/src/learn_store.rs`，含 Windows ACL、junction 與完整性等級檢查；資料夾權限的繼承與擁有者另有覆蓋）。檔案格式不變，`learning.tsv` 直接沿用。
- 按鍵方案（`shanjie_engine_set_key_scheme`）、直欄三欄展開（`set_vertical_expand`）、候選翻頁（`shanjie_engine_page`，兩端循環）、標點排列（`set_punct_layout`）與部分符號半形（`set_half_punct`，27 鍵遮罩）。
- 共用唯讀 Core 與個別 Pack Layer、串流詞庫、預測索引、WORD_BOOST、SLOWKEY-1 前綴表、Prefix KV Cache 與標點候選（含 `。` 改選 `……`）。之前因 p95 門檻沒採用的 SLOWKEY-1，現在隨上游核心一起使用。
- 六詞補讀音（[#244](https://github.com/Nanako0129/BopoMola/pull/244)）、SJPI 主預測索引（[#247](https://github.com/Nanako0129/BopoMola/pull/247)）、醫療／法律詞包位元與詞包加權（[#264](https://github.com/Nanako0129/BopoMola/pull/264)）、數字層後繼詞清單重用（[#276](https://github.com/Nanako0129/BopoMola/pull/276)），以及方案 1 全形標點的替代候選（[#299](https://github.com/Nanako0129/BopoMola/pull/299)）。v1.1.0 升版時移除了這些功能的回補與 Windows 覆蓋。
- v1.2.0／v1.2.1：SJT30002 無損連文表與按需載入、掃描頁回收與前綴快取、200,000 字英文字表與「還」讀音修正、醫學詞包擴充（17,294 詞）與法律詞包（669 詞，預設關閉，皆含 `-boost.tsv` 與 `-protect.tsv`）、雙拼（`layout = 2`，微軟／國標／自訂匯入）與無聲調連續漢語拼音（`layout = 3`）、未完成音節原始按鍵（`shanjie_engine_set_english_raw_preedit`），以及自動判定小寫英文的補全列（[#407](https://github.com/Nanako0129/BopoMola/pull/407)，移除了先前在 `prepare-smart-input.ps1` 的 Windows 覆蓋）。
- v1.2.2：同音節快打多一個數字鍵時吸收（[#421](https://github.com/Nanako0129/BopoMola/pull/421)，與 `prepare-smart-input.ps1` 的數字層覆蓋並存）、會意小模型工作區重用與啟動暫存配置（[#408](https://github.com/Nanako0129/BopoMola/pull/408)、[#416](https://github.com/Nanako0129/BopoMola/pull/416)）、天文詞條讀音（[#412](https://github.com/Nanako0129/BopoMola/pull/412)）。右方數字鍵盤 `KEYPAD`（kind 16）不使用，數字鍵盤仍由 TSF 照微軟注音處理。
- v1.3.0／v1.3.1：資料讀取模式（`AssetMode`，Windows 固定用速度優先）、預編譯英文詞表 `english-auto.sjea`、選了預測詞後接著預測下一個詞、把握足夠時略過會意校正、補讀音與語氣詞音節，以及「命理與占星詞」「動畫迷因台詞」詞包。下列上游功能不接：拼音／雙拼標點排列與反引號標點窗（鍵盤配置只留標準注音）、空白鍵行為、從游標右側選字、「Shift + Enter 只確認組字」開關，以及上游的簡體輸出與全形狀態（Windows 前端已有自己的實作）。
- v1.3.2：詞庫增補店家與品牌詞及讀音、移除 94 個冒犯詞並精簡迷因詞包；語意校正的工作區在 Windows 上改為用多少長多少，移除我們相同的覆蓋。被重新判讀成注音的數字鍵可再還原成數字，`prepare-smart-input.ps1` 補上原鍵混打記錄的原始按鍵同步。下列新功能不接：標點小鍵盤（`insert_symbol`）、兩層符號選單（`set_symbol_menu`，上游在方案 1 也預設關閉）與全形按鍵開關（`set_full_width_keys`，維持預設開啟）。
- v1.4.0：全面換上新模型組（通語 `SJ-LM-8-18M` `SJLM0002`、辨類 `SJ-WC-7-512C`、承接 `SJ-KN-3-650K`、連文 `SJ-CX-4-11M`、會意 `SJ-SR-11-31M` `SJTL0007`）；合併聊天與書面排名，不再出貨 `trigram-chat.sjt3`、`colloquial.sjlm` 與 `colloquial-attribution.tsv`。主詞庫更名 `bopomola-data.txt`（734,356 詞），動畫迷因詞包擴充至 1,037 句（1,232 列）；主預測索引 `predidx-core.sjpi` 升至 v5。會意語意校正前綴樹快取（[#549](https://github.com/Nanako0129/BopoMola/pull/549)）與方案 1 組字 128 單元上限（[#633](https://github.com/Nanako0129/BopoMola/pull/633)）已進上游核心，移除對應的 Windows 覆蓋（選項位元 30 保留為 ABI 空操作）。下列上游新功能暫不接到 Windows 前端：內建圈選加詞／自訂詞管理（`shanjie_engine_user_word*`、`set_user_word_marking`，Windows 維持個人詞庫與雙 Ctrl 反白加詞）、`asdfghjkl` 選字鍵（`set_selection_keys`）、Shift＋字母首字母小寫（`set_english_lower_first`）、按鍵習慣細項開關（`set_shift_punct`、`set_backtick_key`、`set_shift_letter`）與就地切換鍵盤排列（`set_layout`）。

## 核心覆蓋

| 上游來源 | Windows 建置副本的變更 | 維護來源 |
| --- | --- | --- |
| `core/src/learn.rs` | 選字預覽以異動日誌撤回更新、新增與淘汰的紀錄；計分與衰減不變 | `platform/selection_journal_windows.rs`、`prepare-selection-learning.ps1` |
| `core/src/engine.rs` 選字學習 | 數字鍵、Enter、滑鼠及預測選字先建立可回復的學習，提交時保存一次。分段 Enter 保留前綴的讀音與選字標記，取消或刪改時撤回暫存學習 | `prepare-selection-learning.ps1`、`platform/selection_learning_windows.rs` |
| `core/src/engine.rs` 確認詞 | 選字標記 `picked`；確認詞參與組字解碼、候選窗與預測列排序；改選過的單字依選字記錄往第一頁移；學習開啟、清除與忘記時一併處理確認詞檔 | `prepare-selection-learning.ps1`、`platform/selection_learning_windows.rs`、`platform/confirmed_words_windows.rs` |
| `core/src/engine.rs` 候選 | 上游開好的詞庫候選窗後面補 Windows 項目：讀音項（`reading_item`）放最後；原鍵混打時，原始按鍵接在反白項之後。Windows 以預設表補充符號家族，可編輯的全形標點沿用上游的候選、去重及選取規則。方案 0 開啟 `vertical_expand` 時，直排候選改以整頁（9 項）翻頁，並可按 ←／→ 展開三欄（最多 27 項）及換欄 | `prepare-candidates.ps1`、`platform/input_windows.rs`、`platform/vertical_expand_windows.rs`、`platform/key_options_windows.rs` |
| `core/src/engine.rs` 目前詞段 | 候選窗沒開時，上游 `active_span` 以游標前一字找解碼詞段；方案 1（Windows 互動）改以游標上的字找，與組字列反白一致，不再在詞首時底線落到前一個詞。方案 0 與上游一致 | `prepare-candidates.ps1` |
| `core/src/engine.rs` 微軟注音符號 | 方案 1 的直接符號鍵可依 Windows 設定指定全形，或改用 Apple／麥注音標點排列（含部分符號半形）。空組字的直送規則會送出指定的全形符號 | `prepare-candidates.ps1`、`platform/input_windows.rs`、`shared/src/input.rs` |
| `core/src/engine.rs` 按鍵 | `key` 改為 Windows 入口（上游原函式改名 `key_original`），兩種按鍵方案都經過它：字面數字、可關閉的單獨聲調、純注音輸出、「標點保留未完成讀音」（掛在上游 `insert_punct`／`insert_half_punct`）、原鍵混打與容錯、Enter 只提交游標前。原鍵混打用的英文詞表由 Windows 以上游工具產生，核對 v0.6.0 記錄的雜湊後編進核心 | `prepare-keys.ps1`、`prepare-smart-input.ps1`、`platform/key_options_windows.rs`、`platform/smart_input_windows.rs`、`platform/smart_input/`、`platform/composition_windows.rs` |
| `core/src/engine.rs` 網址 | 混打保留常見網址協定的大小寫；從游標前的組字辨識協定與 `://`，接續的英數、標點以半形原樣插入 | `platform/smart_input/url.rs`、`platform/smart_input/official.rs`、`platform/smart_input_windows.rs` |
| `core/src/engine.rs` 英文正式寫法 | 上游的表查不到時，再查一份多字產品名（如 `claudecode` → `Claude Code`）；使用者自訂的寫法排在兩者之前，開啟引擎時一次載入。上游英文與原鍵混打都經同一個查詢。英文詞的候選寫法去掉空格再產生，可選回原本打的字 | `prepare-smart-input.ps1`、`platform/smart_input/official.rs`、`platform/smart_input/multiword-names.txt` |
| `core/src/engine.rs` 原鍵混打英文補全 | 即時預測開啟時，原鍵混打的英文段也有預測列，單字與排序取自上游英文段的補全（`run_row_for`）；大小寫與正式寫法改用原鍵混打的規則。選字後英文段仍開著，視同以 Shift 輸入的英文。目前詞段（反白）是整個英文段，與上游英文段一致 | `prepare-smart-input.ps1`、`platform/smart_input/completion.rs` |
| `core/src/engine.rs` 字根提示與預測 | 字根提示顯示時，組字左右移動保留原預測列。選取預測仍以原讀音範圍取代，從組字中間開一般候選時使用游標所在詞段。上游的預測列只在游標位於結尾時存在，所以這兩條只在字根提示保留預測列時起作用 | `prepare-smart-input.ps1`、`platform/smart_input_windows.rs`、`windows/src/tsf/keys.rs` |
| `core/src/engine/layout_switch.rs` 欄位登記 | 將 Windows 覆蓋加入 `Engine` 的欄位登記進上游的 `engine_fields!` 清單，並於就地切換鍵盤排列時重設暫態欄位 | `prepare-core.ps1` |
| `core/src/engine.rs` 資源 | 常駐快取共用不可變詞庫、詞包、數字表、英文比較表、模型、會意與常談，快取鍵包含所選詞包、各詞表與模型配套。正式與聊天文體的工作階段共用同一份模型，載入時先定文體，另一文體的 trigram 在用到時才補載；直接呼叫上游 `load_lm` 則維持「只載入目前文體」的契約。個人詞典按「讀音＋字詞」替換相同的內建列，保留 `manual` 保護與詞包標記；建好的個人核心以上游 SJLX 格式寫到詞典旁 `lexicon-cache\personal-<內容雜湊>.sjlx` 再映射，它的預測索引也以上游 SJPI 格式寫在同資料夾（檔名含模型雜湊），寫入或檢查失敗就照舊留在記憶體；換詞典後下次載入刪掉其他個人快取。模型資料夾內的 `predidx-core.sjpi` 若是替其他詞庫、模型或推導版本建的（例如更新後的下載配套），改在記憶體建表，不讓載入失敗；資料夾在 data 以外時另在背景重建該檔，下次直接映射；安裝目錄 `models\` 裡的配套核心寫不進去，改由 manager 在加入配套與每次更新時建好。損壞的索引仍照上游載入失敗。上游每開一個引擎就為每份詞包加權表各掃一次詞庫文字檔，這裡改成一次掃完所有表，並記住結果到加權表或詞庫檔改變為止；檢查規則與錯誤訊息不變。冷載入時加權檢查、主模型與讀音表各在一個執行緒進行 | `prepare-resident.ps1`、`platform/resident_windows.rs`、`platform/word_boost_windows.rs`、`resident_files_windows.rs`、`platform/resident_rerank_windows.rs`、`platform/resident_predidx_windows.rs`、`platform/input_windows.rs`、`platform/lexicon_windows.rs` |
| `core/src/learn_store.rs` | 學習資料夾的 DACL 加上 `OICI`，並把資料夾與學習檔的擁有者固定為目前使用者。上游的資料夾只放學習檔，所以不帶繼承；Windows 的設定、詞庫與更新下載也在裡面，沒有繼承時，管理員權限建立的檔案會讓一般權限無法存取。仍只寫入物件本身，既有檔案與硬連結對端不受影響 | `prepare-learning-access.ps1` |
| `core/src/digits.rs` | 混打專用的欄位正規化查詢 `Legal::tail_units_mixed` 與 `Scorer::decide_mixed`（混打關閉時與上游一致） | `prepare-smart-input.ps1` |
| `core/src/ffi.rs` | 追加 Windows 專用的輸入選項、標點、讀音、聯想與混打 ABI（`shanjie_windows_*`），不改上游既有簽名 | `platform/*_windows_ffi.rs`、`windows/src/engine.rs` |
| `core/Cargo.toml` | 加入資料映像建置工具 `map-lexicon`、`map-predidx`、`map-english` | `prepare-lm.ps1`、`platform/map_*.rs` |
| `core/src/mmap.rs` | 開檔時允許刪除共用，更新與替換檔案不必等核心結束 | `prepare-lm.ps1` |

prepare 腳本以確切錨點核對替換位置，錨點對不上就失敗。不要為了通過而移除檢查。上游日後提供相同的正式 API 時，應遷移並刪除對應覆蓋。

## 只在 Windows 前端

| 範圍 | 位置 |
| --- | --- |
| Ctrl 標點、反引號特殊輸入、快捷鍵政策 | `windows/src/input.rs`、`tsf/keys.rs` |
| 中英／全半形切換、工作列模式按鈕 | `windows/src/tsf/keys.rs`、`tsf/mode.rs`、`native.rs` |
| TSF 組字、提交、游標、sink、COM lifetime | `windows/src/tsf/` |
| 候選窗繪製、滑鼠點選、DPI 定位、組字面板 | `windows/src/candidate.rs`、`tsf/candidates.rs` |
| 設定檔、詞庫／學習保存、WinUI 綁定、跨實例通知 | `shared/`、`windows/src/profile.rs`、`bridge.rs`、`native.rs`、`ui/` |
| 初始設定（第一次開啟設定時的介紹、題目、動畫示範與試打） | `ui/QuickSetupView.xaml`、`ui/Setup/`、`ui/Controls/` |
| 中英文之間自動加空格、依 App 自動選聊天／書面 | `shared/src/spacing.rs`、`shared/src/profile.rs`、`tsf/` |
| 語意校正與預測的背景工作 | `windows/src/engine.rs`、`broker/`、`prediction_worker.rs`、`tsf/rerank.rs` |
| 常駐核心、管道 broker、使用者模型管理 | `windows/src/broker.rs`、`broker/`、`bin/featherkey-core.rs`、`model_store.rs`、`shared/src/models.rs` |
| 註冊、安裝、更新、解除安裝、WER 排除 | `windows/src/registration.rs`、`installer.rs`、`wer.rs`、`bin/featherkey-manager.rs` |
| 原生檔案的產品名稱與版本資訊 | `windows/build.rs`、`windows/winres.rs` |

上游的聊天／正式權重、詞庫、beam decoder 與 bigram scorer 都沒有改。

## 平台差異

只在 Windows 前端，和核心無關：

- **語意校正**由常駐核心在每個會話的背景執行緒執行，一般 Enter 不等待或套用背景結果，移動組字游標時捨棄待套用的結果，增刪文字後可再校正；上游在背景佇列跑完後回主執行緒套用。
- **依 App 自動**選聊天／書面以執行檔名稱判斷（`[engine] chat_apps`）。
- **內建模型在安裝時下載**：`Featherkey-Windows-Setup.exe` 不附 `MODEL-SOURCES.json` 列出的內建模型檔，安裝畫面先問 manager 缺哪些（`models-needed`），從上游 release 下載（讀不到改用本 repo 的 `upstream-models` 鏡像），校驗 SHA-256 後交給 manager，manager 在安裝目錄裡再校驗一次。更新時沿用目前安裝中雜湊相同的檔案，以硬連結共用，不重新下載。`Featherkey-Windows-Setup-Offline.exe` 內含完整模型。由建置從詞庫與 bigram 推導的 `predidx-core.sjpi` 兩種安裝檔都附。
- **自動檢查更新**與**更新通道**存在 `%LOCALAPPDATA%\Featherkey\` 的獨立檔案，不在 `profile.ini`。

## 模型遷移

舊版使用者下載的 v1 配套保存 `.winmap`。第一次讀取時，若下載快取（`Models/Assets/<sha256>`）還在，就複製回 `bigram.sjlm` 並改寫收據，刪除 `.winmap`；快取不在時提示重新取得該配套。內建配套隨安裝更新。

## 測試

`scripts/test-core.ps1` 在獨立的 `build/test` 樹跑上游 core 的全部單元與整合測試（包括上游的 Windows 學習儲存測試），使用完整原始模型組。Windows 只做以下調整，其餘斷言照上游：

- 符號連結改為複製；不存在的來源以資料夾代替（同樣是「存在但讀不到」）。
- `learn_store_win` 的 `junction_and_symlink_defenses` 需要開發人員模式或系統管理員權限才能建立符號連結，一般驗證不執行。
- Windows 自己的組字政策預設關閉時與上游相同，上游斷言不改寫；開啟後的行為由 `platform/` 內的單元測試涵蓋。
