# Keyala For Agents：Agent 提交、手機批准、Keyala 執行

> 狀態：**提案 v2.1（KEYALA-29 會後規劃），待 Joseph 審閱**。v2 經 Codex 3 輪審查無 blocker；v2.1
> （2026-12-07）對齊〈Keyala Logs 與紀錄設計〉並寫入 Agent 介面決定（§14），經 Codex 第 4 輪審查
> 無 blocker／major，5 項 minor 已採納。
> 尚未寫入 `docs/PLAN.md`，未實作。契約變更依 AGENTS.md 在實作的同一個 commit 更新 PLAN。
> 作者：Claude（backend owner）；審查與修訂紀錄見 §21。
>
> 目前階段：前置的 Logs Phase 0（KEYALA-37）已於 2026-12-06 上線 production；本案 P1 尚未開始。
>
> 前身：KEYALA-29 初版設計（Claude Code + MCP、OpenAI 專用），已於 2026-12-05 Clark 會議審查。
> 本版只寫相對初版的變更與補齊項；初版中未被推翻的部分（原子執行權、Key 版本綁定、`uncertain`
> 不重送、手機看完整內容）照舊成立。

## 1. 決定與來源

| 決定 | 來源 |
|---|---|
| 目標供應商改為 Gemini 與 ElevenLabs（不再是 OpenAI 專用） | Joseph，會議 12/05 |
| 費用無法估算時拒絕請求 | Joseph 稱「不錯的設計」，12/05 |
| Claude 與 Codex 的共識項全部採用（§9、§10、§11） | Joseph 稱「恰當」，12/05 |
| 金額與 credits／tokens 能換算時，UI 提供 toggle 切換 | Joseph 決定原文，12/05 |
| 成功標準：「我自己能不能毫無保留信任 Keyala 管理我的所有 API keys，並覺得沒有他不行」 | Joseph，12/05 |
| v1 先做 Gemini；ElevenLabs TTS 第二階段（本文件一併設計） | Joseph，12/06 |
| Alert 與使用者自訂上限：dogfood 後再決定；v1 只有伺服器固定門檻 | Joseph，12/06 |
| 本機 adapter 簽章＋Keychain ACL 納入 v1 | Joseph，12/06 |
| 估價失敗／偏差 log（只存 metadata）納入 v1 | Joseph，12/06 |
| Logs Phase 0 先於本案；ElevenLabs 音訊在 adapter 確認收到後刪除，最多 24 小時；counters 保留 30 天 | Joseph，12/06（〈Keyala Logs 與紀錄設計〉） |
| Agent 介面：v1 做 MCP server（與 CLI 同一個執行檔），不另做 skill（§14） | Claude 建議，Joseph 12/07 同意寫入 |

## 2. 定位與成功標準

- 使用者想讓 AI Agent 使用需要 BYOK 的服務時，不把 Key 交給 Agent，而是每次使用都在手機批准；
  Keyala 保管 Key、執行呼叫、留下紀錄。
- 延伸目標是 LLM 以外的 SaaS／AIaaS Key（TTS、STT、影片、地圖等）。v1 用 Gemini 驗證主流程，
  ElevenLabs 驗證非 token 計價與非文字輸出。
- **成功標準改寫成可觀察的 dogfood**（§17）：Joseph 用一把真實 Gemini Key、一個會重複的真實任務，
  連續 2 週經 Keyala 使用。停止條件：出現無法解釋的呼叫、批准流程讓人想繞過 Keyala、`uncertain`
  無法釐清。

## 3. 範圍

| | 內容 |
|---|---|
| **v1** | Claude Code 與 Codex＋本機 stdio MCP adapter（Codex 由 Joseph 12/13 決定納入）；Gemini 文字、非串流、無 tools、無多模態；每次呼叫手機批准；伺服器固定費用門檻；估價 log；adapter 簽章＋Keychain ACL |
| **Phase 2** | ElevenLabs TTS（§6）：字元計價、音訊交付、TTS 審閱畫面 |
| **不做** | 預算內自動放行、使用者自訂 alert／上限（dogfood 後決定）、串流、LLM tools、圖片／音訊輸入、OpenAI／Anthropic 經 Agent 使用、Claude Code 與 Codex 以外的 Agent client、Agent Skill 與 Keyala 託管的 remote MCP（§14） |

## 4. 資料流

```mermaid
sequenceDiagram
    participant A as Claude Code
    participant M as 本機 adapter（簽章）
    participant K as Keyala
    participant P as 使用者手機
    participant V as Gemini

    Note over M,P: 一次性配對：使用者在終端機執行 keyala-agent pair，手機選 Key 並允許
    A->>M: keyala_submit（模型請求）
    M->>K: grant token（Keychain）＋ Idempotency-Key ＋ X-Keyala-Wait: 0
    K->>K: 驗證模型／上限／估價，無法估價即拒絕
    K-->>M: 202 request_id
    K-->>P: 一般提醒推播（不含內容）
    M-->>A: 「等待手機批准」＋ request_id
    P->>K: 看完整內容，批准這一次
    K->>K: 交易內：grant 有效、Key 版本吻合、approved→sending
    K->>V: 固定 URL，使用批准時綁定的 Key 版本
    V-->>K: 結果＋usage
    A->>M: keyala_get(request_id)
    M->>K: GET /v1/requests/{id}
    K-->>M: 狀態＋結果
    M-->>A: 結果（標示為外部不可信資料）
```

配對不等於批准呼叫：它只讓這台機器的 adapter 能提交請求，每筆呼叫仍需手機批准。

## 5. Gemini 接法（v1）

**沿用現有 OpenAI 形狀的路徑**，新增 vendor `gemini`：

- 上游固定：`POST https://generativelanguage.googleapis.com/v1beta/openai/chat/completions`，
  `Authorization: Bearer <key>`。這是 Gemini 官方的 OpenAI 相容層（官方標為 beta）。Key 一律放標頭，
  不放 URL 的 `?key=`；上游錯誤寫 log 前先去掉 URL（`without_url()`，Logs 設計 §8）。G1 備援的原生
  `:generateContent` 用 `x-goog-api-key` 標頭。
- Keyala 端點：`POST /v1/gemini/chat/completions`（與 `/v1/openai/...` 同形狀），`pricing::openai_shape`
  對 `gemini` 為真，沿用 `validate`、位元組估算與 `actual_cost`。
- 參數：`gemini` 有自己的白名單（`OPENAI_KEYS` 的子集）：`model`、`messages`、`max_tokens`、
  `temperature`、`top_p`、`stop`、`seed`。輸出上限**只接受 `max_tokens`**（拒絕
  `max_completion_tokens`，只驗證一種參數）；不開放 `reasoning_effort`，使用模型預設 thinking 等級；
  `n` 只能是 1；拒絕 `stream`、`tools`、`response_format`、`service_tier`（flex／priority 會改價）、
  `extra_body`（含 Search grounding，每千次 US$14）、`cached_content`、圖片／音訊內容。官方說明不支援的
  參數會被**靜默忽略**，所以只能靠白名單。
- 模型白名單（Standard tier，USD／1M tokens，2026-12-06 查證）：

  | 模型 | 輸入 | 輸出（含 thinking） | 預設 thinking |
  |---|---|---|---|
  | `gemini-3.5-flash-lite` | 0.30 | 2.50 | minimal |
  | `gemini-3.6-flash` | 0.75 → 1.50 | 3.75 → 7.50（2027-01-01 起） | medium |

  價格表直接使用 2027 年價格（保守；dogfood 預計在 1 月後）。只收兩個模型，讓 G1 逐模型驗證可行；
  Pro 系列有 200k 以上分級價，v1 不收。
