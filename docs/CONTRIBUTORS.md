# 關於頁的貢獻者資料

關於頁以一排隨安裝包提供的頭像顯示貢獻者。滑鼠停在頭像上會顯示較大的頭像、姓名、GitHub 帳號與貢獻摘要，離線時也能讀取。輕羽注音的維護者置頂並標示角色，其餘依 GitHub 提交數排序。Nyanako 的摘要說明善解輸入法（BopoMola）如何構成輕羽注音的上游基礎。

圓角提示卡會跟隨設定視窗的主題與玻璃濃度。純黑背景、高對比或 Windows 關閉透明效果時，提示卡使用對應的不透明背景。

名單只列人類帳號：GitHub 帳號類型必須是 `User`，並排除 `[bot]` 與已知的自動化帳號（GitHub、Claude、Codex 等）。提交數依 GitHub Contributors API 的統計，不另計共同作者或 PR 數。

Release 建置（Actions 的 `release-pipeline.ps1 -Phase Build` 與本機 RELEASE）會呼叫 `scripts/update-contributors.ps1`，向 GitHub API 重新計算名單與提交數，把 JSON 與頭像寫到 ignored 的 `build/generated/contributors/`，再以 `ContributorsDir` 交給設定程式建置。新帳號會自動下載頭像並使用 GitHub 名稱。已知帳號沿用快照中的名稱、頭像、`role`、`summary` 與 `maintainer`。API 失敗時 Release 建置失敗。

其他建置直接使用 `ui/Assets/contributors.json` 與 `ui/Assets/Contributors/` 的快照。貢獻摘要依提交紀錄人工撰寫，加入快照後便會出現在提示內。`VisualVerifier` 檢查排序、上游致謝、排除自動化帳號、本機頭像及提示內容。可用 `scripts/verify-ui.ps1 -Scenario contributors -SkipCandidateHost` 驗證淺色與深色的提示卡。
