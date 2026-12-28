# 微軟注音對照與設定索引

對照 [Microsoft Support 繁體中文 IME](https://support.microsoft.com/en-us/windows/hardware/input-devices/microsoft-traditional-chinese-ime) 與 [Microsoft Learn 繁體中文輸入指南](https://learn.microsoft.com/en-us/globalization/input/traditional-chinese-ime)（核對於 2026-11-06），列出兩份操作範本的鍵位與每個設定。

Windows 範本使用上游的按鍵方案 1（微軟注音的按鍵習慣，依 Win11 微軟注音實測）加直欄三欄展開，上游範本使用方案 0。兩者的按鍵規則都照上游 `docs/spec/keys-and-composition.md` §4.1／§4.1.1，本專案不另設按鍵開關。即時讀音預測與選字後聯想預設關閉；Caps Lock、學習與反引號標點用專案自訂的值；注音讀音項排在候選最後一項；語意校正、ACG／IT 詞包、依 App 排名、雙 Ctrl 加詞與混打（預設原鍵混打）預設開啟，明顯改變體驗。這些是本專案的選擇，不是微軟的出廠值。候選排序、整句解碼與學習仍是輕羽注音的，沒有重製微軟的私有引擎。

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
| 候選中 ↑／↓ | 逐項選字；在第一頁第一項（或已進入預測列的第一項）按 ↑ 收合，像 Esc；↓ 到末項後循環 | 逐項選字，兩端停住 |
| 候選中空白、PageUp／PageDown | 整頁翻（九項，展開時 27 項），兩端循環 | 空白整頁下一頁並從末頁回首頁（直排一樣整頁翻九項，展開時 27 項） |
| 候選中 Tab／→ | 超過九項時展開三欄；展開後 →／← 換欄 | 直排超過九項時 ←／→ 展開三欄；展開後 ←／→ 換欄，第一頁第一欄按 ← 收合；橫排照上游規則表 |
| 候選中 1–9 | 選目前頁（展開時目前欄）的候選 | 選目前頁的候選 |
| 候選中 Enter | 選字並關窗，組字留著 | 相同 |
| 候選中 Shift＋Enter／Esc | 關窗，組字不變 | Esc 關窗 |
| 候選中 Backspace、←、Home、Delete、注音鍵 | 不動作，窗開著 | 照上游規則表 |
| Shift＋符號鍵、單按 `` ` = [ ] \ ' `` | 半形模式預設輸入半形 ASCII，可在「自訂符號全／半形」逐鍵選擇寬度 | 中文標點，照標點排列與部分符號半形設定 |
| Ctrl／Ctrl＋Shift＋標點 | 插入組字（`ctrl_punctuation`，預設開） | 預設關 |
| 組字中 Shift＋字母 | 插入一個大寫字母單位；未完成注音時丟掉注音直接送出大寫 | 開英文段 |
| 組字達 128 個單元 | 逐段送出最前面的詞，留下的組字繼續編輯（上游方案 1 是 31 個單元） | 一次送出整句 |
| 未完成注音 Backspace | 刪畫面最後的注音，韻母→介音→聲母 | 相同 |
| 數字鍵盤 | 輸入字面字元；候選開啟時 1–9 仍選字 | 相同 |
| 雙按 Ctrl | 反白字詞後加詞（`add_word`） | 相同 |
| Win 快捷鍵 | 交給 Windows | 相同；Win＋Backspace 不會忘記學習 |
| App 的 Ctrl／Alt 快捷鍵 | 通過；只攔截已啟用的明確 IME 快捷鍵 | 相同 |

原鍵混打、純注音輸出與讀音項在兩種方案下都由核心覆蓋處理，見 [UPSTREAM-CHANGES.md](../UPSTREAM-CHANGES.md)。是否與微軟注音完全一致，仍需在真實 App 中對照。

### Windows 範本的其他處理

- **標點**預設使用微軟注音的配置。中文半形模式可在「標點符號 → 標點樣式」開啟「自訂符號全／半形」並逐鍵選擇寬度。開關預設關閉，關閉時保留選擇。全形模式統一輸出全形。反引號快捷鍵優先。沒有組字時，主鍵盤的符號與數字鍵盤的 `/ * - + .` 預設留在組字裡（`symbols_in_composition`）。關閉此項後，半形符號由 App 接收，指定全形的符號由輸入法直接送出。全形與半形符號都可用 ↓ 選替代項。反引號接 Shift＋反斜線輸入「｜」，按 ↓ 可選箭頭。
- **符號表**：保留舊版的符號家族與「……」「⋯⋯」「——」，補上小麥注音符號表（MIT 署名）和可查證的微軟注音候選。星號候選首頁可選「★」「☆」，各組純文字符號之後才接相關 emoji。自訂標點表照上游規則覆寫。[微軟注音使用說明](https://support.microsoft.com/zh-tw/windows/hardware/input-devices/microsoft-traditional-chinese-ime) · [公開符號對照表](https://www.tsjh.ntpc.edu.tw/p/404-1000-6387.php?Lang=zh-tw) · [BopoMola 的 Windows 11 實測](https://github.com/Nanako0129/BopoMola/blob/ced0bc6791cc06f1a2dc626fb1876e8ee6afa6df/docs/windows/ms-zhuyin-ref.md)
- **符號與表情面板**：符號與表情共用一個搜尋框。直接打注音，不必選字；聲調和每個字後面的韻母可省略，也可以打英文。方向鍵選取，Tab 換分類，Enter 輸入後面板留著，可以連續按，接著打字就是新的搜尋；Shift＋Enter 輸入並關閉。Esc 先清除搜尋再關閉，剛輸入過就直接關閉。滑鼠點選後面板留著，鍵盤還給 App；點面板以外的地方就關閉。輸入時先送出組字再接上符號。字型沒有的表情不列出；Windows 沒有國旗圖案，以兩個字母顯示。膚色變化不提供。密碼與私密欄位裡的選用不記進「最近使用」。
- **全形模式**：沒有組字時，Shift＋字母與符號鍵改由輸入法送出全形字元。
- **英文段的 Tab**：進入英文補全列後，Tab 補上反白的字並留在組字中。
- **組字反白**：只在游標移進句中時反白目前的詞段；詞段涵蓋整句時只反白游標所在的字。游標在句尾、還在往後打時不反白，沒有組字就不反白。

## 逐項開關

W／S 為全新 Windows／上游範本的值。在設定中載入操作預設只改操作、候選與預測；標「保留」的項目不會被覆寫。目前 schema 13。匯出的操作預設會寫入 schema 與匯出它的版本（`[preset] app_version`）；匯入舊 schema 會先遷移，比目前新的 schema 則拒絕並請使用者先更新。

| 設定分類與 INI key | 設定頁／作用 | W／S |
| --- | --- | --- |
| `profile.interaction` | 按鍵習慣：微軟注音（上游方案 1）／空白選字（方案 0） | windows／shanjie |
| `engine.model_id` | 一般：內建或已下載的模型 | 內建；保留 |
| `engine.ranking` | 一般：依 App 自動／聊天／正式權重 | auto／auto；保留 |
| `engine.chat_apps` | 自動時算聊天的程式；未設定用內建清單 | 未設定；保留 |
| `engine.acg_pack`／`engine.it_pack`／`engine.quote_pack` | 動漫遊戲／資訊 AI／經典台詞詞包。動漫與遊戲詞說明顯示套件內 `acg.json` 的資料更新日期。[BopoMola #183](https://github.com/Nanako0129/BopoMola/pull/183) | 全 1；保留 |
| `engine.medical_pack`／`engine.legal_pack` | 醫學與藥品詞包（17,294 詞）、法律與法規詞包（669 詞），連同詞包加權與保護表 | 1、1／1、1；保留 |
| `engine.astro_pack`／`engine.acgmeme_pack` | 命理與占星詞包（2,016 詞，連同詞包加權與保護表）、動畫迷因台詞詞包（110 句） | 1、1／1、1；保留 |
| `engine.rerank`／`engine.rerank_level` | 語意校正與等級 | 1、standard；保留 |
| `engine.fuzzy_en_eng`、`fuzzy_zh_z`、`fuzzy_ch_c`、`fuzzy_sh_s`、`fuzzy_adjacent` | 模糊音與鄰鍵打錯 | 全 0；保留 |
| `engine.prediction` | 未完成讀音的即時預測 | 0／1 |
| `engine.demote` | 避免特定敏感詞排名過高，詞仍可選 | 1／1；保留 |
| `input.chinese` | 一般：預設中文／英文 | 1／1；保留 |
| `input.full_width` | 一般：預設全／半形 | 0／0；保留 |
| `input.caps_lock_english` | Caps Lock 暫時輸入英文；關閉時仍輸入注音 | 0／1 |
| `input.mixed_input`／`input.upstream_english` | 中英文：關閉／原鍵混打／自動判斷，三選一（兩個都開的舊設定讀成原鍵混打） | 兩個範本都是 1、0，預設原鍵混打（既有設定檔保留原本選擇） |
| `input.zhuyin_only` | 純注音輸出：注音與聲調逐鍵以字面輸出，不開候選、預測或聯想 | 0／0 |
| `candidates.layout` | 候選排列：由上往下／由左到右 | vertical／horizontal |
| `candidates.reading_panel` | 組字面板：顯示整句組字並標出游標所在的字，可依需要開啟；原鍵混打時固定開啟 | 0／0 |
| `input.english_overwrite` | 自動判斷：重複打同一個位置算英文 | 0／0，保留使用者已儲存的值。限標準注音 |
| `input.english_key_order` | 自動判斷：聲調後音節不存在、注音鍵沒照順序算英文 | 1／1（舊設定檔保留原值）；限標準注音 |
| `input.raw_preedit` | 自動判斷：未完成音節顯示原始按鍵 | 0／0；限標準注音、可省略韻母關閉時生效 |
| `input.english_reversal_guard` | 自動判斷：快打時鍵序顛倒不當英文 | 1／1；限標準注音 |
| `input.mixed_tolerance` | 原鍵混打片段的相鄰重複鍵容錯 | 0／0 |
| `input.alphanumeric` | 引擎失敗時輸出實際英數的後備，平時英文判斷靠混打 | 1／0 |
| `input.cjk_spacing` | 中英文之間自動加空格 | 0／0；保留 |
| `input.punctuation_keeps_reading` | 標點保留未完成的注音 | 0／0 |
| `input.space_inputs_zhuyin` | 空白鍵把無法轉換的按鍵當注音符號；關閉時照原樣輸出，並固定提供注音讀音項 | 1／1 |
| `input.standalone_tones` | 沒有組字時，聲調鍵輸入聲調符號 | 0／1 |
| `punctuation.style`／`punctuation.windows_style` | 標點排列：上游範本用 `style`（apple／mcbopomofo）；微軟注音按鍵習慣用 `windows_style`（windows／apple／mcbopomofo，預設 windows），改選 Apple 或麥注音時可搭配部分符號半形 | apple、windows／apple、windows |
| `punctuation.half_punct`／`half_punct_mask` | 部分符號使用半形與 27 鍵遮罩（只在上游範本作用） | 0、上游 14 鍵／相同 |
| `punctuation.windows_custom_punct`／`windows_full_punct_mask` | 微軟注音在中文半形模式的逐鍵寬度。位元為 1 時該鍵輸出全形 | 關閉、遮罩 0／只在微軟注音按鍵習慣作用 |
| `punctuation.symbols_in_composition` | 沒有組字時，主鍵盤的半形符號及數字鍵盤的 `/ * - + .` 留在組字區，可按 ↓ 選替代符號（只在 Windows 範本作用）。關閉後，半形模式把這些鍵交給 App，全形模式直接送出全形符號 | 1／0 |
| `input.context` | 使用少量游標前文作為本機選字及學習前文 | 1／1；保留 |
| `input.associations` | 數字／滑鼠選字後的後續詞聯想 | 0／0 |
| `input.learning` | 學習明確選字並在提交時記錄 | 1／1；保留 |
| `input.dictionary` | 設定頁編輯、原子保存的個人詞庫 | 保留內容／路徑 |
| `input.english_writings` | 個人詞庫頁裡的英文寫法，另存一個檔案 | 預設空白；保留內容／路徑 |
| `candidates.enter_to_cursor` | Enter 只提交游標前；固定詞不拆開 | 1／0；舊設定缺值為 0 |
| `candidates.reading_item` | 候選清單最後一項提供打出的注音本身 | 1／0 |
| `shortcuts.shift_toggle` | 單按 Shift 中英切換 | 1／1 |
| `shortcuts.shift_side` | 左右／左／右 Shift | 0／0 |
| `shortcuts.ctrl_space_toggle` | 額外 Ctrl＋空白中英切換 | 0／0；保留 App 補全 |
| `shortcuts.shift_space_toggle` | Shift＋空白全半形 | 1／0 |
| `shortcuts.ctrl_punctuation` | Ctrl／Ctrl＋Shift 標點 | 1／0 |
| `shortcuts.backquote_symbols` | 反引號＋標點 | 1／0 |
| `shortcuts.code_input` | 反引號＋U 的 Unicode 字碼，按 Space 或 Enter 結束；微軟另有反引號＋B 的內碼輸入，這裡不提供 | 1／0 |
| `shortcuts.symbol_keyboard` | Ctrl＋Alt＋逗號開啟符號面板，中英文模式都能用 | 1／0 |
| `shortcuts.emoji_panel` | Win＋句號開啟表情面板。只在輕羽注音是目前視窗的輸入法時接手，其他輸入法、以系統管理員身分執行的 App，或關閉此項時，照樣開啟 Windows 的面板。Win＋分號一律留給 Windows | 1／0 |
| `shortcuts.ctrl_backslash` | 上游的 Ctrl＋反斜線頓號 | 0／1 |
| `shortcuts.forget_candidate` | Ctrl＋Shift＋Backspace 忘記目前反白項的學習 | 0／1；學習開啟時生效 |
| `shortcuts.add_word`、`add_word_side`、`add_word_interval`、`add_word_shortcut` | 反白加詞的開關、哪一邊 Ctrl、雙按間隔、替代快捷鍵 | 1、0、450、0／相同 |
| `appearance.theme` | 系統／淺／深色 | 0／0；保留 |
| `appearance.font_size` | 候選 14–32 DIP | 16／16；保留既有值，舊 schema 未指定時保留 18 |
| `appearance.mode_indicator` | 中英切換的游標旁提示 | 1／1；保留 |
| `appearance.glass_tint` | 設定、安裝與更新視窗的玻璃濃度 | 42／42；保留 |

Ctrl 標點不再靠改成上游 Shift 標點來模擬，避免 Ctrl＋[ 變成『、Ctrl＋反斜線變成｜等錯誤。標點插入原組字，不先提交整句；Ctrl＋1／9／0 沒有 Shift 時不攔截；Ctrl＋Shift＋2～8 與 Ctrl＋減號（含 Shift）不支援，微軟寫的是通用規則。反引號標點共用同一份字元對照。個別非標準符號以 `windows/src/input.rs` 的表為本專案定義。

### 與善解輸入法預設不同

Windows 另提供 Email 補全。中文原鍵混打（`input.email_mixed`）與半形英文模式（`input.email_english`）各自預設關閉，不隨操作預設分享。需開啟選字學習，可獨立於即時預測使用。單獨輸入同一完整信箱兩次才會記住，前三碼相符時按兩次 Tab 補全，Esc 關閉。設定可逐筆或全部刪除。信箱以純文字保存在本機個人資料夾，不在密碼或標為私密的欄位使用；應用程式未標示的無痕視窗無法辨識。

上游範本（S 欄）照善解輸入法的預設，只有下面幾項不同。和善解不同的新決定記在這裡。

| 項目 | 輕羽注音 | 善解輸入法 v1.3.2 |
| --- | --- | --- |
| 經典台詞（`engine.quote_pack`）、醫學與藥品詞（`engine.medical_pack`）、法律與法規詞（`engine.legal_pack`）、命理與占星詞（`engine.astro_pack`）、動畫迷因台詞（`engine.acgmeme_pack`） | 開。詞包一律預設開啟，上游之後新增的也是；schema 13 以前的設定檔升級時開啟一次，之後手動關閉會保留 | 關 |
| 中英混打（`input.mixed_input`／`input.upstream_english`） | 新設定檔預設「原鍵混打」（`1`、`0`），既有設定檔保留原本的混打模式 | 上游英文（自動判斷） |
| 資料讀取模式 | 速度優先（整檔映射）。Windows 實測每鍵 CPU 時間與 p95 延遲約為記憶體優先的一半，私有記憶體也較少；沒有設定可調 | 記憶體優先（分塊讀取） |
| 反白加詞（`add_word`） | 開 | 沒有這項功能 |
| 符號與表情面板（`symbol_keyboard`、`emoji_panel`） | 自己的面板，可用注音或英文搜尋符號與表情。只在 Windows 範本預設開啟 | v1.3.2 起是標點小鍵盤，照鍵盤排列標點，沒有搜尋與表情 |
| 玻璃濃度（`glass_tint`） | 42，有最低濃度 | 沒有這個設定 |
| 標點保留未完成讀音 | 新設定檔關；舊版升級的設定檔開 | 關 |
| 輸出模式（`input.zhuyin_only`／`input.simplified_output`） | 「中英文 → 文字輸出」的輸出模式三選一。簡體中文輸出用 OpenCC `tw2s` 轉換交給 App 的漢字（含內碼輸入的字），組字、候選與學習使用繁體 | 有簡體中文輸出，做法不同；沒有純注音輸出 |
| 字根查詢 | 「選字 → 字根提示」。送出後反查和組字時查字皆預設關，共用倉頡／速成碼表，預設倉頡。可點選結果，或按 ↑ 進字根列。組字內的 → 先移動游標，到末尾後可再按 → 開始選字根，從第一個結果按 ← 可回到原組字。Tab 進入預測詞，↓ 開一般候選；收合後可再按 ↑ 進字根列。只有兩個以上的字根才查字。字根結果保留在組字中，可繼續輸入或按 Enter 送出。反查在游標旁短暫顯示 | 沒有這些設定 |
| 網址與英文寫法 | 混打辨識為英文的 http、https、ftp、ftps、ws、wss、file 保留輸入大小寫，自訂寫法仍優先。接著輸入的冒號與 `://` 後連續的網址字元使用半形 | 套用英文正式寫法與標點設定 |
| 多字英文專名 | 連著打的產品名補上空格，例如 `claudecode` 寫成 `Claude Code`。名單在 `platform/smart_input/multiword-names.txt`，上游的正式寫法表查不到才用，不自動拆字。大小寫條件與開關沿用英文正式拼寫。英數狀態不改寫 | 正式寫法表只收單字 |
| 自訂英文寫法 | 個人詞庫頁可填英文寫法，只收字母與空格。順序是自訂、上游正式寫法表、內建多字專名。全小寫的自訂寫法可取消內建改寫 | 沒有這項功能 |
| 微軟注音標點排列（`punctuation.windows_style`） | 微軟注音按鍵習慣可在「標點符號 → 標點排列」改選 Apple 或麥注音標點（如 `[ ]` 輸入「」、Shift＋,／. 輸入，／。），並沿用部分符號半形 | 方案 1 固定微軟原廠半形符號 |
| 直排候選翻頁與展開（方案 0） | 空白選字範本改用直排時，空白鍵與 ↑／↓ 改以整頁九項翻頁，按 ←／→ 可展開三欄（每頁最多 27 項）並換欄，第一頁第一欄按 ← 收合 | 直排單行捲動，不展開三欄 |

## 預測、學習與生命週期

- 即時預測補完輸入中的讀音，以及中英混打時正在打的英文字。未進入時無數字／反白，數字仍是注音鍵；Tab 進入後才用數字選詞。Windows 的 ↑↓ 在已進入列中移動，Tab／Shift＋Tab 保留預測列本身的進退操作，不會誤展開格狀；英文補全列已進入時，再按 Tab 補上反白的字（像指令列補全），改用 ←→／↑↓ 換項，上游範本照上游仍是下一項。滑鼠點選是明確選取。
- 聯想是選字後尚未輸入的後續詞，使用 Shift＋數字／滑鼠；Enter 提交並關閉。不是即時讀音預測，也不是一般 Enter／空白提交就要開的視窗。
- 關閉即時預測會清除目前列與反白；關閉聯想也會清除目前聯想。兩者保留既有組字。即時預測關閉時不建立預測索引。
- 開啟學習後，普通候選與新預測的明確選取沿用上游規則；Windows 以 mutex／重讀／epoch 協調保存與清除，不提供帳號／雲端同步。
- 變更排名、聊天程式清單、模型、詞包、語意校正、模糊音、詞庫、自訂英文寫法、學習、按鍵習慣、前文、混打方式與英文判斷，或 `space_inputs_zhuyin` 時，先提交目前組字再換引擎（清單在 `shared/src/profile.rs` 的 `REBUILD`）；字碼也保留其可見輸入。外觀、按鍵與預測開關透過通知套用。
- key／document／thread focus、layout destroy 都關閉候選；舊滑鼠 frame 不可選取新內容。這是生命週期與資料正確性，沒有提供「保留失焦候選」開關。

## 不做成虛假選項的功能

候選每頁最多九個，以及 128 個單元的組字上限仍是核心契約，不放沒有實作後端的頁數／無限組字選單。Windows 範本的表格由 Tab／→ 進入，顯示三欄。Backspace 順序採既有上游修正；「可省略韻母」沒有正式 API，因此沒有開關。

微軟私有候選排序、聯想模型、舊版相容引擎、私有詞庫匯入、IME Pad 手寫／筆畫／部首辨識、IME 工具列、字元集選項、學習資料匯入匯出、組字顯示屬性、雲端與搜尋都沒有實作，設定中也不提供。模式圖示左鍵切換中英，右鍵開啟快捷選單（可切換中英、全半形、輸出模式、中英混打、字根提示與目前 App 聊天設定，並可開啟符號面板、新增字詞、檢查更新或開啟設定視窗；選字引擎開關與詞包只在設定視窗調整）。符號面板取代 IME Pad／字元對應表的常用用途：分頁點選標點、箭頭、數學、編號、框線、注音等符號直接送到目前 App，記得最近使用的符號，不提供字型選擇與進階檢視，而非微軟的專屬選單。注音原文以候選清單最後一項提供（`reading_item`），沒有另外的按鈕。

## 遷移與通知

設定讀取只在記憶體中遷移舊 schema；明確儲存時才備份舊檔並寫回，遇到未知的新版 schema 不覆寫。遷移保留個人偏好、詞庫與學習，即時預測不會自己打開；退役的舊 key（如免聲調／簡拼、`tab_expands`、`right_expands`，以及 schema 11 移除的候選錨點、開候選鍵、空白／Right／Up／Enter／Backspace／Esc 開關與逐鍵標點開關）會移除或改寫。上游範本關掉的逐鍵標點併入半形遮罩。schema 12 把舊版 Windows 設定檔的 `symbols_in_composition` 改成開啟一次（舊範本把預設存成 0，分不出手動關閉）。命令列與設定程式共用 `profiles/` 範本與同一套 Rust 邏輯。

儲存時以 v2 非同步通知新版實例，舊版 DLL 保留原本設定，避免共存時互相改寫。沒有 INI 監控或逐鍵查檔：直接改 INI 後，按「重新啟動輸入法」或重新啟用輕羽注音才會讀取。這個按鈕不終止 App，也換不掉 App 已載入的舊版 DLL。

## 可選的智慧組字

上游英文模式開啟即時預測後，已判定為英文的小寫字母也會提供補全。例如開啟「重複打同一個位置算英文」，輸入 `win` 可以選取 `windows`，輸入 `hyp` 可以選取 `hyper`。仍在組注音時維持中文預測。原鍵混打也有英文補全，規則見下方。

「中英文」提供關閉、原鍵混打、自動判斷三選一。以下例子說明原鍵混打模式。自動判斷模式下 Shift＋字母可開始英文組字段。Caps Lock 與 Shift＋Caps Lock 保留 Windows 實際大小寫。容錯只屬於原鍵混打，不改寫上游英文組字段。

- 從第一個按鍵顯示英數原文。例如標準鍵盤 `gj` 直接顯示在組字區，下方藍色小提示顯示 `ㄕㄨ`，沒有選字序號，也不能點選成字。
- 注音仍需完整讀音與聲調；`su3` 轉成「你」。未完成時按 Enter 保留英數原文，也可按 ↓／Tab 改回注音顯示後繼續操作。
- 開啟即時預測後，按鍵組不成注音時提供英文補全，例如 `win` 可選 `windows`；還組得成注音時（如 `wi`）維持注音提示。Tab 進入後才選字，只取代正在打的英文，選好的字可接著打或刪改。沒有補全時 Tab 仍是改回注音顯示；↓ 一律改回注音。大小寫跟著打的字，正式寫法沿用「英文正式拼寫」開關與自訂寫法。
- 本機常用英文辨識保留，`su3hello` 得到「你hello」，`callsu3` 得到「call你」。已辨識英文後空白保留空格。未知或短英文可按 Enter 保留原文。

「外觀」的 **介面與選字框主題** 同時控制設定窗與候選窗；跟隨 Windows 時讀取系統應用程式淺深色。深色候選為深灰底與淺色字，保持原有細邊線；高對比優先使用系統配色。