- **無法估價即拒絕**：模型不在白名單 → `400 model_not_allowed`；價格未確認（`verified: false`）→
  `400 model_not_priced`；模型未通過 G1 → 同樣不開放。Agent grant **一律不吃 `allow_unpriced`**
  （即使營運端設了 `KEYALA_PRICES_VERIFIED=1` 或 mock 模式以外的環境），要有測試。
- **thinking**：Gemini 3／4 的 thinking 無法關閉，thinking tokens 以輸出價計費。原生
  `maxOutputTokens` 官方寫明涵蓋 thinking＋輸出；OpenAI 相容層的 `max_tokens` 是否同樣涵蓋、
  `usage.completion_tokens` 是否含 thinking，**官方未寫明**。→ 上線閘門 G1（§16），逐模型驗證。
- **Key 檢查**：`GET .../v1beta/openai/models`（Bearer）。官方未公開 Key 前綴，且 2026-05-28 起新 Key
  預設為 auth key，所以格式檢查只做長度與字元集，不假設 `AIza`。
- **credits**：Key 屬於某個 Google Cloud 專案，計費在專案層級；Google Cloud promotional credits 是否
  折抵，官方未寫明。Keyala 一律顯示「依定價估算」，不宣稱實付。

## 6. ElevenLabs TTS（Phase 2，本版只設計）

- 上游固定：`POST https://api.elevenlabs.io/v1/text-to-speech/{voice_id}?output_format=mp3_44100_128`，
  標頭 `xi-api-key`，回應主體是音訊位元組。
