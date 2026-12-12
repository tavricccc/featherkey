# 倉頡／速成字根查詢資料

- 字根資料來源為「數位發展部，CNS11643 中文標準交換碼全字庫網站，https://www.cns11643.gov.tw」，依[政府資料開放授權條款－第1版](https://data.gov.tw/license)使用，見[資料集](https://data.gov.tw/dataset/5961)及[全字庫授權](https://www.cns11643.gov.tw/pageView.jsp?ID=59)。

輕羽的字根表取自[固定的全字庫公開資料快照](https://github.com/yintzuyuan/CNS11643-OpenData/tree/27a0ea7451215a4b4e5bad0fa1640977630e4b00/Tables)。將屬性檔 CNS_cangjie.txt 依 CNS 字面與碼位和 BMP、Unicode 第 2、3 字面對照表合併，保留標準 Unicode 漢字的 1 至 5 鍵倉頡碼，刪除重複配對。TSV 依漢字與碼排序，第三欄表示 CNS 第 1 字面，用於查詢結果排序。速成提示由這份倉頡碼取首尾鍵產生。

| 來源檔 | SHA-256 |
| --- | --- |
| CNS_cangjie.txt | 7e4a21086708b11dfa607f7e5c4ceef7f732278349011566776f28f32774eece |
| CNS2UNICODE_Unicode BMP.txt | c26182dc5e971371924fbc5fa54c7b63a428115f49c38e34556fb84937047955 |
| CNS2UNICODE_Unicode 2.txt | 7e4476545d064d333444260493eb4497951e3741cfef674b4facd2d51b0e5434 |
| CNS2UNICODE_Unicode 3.txt | d4373665e36f404f102470dbec9d5528eedae533daf227484d46706b73729a88 |
