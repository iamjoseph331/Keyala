# Gemini、Grok (xAI)、ElevenLabs 支援＋使用者自訂 vendor 探討

> 狀態：**提案 v1.2（2026-12-10），已採納 Codex 第 1、2 輪審查（見文末），待 Joseph 審閱**。尚未寫入 `docs/PLAN.md`，未實作。
> 作者：Claude（backend owner）。

## Context

Joseph 想讓 Keyala 管理更多 API Key：Gemini (Google)、Grok (xAI)、ElevenLabs，並評估「使用者自訂 API vendor」。
`origin/dev` (30d5177) 的現況（目前分支 `keyala-for-agents` 落後 dev，實作要從 dev 開始）：

| Vendor | 存 Key／檢查 | 代理呼叫 | 一般 App 可用 |
|---|---|---|---|
| Gemini | 有（只在 `KEYALA_AGENTS=1` 時） | `/v1/gemini/chat/completions`，**只接受 Agent grant** | 否 |
| ElevenLabs | 有（`storable_ok`）、usage connection | 無（Agents 計劃 §6 已設計 TTS，未實作） | 否 |
| Grok | 無 | 無 | 否（iOS PR96 只有 Coming soon） |

Joseph 12/10 決定：**三家都對一般 App 與 Agent 開放**；ElevenLabs **照 Agents 計劃 §6 做 TTS 代理**（要先過 G4）。
既有原則照舊：上游 URL 固定、模型白名單、無法估價即拒絕、text-only／非串流、at-most-once。


## 設計

### 0. 先收斂 vendor 表（給後面三家與自訂 vendor 打底）
現在每加一家要改約 10 個 `match vendor`（`routes::vendor_ok`、`keys.rs` 的 `PROVIDERS`／`endpoint`／
`shape_check_storable`／`probe`、`proxy.rs` 的 URL 選擇與 auth 標頭、`pricing.rs` 的 `openai_shape`／參數白名單）。
把 `keys.rs` 既有的 `PROVIDERS` tuple 擴成 struct（id、name、上游 URL、key check endpoint、auth 標頭樣式、
key 形狀規則、`app_ok`／`agent_ok`），被碰到的 match 改查表。不另開模組，不做 plugin 機制。

### 1. Gemini 開放給一般 App（最小）
- 現在 Gemini 只限 Agent，是因為兩件事：`/v1/gemini/chat/completions` 只在 `KEYALA_AGENTS` 區塊內註冊
  （`lib.rs` `router()`），而且 connect 驗證不收 `gemini`。proxy 裡沒有專門擋 Agent 的守門。
- 把路由移出 `KEYALA_AGENTS` 區塊，`vendor_ok` 接受 `gemini`（connect、grants、enroll、usage 篩選）。
  `/v1/agent/*` 和 Agent grant 的關閉檢查留在原位。
- **閘門對兩種 grant 都強制**：App grant 目前吃營運端的 `prices_verified` 覆寫（`proxy.rs` 呼叫 `pricing::validate`
  的地方），會繞過 `verified: false`。改成在 `Model` 加一個與價格查證分開的 `gated: bool`（G1／GX／G4 未過為 true），
  除了 mock 模式，任何覆寫都不能放行。要有測試。
- `KEYALA_AGENTS` 不再控制 Gemini Key 能不能存（改成永遠可存）；需改 PLAN `/v1/providers` 與 §Agents 開關說明。
- Coupon 不擴：`coupons.rs` 建批次時呼叫共用的 `vendor_ok`，放寬後會連帶開放。改成 Coupon 自己的白名單
  （`openai`、`anthropic`、`openrouter`）。

### 2. Grok：新 vendor `xai`

