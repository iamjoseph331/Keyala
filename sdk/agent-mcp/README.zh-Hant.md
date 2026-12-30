# keyala-agent

[English](README.md) · 繁體中文 · [日本語](README.ja.md)

讓 Claude Code 或 Codex 透過 Keyala，用你自己的 Key 呼叫 AI 服務。Agent 看不到 Key，每一筆呼叫都要你在手機上批准。

僅支援 macOS（Apple 晶片與 Intel）。正式版執行檔以 Developer ID 簽章並經 Apple 公證；儲存的連線只有這個簽章執行檔讀得到。

## 1. 安裝

之前已安裝 formula？請先依照[遷移步驟](https://github.com/iamjoseph331/homebrew-keyala#switching-from-the-formula)切換，保留現有配對與 MCP 設定。

```bash
brew tap iamjoseph331/keyala
brew trust --cask iamjoseph331/keyala/keyala-agent
brew install --cask keyala-agent
```

Homebrew 安裝第三方 tap 前要先信任它；`brew trust --cask` 只信任這一個 formula。
更新：`brew upgrade --cask keyala-agent`。有新版本時，`keyala-agent status` 會提示。

## 2. 配對（由你在自己的終端機執行）

```bash
keyala-agent pair --vendor gemini
```

可用的服務：`gemini`、`openai`、`openrouter`、`xai`。加上 `--label "我 Mac 上的 Codex"` 可為連線命名。
請先在 [Keyala iPhone App](https://apps.apple.com/app/id6838141240) 存入 Key。自架伺服器請加上 `--server` 與網址。

1. 終端機會顯示 8 碼配對碼。打開手機上的 Keyala 輸入它（10 分鐘內有效）。
2. 在手機上選擇 Key，允許這個連線。
3. 回到終端機，確認顯示的帳號與 Key 正確，按 Enter。

連線有效 24 小時，到期後請重新配對。`pair` 必須在互動式終端機執行，Agent 無法自行配對。
`keyala-agent status` 會顯示連線狀態與尚未完成的呼叫。

## 3. 連接 Agent

用 plugin（兩邊共用同一個 marketplace）：

```bash
claude plugin marketplace add 'iamjoseph331/Keyala#keyala-agent-v0.1.0' --sparse .claude-plugin sdk/agent-mcp/plugin
claude plugin install keyala@keyala
```

```bash
codex plugin marketplace add iamjoseph331/Keyala --ref keyala-agent-v0.1.0 --sparse .claude-plugin --sparse sdk/agent-mcp/plugin
codex plugin add keyala@keyala
```

或不用 plugin：

```bash
claude mcp add keyala -- keyala-agent mcp
codex mcp add keyala -- keyala-agent mcp
```

兩種方式擇一，不要同時使用。Plugin 從 `PATH` 啟動 `keyala-agent`；若 Agent 找不到它，改用 `mcp add`，
並填入 `which keyala-agent` 顯示的完整路徑。

## 4. 使用

請 Agent 透過 Keyala 呼叫模型。每筆呼叫都會出現在你的手機上，在那裡批准或拒絕。

| 工具 | 用途 |
|---|---|
| `keyala_status` | 帳號、服務、Key、允許的模型、上限、到期時間、未完成的呼叫 |
| `keyala_submit` | 送出一筆呼叫，最多等你批准 45 秒；逾時則回傳 `pending` 與 `request_id` |
| `keyala_get` | 依 `request_id`（或 `operation_id`）查詢呼叫，最多等 45 秒 |

每次工具呼叫約 55 秒內回應，低於 Codex 預設 60 秒的工具逾時。回傳結果會標示為不可信的外部輸出。
無法確認的呼叫絕不會自動重送。

## 解除安裝

先在手機的 Keyala 撤銷這個連線，再執行：

```bash
claude plugin uninstall keyala@keyala   # 或：claude mcp remove keyala
codex plugin remove keyala@keyala       # 或：codex mcp remove keyala
brew uninstall --cask keyala-agent
security delete-generic-password -s io.keyala.agent
rm -rf ~/Library/Application\ Support/keyala-agent
```
