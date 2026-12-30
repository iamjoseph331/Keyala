# keyala-agent

[English](README.md) · [繁體中文](README.zh-Hant.md) · 日本語

Claude Code や Codex から、Keyala を通じて自分の API キーで AI サービスを呼び出せます。エージェントはキーを
見られず、呼び出しは 1 件ずつスマートフォンで承認します。

macOS のみ（Apple シリコンと Intel）。配布版の実行ファイルは Developer ID で署名され、Apple の公証を受けています。
保存された接続を読めるのは、この署名済み実行ファイルだけです。

## 1. インストール

Formula版をお使いの場合は、[移行手順](https://github.com/iamjoseph331/homebrew-keyala#switching-from-the-formula)に従うと、ペアリングとMCP設定を引き継げます。

```bash
brew tap iamjoseph331/keyala
brew trust --cask iamjoseph331/keyala/keyala-agent
brew install --cask keyala-agent
```

Homebrew はサードパーティの tap を信頼してからでないとインストールしません。`brew trust --cask` はこの cask だけを信頼します。
更新は `brew upgrade --cask keyala-agent`。新しいバージョンがあると `keyala-agent status` が知らせます。

## 2. ペアリング（ご自身のターミナルで実行）

```bash
keyala-agent pair --vendor gemini
```

対応サービス：`gemini`、`openai`、`openrouter`、`xai`。`--label "Mac の Codex"` で接続に名前を付けられます。
[Keyala の iPhone アプリ](https://apps.apple.com/app/id6838141240)にキーを登録しておいてください。自分で立てたサーバーを使う場合は `--server` で URL を指定します。

1. ターミナルに 8 文字のコードが表示されます。スマートフォンで Keyala を開いて入力します（有効期限 10 分）。
2. スマートフォンでキーを選び、接続を許可します。
3. ターミナルに戻り、表示されたアカウントとキーを確認して Enter を押します。

接続の有効期間は 24 時間です。期限が切れたら再度ペアリングしてください。`pair` は対話式ターミナルでしか
動かないため、エージェントが自分でペアリングすることはできません。`keyala-agent status` で接続と未完了の
呼び出しを確認できます。

## 3. エージェントに接続

プラグインを使う場合（両方で同じマーケットプレイスを使います）：

```bash
claude plugin marketplace add 'iamjoseph331/Keyala#keyala-agent-v0.1.0' --sparse .claude-plugin sdk/agent-mcp/plugin
claude plugin install keyala@keyala
```

```bash
codex plugin marketplace add iamjoseph331/Keyala --ref keyala-agent-v0.1.0 --sparse .claude-plugin --sparse sdk/agent-mcp/plugin
codex plugin add keyala@keyala
```

プラグインを使わない場合：

```bash
claude mcp add keyala -- keyala-agent mcp
codex mcp add keyala -- keyala-agent mcp
```

どちらか一方だけを使ってください。プラグインは `PATH` 上の `keyala-agent` を起動します。エージェントが
見つけられない場合は、`which keyala-agent` で表示されるフルパスを指定して `mcp add` を使ってください。

## 4. 使い方

エージェントに「Keyala 経由でモデルを呼び出して」と頼みます。呼び出しごとにスマートフォンに通知が届くので、
そこで承認または拒否します。

| ツール | 内容 |
|---|---|
| `keyala_status` | アカウント、サービス、キー、使えるモデル、上限、有効期限、未完了の呼び出し |
| `keyala_submit` | 呼び出しを 1 件送信し、承認を最大 45 秒待ちます。時間内に決まらなければ `pending` と `request_id` を返します |
| `keyala_get` | `request_id`（または `operation_id`）で呼び出しを確認し、最大 45 秒待ちます |

各ツール呼び出しは約 55 秒以内に応答し、Codex の 60 秒のツールタイムアウトを超えません。結果は信頼できない
外部出力として表示されます。確認できなかった呼び出しが自動で再送されることはありません。

## アンインストール

スマートフォンの Keyala で接続を取り消してから、次を実行します：

```bash
claude plugin uninstall keyala@keyala   # または：claude mcp remove keyala
codex plugin remove keyala@keyala       # または：codex mcp remove keyala
brew uninstall --cask keyala-agent
security delete-generic-password -s io.keyala.agent
rm -rf ~/Library/Application\ Support/keyala-agent
```