> **2026-12-12 改版（Joseph 要求）**：改接 xAI Responses API。Keyala 端點 `POST /v1/xai/responses`、上游
> `https://api.x.ai/v1/responses`，永遠送 `store:false`；白名單 `model, input, instructions, max_output_tokens,
> temperature, top_p, store(false)`。xAI 文件寫明 `max_output_tokens` 不限制 reasoning tokens，而 `grok-4.7` 的
> reasoning 關不掉，所以拿掉 `grok-4.7`（無法估上限即拒絕），只留 `grok-4.20-0309-non-reasoning`。計費把
> `output_tokens_details.reasoning_tokens` 一併算成輸出。GX 改為驗證此模型在 Responses 上的用量與計費。
> 以下為原始設計（Chat Completions），保留作紀錄。
- OpenAI 相容：`POST https://api.x.ai/v1/chat/completions`，`Authorization: Bearer`；Keyala 端點
  `POST /v1/xai/chat/completions`，`openai_shape("xai") = true`。
- **`pricing::validate` 要有自己的 `xai` 分支**：未知 vendor 現在會落到 `OPENAI_KEYS`（含 `response_format`、
  `max_completion_tokens`），不能沿用。
- Key：前綴 `xai-`；檢查用免費的 `GET https://api.x.ai/v1/models`（實作時確認 401/403 語意）。
- 參數白名單同 Gemini（`model, messages, max_tokens, temperature, top_p, stop, seed`，`n=1`）；明確拒絕並測試：
  `stream, tools, tool_choice, response_format, search_parameters`（Live Search 另計費）、`service_tier`（priority 加價）、
  `reasoning_effort`、`max_completion_tokens`、`extra_body` 一類逃生欄位、圖片。
- 模型白名單：實作當天查 xAI 官方定價頁，先收 1–2 個（一個便宜、一個主力），`gated: true` 直到 GX 通過。
- **計價限制**：xAI 有依模型而異的長上下文分級，現有 `LONG_PROMPT = 100_000` 是全域值，`actual_cost` 只算兩個 token 總數。
  v1 只收分級門檻能被正確表達的模型，否則把 `max` 輸入上限壓在第一級以下；不為此重寫計價。
- **閘門 GX**（同 G1 精神）：用 Joseph 的 Key 小額實測 reasoning 模型的 `max_tokens` 是否涵蓋 reasoning tokens、
  `usage.completion_tokens` 是否含 reasoning、cached input 是否另計、實際計費項目是否只有輸入／輸出兩項；不符的模型不開。
- `openrouter_for_direct_apis` 不套用到 gemini／xai（只管 openai／anthropic）。

### 3. ElevenLabs TTS（照 Agents §6，App 也可用）
- `POST /v1/elevenlabs/text-to-speech/{voice_id}` → 固定上游 `.../v1/text-to-speech/{voice_id}?output_format=mp3_44100_128`，
  `xi-api-key`。主體白名單、5,000 字元上限、模型與聲音白名單、字元計價、`qty_method = computed_from_input` 全照 §6。
- **請求身分包含聲音**：冪等雜湊照舊比對完整 body（`proxy.rs` 現有的整體比對，所以 `voice_settings`、`language_code`、
  `seed` 不同也會 `409 idempotency_conflict`），再加上 operation 與路徑上的 `voice_id`、固定的 `output_format`。
  批准時凍結**整份驗證後的 payload**＋`voice_id`。
- **音訊交付契約**（現有上游結果只存字串 `resp.text()`、回應固定 JSON、polling 是 JSON envelope，不能直接沿用）：
  - 上游讀取用有上限的二進位讀取（10 MB）；超過或中斷 → `uncertain`，不重送。
  - 新表 `request_audio`（`request_id`、密文、`content_type`、`bytes`、`expires_at`）；用使用者 data key 加密，
    AAD = `user|request_id|audio`。總量上限：每使用者同時最多 N 筆／M MB、全站上限，超過時新請求在送出前拒絕。
  - 下載（發出者）：`GET /v1/requests/{id}/audio`，只限同一個 grant（App 或 Agent，`keyala_grant_` token），回 `audio/mpeg`。
    polling 的 JSON envelope 只回 `{audio: {bytes, content_type, expires_at, download_url}}`，不放音訊本體。
  - 下載（手機）：`GET /v1/me/requests/{id}/audio`，user session、只限擁有者，給歷史畫面播放。**唯讀，不算 ack、不刪除**，
    手機看過不會刪掉 adapter 還沒拿到的那份。
  - Ack：`POST /v1/requests/{id}/audio/ack`（只限發出的 grant）→ 立即刪除。App 可選擇 ack，Agent adapter 必須 ack。
    手機沒有 ack 端點。
  - 刪除：ack、讀取時已過期、sweeper 定期掃、啟動時掃一次；帳號刪除與備份還原時一併清除。
  - 刪除後冪等重送：回 `410 audio_expired`，**不重新生成**（重新生成會再扣一次費）。