- Keyala 端點：`POST /v1/elevenlabs/text-to-speech/{voice_id}`。部分共享聲音有 credits 倍率
  （[官方說明](https://elevenlabs.io/docs/help-center/account/general/have-characters-changed)），所以
  `voice_id` 只接受已確認費率的聲音（預設聲音或使用者自己的聲音，P2 實作時逐一查證）；倍率不明 →
  `400 cost_not_estimable`，視同無法估價。
  主體白名單：`text`、`model_id`（Keyala 必填，白名單）、`voice_settings`、`language_code`、`seed`；
  拒絕 `previous_text`／`next_text`（是否計費未寫明）與需要較高方案的 `output_format`。
- 模型與上限（官方 Character limits）：`eleven_multilingual_v2` 10,000 字元、`eleven_flash_v2_5`
  40,000、`eleven_v3` 5,000。Keyala 統一上限 5,000 字元（手機讀得完）。
- **計價**：API 定價每 1,000 字元 US$0.08（v2 Multilingual、v3）／US$0.04（Flash、Turbo）。
  訂閱方案依「方案費率」扣 credits，每字元扣多少官方未公開。
- **用量來源**：回應沒有文件化的用量標頭，帳戶層級只有 `GET /v1/user/subscription`
  （`character_count`、`character_limit`、`next_character_count_reset_unix`、`max_credit_limit_extension`）。
  所以單筆用量記為「依輸入字元估算」（`qty_method = computed_from_input`），明確不是供應商回報，
  也不等於實際扣款量（字元計算方式、文字正規化與方案費率都未公開）；帳戶前後差額會被其他用量干擾，
  不拿來歸屬單筆。
- **P2 閘門 G4**：以 Joseph 的 Key 小額實測字元計數與扣量的關係、白名單聲音的倍率；未通過的模型或聲音
  不開放。US$0.40／單筆的上限估算以 G4 結果為準。
- **批准畫面**：要朗讀的完整文字、voice ID、模型、字元數、預估扣量；方案餘額另起一行並標示帳戶層級與
  同步時間，取不到就顯示「未知」。若 `max_credit_limit_extension` 不為 0，警告「超過方案額度可能另計費」。
  主數字用哪個待 Joseph 決定（§20）。
- **建議縱深防護**：ElevenLabs 支援對單一 API Key 設 credit 配額，引導使用者在供應商端也設上限。
- **音訊交付**：伺服器加密暫存音訊（上限 10 MB），adapter 下載到本機
  `~/Library/Application Support/Keyala/agent-output/`，只把檔案路徑、大小、時長交給 Agent，
  不把 base64 塞進模型上下文。adapter 寫入本機檔案後**明確確認收到**（ack），伺服器才刪除音訊；沒有 ack
  則完成後 24 小時刪除（Joseph 12/06；送出位元組不代表對方收到）。只存一份，用使用者的 data key 加密；
  備份中可能殘留，寫在隱私頁。ack 端點在 P2 契約一併定義。

## 7. Key 識別（對齊 KEYALA-28）

- 直接採用 KEYALA-28 規格 §5.2–5.3 的命名：`Key.id`、`key_version`、`grant.key_id`、
  `requests.key_id`／`key_version`。初版的 `revision` 改名 `key_version`。
- v1 只做子集：每個使用者／vendor 仍一把 Key，但有穩定 `id` 與 `key_version`；更換 Key 時
  `key_version` +1，刪除後再新增換新 `id`。KEYALA-28 的多 Key 遷移在此之上延伸，不重做。
- **加密遷移在 v1 一次做完**：現行 AAD 是 `user|vendor`（`lib.rs` 的 key 加解密）。v1 migration 在單一
  交易內為每把 Key 產生 `id`、`key_version = 1`，解密後以 AAD `user|vendor|key_id` 重新加密，任一失敗
  全部回滾。KEYALA-28 之後只需放寬「每 vendor 一把」的唯一性，不再動密文。
- **遷移時機**：現有 `ops` 暫停只停上游呼叫，Enrollment／OAuth 仍會寫 Key，不能拿來保護遷移。改為：
  新版程式在**啟動時、開始接流量前**執行這個 migration，失敗就拒絕啟動；同一版本內所有 Key 讀寫入口
  一起改用新 AAD；部署時舊版程式不得與新版同時使用同一個 DB（掛磁碟的服務是停舊再起新，部署前確認）。
  遷移當下未完成的 Enrollment／OAuth flow 隨重啟失效，使用者重做即可。
- 所有寫入 Key 的入口（`PUT /v1/me/keys/{vendor}`、Enrollment、OpenRouter OAuth、刪除、帳號刪除）都在
  寫入密文的**同一交易**內遞增 `key_version`（刪除則標記移除），並讓綁定舊版本的 Agent grant 與未送出
  請求失效（`409 key_changed`，要求重新配對）。
- 舊請求維持「Key 不明」，不回推。

## 8. 配對與 Agent grant

- `POST /v1/agent/connect {vendor, client_label}` → `{connect_code, connect_url, expires_at, connect_secret}`
  （10 分鐘）。沿用 connect 表與 `connect_secret` 雜湊保存；新增 `kind = 'agent'`、`client_label`。
  每 IP 20 次／10 分鐘（沿用 `rate_limit`）。
- **配對碼防猜**：現有 `KY-` 後 4 碼熵太低。若攻擊者猜中 Agent 的配對碼並用**自己的帳號**批准，
  受害者的 Agent 會綁到攻擊者的 Key，之後的 prompt 會進攻擊者的歷史。對策：
  1. Agent 配對碼改 8 碼；手機端 `GET /v1/me/connect/{code}` 每個 session 10 次查無／10 分鐘。
  2. `connect_secret` 只能領取一次。
  3. adapter 領到 grant 後在終端機顯示綁定結果（帳號 email 遮罩、vendor、Key 名稱與末四碼），
     使用者按 Enter 確認才寫入 Keychain。
- 手機批准時選擇 Key（v1 該 vendor 只有一把時預設）。grant 綁定 `key_id + key_version`。
- Agent grant 的 policy 跟 App grant 同一套邏輯（Joseph 12/10 決定）：配對時一律 `ask`（同 App 第一次連線），
  之後批准某一筆時或在 Grants 可改成「接下來 N 次」（`count`）或「預算上限」（`budget`）；**不允許 `trust`**
  （`400 trust_not_allowed`）。存活 24 小時（policy `expires_at`，任何 policy 變更都不會移動它），到期需重新配對。
  固定門檻（單筆 ≤ US$0.50、20 次／10 分鐘、32 KB、允許模型）對自動放行的呼叫一樣生效。
- **到期要真的生效，但只限 Agent grant**：既有 App grant 的 policy `expires_at` 到期代表「回到逐次詢問」，
  不是 token 失效（`proxy.rs` 的 `decide`），這個語意不變。現行 `auth_grant` 只檢查 `revoked_at`，送出時的
  `approved → sending` 也只檢查撤銷。修改範圍，**全部加 `kind='agent'` 條件**：
  1. `auth_grant` 對 Agent grant 檢查 `expires_at`，到期或撤銷回 `403 grant_expired`／`grant_revoked`
     （明確原因，adapter 停止輪詢；結果改在手機歷史查看）。
  2. `try_send` 的搶執行權 SQL 加上「若 `kind='agent'` 則 grant 未到期」；失敗依現有路徑改 `denied` 並退回預留。
  3. 回歸測試：既有 App grant 的 policy 到期後，請求仍照逐次詢問建立、批准後照常送出。
- 手機採 Joseph 核准的 Design A：Apps 列表用 terminal tile 識別 Agent，不放「Local agent」徽章；
  名稱是 `client_label`，供應商與剩餘連線時間在第二行，右側顯示花費與 policy 圖示。
  配對／請求審閱與連線詳情才顯示「Local agent」及「self-reported」，不宣稱已驗證 Claude Code 身分。
- 連線詳情的 Key 為鎖定標籤，沒有 Change key；`count`／`budget` 的剩餘授權可改，但不移動 24 小時的
  連線終點。管理頁的 budget 標為「Future calls」，金額代表後續可用餘額，不是累計花費上限。
  連線結束時 Access 顯示破折號、所有編輯停用，改提供 Pair again 與 Remove from list（撤銷）；
  已撤銷的連線不留在列表。
- `GET /v1/agent/grant`（grant token）→ `{grant_id, vendor, key: {id, key_version, name, last4},
  models, limits, expires_at}`。不含任何秘密。

## 9. 提交、輪詢與恢復

- 提交**沿用既有 proxy**：`POST /v1/gemini/chat/completions`，grant token＋`X-Keyala-Wait: 0`。
  Agent grant **必填** `Idempotency-Key`（缺少回 `400`）。輪詢沿用 `GET /v1/requests/{id}`。
  不另建 `/v1/agent/requests` 提交端點。
- **回應不一定是 `202`**：冪等重送一筆已完成的請求會直接回供應商結果；批准競態也可能直接回終態
  （拒絕、到期、`504 keyala_uncertain`）。adapter 必須處理所有狀態碼；回應帶 `X-Keyala-Request-Id`
  時一律寫入 journal。認證、驗證、`503 storage_low` 等前置錯誤沒有這個標頭。其中 `storage_low`
  （Phase 0 已上線）在認證與冪等查詢之前就拒絕，只代表**本次**沒有建立請求，不代表同鍵的舊請求不存在，
  所以稍後必須沿用原冪等鍵重送，不可換新鍵。
- 冪等：以 `(grant_id, idem_key)` 對應 requests 列。內容清除前，同鍵且**原始 body 位元組相同**回同一筆，
  否則 `409 idempotency_conflict`；adapter 重送時必須送出完全相同的位元組。終態請求（completed／failed／
  denied／expired）在 30 天內容清除時一併清除 `body_hash`（Phase 0 已上線；`uncertain` 與未決的請求不清）。
  之後同鍵的請求只要通過前置驗證（JSON、模型與參數白名單），就只回原請求的狀態、不再比對 body，也不會再送出。
  `idem_key` 跟著 requests 的 metadata 保存到帳號刪除，恢復期間不受限，不需另訂保存期。
- 新增 `GET /v1/agent/requests?idempotency_key=…`（grant 範圍）：處理「POST 已送達但 `202` 遺失」，
  因為 adapter journal 不存 prompt，無法以重送同一內容來查回。
- adapter journal（本機檔案）：operation ID、冪等鍵、內容 hash、request ID、狀態與時間；不存 prompt、
  結果或 token。送出前先寫入，依 server／帳號／grant 分開（Logs 設計 §9）。重啟後：有 request ID 就輪詢；沒有就用冪等鍵查；查無（404）只代表「目前查不到」，告知使用者，
  不自動重送。重新執行需要新冪等鍵＋新的手機批准，並提示可能重複計費。
- `sending` 卡住：上游 HTTP 逾時 120 秒 → `uncertain`、伺服器重啟時 `sending` → `uncertain` 已存在；
  **缺口**是取得執行權後讀 DB 或寫結果失敗時，`send_request` 只記錯誤，程序不重啟就永遠停在 `sending`。
  補法：
  1. 取得執行權的同一個 UPDATE 寫入新欄位 `sending_at`（不能用 `decided_at`：營運暫停或排隊時，批准與
     送出之間可能超過 10 分鐘，會把剛送出的請求誤判為卡住）。
  2. sweeper 把 `status='sending' AND sending_at` 超過 10 分鐘（上游逾時 120 秒的 5 倍）的請求改成
     `uncertain`（保留預留額度、不重送）。
  3. `finish` 先確認 `status='sending'` 的更新**確實改到 1 筆**才結算額度與花費；現行未檢查筆數，
     sweeper 先改成 `uncertain` 時會重複結算。
  4. 故障注入測試：取得執行權後讓寫入失敗 → 10 分鐘後 `uncertain`、上游只被呼叫一次；sweeper 與
     `finish` 競態時只結算一次；暫停 15 分鐘後恢復送出的請求不被誤判。
- 撤銷分界：`approved → sending` 的交易提交。之前撤銷 → 不執行；之後撤銷 → 可能已執行，結果照記入歷史。
- 回應大小：`max_tokens` 不等於位元組上限。上游回應**逐塊讀取**、累計超過 1 MB 即停止（現行
  `resp.text()` 會先整包讀進記憶體，要改）；超過 → `uncertain`（已送出、無法確認用量，保留預留、
  不重送、不交付結果）。

### 資料保留

| 資料 | 保存 | 備註 |
|---|---|---|
| Agent 請求的 prompt、結果（伺服器，加密） | 沿用 30 天清除 | `uncertain` 現行保留到釐清；Agent 請求提案：寫入檢閱結論後清除，最晚 90 天（待 Joseph） |
| 用量 metadata（模型、tokens、費用、狀態、Key 歸屬） | 到帳號刪除 | 沿用現行 |
| 批准證據、grant 來源、`uncertain` 原因與檢閱 | 到帳號刪除 | metadata，跟著請求與 grant（Logs 設計 §6） |
| adapter journal（本機） | 已結束的保留 7 天；未解決的 `uncertain` 不刪 | 不含 prompt、結果、token（Logs 設計 §9，已定） |
| 估價 log | 13 個月（提案值） | §12；與 counters 是不同的表 |
| counters | 30 天滾動 | Joseph 12/06（Logs 設計 §7） |
| ElevenLabs 音訊（P2） | adapter 確認收到即刪，最多 24 小時 | Joseph 12/06（§6） |

## 10. 濫用防護（共識）

伺服器固定常數，v1 不開放使用者設定：

| 防護 | v1 值 | 超過時 |
|---|---|---|
| 每個 Agent grant 同時待審 | 3 筆 | `429 too_many_pending` |
| 每個 Agent grant 提交速率 | 20 次／10 分鐘 | `429 rate_limited` |
| 推播節流（伺服器） | 同一 grant 60 秒內最多推播一次；期間的新請求不推播，只出現在 App 待審列表 | 不送 |
| 推播替換（裝置） | 同一 grant 的推播帶 APNs `apns-collapse-id`、FCM collapse key（現行 FCM 沒有），新的取代舊的 | 只留一則 |
| 推播內容 | Agent 請求**一律**用一般文字，即使使用者開了 APNs `detailed`（現行 detailed 會帶模型與費用） | |
| 配對 | §8 | |

節流與替換是兩件事：前者減少推播次數，後者避免通知中心堆疊。被拒絕後重複提交由待審上限與速率壓住；
dogfood 觀察是否需要「連續拒絕自動暫停」。

## 11. 費用門檻（共識＋決定）

- 模型白名單、伺服器注入並夾住輸出上限（Gemini flash 系列 8,192 tokens）。
- 輸入上限：正規化後 JSON 32 KB（約 1 萬字仍可在手機讀完）。超過 4,000 字時批准畫面加「內容很長」提示，
  不強制捲到底。
- 單筆估算上限 US$0.50（伺服器常數）→ `400 cost_over_limit`。以上述上限計，Gemini flash 單筆最多約
  US$0.11、ElevenLabs 5,000 字元最多 US$0.40，正常不會碰到；用來擋未來模型或設定錯誤。
- 無法估價（模型未定價、單位不明、價格未確認、未通過 G1）→ 拒絕（現有 `model_not_priced`／
  `model_not_allowed`）並寫一筆估價 log。Agent grant 不吃 `allow_unpriced` 例外（§5）。
- 估算是預留上限，不是供應商帳單保證；首版沒有預算扣款。

## 12. 計價欄位與估價 log

**計價欄位 v1 只新增 `requests.price_version`**（價格表版本，例如 `2027-01`）。token 類沿用既有
`input_tokens`／`output_tokens`。紀錄欄位另見本節最後的 Logs 設計 Phase 1。

**非 token 單位欄位放 P2**（ElevenLabs 才需要）：`unit`（`token`｜`character`）、`est_qty`、
`actual_qty`、`qty_method`（`reported`｜`computed_from_input`）。本版已用 ElevenLabs 的字元計價檢查過
這組欄位足夠（§6）。

**新表 `estimate_log`**（只存可信的結構化值；不存 prompt、Key、user_id、grant_id、request_id）：

`day_utc, vendor, model, endpoint, input_bytes, est_input_tokens, est_output_tokens, est_micro,
actual_input_tokens, actual_output_tokens, actual_micro, deviation_ppm, outcome, reason_code, price_version`

- **不寫入任何呼叫者給的字串**：`model` 只在白名單內時記錄模型 ID，否則為 `NULL`；`endpoint` 是 Keyala
  路由常數；`outcome` 為固定列舉（`rejected`｜`completed`｜`unmetered`｜`uncertain`）；`reason_code` 為固定
  列舉（`model_not_allowed`｜`model_not_priced`｜`cost_over_limit`｜`usage_missing`…），不存錯誤訊息。
  這樣 Agent 無法把 prompt 或 Key 夾帶進 log。
- 時間只到 UTC 日。這是**低識別度 metadata，不是匿名資料**：使用者很少時（dogfood 期間就是 Joseph 一人）
  仍可能對應到個人，所以保存期限從短：13 個月（提案值），且不對外提供。
- 用途：校準估算方法；`price_version` 讓偏差可區分「估算方法」或「價格變動」。

**Logs 設計 Phase 1 的欄位隨本案 P1 一起做**（定義以〈Keyala Logs 與紀錄設計〉§6–7 為準，這裡不重複）：
請求上的批准證據（`decided_source`、`decided_audit_id`）、grant 來源（`created_audit_id`、`revoked_source`、
`revoked_audit_id`）、執行紀錄（`outcome_reason`、`upstream_status`、供應商 request id）、`uncertain_reason`／
`uncertain_at` 與檢閱結論；新表 counters（還沒有請求紀錄就被擋下的呼叫、推播節流與失敗；每小時 UPSERT，
30 天；驗證成功前的拒絕不歸到任何 grant 或使用者；手機只顯示自己 grant 的近 30 天累計，沒有資料不能顯示成
0 次）。分工：估價拒絕（`model_not_priced`、`cost_over_limit` 等）同時寫 counters 與 `estimate_log`，
counters 只記次數，用於 grant 累計與濫用觀察；`estimate_log` 記估價明細，用於校準。估價偏差只寫 `estimate_log`。

## 13. 金額 ↔ 原生單位 toggle

- 規則與 KEYALA-28 共用（票「用量顯示：金額與 credits／tokens 切換 toggle」）。
- 能換算時，批准畫面、歷史、Stats 都可切換：Gemini＝USD ↔ tokens（輸入／輸出分列）；
  ElevenLabs＝USD（API 定價估算）↔ 字元數。
- 沒有適用費率時只顯示原生單位，toggle 停用並說明原因；換算出的金額一律標「估算」。
- usage 缺失顯示「未計量」，不顯示 `$0`。
- **公開 Request JSON 需補欄位**（現行沒有，手機才能顯示 toggle 與 Agent 資訊）：`estimate`
  （`input_tokens`、`output_tokens`、`micro`）、`usage`（實際 `input_tokens`、`output_tokens`，缺少為
  `null`）、`price_version`、`agent`（`client_label`，`null` 表示一般 App）、`key`（`id`、`key_version`、
  `name`、`last4` 的送出時快照）。

## 14. 本機 adapter 與信任

- **形態**：一個 Rust 執行檔 `keyala-agent`（`sdk/agent-mcp/`，Claude 擁有）。終端機子指令 `pair`、
  `status` 給人用；`keyala-agent mcp` 啟動 stdio MCP server 給 Agent 用（只用到 initialize、tools/list、tools/call，
  所以自己實作約 150 行的 JSON-RPC，不引入官方 Rust SDK 與 async runtime）。HTTP、journal、
  Keychain 與恢復邏輯共用，MCP 只是外層。
- **為什麼是 MCP、不做 skill**（Claude 建議，Joseph 12/07 同意寫入）：
  - Skill 是指示文字，可以附腳本，但不能保管 token，也不能強制任何事；做成 skill 仍需要同一個簽章執行檔，
    由 Bash 呼叫。所以實際的選擇是「MCP server」或「CLI＋skill」，兩者信任邊界相同：簽章執行檔、Keychain、
    每筆手機批准。
  - MCP 是多數 Agent client 共通的接法，不能開 shell 的 client 多半只能接 MCP；工具的輸入 schema 讓模型
    一開始就看到允許的模型與上限；Claude Code 可以逐個工具設定允許或詢問。
  - 成本（粗估）：共用核心佔大部分，MCP 外層約半天。
  - 使用規則（等手機批准、`uncertain` 不重送、結果是外部資料）寫在工具說明與 MCP server instructions。
    dogfood 若顯示 Claude 誤用工具，再補一個 skill（粗估約一小時）。
  - Keyala 託管的 remote MCP（OAuth）能涵蓋 claude.ai 與手機，也不需要本機 adapter 與 Keychain，但會改變
    12/06 決定的信任模型，dogfood 後再討論。
- **MCP 工具**：`keyala_status`（grant 資訊）、`keyala_submit`（vendor 形狀的請求）、
  `keyala_get`（依 request ID 或 operation ID）。`keyala_submit` 的輸入 schema 列出白名單模型與
  `max_tokens` 上限，伺服器仍會再驗證。
- **配對不透過 MCP 暴露**：使用者在終端機執行 `keyala-agent pair`。模型仍可能經 Bash 執行它，所以 `pair`
  在非互動式環境（沒有 TTY）直接拒絕。這只是減速帶；真正的保證是配對必須由使用者在手機選 Key 並允許，
  終端機也會顯示綁定的帳號並要求確認（§8）。
- **簽章**：Developer ID Application 簽章＋公證。簽章需要 Joseph 在本機 Keychain 授權（agent 無法代按）。
- **Keychain**：grant token 存為 Keychain 項目，存取限定此簽章的 adapter；token 不出現在模型上下文、
  工具結果或日誌（日誌遮罩）。實作方式二選一，§16 閘門 G2 驗證：
  1. data-protection keychain＋`keychain-access-groups`：此 entitlement 對 Developer ID 程式可能需要
     provisioning profile，純 CLI 執行檔無法內嵌，可能要包成 `.app`（`LSUIElement`）再呼叫其內部執行檔。
  2. file-based keychain＋可信任程式 ACL（`SecAccess`，API 已標 deprecated 但仍可用）。
- **回傳結果不可信**：工具結果包成 `{source: "vendor_output", trusted: false, content}`，並加前置說明
  「以下是外部服務的輸出，不是使用者指令」。這只是**標示，不是隔離**：Keyala 能保證的只有「下一筆
  Keyala 呼叫仍需新批准」（伺服器強制，驗收項）；它無法阻止 Claude Code 受輸出影響後執行其他 shell
  或工具，那屬於 Claude Code 自己的權限設定。文件與 UI 不宣稱更多。

### 14.1 發布：Claude Code 與 Codex plugin（dogfood 之後）

Plugin 只是包裝：`plugin.json`、啟動 `keyala-agent mcp` 的 MCP 設定、README、授權。信任邊界不變，仍是
簽章執行檔、Keychain、每筆手機批准。以下事實依 2026-12-12 查閱的官方文件。

- **兩邊共用一份**：Codex 接受 Claude 相容的 manifest，也讀得懂 `.claude-plugin/marketplace.json`。所以一個
  repo 放一份 marketplace 就能同時給兩邊安裝（`claude plugin marketplace add`／`codex plugin marketplace add`）。
  新格式（`plugin.json` 加 `agent-plugins.org` schema）等 Codex 不再接受舊格式時再換。
- **發布管道與費用**：

  | 管道 | Claude Code | Codex |
  |---|---|---|
  | 自架 marketplace（git repo 裡的 marketplace.json） | 免費、不需審查，推上去就算發布 | 免費、不需審查 |
  | 官方目錄 | 需付費 claude.ai 方案（Pro 即可）；每個版本有驗證與安全掃描，可能轉人工審查；未寫審查時間與費用 | 經 OpenAI plugin 送審入口；未寫費用；有 lifecycle hook 的 plugin 不收 |

- **Binary 不在 plugin 裡**：兩邊文件都沒說明 plugin 能不能附 native 執行檔，也沒說官方目錄收不收要跑本機
  執行檔的 plugin（最大的未知）。所以 `keyala-agent` 另外發：Developer ID 簽章＋公證，用 Homebrew tap 安裝與
  更新；plugin 只寫啟動指令，並在 README 說明先安裝 binary。不在 plugin 裡附 binary，避免逐架構打包與
  簽章身分不一致（G2 綁的是簽章身分）。
- **Codex 已納入 v1**（Joseph 12/13）：用 `codex mcp add` 接同一個執行檔，不需 plugin。仍須補驗：
  G2 從 Codex 啟動時的 Keychain 行為、配對與批准、`uncertain` 不重送；工具說明兩邊各測一次。
  每次等待手機 45 秒後回 `pending`，低於 Codex 預設 60 秒的工具逾時。
- **更廣的上架**：OpenAI 公開目錄的 remote MCP 只接受無認證或 OAuth，不接受 API key。要上 ChatGPT 或
  公開目錄的遠端版本，等於做 §14 延後的 Keyala 託管 remote MCP（OAuth），另案評估，不在此估。
- **成本（粗估）**：plugin 檔案兩邊合計約半天；binary 發布（Homebrew tap、版本檢查與更新）1–3 天；
  Codex 補驗約 1 天；官方目錄送審與每版審查是持續成本。金錢成本接近 0（Apple Developer Program 已有）。
- **順序**：P1 adapter 通過 dogfood → repo 內自架 marketplace（兩邊共用）→ 有真實使用者要求再送官方目錄。
- **擁有權**：marketplace 檔案在 repo 根目錄，不在 AGENTS.md 擁有權表內；plugin 本體放 `sdk/agent-mcp/plugin/`
  （Claude），根目錄的 marketplace 檔案為 Shared（Joseph 12/13）。
- **實作（KEYALA-50，2026-12-13）**：
  - Homebrew tap 放獨立 repo `iamjoseph331/homebrew-keyala`（Joseph 12/13 選定；不必 clone 整個 Keyala repo）。目前的 Homebrew 不再自動 tap，且要求先信任：
    `brew tap iamjoseph331/keyala`、`brew trust --cask iamjoseph331/keyala/keyala-agent`、`brew install --cask keyala-agent`。
    0.1.0 已發布（2026-12-13，Developer ID 簽章＋公證）。執行檔放 Keyala 的 GitHub Release
    `keyala-agent-v<版本>`（universal tarball＋`.sha256`）；cask 由 `sdk/agent-mcp/release/release-macos.sh`
    從 `keyala-agent.rb.in` 產生。更新走 `brew upgrade --cask keyala-agent`；`keyala-agent status` 查 GitHub Release 提示新版（`mcp` 不查）。
  - 簽章 identifier 固定 `io.keyala.agent`、hardened runtime、公證；Keychain 項目信任的是這個 designated requirement，
    之後的版本不得更換 identifier 或簽章團隊。
  - `.claude-plugin/marketplace.json`＋`sdk/agent-mcp/plugin/`（`plugin.json`、`.mcp.json` 只跑 `keyala-agent mcp`）。
    Claude Code 2.1.332 與 Codex 0.171.0 都能從同一份 marketplace（本機路徑）安裝並註冊 MCP server。
  - Codex 補驗（mock server，`codex exec`，等同 `codex mcp add` 的設定）：未批准的呼叫在約 45 秒回 `pending`，
    沒有觸發 60 秒逾時；`uncertain` 時 Codex 改用 `keyala_get`，沒有重送（mock 只收到 1 次 POST）；批准路徑正常。
    Codex 對 MCP 工具預設要求批准，`codex exec` 需 `default_tools_approval_mode`。修正：等待原本從送出後才計時，
    且單次 HTTP 逾時 30 秒，網路慢時可能超過 60 秒；改為整個工具呼叫共用 45 秒期限、單次 HTTP 10 秒（最壞約 55 秒）。
    真機（staging＋手機批准，簽章版 0.1.0）2026-12-14 完成：Claude Code 與 Codex 各一筆 Gemini 呼叫批准後完成；
    Codex 那筆超過 45 秒才批准，回 `pending` 後以 `keyala_get` 取得結果，沒有重送。`uncertain` 只在 mock 驗證。

## 15. 手機 UX（iOS／Android 由 Codex 實作）

**Gemini 批准畫面**

```text
本機 Agent 請求使用 Gemini
Claude Code〔本機自稱〕

資料將送往 Google Gemini
Key：個人 Gemini · 末四碼 1234
模型：gemini-3.6-flash
預估上限：US$0.07  ⇄  輸入 ≤ 3,200 tokens · 輸出 ≤ 8,192 tokens
依定價估算，不反映 credits 折抵

完整請求（2,140 字）
[全部訊息與參數，可展開]

[拒絕]   [批准：這一次 ▾]（這一次／接下來 N 次／預算，無「信任」）
```

- 推播只寫「Open Keyala to review a request」，不含 prompt、模型、費用（不受 detailed 設定影響）。
- 批准選項沿用 App 的 `ApprovalPolicyView`，拿掉「信任」。自動放行的風險：回傳內容若含指令，後續呼叫在額度內不會再問；
  上限由 count／budget、單筆 US$0.50 與 24 小時到期封住。
- 結果狀態與 Agent 端一致：已完成／已拒絕／已到期／Key 已變更（重新配對）／結果不確定（可能已執行，不自動重送）。
- 三語、深淺色、大字級、VoiceOver／TalkBack。
- **客戶端相容（P1 必做）**：iOS 現有 Provider enum 不接受 `gemini`，舊版解碼 grants／requests 列表會失敗；
  配對碼解析只接受 4 碼。iOS／Android 先改成容忍未知 vendor 與 8 碼配對。
- **Rollout**：後端旗標 `KEYALA_AGENTS`，**未設定＝關閉**（`gemini` 與 Agent 端點回 404）。環境旗標無法
  限定裝置，所以：
  1. Dogfood：只在 staging 設 `KEYALA_AGENTS=1`，Joseph 用支援版 App 連 staging。production 不開。
  2. 正式開放：先定最低支援版本（容忍未知 vendor 的版本），確認 production 上沒有更舊的版本在用
     （或強制更新）之後才在 production 開旗標。關端點不能消除舊版列表解碼風險，所以順序不能反過來。
  3. 開過之後再關：端點回 404、撤銷所有 Agent grant；既有 Gemini 歷史保留，由支援版 App 顯示。

### 15.1 手機實作規格（Design A，iOS 與 Android 同步）

Joseph 於 2026-12-12 核准 Design A，沿用 Apps、Inbox、審閱頁與 access sheet；API 仍以
`docs/PLAN.md`「Keyala For Agents」為準。以下是畫面呈現與操作規則，不新增 API 或授權來源欄位。
畫面只用短標籤、數值與動詞；英文依核准稿，並提供繁體中文與日文。深淺色沿用 R6 adaptive tokens。

1. **輸入與審閱分開**：Apps ＋ 開啟「Connect」sheet，只有「Connection code」欄位及「Review」按鈕。
   接受 `KY-` 加 4 碼（App）或 8 碼（Agent），大小寫不拘。深連結 `keyala://connect/KY-…` 與 QR
   同樣先填入輸入頁，按 Review 才載入預覽。Coupon 入口維持原位與原行為。
2. **Review connection（Agent）**：terminal tile、「Local agent」徽章、`client_label` 與
   「self-reported」標籤；資料列為「Data goes to」、「Key」、「Each call」／「Asks you first」、
   「Ends」／「In 24 hours」。Key picker 只列同一 vendor 的可用 Key，不經 OpenRouter；沒有 Key 時
   保留 Add key first 路徑。底部固定「Connect」與「Deny」，配對不提供 policy 選擇，一律 ask。
   成功後顯示「Connected {client_label}」toast 約 2–3 秒。
3. **Apps 列表**：Agent row 以 terminal tile 識別，不放 Local agent 徽章；名稱為 `client_label`，
   第二行顯示供應商與「Ends in 23 h」等剩餘時間，右側為花費與 policy 圖示。已到期改為警示色
   「Ended」與「Pair again」；已撤銷的 grant 不顯示。未知 vendor 仍可顯示原字串。
4. **Inbox 與 Review request**：待批准 Agent row 顯示 Local agent 徽章與模型，沒有 swipe-approve。
   審閱頂部顯示 terminal tile、Local agent、名稱與 self-reported；接著是一行供應商及模型、Pending、
   預估金額與「Estimated cost」。完整內容可捲動／展開並標字元數，不截去 32 KB 請求的內容。
   「Allow」列預設「This call only」，底部固定「Deny」／「Allow」。
5. **Access for this agent**：只有「Once」、「Next calls」、「Budget」，沒有 Trust。
   批准請求時 Next calls 與 Budget 都標「Includes this call」；Next calls 使用有語意標籤的 N calls
   stepper，送出的 count 包含目前這筆。按「Use this access」只選定範圍，最終 Allow 才送出批准。
   管理現有 grant 時 budget 標「Future calls」，按「Apply access」更新剩餘授權。
6. **連線詳情**：顯示連線結束時間、Provider、鎖定的 Key 名稱與末四碼、可點的 Access 與 Spent；
   沒有 Change key。底部「Disconnect」會撤銷。已到期詳情改為 Ended、Access 破折號、Pair again 卡片，
   可複製 `keyala-agent pair --vendor gemini` 等該供應商的指令，底部「Remove from list」仍是撤銷。
   到期即停用編輯，包括 access sheet 開啟途中到期；裝置驗證回來後仍須重讀目前 selection、session、
   request／grant 與到期狀態，不能使用舊快照送出修改。
7. **歷史語意**：完成顯示「Done」，其餘終態為「Denied」、「Expired」、「Uncertain」、「Failed」；
   approved／sending 為進行中。沒有 approval-source 欄位，所以歷史不顯示 Auto 或 N left。
   Uncertain 只顯示預估金額並加「est.」，搭配「Uncertain: final cost unknown. Not retried.」，不提供重送。
8. **狀態與安全**：涵蓋同 vendor 無 Key、Key 已移除（歷史保留標籤）、無效／過期代碼、離線、載入與送出
   失敗；`trust_not_allowed` 等錯誤保留在地化文案及伺服器說明。request 的 grant_kind 缺失／null／未知時
   維持 fail-closed；既有最新請求驗證與 Coupon Ask-only 行為不得退化。
9. **驗收**：兩平台三語、深淺色、大字與完整捲動；terminal tile、鎖頭、policy 圖示、複製與 stepper 提供
   VoiceOver／TalkBack 語意。以合成資料產出 native simulator／emulator 截圖，不使用真實 Key 或 email。
   API／狀態流程測試、App／Widget 與 Android 建置通過後，仍須另列真機、人工無障礙與 provider gate 驗收。

不在本輪：adapter binary、歷史授權來源欄位、推播合併、金額與 token 切換、`key_changed` 狀態、估價 log。
Agent 推播文字已由 backend 一律泛化；Design A 不改變發送或計費契約。

## 16. 上線閘門

| 閘門 | 內容 | 誰 |
|---|---|---|
| **G1** Gemini 相容層（逐模型） | 白名單兩個模型各做小額真實呼叫（合計預估 < US$0.05，需 Joseph 批准），用會引發長 thinking 的 prompt 配小 `max_tokens`：① 回報的輸出＋thinking 不超過 `max_tokens`；② `usage.completion_tokens`（或 `completion_tokens_details`）含 thinking，與 `total_tokens − prompt_tokens` 一致。任一否 → 該模型改走原生 `:generateContent`（`maxOutputTokens` 官方涵蓋 thinking，解析 `usageMetadata`）或不開放。另測 production 設定下 Agent grant 無法經 `allow_unpriced` 繞過 | Joseph 批准，Claude 執行 |
| G1 結果（2026-12-13） | 兩個模型 `max_tokens` 都涵蓋思考＋輸出（3.6 Flash：64 → total−prompt 61；2048 → 2044）。3.5 Flash-Lite 沒有隱藏思考，`completion_tokens` = total − prompt。3.6 Flash 的 `completion_tokens` **不含**思考（2048 時回報 80、實際 2044），所以不改走原生端點，改為 Gemini 輸出以 `max(completion_tokens, total_tokens − prompt_tokens)` 計費（同 xAI 把 reasoning 算進輸出），兩個模型解鎖。4 次呼叫約 US$0.02 | 已完成 |
| **G2** Keychain ACL | 綁定的是 adapter 的**簽章身分**（Team ID＋identifier 的 designated requirement）：① 簽章 adapter 讀得到；② 未簽章程序、ad-hoc 簽章、**其他 Developer ID 簽章**的同名執行檔讀不到（`security` 是 Apple 簽章工具，不能當測試對象）；③ 替換執行檔後讀不到；④ 同身分簽的新版 adapter 仍讀得到；⑤ 從 shell 與從 MCP client 啟動時行為一致（ACL 只辨識簽章程式，不區分子指令或啟動者） | Claude，Joseph 簽章 |
| G2 結果（2026-12-13） | keyala-agent 0.1.0（Developer ID Application: Joseph Chen，Team 83APHP8F76，identifier `io.keyala.agent`，已公證），經 `brew install` 安裝後以簽章版配對，跑 `release/g2-check.sh`：① 簽章版從 shell（`status`）與作為 MCP server（`keyala_status`）都讀得到、無對話框；② 未簽章建置、ad-hoc 簽章、同團隊不同 identifier 都被擋（跳出 Keychain 對話框，按拒絕後讀不到）；③ 原地把安裝的執行檔換成未簽章版被擋；④ 同身分簽的新版本讀得到、無對話框。其他團隊的 Developer ID（②d）未實測：項目信任的 designated requirement 要求 `leaf[subject.OU] = 83APHP8F76`，其他團隊無法滿足。⑤ 2026-12-14 真機通過：Claude Code（`claude -p`）與 Codex（`codex exec`，`codex mcp add` 設定）都啟動 brew 安裝的簽章版，無對話框讀到連線，staging 上各一筆 gemini-3.5-flash-lite 經手機批准完成（Codex 那筆先回 `pending` 再以 `keyala_get` 取得，未重送；journal 各 1 筆）。附帶觀察：其他程式（如 `security`）可**刪除**此項目而不跳對話框，只會讓使用者需重新配對，不能讀取 | 通過（②d 除外） |
| **G3** 契約 | PLAN.md CONTRACT CHANGE 與實作同一個 commit | Claude |
| **G4**（P2） | ElevenLabs 字元計數、扣量與聲音倍率（§6） | Joseph 批准，Claude 執行 |

## 17. Dogfood 計畫

- 期間 2 週；Joseph 一把真實 Gemini Key；一個會重複的真實任務（待 Joseph 指定）。
- 環境：staging（`KEYALA_AGENTS=1`）＋Joseph 的支援版 App。只開通過 G1 的模型（至少一個即可開始）；
  Keychain 用 G2 選定的單一方案；ElevenLabs 不在 dogfood 依賴內。
- 觀察：每筆呼叫能否在手機對帳、批准延遲、拒絕次數、估價偏差（估價 log）、`uncertain` 次數。
  查詢用的 SQL 放在 `docs/ops/`（Logs 設計 §12）；「無法解釋的呼叫」靠批准證據與 grant 來源判斷。
- 「想繞過 Keyala」的時刻由 Joseph 記在 Notion 的 dogfood 日誌，系統紀錄推不出意圖。
- 停止條件：無法解釋的呼叫；批准讓人想繞過 Keyala；`uncertain` 無法釐清。
- 結束後決定：alert／使用者上限、ElevenLabs 實作時機、是否開放給他人。

## 18. 驗收

- **授權**：跨使用者／跨 grant 的 Key 與 request 參照不可用；Agent grant 無法經任何 policy／proxy
  入口拿到 `trust`（`trust_not_allowed`），配對時只能 `ask`，count／budget 不移動 24 小時到期；Key 更換與送出競態只用批准綁定的版本。
- **濫用**：待審上限、速率、推播合併；配對碼查無限流；`connect_secret` 第二次領取失敗；
  綁定確認畫面顯示正確帳號。
- **費用**：未定價模型拒絕並寫估價 log；`cost_over_limit`；`max_completion_tokens`／`reasoning_effort`／
  `service_tier`／`extra_body`／`stream`／`tools` 被拒；Agent grant 不吃 `allow_unpriced`；估價 log 在
  惡意 `model` 字串下仍只寫 `NULL`，不含 prompt、Key、使用者識別。
- **期限**：grant 到期後輪詢回 `grant_expired`；到期與撤銷都擋得住 `approved → sending`。
- **恢復**：批准、拒絕、到期、撤銷、重複提交的狀態與上游呼叫次數；`X-Keyala-Wait: 0` 下的 200／202／
  終態都被 adapter 正確處理；遺失 `202` 用冪等鍵查回；adapter 重啟、伺服器送出前後崩潰、取得執行權後
  寫入失敗（10 分鐘後 `uncertain`）都不重複執行；回應超過 1 MB → `uncertain`；未知 usage 不當 0。
- **推播**：60 秒節流、collapse id／key、detailed 開啟時 Agent 請求仍是一般文字。
- **本機**：G2；token 不出現在工具結果與日誌；結果夾帶「再呼叫一次」時，下一筆仍需手機批准；
  沒有 TTY 時 `pair` 被拒；`storage_low` 後 adapter 沿用原冪等鍵重送。
- **UI**：toggle 換算、未計量、三語與輔助使用。
- **紀錄**：Logs 設計 §15 的檢查（log 不含秘密、crash 後 `uncertain_reason` 有寫入、P2 音訊到期刪除）；
  MCP 工具結果與 CLI 輸出都不含 token。
- 全部以 mock vendor 跑；真實呼叫只限 G1 與 dogfood。

## 19. 分期與負責

| 階段 | 工作 | 負責 |
|---|---|---|
| P1 backend | migration（key id／version＋AAD 重新加密、grant kind／client_label／key 綁定、`requests.price_version`、`estimate_log`）、vendor `gemini`、Agent connect／grant／冪等查詢、grant 到期檢查、`sending` 收尾、回應上限、濫用防護與推播、Request JSON 新欄位、`KEYALA_AGENTS` 旗標、Logs 設計 Phase 1（批准證據、grant 來源、`uncertain` 原因與檢閱、counters 與 30 天 sweep）、`/privacy` 三語（backend `trust.html`）、PLAN 契約 | Claude |
| P1 adapter | `sdk/agent-mcp/`：`keyala-agent` 執行檔（`pair`／`status` 子指令＋`mcp` stdio server）、journal、Keychain、簽章流程文件 | Claude |
| P1 mobile | 容忍未知 vendor、8 碼配對、Agent 配對與選 Key、Gemini 批准畫面、toggle、Agent grant 標記與近 30 天累計（counters）、App 內隱私文字（Agents 紀錄與保存期間） | Codex |
| P2 | ElevenLabs vendor（G4）、非 token 計價欄位、音訊暫存／ack／下載、TTS 批准畫面 | Claude／Codex |

隱私文字分工：Logs 設計 §14 寫「`/privacy` 三語與手機隱私文字（Codex）」。依 AGENTS.md 的擁有權拆開：
`/privacy` 由 backend 提供（Claude），App 內文字由 Codex。

依賴：KEYALA-28 的 Key 識別子集由本案先做，KEYALA-28 延伸為多 Key。Logs Phase 0（KEYALA-37）已於
2026-12-06 上線 production（`X-Request-Id`、`event=http` access log、`503 storage_low`、內容清除時清 `body_hash`）。

## 20. 待 Joseph 決定

- [ ] Dogfood 任務與 Gemini Key（哪個 Google Cloud 專案、credits 是否適用 Gemini API）。
- [ ] G1 小額真實呼叫的批准。
- [ ] ElevenLabs 批准畫面主數字：本次預估扣量（建議）或方案剩餘量。
- [ ] 保存期限提案值：Agent 的 `uncertain` 內容寫入檢閱結論後清除、最晚 90 天；估價 log 13 個月。
  已定、不需再決定：ElevenLabs 音訊 adapter 確認收到即刪、最多 24 小時；counters 30 天；adapter journal
  已結束的 7 天、未解決的 `uncertain` 不刪（Logs 設計）。
- [ ] KEYALA-28 優先級（目前 P3），本案先做其 Key 識別子集。
- [x] 是否支援 Codex：支援，v1 就做（Joseph 12/13）。
- [ ] Plugin 發布（§14.1）：是否送官方目錄。已定（12/13）：根目錄 marketplace 檔案為 Shared；Homebrew tap 為獨立 repo `homebrew-keyala`。

## 21. 審查與修訂紀錄

**第 1 輪（2026-12-06，唯讀 `codex exec`）**：1 blocker、9 major、2 minor，全部採納。

- Blocker：G1 不足以證明費用上限 → 只接受 `max_tokens`、不開放 `reasoning_effort`、模型縮為 2 個並逐模型驗證、
  測 `allow_unpriced` 無法繞過（§5、§16）。
- Major：AAD 重新加密遷移與寫入入口同交易遞增版本（§7）；grant 到期在輪詢與送出時都要檢查（§8）；
  `X-Keyala-Wait: 0` 不保證 202（§9）；取得執行權後寫入失敗會卡在 `sending`（§9）；Request JSON 欄位與
  舊版 App 相容（§13、§15）；推播節流與替換分開、Agent 請求強制一般文字（§10）；估價 log 不寫呼叫者
  字串（§12）；資料保留表與回應位元組上限（§9）；ElevenLabs 聲音倍率（§6）。
- Minor：G2 改測簽章身分（§16）；不可信輸出的承諾縮小為「標示，不是隔離」（§14）。
- 依 Codex 建議把非 token 計價欄位移到 P2（§12）。

**第 2 輪（2026-12-06）**：第 1 輪項目確認已補齊（部分為 ⚠️，本輪修正）；新 1 blocker、3 major、1 minor，全部採納。

- Blocker：`sending` 收尾改用取得執行權時寫入的 `sending_at`，不用 `decided_at`；`finish` 確認狀態更新
  改到 1 筆才結算（§9）。
- Major：AAD 遷移改為啟動時、接流量前執行，失敗拒絕啟動，不與舊版並行（§7）；到期檢查只限
  `kind='agent'`，既有 App grant 的到期語意不變並加回歸測試（§8）；旗標極性與 rollout 順序（§15）。
- Minor：回應逐塊讀取；dogfood 只需一個通過 G1 的模型與單一 Keychain 方案（§9、§17）。

**第 3 輪（2026-12-06）**：第 2 輪 5 項全部 ✅；無剩餘 blocker／major。Codex 結論：「可以交給 Joseph 審閱」。
通過僅限計畫審查；G1／G2 仍待實證。

**v2.1（2026-12-07，Claude）**：對齊〈Keyala Logs 與紀錄設計〉§19 的四項差異（音訊 ack、Agent `uncertain`
內容清除、journal 保存、`estimate_log` 與 counters 分工）與已上線的 Phase 0（`storage_low`、清除後的冪等行為、
Key 不放 URL）；Logs Phase 1 欄位併入 P1（§12、§19）；寫入 Agent 介面決定：MCP server，不做 skill（§14）。

**第 4 輪（2026-12-07，唯讀 `codex exec`，審 v2.1）**：無 blocker／major；5 項 minor 與一項 G2 建議，Claude 已在
程式碼（origin/dev `proxy.rs`、`lib.rs`）核對後全部採納。

- `storage_low` 在認證與冪等查詢之前就拒絕、沒有 `X-Keyala-Request-Id`：改成「本次未建立請求」，必須沿用原鍵重送（§9）。
- 清除後的冪等行為加前提：只清終態請求，且仍須通過前置驗證（§9）。
- §12 改成「計價欄位只新增 `price_version`」；counters 補推播失敗、認證前不歸戶、沒資料不顯示 0；估價拒絕同時寫兩張表、用途不同。
- §14 收斂宣稱（skill 可附腳本、「多半」只能接 MCP、工時是粗估）；配對改為「不透過 MCP 暴露」，`pair` 沒有 TTY 就拒絕（Claude 補，減速帶而非保證）。
- 隱私文字分工依擁有權拆開（§19）；G2 加測從 shell 與從 MCP client 啟動（§16）。
- Codex 結論：「可以交給 Joseph 審閱」。G1／G2 仍待實證。

**v2.2（2026-12-12，Claude）**：新增 §14.1 plugin 發布（Claude Code 與 Codex 共用自架 marketplace、binary
另以 Homebrew tap 發布、官方目錄延後、成本粗估）與 §20 待決項。依 Joseph 要求加入，尚未經 Codex 審查。

**v2.3（2026-12-13，Claude）**：Joseph 決定 Codex 納入 v1（§3、§14.1、§20）。`keyala-agent` 第一版在
`sdk/agent-mcp/`：`pair`／`status`／`mcp`，三個 MCP 工具、journal、Keychain（未簽章，G2 未做）。MCP 改為自行
實作的最小 stdio JSON-RPC（§14）。

**v2.4（2026-12-13，Claude）**：G1 完成並解鎖兩個 Gemini 模型（§16 結果列）；3.6 Flash 的思考 token 以
total − prompt 計費，取代原規則的「改走原生端點或不開放」。`allow_unpriced` 子項未另測（Agent grant
不吃 `KEYALA_PRICES_VERIFIED` 的既有測試改用仍鎖著的 xAI 模型）。
