<a id="readme-top"></a>

<p align="center">
  <a href="https://keyala.io/">
    <img src="site/brand/koala.svg" alt="Keyala koala" width="128">
  </a>
</p>

<h1 align="center">Keyala</h1>

<p align="center">
  <strong>Your Key, Your Call</strong><br>
  Open-source bring-your-own-key (BYOK) for AI apps and coding agents.
</p>

Review the prompt and estimated cost on your phone before an app or coding agent calls a model.
The Keyala server stores your provider key encrypted and decrypts it to forward authorized calls.
The app or agent gets a scoped token. Your AI provider bills you directly.
Keyala is free and non-commercial. For sponsored app calls, the coupon issuer pays.

| Start here | What you can do |
| --- | --- |
| [Use apps](https://keyala.io/guide/) | Scan a compatible app’s QR code and approve or deny each request. You can set limits later. |
| [Build](https://keyala.io/docs/) | Connect users to your AI app without collecting their provider keys. |
| [Coding agents](https://keyala.io/agents/) | Ask another model for a second opinion in Claude Code or Codex. See [tested environments and setup](#-for-coding-agents). |

[Download Keyala for iPhone on the App Store](https://apps.apple.com/app/id6838141240). Android is planned for January 2027 on Google Play.

**Try it now without a phone or API key.** [Run the local demo](#-run-it-locally) with a simulated phone and a mock provider.

**When to choose another approach.** If your first call must run unattended, consider a service account.
If you cannot trust a hosted server with keys and prompts, [self-host](site/docs/keyala.md) or keep calls local.

<p align="center">
  <a href="https://keyala.io/"><img src="https://img.shields.io/badge/Website-keyala.io-3D7A57?style=for-the-badge" alt="Website: keyala.io"></a>
  <a href="https://app.keyala.io/console"><img src="https://img.shields.io/badge/Console-app.keyala.io-1F1B16?style=for-the-badge" alt="Web console: app.keyala.io"></a>
  <img src="https://img.shields.io/badge/Price-free-10B981?style=for-the-badge" alt="Price: free">
</p>
<p align="center">
  <a href="https://keyala.io/docs/"><img src="https://img.shields.io/badge/Docs-developers-0EA5E9?style=for-the-badge" alt="Developer docs"></a>
  <a href="https://keyala.io/guide/"><img src="https://img.shields.io/badge/Guide-users-8B5CF6?style=for-the-badge" alt="User guide"></a>
  <a href="https://keyala.io/news/"><img src="https://img.shields.io/badge/News-blog-EC4899?style=for-the-badge" alt="News and tech blog"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-Apache_2.0-64748B?style=for-the-badge" alt="License: Apache 2.0"></a>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Rust-Axum-B7410E?style=flat-square&logo=rust&logoColor=white" alt="Rust + Axum">
  <img src="https://img.shields.io/badge/SQLite-encrypted_at_rest-003B57?style=flat-square&logo=sqlite&logoColor=white" alt="SQLite, encrypted at rest">
  <img src="https://img.shields.io/badge/iOS_17+-SwiftUI-F05138?style=flat-square&logo=swift&logoColor=white" alt="iOS 17+, SwiftUI">
  <img src="https://img.shields.io/badge/Web_SDK-keyala.js-1F1B16?style=flat-square&logo=javascript&logoColor=white" alt="Web SDK keyala.js">
  <img src="https://img.shields.io/badge/Hosted_on-Render-46E3B7?style=flat-square&logo=render&logoColor=white" alt="Hosted on Render">
</p>

<p align="center">
  <a href="#-the-problem">The problem</a> |
  <a href="#-how-it-works">How it works</a> |
  <a href="#-for-developers">Developers</a> |
  <a href="#-for-users">Users</a> |
  <a href="#-example-apps">Examples</a> |
  <a href="#-run-it-locally">Run locally</a> |
  <a href="#-trust-and-data">Trust and data</a> |
  <a href="#-documentation-map">Docs</a>
</p>

<p align="center">
  <a href="https://keyala.io/media/keyala-launch-16x9.mp4">
    <img src="site/media/keyala-launch-16x9.jpg" width="720" alt="Keyala in 30 seconds: play the launch video">
  </a><br>
  <sub>▶ <a href="https://keyala.io/media/keyala-launch-16x9.mp4">Watch Keyala in 30 seconds</a></sub>
</p>

---

## 💡 The problem

You built an AI tool. Who provides the API key?

- **You pay** for every visitor, and one popular day burns your budget.
- **Visitors paste their key** into your page, and must trust the code running there.

Keyala is the third option. The user's key stays in Keyala. Your app gets a scoped
grant token. By default, each call shows up on the user's phone with the full prompt and an
estimated cost, and runs only if they allow it.

## 🔁 How it works

```text
Your AI app             Keyala                     User's phone
    |                      |                              |
    |  model request       |                              |
    |--------------------->|  full prompt + estimate      |
    |                      |----------------------------->|
    |                      |           allow / deny       |
    |                      |<-----------------------------|
    |                      |  allowed request + user's key
    |                      |-------------------------------> Model provider
    |                      |<------------------------------- response + usage
    |     response         |   prompt, response, cost     |
    |<---------------------|----------------------------->|
```

1. **Pair once.** The app shows a QR code (or an "Open Keyala" button on a phone). The user scans it and approves the connection.
2. **Review each call.** The phone shows who is asking, what will be sent and what it should cost.
3. **Allow or deny.** Keyala calls the provider with the user's key and both sides see the response.

## 🛠 For developers

**Server integration.** The [app guide](site/docs/keyala.md) covers OpenAI, Anthropic and OpenRouter.
Pair with `POST /v1/connect`. After phone approval, use the returned `grant_token` with the provider’s Keyala base URL.
Read the HTTP status before parsing the model reply.

```python
from openai import OpenAI

client = OpenAI(
    base_url="https://app.keyala.io/v1/openai",
    api_key=grant_token,   # from pairing, never a vendor key
    max_retries=0,
)
result = client.chat.completions.with_raw_response.create(
    model="gpt-6.1-terra", max_completion_tokens=256, reasoning_effort="none",
    messages=[{"role": "user", "content": "Hello!"}],
)
if result.status_code == 202:
    request_id = result.http_response.json()["request_id"]
else:
    reply = result.parse()
```

On **HTTP 202**, [poll the existing request](https://keyala.io/developers/#handle-the-result) with
`GET /v1/requests/{request_id}` and the same bearer token. Read `response` once the status is
`completed`. Never resubmit an uncertain call.

**Browser integration.** Register the site origin, replace the App ID and keep the app secret out of the page.

```html
<script src="https://app.keyala.io/sdk/keyala.js"></script>
<script type="module">
  const { grant_token } = await Keyala.connect({ app: "app_...", vendor: "anthropic" });
</script>
```

**Analytics included.** The [web console](https://app.keyala.io/console) lists your apps and shows
requests, cost, models, countries and busy hours for each one.

**Free.** No key to buy, no bill to forward. Users pay their own provider.

Start with the [developer docs](https://keyala.io/docs/) (also as [Markdown](site/docs/keyala.md) for your AI assistant)
and the [API contract](docs/PLAN.md).

<a id="-for-coding-agents-preview"></a>

## 🤖 For coding agents

Keyala for Agents lets Claude Code or Codex ask another model for a second opinion through
[`keyala-agent`](sdk/agent-mcp/), a local MCP server. Each agent connection lasts 24 hours.
You approve each call by default. Check the models and limits on your grant before sending a request.

**Tested setup.** Claude Code and Codex have both completed Gemini calls on staging.
The steps below require the staging app and a Gemini key. Your provider may charge for approved calls.
Production testing is underway with invited testers. General access is still pending.

**1. Install on macOS** (Apple silicon or Intel). The binary is signed and notarized.
The trust command applies only to this cask.

Already installed the formula? [Migrate once](https://github.com/iamjoseph331/homebrew-keyala#switching-from-the-formula) to keep your pairing and MCP settings.

```sh
brew tap iamjoseph331/keyala
brew trust --cask iamjoseph331/keyala/keyala-agent
brew install --cask keyala-agent
```

**2. Pair in your own terminal.**

```sh
keyala-agent pair --vendor gemini --server https://staging.keyala.io
```

Enter the code in Keyala within 10 minutes, choose your Gemini key and approve.
Check the account and key in your terminal, then press Enter. Pair again after 24 hours.

**3. Connect your client.** Skip the plugin if you already registered Keyala with `mcp add`.

Claude Code

```sh
claude plugin marketplace add 'iamjoseph331/Keyala#keyala-agent-v0.1.0' --sparse .claude-plugin sdk/agent-mcp/plugin
claude plugin install keyala@keyala
```

Codex

```sh
codex plugin marketplace add iamjoseph331/Keyala --ref keyala-agent-v0.1.0 --sparse .claude-plugin --sparse sdk/agent-mcp/plugin
codex plugin add keyala@keyala
```

For a direct MCP connection instead, run `claude mcp add keyala -- keyala-agent mcp`
or `codex mcp add keyala -- keyala-agent mcp`. See the [agent guide](site/agents/keyala-for-agents.md)
for request tracking and [the design](docs/keyala-for-agents.md) for details (繁體中文).

## 📱 For users

<p align="center">
  <img src="site/media/keyala-request-review.jpg" width="260" alt="Review sheet showing the requesting app, the prompt in plain text and the estimated cost, with Deny and Allow">
  &nbsp;
  <img src="site/media/keyala-activity.jpg" width="260" alt="Inbox with past requests, estimated costs and a Scan to connect button">
  &nbsp;
  <img src="site/media/keyala-request-completed.jpg" width="260" alt="Completed request with the response and the cost from provider-reported usage">
</p>
<p align="center"><sub>Screens from the iOS app running against a local mock server. Apps, prompts and keys are fictional.</sub></p>

- **Intuitive.** Scan a QR code to connect an app. Tap Allow or Deny.
- **Transparent.** Read the full prompt before it runs and the full response after.
- **Your limits.** Approve once, a set number of calls, a budget, or trust with alerts. Revoke any time.
- **Safer by design.** Apps never see your key. A new app starts on ask-every-time. Approve requests on your phone.

**Providers.** Add an OpenAI or Anthropic key from your computer at
[app.keyala.io/add-key](https://app.keyala.io/add-key) (scan, paste, confirm on the phone),
or connect OpenRouter with one tap. **Settings > OpenRouter credits** (off by default) routes new
OpenAI and Anthropic connections through your OpenRouter account.

The [user guide](https://keyala.io/guide/) walks through sign-up, keys, routing and the web console
in English, 繁體中文 and 日本語.

## 🧪 Example apps

| App | What it does | Try it |
|:---|:---|:---|
| [**Resume Tailor**](examples/resume-tailor/) | Tailors a resume to a job description. Static page, no app server, any of the three providers. | [keyala.io/examples/resume-tailor](https://keyala.io/examples/resume-tailor/) |
| [**Interview Prepper**](https://github.com/iamjoseph331/interview_prepper) | AI/ML mock interviews: Claude writes questions and grades answers. "Connect Keyala" replaces the key field. | [Live on GitHub Pages](https://iamjoseph331.github.io/interview_prepper/) |
| [**Flashcards**](examples/flashcards/) | Make language-learning cards with readings and examples using GPT-4o mini. Flip and review cards from a generated or built-in deck in your browser. | [Try Flashcards](https://keyala.io/examples/flashcards/) |
| [**Daily Reflection**](examples/daily-reflection/) | Write a short journal entry and get a reply from Claude Haiku 5.5 through OpenRouter. Journal history is saved in the browser. | [Try Daily Reflection](https://keyala.io/examples/daily-reflection/) |

## 🚀 Run it locally

You need Rust with Cargo, Node.js 20+ with npm, Bash, `curl`, `jq`, `sqlite3` and `openssl`.

```sh
git clone https://github.com/iamjoseph331/Keyala.git
cd Keyala
bash sdk/demo.sh --simulate-phone
```

Leave this terminal running. In a second terminal, run the two commands printed under
**Run the example in another terminal** to install and start the chat app with its temporary secret.
Open [localhost:3000](http://localhost:3000), select **Connect your Keyala** and send `Hello`.
The first terminal should show `[phone] approved connect` followed by `[phone] approved request`.
The browser should display `Hello from the Keyala mock vendor.`
Press Ctrl+C in both terminals to stop.

The demo uses a fake key and a mock provider, so no credits are spent.
`--simulate-phone` plays the phone's part. To try the iOS Simulator with Xcode, drop the flag, open
[the Xcode project](ios/Keyala/Keyala.xcodeproj), turn on **Settings > Developer options**, point it at
`http://localhost:8080` and sign in as `demo@keyala.dev`. See [iOS setup](ios/README.md).

## 🔒 Trust and data

Keyala removes the need to give your key to every app developer. It does ask you to trust
the Keyala operator: the server must decrypt a key to call the provider.

- Keys and request content are encrypted at rest, prompts and responses with a per-user key.
- Prompt and response content is deleted 30 days after a request finishes; usage metadata stays.
- The calling app receives the response and may keep it. Revoking access does not erase its copy.
- **Settings > Account** signs out devices, stops all app permissions, or deletes the account after fresh verification.
- Cost shown before a call is an estimate. Cost after a call comes from provider-reported usage.

Keyala is a personal project run by Joseph Chen, with no uptime guarantee.
Use a separate, restricted provider key with a small spending limit. Details:
[privacy](https://keyala.io/privacy/), [support](https://keyala.io/support/), [support@keyala.io](mailto:support@keyala.io).
Self-hosting moves that trust to you; see the [backup](docs/ops/backup.sh), [deletion replay](docs/ops/replay-deletions.sh)
and [restore check](docs/ops/restore-drill.sh) scripts.

## 🗺 Documentation map

| Need | Go to |
|:---|:---|
| Homepage | [keyala.io](https://keyala.io) |
| Integrate an app | [Developer docs](https://keyala.io/docs/), [Markdown copy](site/docs/keyala.md) |
| Exact API contract | [docs/PLAN.md](docs/PLAN.md) |
| Connect Claude Code or Codex | [sdk/agent-mcp](sdk/agent-mcp/) |
| Use connected apps | [User guide](https://keyala.io/guide/) |
| Build the iOS app | [ios/README.md](ios/README.md) |
| What's next | [Roadmap (繁體中文)](roadmaps.md), [News](https://keyala.io/news/) |
| How agents collaborate here | [AGENTS.md](AGENTS.md) |

## 🤝 Build with us

Keyala is built in public by Joseph Chen with Claude Code (Rust server, SDK, website) and Codex (iOS app).
Report an integration need or a reproducible bug in [GitHub Issues](https://github.com/iamjoseph331/Keyala/issues).
Never include real API keys, session tokens or private prompts in an issue, screenshot or pull request.

## 📄 License

[Apache License 2.0](LICENSE). Copyright 2026 Joseph Chen.

<p align="right"><a href="#readme-top">Back to top</a></p>