- **非 token 計價**（欄位名照 Agents 計劃 §12）：`requests` 加 `unit`（`token`｜`character`，舊資料為 `token`）、
  `est_qty`、`actual_qty`（可為 null）、`qty_method`（`reported`｜`computed_from_input`），以及 `computed_micro`（可為 null）。
  `pricing.rs` 加每 1,000 字元價格並納入 `price_version`。
  - TTS 完成時：`est_qty` = 驗證後字元數、`actual_qty = null`、`actual_micro = null`（供應商沒回報，絕不填）、
    `computed_micro` = 字元數 × 單價、`qty_method = computed_from_input`。
  - 用量總額、statements、匯出：現有的 reported 總額只加 `actual_micro`，**維持不變**；另起一欄／一行
    「依輸入字元估算」，加總 `computed_micro`，兩者不相加成一個數字。這樣 TTS 的錢不會消失，也不會被寫成回報用量。
  - 現有完成時記帳是從 JSON token 欄位算，TTS 走自己的分支。Request 公開 JSON 加這五個欄位（舊客戶端忽略即可）。
- `usage_connections.rs` 的訂閱解析要保留 `max_credit_limit_extension`（批准畫面的超額警告要用）。
- **G4 未過不開**（字元計數 vs 扣量、聲音倍率）。

### 4. Mobile（Codex 負責，列給 Codex 審）
- iOS／Android 的 vendor 本來就是字串，未知 vendor 解碼已有測試（`ios/Tests/ContractTests.swift`），不用改 enum。
  要做的是：顯示名稱與圖示加 `xai`；Gemini／Grok／ElevenLabs 拿掉 Coming soon；Key 設定頁的 console 連結與形狀提示。
- 批准畫面：Gemini／Grok 用現有 chat 審閱；ElevenLabs 要**新的** TTS 審閱與歷史畫面（完整文字、voice、字元數、
  預估扣量、方案餘額、超額警告、音訊下載）。iOS 現在從 chat messages 擷取內容，且完成費用標成「回報用量」，
  TTS 要改成「依輸入字元估算」；Android 現在顯示原始 JSON。兩個平台上線前都要驗證。
- 舊版容忍未知 vendor 的最低版本（Agents P1 已在做），新 vendor 上 production 前要確認。

### 5. 契約（PLAN.md，與實作同 commit）
Grant／Request `vendor` 列舉加 `gemini`（App）、`xai`、`elevenlabs`；`/v1/providers` 加 `xai`、capabilities 改 `proxy`；
新端點兩個；錯誤碼沿用 `model_not_allowed`／`model_not_priced`／`unsupported_option`／`cost_not_estimable`。

## 使用者自訂 vendor：探討與建議

**情境**：使用者想接 Keyala 沒收的服務（DeepSeek、Mistral、自架 vLLM…）。

| 方案 | 說明 | 評估 |
|---|---|---|
| A. 擴充官方 vendor 表 | §0 的表收斂後，新 OpenAI 相容 vendor 的連線設定只要一列；但參數驗證、計價、閘門實測仍要逐家做 | **建議**。不碰任何安全原則；使用者以「許願」管道提出，我們查證後加 |
| B. 使用者自填 OpenAI 相容 base URL | 伺服器替使用者打任意 URL | 目前**不建議**，原因如下 |

