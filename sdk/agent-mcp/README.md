# keyala-agent

English · [繁體中文](README.zh-Hant.md) · [日本語](README.ja.md)

Lets Claude Code or Codex call an AI vendor with your own key through Keyala. The agent never sees the key,
and you approve every call on your phone. Design: [docs/keyala-for-agents.md](../../docs/keyala-for-agents.md) §14.

macOS only (Apple silicon and Intel). The released binary is signed with a Developer ID and notarized, and
its saved connection can only be read by that signed binary.

## 1. Install

Already installed the formula? [Migrate once](https://github.com/iamjoseph331/homebrew-keyala#switching-from-the-formula) to keep your pairing and MCP settings.

```bash
brew tap iamjoseph331/keyala
brew trust --cask iamjoseph331/keyala/keyala-agent
brew install --cask keyala-agent
```

Homebrew asks you to trust a tap before it installs from it; `brew trust --cask` trusts only this cask.
Update with `brew upgrade --cask keyala-agent`. `keyala-agent status` says when a newer version is out.

## 2. Pair (you, in your own terminal)

```bash
keyala-agent pair --vendor gemini
```

Vendors: `gemini`, `openai`, `openrouter`, `xai`. Add `--label "Codex on my Mac"` to name the connection.
You need the [Keyala iPhone app](https://apps.apple.com/app/id6838141240) with the key saved in it. For a self-hosted server, add `--server` with its URL.

1. The terminal shows an 8-character code. Open Keyala on your phone and enter it (valid 10 minutes).
2. Choose the key on your phone and allow the connection.
3. Back in the terminal, check the account and key it shows, then press Enter.

The connection lasts 24 hours (longer only on a server with Extended Access, chosen on the phone); pair again after that. `pair` refuses to run without an interactive terminal,
so an agent cannot pair by itself. `keyala-agent status` shows the connection and any unfinished calls.

## 3. Connect your agent

With the plugin (one marketplace for both):

```bash
claude plugin marketplace add 'iamjoseph331/Keyala#keyala-agent-v0.1.0' --sparse .claude-plugin sdk/agent-mcp/plugin
claude plugin install keyala@keyala
```

```bash
codex plugin marketplace add iamjoseph331/Keyala --ref keyala-agent-v0.1.0 --sparse .claude-plugin --sparse sdk/agent-mcp/plugin
codex plugin add keyala@keyala
```

Or without the plugin:

```bash
claude mcp add keyala -- keyala-agent mcp
codex mcp add keyala -- keyala-agent mcp
```

Use one or the other, not both. The plugin runs `keyala-agent` from your `PATH`; if your agent cannot find
it, use `mcp add` with the full path from `which keyala-agent`.

## 4. Use it

Ask your agent to call the model through Keyala. Each call shows up on your phone; approve or deny it there.

| Tool | What it does |
|---|---|
| `keyala_status` | account, vendor, key, allowed models, limits, expiry, unfinished calls |
| `keyala_submit` | sends one call (`{request: <vendor body>}`), waits up to 45 s for your approval, else returns `pending` with a `request_id` |
| `keyala_get` | checks a call by `request_id` (or `operation_id`), waits up to 45 s |

Each tool call answers within about 55 s, under Codex's 60 s tool timeout. Results are marked as untrusted
vendor output. A call the agent cannot confirm is never resent automatically.

## Where things are kept

- Connection token: macOS Keychain, service `io.keyala.agent`, account = server URL. Only the signed
  `keyala-agent` can read it without asking you. Never printed or returned to the agent.
- `~/Library/Application Support/keyala-agent/` (`KEYALA_AGENT_HOME` overrides): `config.json` (server, grant id,
  vendor) and `journal/` (operation id, idempotency key, body hash, request id, status; no prompt, result or
  token; finished entries kept 7 days).
- Debug builds only: `KEYALA_AGENT_INSECURE_FILE_STORE=1` keeps the token in a plain file, for automated tests.

## Uninstall

Revoke the connection in Keyala on your phone, then:

```bash
claude plugin uninstall keyala@keyala   # or: claude mcp remove keyala
codex plugin remove keyala@keyala       # or: codex mcp remove keyala
brew uninstall --cask keyala-agent
security delete-generic-password -s io.keyala.agent
rm -rf ~/Library/Application\ Support/keyala-agent
```

## Build from source

```bash
cargo build --release   # target/release/keyala-agent
```

A binary you build yourself is not signed with Keyala's Developer ID, so macOS asks before it reads a
connection saved by the released binary, and the other way round.

## Releasing (maintainers)

One-time setup on the Mac that signs:

1. A **Developer ID Application** certificate in the login Keychain (Xcode → Settings → Accounts →
   Manage Certificates → + → Developer ID Application; needs the Account Holder role).
   `security find-identity -v -p codesigning` must list it.
2. A notarization profile: `xcrun notarytool store-credentials keyala-notary --apple-id <id> --team-id <TEAMID>`
   (asks for an app-specific password; it stays in your Keychain).
3. `rustup target add x86_64-apple-darwin`.

For a packaging test, run `KEYALA_UNSIGNED=1 release/release-macos.sh`. Test files stay in
`dist/unsigned/`. Never publish them.

Each release: bump `version` in `Cargo.toml` (and in `plugin/.claude-plugin/plugin.json` and
`../../.claude-plugin/marketplace.json` when the plugin changes). Commit and push the release source before running

```bash
KEYALA_SIGN_IDENTITY="Developer ID Application: <Name> (<TEAMID>)" KEYALA_NOTARY_PROFILE=keyala-notary \
  release/release-macos.sh
```

It builds the universal binary, signs it with the hardened runtime and identifier `io.keyala.agent`, notarizes
it, and writes the tarball, its checksum and the Homebrew cask to `dist/`, then prints the
`gh release create keyala-agent-v<version>` command. Copy `dist/keyala-agent.rb` to `Casks/` in a checkout of
`iamjoseph331/homebrew-keyala` (`gh repo clone iamjoseph331/homebrew-keyala`), commit and push. Never change the
identifier or the signing team: the saved connection is tied to them.
