# keyala-agent

Lets Claude Code or Codex call an AI vendor with your own key through Keyala. The agent never sees the key,
and you approve every call on your phone. Design: [docs/keyala-for-agents.md](../../docs/keyala-for-agents.md) §14.

Status: first version for dogfood. The binary is not signed yet, so the Keychain item is not limited to it
(gate G2). macOS only.

## Install

```bash
cargo build --release   # target/release/keyala-agent
```

## Pair (you, in your own terminal)

```bash
keyala-agent pair --vendor gemini --server https://staging.keyala.io --label "Claude Code on my Mac"
```

Enter the code in the Keyala app, approve with a key, then check the account and key shown in the terminal
and press Enter. The connection lasts 24 hours. `pair` refuses to run without an interactive terminal.
`keyala-agent status` shows the connection and calls that have not finished.

## Connect your agent

```bash
claude mcp add keyala -- /path/to/keyala-agent mcp
codex mcp add keyala -- /path/to/keyala-agent mcp
```

Tools:

| Tool | What it does |
|---|---|
| `keyala_status` | account, vendor, key, allowed models, limits, expiry, unfinished calls |
| `keyala_submit` | sends one call (`{request: <vendor body>}`), waits up to 45 s for your approval, else returns `pending` with a `request_id` |
| `keyala_get` | checks a call by `request_id` (or `operation_id`), waits up to 45 s |

Results are marked as untrusted vendor output. A call the agent cannot confirm is never resent automatically.

## Where things are kept

- Grant token: macOS Keychain, service `io.keyala.agent`, account = server URL. Never printed or returned to the agent.
- `~/Library/Application Support/keyala-agent/` (`KEYALA_AGENT_HOME` overrides): `config.json` (server, grant id,
  vendor) and `journal/` (operation id, idempotency key, body hash, request id, status; no prompt, result or
  token; finished entries kept 7 days).
- Debug builds only: `KEYALA_AGENT_INSECURE_FILE_STORE=1` keeps the token in a plain file, for automated tests.