方案 B 和既有決定直接衝突：
1. **固定上游 URL**（11/14 Codex 安全審查）→ 任意 URL 會造成 SSRF（打到內網、雲端 metadata）、Keyala 變成開放轉發器。
   若要做：只收 HTTPS、解析後所有 IP 必須是公網（擋 private／loopback／link-local／metadata）、每次請求釘選已解析 IP、
   不跟隨 redirect、回應大小與逾時上限。
2. **無法估價即拒絕**（Joseph 12/05）→ 自訂 vendor 沒有查證價格。只能讓使用者自填價格，並在批准畫面標「使用者自填，未查證」；
   但自填價格也**不能**讓估價變得可信（不知道哪些參數會改價、用量欄位是否可靠）。這需要 Joseph 重新決定是否放寬。
3. **App 不知道使用者的自訂 vendor**：App 只能請求 `custom`，批准時由使用者選哪個端點；模型名由 App 傳、使用者端點自己認，
   Keyala 無法驗證參數會不會改價。
4. 最常見的需求「本機 Ollama」本來就做不到（伺服器連不到使用者的 localhost）。

**結論**：先做 A（本次 §0 就是基礎）。B 只在 Joseph 回答以下問題後才另開設計：
- QUESTION：是否接受「使用者自填價格」取代「無法估價即拒絕」？
- QUESTION：是否接受 Keyala 伺服器連線到使用者指定的公網主機（含濫用與法律責任）？

## 分期

| 期 | 內容 | 負責 |
|---|---|---|
| V0 | vendor 表收斂（無行為變更，測試全綠） | Claude |
| V1 | Gemini 開放 App；`xai` vendor＋GX 閘門 | Claude（backend）／Codex（mobile） |
| V2 | ElevenLabs TTS：音訊交付契約與 `request_audio` migration、非 token 記帳欄位、G4 | Claude／Codex |
| — | 自訂 vendor B：等 Joseph 回答再議 | — |

## 主要檔案（`origin/dev`）
- `backend/src/keys.rs`（`PROVIDERS`、`endpoint`、`storable_ok`、`shape_check_storable`、`probe`）
- `backend/src/routes.rs`（`vendor_ok`）
- `backend/src/proxy.rs`（URL 常數、`call_upstream`、`mock`、`respond`、`poll_request`）
- `backend/src/pricing.rs`（`MODELS`、`openai_shape`、參數白名單、`price_version`）
- `backend/src/agent.rs`（`VENDORS`）、`backend/src/lib.rs`（路由）、`backend/src/usage_connections.rs`
- `docs/PLAN.md`、`docs/keyala-for-agents.md` §5／§6

## 驗證
- `cargo test`（`KEYALA_VENDOR_MOCK=1`）：每個新 vendor 的 key 形狀、固定 URL（mock 的 `mock_url`）、參數拒絕、
  `model_not_priced`、Agent grant 不吃 `allow_unpriced`、TTS 音訊 24h 刪除與 ack。`cargo fmt`／`clippy`。
- Staging：用 Joseph 真實 Key 跑 G1／GX／G4（小額），iOS 實機走一次 connect → 批准 → 結果。
- 本計劃文件階段：Codex 審查無 blocker 後再交 Joseph。

## 審查紀錄

- 2026-12-10 Codex 第 1 輪（對 `origin/dev` 30d5177）：blocker 2（App grant 可用 `prices_verified` 繞過 Gemini 閘門、
  路由在 `KEYALA_AGENTS` 區塊內；音訊儲存與交付沒有完整契約）、major 5（Coupon 會隨 `vendor_ok` 放寬、
  xAI 需要獨立驗證與計價限制、TTS 冪等身分要含 voice、非 token 記帳欄位不足、mobile 範圍與現況不符）、
  minor 1（現況描述與自訂 vendor 工作量）。全部採納，Claude 已在 dev 程式碼確認兩個 blocker。
- 2026-12-10 Codex 第 2 輪：無 blocker；第 1 輪項目皆已解決。major 3（TTS 冪等身分漏了 `voice_settings` 等參數；
  手機用 user session 無法下載只限 grant 的音訊；非 token 欄位名與報表語意未定）。全部採納為 v1.2。
