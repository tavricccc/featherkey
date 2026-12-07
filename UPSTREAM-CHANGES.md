# 上游差異

核心、詞庫、詞包與模型取自 [善解輸入法](https://github.com/Nanako0129/BopoMola)（原作者 Nanako0129）v1.0.0（`391a31d9`），固定提交以 `UPSTREAM.json` 為準。子模組與模型清單優先讀官方倉庫，讀不到才改用[鏡像](https://github.com/tavricccc/shanjie-upstream-backup)；附件大小與 SHA-256 照常核對，既有收據的來源與 ID 不改寫。各版變更見 [Changelog](Changelog.md)。

`upstream/shanjie` 的追蹤檔案保持原樣。`scripts/prepare-core.ps1` 每次把上游 core 複製到 `build/core`，再套用下表的覆蓋。**子模組沒改，不代表建出來的核心等於上游**：原鍵混打、選字學習預覽、讀音項與 128 音節上限都是核心行為變更，不是改設定就能做到。

## 直接採用上游

v1.0.0 已提供的功能一律改用上游版本，移除 Windows 自己的實作：

- SJLX 主詞庫映像、模型與詞類表的唯讀映射（`core/src/mmap.rs`）。內建配套直接出貨上游的 `bigram.sjlm`，不再轉成 `.winmap`。上游映射後即關閉檔案控制代碼，映射中的檔案可以用改名替換，不能截斷。
- 學習儲存（`core/src/learn_store.rs`，含 Windows ACL、junction 與完整性等級檢查）。檔案格式不變，`learning.tsv` 直接沿用。
- 按鍵方案（`shanjie_engine_set_key_scheme`）、直欄三欄展開（`set_vertical_expand`）、候選翻頁（`shanjie_engine_page`，兩端循環）、標點排列（`set_punct_layout`）與部分符號半形（`set_half_punct`，27 鍵遮罩）。
- 共用唯讀 Core 與個別 Pack Layer、串流詞庫、預測索引、WORD_BOOST、SLOWKEY-1 前綴表、Prefix KV Cache 與標點候選（含 `。` 改選 `……`）。之前因 p95 門檻沒採用的 SLOWKEY-1，現在隨上游核心一起使用。
- v1.0.0 升版時移除了已由固定提交提供的舊回補。固定點之後的個別回補另列於本文。

## 六詞補讀音

回補 Nanako Tsai 的 [BopoMola #244](https://github.com/Nanako0129/BopoMola/pull/244)，保留八列手動資料、十列疊加詞庫、分數及來源授權。出貨的兩個詞庫檔與合併提交 `8d523b57` 的 Git blob 一致。同步數字層、dev302、前文重播及探針的核心比對資料，並依固定點與補丁重建 SJLX。

## SJPI 主預測索引

回補 [BopoMola #247](https://github.com/Nanako0129/BopoMola/pull/247) 的上游 SJPI v1（合併提交 `11c09b71`）。建置從 SJLX 與內建 `bigram.sjlm` 產生 `predidx-core.sjpi`，與相符模型放在同一目錄。載入時保留上游的格式、內容／來源雜湊與封頂驗證。Windows 的共用預測索引依模型和索引檔案快取，背景工作持有映射直到釋放。沒有索引的配套和個人詞典沿用執行時建表。

## 核心覆蓋

| 上游來源 | Windows 建置副本的變更 | 維護來源 |
| --- | --- | --- |
| `core/src/learn.rs` | 選字預覽以異動日誌撤回更新、新增與淘汰的紀錄；計分與衰減不變 | `platform/selection_journal_windows.rs`、`prepare-selection-learning.ps1` |
| `core/src/engine.rs` 選字學習 | 數字鍵、Enter、滑鼠及預測選字先建立可回復的學習，提交時保存一次。分段 Enter 保留前綴的讀音與選字標記，取消或刪改時撤回暫存學習 | `prepare-selection-learning.ps1`、`platform/selection_learning_windows.rs` |
| `core/src/engine.rs` 確認詞 | 選字標記 `picked`；確認詞參與組字解碼、候選窗與預測列排序；改選過的單字依選字記錄往第一頁移；學習開啟、清除與忘記時一併處理確認詞檔 | `prepare-selection-learning.ps1`、`platform/selection_learning_windows.rs`、`platform/confirmed_words_windows.rs` |
| `core/src/engine.rs` 候選 | 上游開好的詞庫候選窗後面補 Windows 項目：讀音項（`reading_item`）放最後；原鍵混打時，原始按鍵接在反白項之後。方案 1 下反引號打出的全形符號照方案 0 列替代項 | `prepare-candidates.ps1`、`platform/input_windows.rs` |
| `core/src/engine.rs` 按鍵 | `key` 改為 Windows 入口（上游原函式改名 `key_original`），兩種按鍵方案都經過它：字面數字、可關閉的單獨聲調、純注音輸出、「標點保留未完成讀音」（掛在上游 `insert_punct`／`insert_half_punct`）、原鍵混打與容錯、Enter 只提交游標前。原鍵混打用的英文詞表由 Windows 以上游工具產生，核對 v0.6.0 記錄的雜湊後編進核心 | `prepare-keys.ps1`、`prepare-smart-input.ps1`、`platform/key_options_windows.rs`、`platform/smart_input_windows.rs`、`platform/composition_windows.rs` |
| `core/src/engine.rs` 組字上限 | Windows 選項位元 30 把方案 1 的逐段送出上限從 31 提高到 `MAX_SYLLABLES`（128） | `prepare-smart-input.ps1` |
| `core/src/engine.rs` 資源 | 常駐快取共用不可變詞庫、詞包、數字表、英文比較表、模型、會意與常談，快取鍵包含所選詞包、各詞表與模型配套。個人詞典按「讀音＋字詞」替換相同的內建列，保留 `manual` 保護與詞包標記 | `prepare-resident.ps1`、`platform/resident_windows.rs`、`platform/input_windows.rs` |
| `core/src/digits.rs` | 混打專用的欄位正規化查詢 `Legal::tail_units_mixed` 與 `Scorer::decide_mixed`（混打關閉時與上游一致） | `prepare-smart-input.ps1` |
| `core/src/ffi.rs` | 追加 Windows 專用的輸入選項、標點、讀音、聯想與混打 ABI（`shanjie_windows_*`），不改上游既有簽名 | `platform/*_windows_ffi.rs`、`windows/src/engine.rs` |
| `core/Cargo.toml` | 加入 SJLX 映像建置工具 `map-lexicon` | `prepare-lm.ps1`、`platform/map_lexicon.rs` |

prepare 腳本以確切錨點核對替換位置，錨點對不上就失敗。不要為了通過而移除檢查。上游日後提供相同的正式 API 時，應遷移並刪除對應覆蓋。

回補 [BopoMola #264](https://github.com/Nanako0129/BopoMola/pull/264) 的醫療／法律詞包位元及詞包專屬加權表，來源合併提交 `8366abdc`。Windows 的本機、常駐及個人詞典路徑共用基底表，再依每個引擎啟用的詞包讀取加權。這次回補涵蓋核心與測試，出貨維持既有五個詞包。

## 只在 Windows 前端

| 範圍 | 位置 |
| --- | --- |
| Ctrl 標點、反引號特殊輸入、快捷鍵政策 | `windows/src/input.rs`、`tsf/keys.rs` |
| 中英／全半形切換、工作列模式按鈕 | `windows/src/tsf/keys.rs`、`tsf/mode.rs`、`native.rs` |
| TSF 組字、提交、游標、sink、COM lifetime | `windows/src/tsf/` |
| 候選窗繪製、滑鼠點選、DPI 定位、組字面板 | `windows/src/candidate.rs`、`tsf/candidates.rs` |
| 設定檔、詞庫／學習保存、WinUI 綁定、跨實例通知 | `shared/`、`windows/src/profile.rs`、`bridge.rs`、`native.rs`、`ui/` |
| 快速設定（第一次開啟設定時的範本、細節與動畫示範） | `ui/QuickSetupView.xaml`、`ui/Setup/`、`ui/Controls/` |
| 中英文之間自動加空格、依 App 自動選聊天／書面 | `shared/src/spacing.rs`、`shared/src/profile.rs`、`tsf/` |
| 語意校正與預測的背景工作 | `windows/src/engine.rs`、`broker/`、`prediction_worker.rs`、`tsf/rerank.rs` |
| 常駐核心、管道 broker、使用者模型管理 | `windows/src/broker.rs`、`broker/`、`bin/featherkey-core.rs`、`model_store.rs`、`shared/src/models.rs` |
| 註冊、安裝、更新、解除安裝、WER 排除 | `windows/src/registration.rs`、`installer.rs`、`wer.rs`、`bin/featherkey-manager.rs` |
| 原生檔案的產品名稱與版本資訊 | `windows/build.rs`、`windows/winres.rs` |

上游的聊天／正式權重、詞庫、beam decoder 與 bigram scorer 都沒有改。

## 與上游行為仍不同之處

- **操作範本**：Windows 範本（微軟注音風格）使用上游按鍵方案 1 加直欄三欄展開，上游範本使用方案 0，兩者的按鍵規則都照上游。v1.0.0 起移除候選錨點、開候選鍵、空白鍵操作、Right／Up／Enter／Backspace／Esc 等開關與逐鍵標點開關；schema 11 一次遷移，上游範本把關掉的標點鍵併入半形遮罩。
- **標點**：Windows 範本照方案 1 規則 2m，Shift＋符號鍵與 6 個單按符號鍵輸入半形 ASCII，標點排列與部分符號半形不作用，設定頁只在上游範本顯示這兩項。
- **原鍵混打**（`[input] mixed_input`）是 Windows 專屬：按鍵排不成合法注音就當英文，原始按鍵留在組字區，聲調完成後轉中文，候選保留原始按鍵。選用時組字面板固定開啟。混打方式是單選（關閉、上游判斷、原鍵混打）。
- **純注音輸出**（`[input] zhuyin_only`）是 Windows 專屬，預設關閉：注音符號與聲調逐鍵以字面輸出，不開候選、預測或聯想。
- **讀音項**（`[candidates] reading_item`）：打出的注音排在候選最後一項，Windows 範本預設開、上游範本預設關。「空白鍵輸入注音符號」關閉時固定提供。
- **Enter 只提交游標前**（`[candidates] enter_to_cursor`）：Windows 範本預設開。分段 Enter 沿用選字學習的前綴。
- **選字學習預覽**：選字立即建立暫存記憶，改選、刪字或取消時撤回，提交時寫入一次。
- **確認詞**：同一讀音的二至四字詞改選（數字鍵、Enter、滑鼠或預測列）並完整送出三次後，成為組字預設與候選第一，原本第一項移到第二。只改一字的詞庫詞（「原件」改「原鍵」）與含詞庫詞的整句（「彈水阿給」）也算。之後改選同讀音的其他詞並送出一次就改用它。上游的新詞學習遇到強勢詞庫詞（如「元件」）不學，這是 Windows 新增的行為，跟著「學習我的選字偏好」開關。確認詞存在學習資料夾的 `confirmed/learning.tsv`（同一套上游學習儲存），不寫進上游的 `learning.tsv`；「忘記詞語」與「清除選字學習」都會清掉。
- **預測列與候選的學習排序**：預測列優先列出符合讀音的確認詞，部分讀音也適用；組字已顯示的多字詞，讀音與前文都符合選字記錄時仍排在預測列第一。改選並送出過的單字，在相同前文與讀音的候選窗每次往前移一格，最多到第一頁。
- **128 音節上限**：Windows 範本達 128 個單元時逐段送出最前面的詞；上游方案 1 的上限是 31。
- **單獨聲調**（`[input] standalone_tones`）：Windows 範本預設關，閒置按聲調鍵輸入字面數字。上游範本照上游。
- **單按數字鍵**：Windows 顯示並送出數字本身，按鍵仍保留，後續可組成注音（`184` 是「爸」）。上游顯示未完成注音。
- **組字面板**（`[candidates] reading_panel`）是 Windows 專屬，預設關閉；開啟後在候選窗位置顯示整句組字並標出游標所在的字。
- **候選窗方向**由 `[candidates] layout=vertical|horizontal` 決定，Windows 範本為直向，上游範本為橫向。
- **單按 Shift 切換中英**：Windows 保留，兩個範本預設開。上游 v1.0.0 的 Windows 版刻意不做，這裡因微軟注音使用者習慣保留。
- **「標點保留未完成讀音」**（`[input] punctuation_keeps_reading`）：新設定檔預設關，與上游相同；舊版升級的設定檔設為開。
- **反引號＋標點**：Windows 範本預設開，上游範本關。打出的全形符號在方案 1 下按 ↓ 仍列上游標點表的替代項（例如「 的 『《），方案 1 原本只列符號本身；Ctrl＋符號的 6 個標點與聲調符號照上游只列自己。
- **單按數字後接符號**：方案 1 下單按數字（顯示為數字）或原鍵混打顯示的數字後按符號鍵，數字保留在組字區、符號接在後面（`1` 再 `Shift+5` 是 `1%`）；上游方案 1 會丟掉未完成讀音、只送出符號。
- **全形模式**：方案 1 在沒有組字時把 Shift＋字母與符號鍵交給 App；Windows 在全形模式下改由輸入法送出全形字元。
- **英文段的 Tab**：Windows 範本進入英文補全列後，Tab 補上反白的字並留在組字中。
- **語意校正**由常駐核心在每個會話的背景執行緒執行，Enter 最多等 100 毫秒；上游在背景佇列跑完後回主執行緒套用。
- **依 App 自動**選聊天／書面以執行檔名稱判斷（`[engine] chat_apps`）。
- **上游範本仍與上游不同**：`add_word=1`（雙 Ctrl 加詞，上游沒有）；`glass_tint=42`（Windows 玻璃視窗有最低濃度）。
- **自動檢查更新**與**更新通道**存在 `%LOCALAPPDATA%\Featherkey\` 的獨立檔案，不在 `profile.ini`，上游沒有對應。

## 模型遷移

舊版使用者下載的 v1 配套保存 `.winmap`。第一次讀取時，若下載快取（`Models/Assets/<sha256>`）還在，就複製回 `bigram.sjlm` 並改寫收據，刪除 `.winmap`；快取不在時提示重新取得該配套。內建配套隨安裝更新。

## 測試

`scripts/test-core.ps1` 在獨立的 `build/test` 樹跑上游 core 的全部單元與整合測試（包括上游的 Windows 學習儲存測試），使用完整原始模型組。Windows 只做以下調整，其餘斷言照上游：

- 符號連結改為複製；不存在的來源以資料夾代替（同樣是「存在但讀不到」）。
- `learn_store_win` 的 `junction_and_symlink_defenses` 需要開發人員模式或系統管理員權限才能建立符號連結，一般驗證不執行。
- Windows 自己的組字政策預設關閉時與上游相同，上游斷言不改寫；開啟後的行為由 `platform/` 內的單元測試涵蓋。
