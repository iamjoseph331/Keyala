---
title: Keyala 1.0 已在 App Store 上架
date: 2026-12-30
category: news
summary: 在 iPhone 查看 AI App 想送出的內容與預估費用，再決定是否核准。
image: media/news/ios-launch.zh-Hant.webp
---

Keyala 1.0 於 12 月 26 日正式上架。使用 iOS 17 以上版本的 iPhone，就能[從 App Store 下載 Keyala](https://apps.apple.com/app/id6838141240)，不再需要 TestFlight 邀請。

## 第一次，不妨先按拒絕

只想潤飾一段文字，寫作工具卻準備把整份文件送給 AI，該怎麼辦？新連線預設會逐筆詢問。使用者可以先在 iPhone 讀完提示詞、確認模型和預估費用。發現範圍不對，就在請求送到供應商之前拒絕。

到[首頁](/)按一次 **Deny**，看看收據上寫了什麼。再按「再試一次」，試試 **Allow**。這個示範使用範例資料，不會呼叫付費 API。

## 連接第一個 App

1. 在 Keyala 加入一把額度較低的專用 API 金鑰。
2. 在支援的 App 選擇 **Connect with Keyala**，核對 iPhone 顯示的 App 名稱後再連線。
3. 查看第一筆請求。確認內容符合預期，就選擇只核准這一次。日後也可以撤銷該 App 的授權。

Keyala 免費且開放原始碼。個人 API 用量由供應商直接向使用者收費。App 取得的是權限有限的權杖。Keyala 伺服器會解密金鑰來轉送核准的請求，因此使用者仍須信任伺服器營運方。

[查看圖解指南](/guide/)或[了解 Keyala 如何處理資料](/privacy/)。

Android 版預計於 2027 年 1 月推出。
