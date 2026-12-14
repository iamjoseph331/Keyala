# Keyala plugin for Claude Code and Codex

Starts the Keyala MCP server (`keyala-agent mcp`). Your agent can then call Gemini, OpenAI, OpenRouter or xAI
with your own key; it never sees the key, and you approve each call on your phone.

The plugin does not include the binary. Install and pair it first:

Already installed the formula? [Migrate once](https://github.com/iamjoseph331/homebrew-keyala#switching-from-the-formula) to keep your pairing and MCP settings.

```bash
brew tap iamjoseph331/keyala
brew trust --cask iamjoseph331/keyala/keyala-agent
brew install --cask keyala-agent
keyala-agent pair --vendor gemini --server https://staging.keyala.io
```

Full guide: [English](../README.md) · [繁體中文](../README.zh-Hant.md) · [日本語](../README.ja.md)
