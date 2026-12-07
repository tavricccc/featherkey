# 微軟注音對照與設定索引

對照 [Microsoft Support 繁體中文 IME](https://support.microsoft.com/en-us/windows/hardware/input-devices/microsoft-traditional-chinese-ime) 與 [Microsoft Learn 繁體中文輸入指南](https://learn.microsoft.com/en-us/globalization/input/traditional-chinese-ime)（核對於 2026-11-06），列出兩份操作範本的鍵位與每個設定。

Windows 範本使用上游的按鍵方案 1（微軟注音的按鍵習慣，依 Win11 微軟注音實測）加直欄三欄展開，上游範本使用方案 0。兩者的按鍵規則都照上游 `docs/spec/keys-and-composition.md` §4.1／§4.1.1，本專案不另設按鍵開關。即時讀音預測與選字後聯想預設關閉；Caps Lock、學習、拼音空白與反引號標點用專案自訂的值；注音讀音項排在候選最後一項；語意校正、ACG／IT 詞包、依 App 排名、雙 Ctrl 加詞與混打（預設上游判斷）預設開啟，明顯改變體驗。這些是本專案的選擇，不是微軟的出廠值。候選排序、整句解碼與學習仍是輕羽注音的，沒有重製微軟的私有引擎。

## 模型

使用上游 Release 內建的模型；設定的一般頁可下載上游發布的其他相容模型。模型與詞類表的搭配沿用上游的規定。即時預測是獨立開關，和模型無關。

## 按鍵與狀態

| 狀態／按鍵 | Windows 範本（方案 1） | 上游範本（方案 0） |
| --- | --- | --- |
| 未完成注音＋空白 | 完成第一聲，不開候選 | 相同 |
| 未完成注音＋Enter | 不動作 | 照上游規則表 |
| 完整組字＋↓ | 開候選：游標在句首／句中時從游標往右列詞，在句尾時只列最後一字；目前顯示的詞排第一 | 開候選，範圍是游標左邊連續的音節 |
| 完整組字＋空白 | 插入半形空白單位，組字繼續 | 開候選 |
| 完整組字＋↑ | 換游標前那個字，第三次開單字候選窗 | 不動作 |
| 完整組字＋Tab | 不動作 | 照上游規則表 |
| 一般 Enter | 提交；`enter_to_cursor` 開時只提交游標前，固定多字詞不拆開 | 相同 |
| 組字中 Shift＋Enter | 提交整句，不換行 | 照上游規則表 |
| 候選中 ↑／↓ | 逐項選字，兩端循環 | 逐項選字，兩端停住 |
| 候選中空白、PageUp／PageDown | 整頁翻（九項，展開時 27 項），兩端循環 | 空白下一頁並從末頁回首頁 |
| 候選中 Tab／→ | 超過九項時展開三欄；展開後 →／← 換欄 | 照上游規則表 |
| 候選中 1–9 | 選目前頁（展開時目前欄）的候選 | 選目前頁的候選 |
| 候選中 Enter | 選字並關窗，組字留著 | 相同 |
| 候選中 Shift＋Enter／Esc | 關窗，組字不變 | Esc 關窗 |
| 候選中 Backspace、←、Home、Delete、注音鍵 | 不動作，窗開著 | 照上游規則表 |
| Shift＋符號鍵、單按 `` ` = [ ] \ ' `` | 半形 ASCII；組字中插入半形單位 | 中文標點，照標點排列與部分符號半形設定 |
| Ctrl／Ctrl＋Shift＋標點 | 插入組字（`ctrl_punctuation`，預設開） | 預設關 |
| 組字中 Shift＋字母 | 插入一個大寫字母單位；未完成注音時丟掉注音直接送出大寫 | 開英文段 |
| 組字達 128 個單元 | 逐段送出最前面的詞，留下的組字繼續編輯（上游方案 1 是 31 個單元） | 一次送出整句 |
| 未完成注音 Backspace | 刪畫面最後的注音，韻母→介音→聲母 | 相同 |
| 數字鍵盤 | 輸入字面字元；候選開啟時 1–9 仍選字 | 相同 |
| 雙按 Ctrl | 反白字詞後加詞（`add_word`） | 相同 |
| Win 快捷鍵 | 交給 Windows | 相同；Win＋Backspace 不會忘記學習 |
| App 的 Ctrl／Alt 快捷鍵 | 通過；只攔截已啟用的明確 IME 快捷鍵 | 相同 |

原鍵混打、純注音輸出與讀音項在兩種方案下都由 Windows 覆蓋處理，見 [UPSTREAM-CHANGES.md](../UPSTREAM-CHANGES.md)。是否與微軟注音完全一致，仍需在真實 App 中對照。

## 逐項開關

W／S 為全新 Windows／上游範本的值。在設定中載入操作預設只改操作、候選與預測；標「保留」的項目不會被覆寫。目前 schema 11。

| 設定分類與 INI key | 設定頁／作用 | W／S |
| --- | --- | --- |
| `profile.interaction` | 按鍵習慣：微軟注音（上游方案 1）／空白選字（方案 0） | windows／shanjie |
| `engine.model_id` | 一般：內建或已下載的模型 | 內建；保留 |
| `engine.ranking` | 一般：依 App 自動／聊天／正式權重 | auto／auto；保留 |
| `engine.chat_apps` | 自動時算聊天的程式；未設定用內建清單 | 未設定；保留 |
| `engine.acg_pack`／`engine.it_pack`／`engine.quote_pack` | 動漫遊戲／資訊 AI／經典台詞詞包。動漫與遊戲詞說明顯示套件內 `acg.json` 的資料更新日期。[BopoMola #183](https://github.com/Nanako0129/BopoMola/pull/183) | 1、1、0；保留 |
| `engine.rerank`／`engine.rerank_level` | 語意校正與等級 | 1、standard；保留 |
| `engine.fuzzy_en_eng`、`fuzzy_zh_z`、`fuzzy_ch_c`、`fuzzy_sh_s`、`fuzzy_adjacent` | 模糊音與鄰鍵打錯 | 全 0；保留 |
| `engine.prediction` | 未完成讀音的即時預測 | 0／1 |
| `engine.demote` | 避免特定敏感詞排名過高，詞仍可選 | 1／1；保留 |
| `input.chinese` | 一般：預設中文／英文 | 1／1；保留 |
| `input.full_width` | 一般：預設全／半形 | 0／0；保留 |
| `input.keyboard` | 跟隨 TSF profile／標準／倚天／漢語／臺灣拼音 | 0／0；保留 |
| `input.caps_lock_english` | Caps Lock 暫時輸入英文；關閉時仍輸入注音 | 0／1 |
| `input.mixed_input`／`input.upstream_english` | 中英混打與切換：關閉／原鍵混打／上游英文，三選一（兩個都開的舊設定讀成原鍵混打） | 兩個範本都是 0、1，預設上游英文 |
| `candidates.reading_panel` | 組字面板：顯示整句組字並標出游標所在的字，可依需要開啟；原鍵混打時固定開啟 | 0／0 |
| `input.english_overwrite` | 上游判斷：重打同一個位置算英文 | 0／0，保留使用者已儲存的值。限標準注音 |
| `input.english_key_order` | 上游判斷：聲調後音節不存在、注音鍵沒照順序算英文 | 1／1（舊設定檔保留原值）；限標準注音 |
| `input.english_reversal_guard` | 上游判斷：快打時鍵序顛倒不當英文 | 1／1；限標準注音 |
| `input.mixed_tolerance` | 原鍵混打片段的相鄰重複鍵容錯 | 0／0 |
| `input.alphanumeric` | 拼音鍵盤無法轉換的序列輸出實際英數；注音鍵盤只用在引擎失敗的後備，注音的英文判斷靠混打 | 1／0 |
| `input.cjk_spacing` | 中英文之間自動加空格 | 0／0；保留 |
| `input.punctuation_keeps_reading` | 標點保留未完成的注音 | 0／0 |
| `input.space_inputs_zhuyin` | 空白鍵把無法轉換的按鍵當注音符號；關閉時照原樣輸出，並固定提供注音讀音項 | 1／1 |
| `input.pinyin_space_converts` | 拼音按一次空白轉換；關閉為分隔／雙空白 | 0／0 |
| `input.standalone_tones` | 沒有組字時，聲調鍵輸入聲調符號 | 0／1 |
| `punctuation.style` | 標點排列：apple／mcbopomofo（只在上游範本作用） | apple／apple |
| `punctuation.half_punct`／`half_punct_mask` | 部分符號使用半形與 27 鍵遮罩（只在上游範本作用） | 0、上游 14 鍵／相同 |
| `input.context` | 使用少量游標前文作為本機選字及學習前文 | 1／1；保留 |
| `input.associations` | 數字／滑鼠選字後的後續詞聯想 | 0／0 |
| `input.learning` | 學習明確選字並在提交時記錄 | 1／1；保留 |
| `input.dictionary` | 設定頁編輯、原子保存的個人詞庫 | 保留內容／路徑 |
| `candidates.enter_to_cursor` | Enter 只提交游標前；固定詞不拆開 | 1／0；舊設定缺值為 0 |
| `candidates.reading_item` | 候選清單最後一項提供打出的注音本身 | 1／0 |
| `shortcuts.shift_toggle` | 單按 Shift 中英切換 | 1／1 |
| `shortcuts.shift_side` | 左右／左／右 Shift | 0／0 |
| `shortcuts.ctrl_space_toggle` | 額外 Ctrl＋空白中英切換 | 0／0；保留 App 補全 |
| `shortcuts.shift_space_toggle` | Shift＋空白全半形 | 1／0 |
| `shortcuts.ctrl_punctuation` | Ctrl／Ctrl＋Shift 標點 | 1／0 |
| `shortcuts.backquote_symbols` | 反引號＋標點 | 1／0 |
| `shortcuts.code_input` | 反引號＋U 的 Unicode 字碼，按 Space 或 Enter 結束；微軟另有反引號＋B 的內碼輸入，這裡不提供 | 1／0 |
| `shortcuts.symbol_keyboard` | Ctrl＋Alt＋逗號符號候選清單，中英文模式都能開，選一個就離開；不是微軟的符號鍵盤 | 1／0 |
| `shortcuts.ctrl_backslash` | 上游的 Ctrl＋反斜線頓號 | 0／1 |
| `shortcuts.forget_candidate` | Ctrl＋Shift＋Backspace 忘記目前反白項的學習 | 0／1；學習開啟時生效 |
| `shortcuts.add_word`、`add_word_side`、`add_word_interval`、`add_word_shortcut` | 反白加詞的開關、哪一邊 Ctrl、雙按間隔、替代快捷鍵 | 1、0、450、0／相同 |
| `appearance.theme` | 系統／淺／深色 | 0／0；保留 |
| `appearance.font_size` | 候選 14–32 DIP | 16／16；保留既有值，舊 schema 未指定時保留 18 |
| `appearance.mode_indicator` | 中英切換的游標旁提示 | 1／1；保留 |
| `appearance.glass_tint` | 設定、安裝與更新視窗的玻璃濃度 | 42／42；保留 |

Ctrl 標點不再靠改成上游 Shift 標點來模擬，避免 Ctrl＋[ 變成『、Ctrl＋反斜線變成｜等錯誤。標點插入原組字，不先提交整句；Ctrl＋1／9／0 沒有 Shift 時不攔截；Ctrl＋Shift＋2～8 與 Ctrl＋減號（含 Shift）不支援，微軟寫的是通用規則。反引號標點共用同一份字元對照。個別非標準符號以 `windows/src/input.rs` 的表為本專案定義。

## 預測、學習與生命週期

- 即時預測只補完輸入中的讀音。未進入時無數字／反白，數字仍是注音鍵；Tab 進入後才用數字選詞。Windows 的 ↑↓ 在已進入列中移動，Tab／Shift＋Tab 保留預測列本身的進退操作，不會誤展開格狀；英文補全列已進入時，再按 Tab 補上反白的字（像指令列補全），改用 ←→／↑↓ 換項，上游範本照上游仍是下一項。滑鼠點選是明確選取。
- 聯想是選字後尚未輸入的後續詞，使用 Shift＋數字／滑鼠；Enter 提交並關閉。不是即時讀音預測，也不是一般 Enter／空白提交就要開的視窗。
- 關閉即時預測會清除目前列與反白；關閉聯想也會清除目前聯想。兩者保留既有組字。即時預測關閉時不建立預測索引。
- 開啟學習後，普通候選與新預測的明確選取沿用上游規則；Windows 以 mutex／重讀／epoch 協調保存與清除，不提供帳號／雲端同步。
- 變更鍵盤、排名、聊天程式清單、模型、詞包、語意校正、模糊音、詞庫、學習、按鍵習慣、前文、混打方式與英文判斷，或 `space_inputs_zhuyin` 時，先提交目前組字再換引擎（清單在 `shared/src/profile.rs` 的 `REBUILD`）；尚未轉換的拼音與字碼也保留其可見輸入。外觀、按鍵與預測開關透過通知套用。
- key／document／thread focus、layout destroy 都關閉候選；舊滑鼠 frame 不可選取新內容。這是生命週期與資料正確性，沒有提供「保留失焦候選」開關。

## 不做成虛假選項的功能

候選每頁最多九個，以及 128 個單元的組字上限仍是核心契約，不放沒有實作後端的頁數／無限組字選單。Windows 範本的表格由 Tab／→ 進入，顯示三欄。Backspace 順序採既有上游修正；「可省略韻母」沒有正式 API，因此沒有開關。

微軟私有候選排序、聯想模型、舊版相容引擎、私有詞庫匯入、IME Pad 手寫／筆畫／部首辨識、IME 工具列、字元集選項、學習資料匯入匯出、組字顯示屬性、雲端與搜尋都沒有實作，設定中也不提供。無聲調拼音分段是本專案自己的做法，不是微軟的。模式圖示右鍵直接開設定，沒有微軟的選單，全半形也沒有滑鼠入口。注音原文以候選清單最後一項提供（`reading_item`），沒有另外的按鈕。

## 遷移與通知

設定讀取只在記憶體中遷移舊 schema；明確儲存時才備份舊檔並寫回，遇到未知的新版 schema 不覆寫。遷移保留個人偏好、詞庫與學習，即時預測不會自己打開；退役的舊 key（如免聲調／簡拼、`tab_expands`、`right_expands`，以及 schema 11 移除的候選錨點、開候選鍵、空白／Right／Up／Enter／Backspace／Esc 開關與逐鍵標點開關）會移除或改寫。上游範本關掉的逐鍵標點併入半形遮罩。命令列與設定程式共用 `profiles/` 範本與同一套 Rust 邏輯。

儲存時以 v2 非同步通知新版實例，舊版 DLL 保留原本設定，避免共存時互相改寫。沒有 INI 監控或逐鍵查檔：直接改 INI 後，按「重新啟動輸入法」或重新啟用輕羽注音才會讀取。這個按鈕不終止 App，也換不掉 App 已載入的舊版 DLL。

## 可選的智慧組字

「中英混打與切換」提供關閉、原鍵混打、上游判斷三選一。以下例子說明原鍵混打模式，適用標準／倚天注音，拼音鍵盤時停用。上游英文模式限標準注音，Shift＋字母可開始英文組字段，Caps Lock 與 Shift＋Caps Lock 保留 Windows 實際大小寫。容錯只屬於原鍵混打，不改寫上游英文組字段。

- 從第一個按鍵顯示英數原文。例如標準鍵盤 `gj` 直接顯示在組字區，下方藍色小提示顯示 `ㄕㄨ`，沒有選字序號，也不能點選成字。
- 注音仍需完整讀音與聲調；`su3` 轉成「你」。未完成時按 Enter 保留英數原文，也可按 ↓／Tab 改回注音顯示後繼續操作。
- 本機常用英文辨識保留，`su3hello` 得到「你hello」，`callsu3` 得到「call你」。已辨識英文後空白保留空格；英文沒有自動補字。未知或短英文可按 Enter 保留原文。

「外觀」的 **介面與選字框主題** 同時控制設定窗與候選窗；跟隨 Windows 時讀取系統應用程式淺深色。深色候選為深灰底與淺色字，保持原有細邊線；高對比優先使用系統配色。
