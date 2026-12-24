# Keyala — plan

> Developers ship AI apps without paying for users' tokens. Users lend their API key without
> ever handing it over — and approve every call from their phone.

## The pitch in one diagram
```
 Developer's app ──(OpenAI/Anthropic-compatible call, grant token)──▶ Keyala server
                                                                         │ cost estimate + policy check
                                          push / live event ◀────────────┤
 User's iPhone (Keyala app): sees full payload + est. cost ──approve──▶│
                                                                         │ decrypts user's key, forwards
                                                         OpenAI / Anthropic ◀┘
                     response ──▶ developer (and recorded for the user to audit)
```
Developer DX goal: **change one line — the base URL** — and use the official OpenAI/Anthropic SDKs.

## Trust model (what we promise, honestly)
- User's key is write-only: encrypted at rest (AES-256-GCM, server master key from env), never
  returned by any API, never sent to the developer. Only `last4` is ever shown.
- The developer never sees the key; the user sees every payload and response.
- Payloads and responses are encrypted at rest with a per-user data key (see § Storage at rest) and
  kept 30 days, then removed; cost, model and token counts stay.
- The user still trusts whoever runs the Keyala server → server is open source and
  self-hostable (one binary + one SQLite file). That is the answer, and the README says so.

## Stack (decided)
- **Backend:** Rust, `axum` + `tokio` + `sqlx` + **SQLite** (single file, zero-ops, fits free
  hosting with a volume). `reqwest` for vendor calls, `aes-gcm` for key encryption.
  Postgres only if someone actually needs it.
- **iOS:** SwiftUI, iOS 17+, no third-party deps unless unavoidable. Polling + SSE for live
  updates; APNs when an Apple Developer account is available (see Open questions).
- **Site:** static GitHub Pages in `site/` (plain HTML/CSS, no build step), simulator screen
  recordings + screenshots as demo media.
- **Mock vendor:** `KEYALA_VENDOR_MOCK=1` makes the server fake OpenAI/Anthropic responses so
  demos, tests and screenshots never burn real credits or expose real keys.

## Core flows
1. **Register app** — developer calls `POST /v1/apps` → `app_id` + `app_secret`.
2. **Connect a user (device-code style, no web UI needed)** — developer backend calls
   `POST /v1/connect` → short `connect_code` (e.g. `KY-4F7Q`) + `connect_url` (universal link /
   QR). User opens it in the iOS app, sees the app name + requested vendor, and approves the
   first grant for that app with `ask` (one phone approval per call). Afterward, BYOK grants can
   widen the policy from Grants; Coupon grants remain `ask`. Developer polls `GET /v1/connect/{code}` → receives a `grant_token`.
3. **Call the model** — developer calls `POST /v1/openai/chat/completions` (or
   `/v1/anthropic/messages`) with `Authorization: Bearer keyala_grant_…`. Server estimates cost,
   checks the grant policy:
   - allowed → forward immediately;
   - needs approval → create pending request, notify phone, **hold the HTTP call** up to
     `X-Keyala-Wait` seconds (default 60, max 120). Approved in time → real vendor response.
     Timeout → `202 {request_id, status:"pending"}`; developer polls `GET /v1/requests/{id}`.
4. **Approve on phone** — options: *once*, *next N calls*, *up to $X*, *trust (with alert at
   $Y/day)*. Approval updates the grant policy. Deny → developer gets `403 keyala_denied`.
5. **Audit** — every request stores payload, estimated + actual cost (from vendor `usage`),
   response, timestamps. The user browses it any time; payload and response are kept 30 days after
   the request is decided, then removed (`purged: true`), metadata stays.

### Cost & money safety (per Codex security review)
- Estimate is a **reservation ceiling, not a guarantee**: input tokens = UTF-8 byte length of the
  full normalized request JSON + 16 per message + 64 per request (1 token/byte is a safe upper
  bound for BPE tokenizers); output = `max_tokens`, **required and capped** per model (server
  injects a cap if missing). Text-only in v1: requests with images/audio/tools/files are rejected
  (`400 unsupported_content`).
- Models are **allowlisted** (static price table); unknown model → `400 model_not_allowed`.
- `gpt-6.1-terra` (OpenAI and `openai/gpt-6.1-terra` on OpenRouter, $1 / $5 per 1M; prompts over 100K input tokens reserve and bill at $2 / $7.50, OpenAI's own threshold is 272K) is priced. Direct OpenAI is open since its live check on staging (2026-12-21: Chat Completions parameters accepted, `usage.completion_tokens` includes reasoning tokens); the OpenRouter route stays **gated** (400 `model_not_allowed` outside mock mode) until its own live call. For that check an operator may list gated model names in `KEYALA_RELEASE_CHECK` (comma-separated, e.g. `gpt-6.1-terra,openai/gpt-6.1-terra`; staging only), which lets them through; production lifts a gate in code. It is a reasoning model: when the body has no output cap, Keyala injects `max_completion_tokens` (not `max_tokens`) for `gpt-6*` models, and a routed `gpt-6*` call may carry `max_completion_tokens`. OpenAI bodies may also carry `reasoning_effort` (a string); `max_completion_tokens` caps reasoning plus output, so the reserved ceiling still holds. Replaces `gpt-4o-mini` in examples before OpenAI retires it on 2027-01-14.
  Billable options outside the allowlist (e.g. `n>1`, web search) → rejected.
- Internal money is **integer micro-USD** (`i64`). Public JSON `*_usd` floats are display only.
- Budget/count consumption is an **atomic reservation** in one SQL transaction before sending;
  settled to actual cost from vendor `usage` afterwards (refund the difference).
- Each request executes **at most once** (status transition `approved → sending` guarded in SQL).
  Timeout/network error after send → status `uncertain`, reserved amount kept, **never retried**. A request still
  `sending` 10 minutes after `sending_at` (a write failed after the claim) is swept to `uncertain` (`stuck`); the
  result write is conditional on `status='sending'`, so a late finish never settles a swept request a second time.
- Provider URLs are fixed constants; nothing from the request picks the upstream host.
- A grant is bound to exactly one user + app + vendor and a fixed funding source at connection approval:
  the user's key for BYOK, or its Coupon batch's dedicated key for sponsored calls. The caller cannot
  select a different key per request; sponsored calls never fall back to the user's key.

## Contract (v1) — source of truth for backend and iOS
All JSON, `snake_case`, timestamps RFC3339 UTC, money as `usd` floats (display only) .
Errors: `{"error":{"type":"...","message":"..."}}` with proper HTTP status.

### Objects
```jsonc
Policy   { "mode": "ask" | "count" | "budget" | "trust",
           "remaining_count": 5,          // mode=count
           "remaining_usd": 2.50,         // mode=budget
           "alert_usd_per_day": 1.00,     // mode=trust (optional elsewhere)
           "expires_at": null }
App      { "id", "name", "homepage", "icon_url" }
Grant    { "id", "app": App, "vendor": "openai"|"anthropic"|"openrouter"|"gemini"|"xai", "policy": Policy,
           "created_at", "last_used_at", "spent_usd", "request_count",
           "key_id": null|"key_…", "key": KeyLabel|null,   // key_id null only for coupon grants
           "kind": "app"|"agent",                          // agent = a local agent paired with POST /v1/agent/connect
           "client_label": null|string,                    // what the agent said it is (self-reported, never verified)
           "created_audit_id": null|"aud_…",               // audit id of the session that approved the connect (null before migration 0029)
           "revoked_at": null, "revoked_source": null|"app"|"web"|"stop_all"|"app_deleted", "revoked_audit_id": null|"aud_…",
           "blocked_30d": { "since", "total": 0, "by_reason": {"<error type>": n} } }  // GET /v1/me/grants only, see § Records
Request  { "id", "grant_id", "app": App, "vendor", "model", "endpoint",
           "status": "pending"|"approved"|"sending"|"denied"|"expired"|"completed"|"failed"|"uncertain",
           "estimated_usd", "actual_usd", "created_at", "decided_at", "completed_at",
           "key_id": null|"key_…", "key_version": null|1, "key": KeyLabel|null,  // frozen at dispatch (approved -> sending); null before, for coupon calls and for calls older than KEYALA-28
           "input_tokens": null|int, "output_tokens": null|int,
           "grant_kind": "app"|"agent", "client_label": null|"…",  // from the request's grant; label = agent's self-description
           "decided_source": null|"app"|"policy"|"expiry"|"grant_revoked"|"stop_all"|"app_deleted"|"claim_refused"|"coupon_revoked"|"coupon_closed",
           "decided_audit_id": null|"aud_…",   // the deciding session's audit id (app, grant_revoked, stop_all)
           "sending_at": null|rfc3339,         // when the send was claimed
           "outcome_reason": null|"completed"|"usage_missing"|"upstream_error"|"upstream_unreachable"|"no_key"|"uncertain",
           "upstream_status": null|int, "upstream_request_id": null|"…",  // provider's id only when it is 8-64 of [A-Za-z0-9_-]
           "uncertain_reason": null|"startup_recovery"|"timeout"|"network"|"response_cut"|"stuck", "uncertain_at": null|rfc3339,
           "review": null|{ "verdict": "executed"|"not_executed"|"still_unknown", "reviewed_at" },  // operator review of an uncertain call
           "price_version": null|"…",          // price table version of the estimate; null before migration 0029
           "purged": false,             // true = payload/response removed by the 30-day retention
           "payload": {...},            // full request body (detail view only; null when purged)
           "response": {...} }          // full vendor response (detail view only; null when purged)
Key      { "id": "key_<22 chars>", "vendor", "name", "purpose": null|string, "project": null|string, "last4",
           "status": "active", "key_version": 1,          // +1 on every secret replacement
           "check": { "result": "valid"|"invalid"|"unverified"|"unreachable"|"unknown", "endpoint": null|url, "checked_at": null|rfc3339 },
           "created_at", "updated_at", "secret_updated_at",
           "last_used_via_keyala_at": null|rfc3339,  // set when a call captured this key's secret (dispatch); not backfilled from history
           "grant_count": 0 }
KeyLabel { "id", "name", "vendor", "last4", "removed": bool }   // survives removal of the key (history, statements)
```

### Storage at rest (SQLite)
- One SQLite file, `secure_delete` on (deleted rows are zeroed in the file, not left in free pages).
- Tokens (session, grant, app, connect, enroll, OAuth state) are stored only as SHA-256 hashes.
- Provider keys: AES-256-GCM with the master key (`KEYALA_MASTER_KEY`, env, never in the DB), AAD `user|vendor|key_id` (single-key rows from before KEYALA-28 are re-encrypted from `user|vendor` by one startup transaction that rolls back, and refuses to start, if any key cannot be read).
- Each user has a data key (32 random bytes) stored wrapped with the master key (AAD `dek|{user_id}`).
  `requests.payload` and `requests.response` are `enc1:` + base64url(nonce‖ciphertext) under it, AAD
  `req|{id}|payload` / `req|{id}|response`. Rows from before migration 0013 are encrypted at the next start.
- Token counts are columns (`input_tokens`, `output_tokens`), so reports never read content.
- TTS audio (`request_audio`) is encrypted with the same data key, AAD `{user_id}|{request_id}|audio`, and is deleted
  on ack, 24 h after the call, and with the account (also by the restore-time replay).
- Retention: content of `completed|failed|denied|expired` requests is removed 30 days after the decision
  (`purged=1`); `pending`, `approved`, `sending`, `uncertain` keep theirs. The purge also clears `body_hash`
  (an unsalted hash of the body); `idem_key` stays, so a repeated `Idempotency-Key` is never sent again.
- Plaintext columns: emails, Apple and Google `sub`, passkey credential IDs and public keys (not secrets), push device tokens (APNs, FCM) with the hash of the session they are bound to, app names/origins, connect codes, policies, costs, models, timestamps, country codes.
- Wrong master key for a database: requests and history answer `503 data_key_unreadable` and nothing is written.
- Backups (`VACUUM INTO`) hold the same encrypted content; they are NOT crypto-erased on deletion, because
  the wrapped data key is in them too and the master key opens it. The newest `KEYALA_BACKUP_KEEP` files are kept
  (one per `KEYALA_BACKUP_INTERVAL_SECS`, so about that many days while the server runs); older files are removed
  only after the next backup succeeds, so outages or skipped backups keep them longer.
- Records (migration 0029, all metadata, see § Records): decision evidence and execution outcome on `requests`,
  grant origin on `grants`, `sessions.audit_id`; `counters` (30 days); `estimate_log` (13 months, no user, grant or
  request id). Account deletion and the restore-time replay remove `counters` rows of the account.
- Logs (stdout, kept by the host): one `event=http` line per request with a server-generated id (also returned
  as `X-Request-Id`), a known method, the route template (never the path or query), status, error type and
  milliseconds; `/healthz` is not logged. Provider, push and database errors are logged as bounded reason codes,
  never their text. No tokens, keys, prompts, replies, emails, user ids or IPs.

### Developer-facing
| Method | Path | Auth | Notes |
|---|---|---|---|
| POST | `/v1/apps` | none (rate-limited) | `{name, homepage?, icon_url?, allowed_origins?}` → `{app_id, app_secret}` |
| POST | `/v1/connect` | app secret, or browser | `{vendor, suggested_policy?}` → `{connect_code, connect_url, connect_qr_url, expires_at}` (10 min). `connect_url` = `{server}/connect/{code}` (universal link; a page with the QR on a computer), `connect_qr_url` = an SVG QR of it for the developer's page. Browser: `{app_id, vendor, suggested_policy?}`, no auth, `Origin` must be in the app's `allowed_origins` (else `403 origin_not_allowed`; 20/10 min per IP) → also `connect_secret` (`keyala_cs_…`) |
| GET | `/v1/connect/{code}` | app secret or `connect_secret` | `{status: pending\|approved\|denied\|expired, grant_token?, seen?}`. While pending, `seen` is `null`, `"web"` (the `/connect/{code}` page was opened in a browser, so the app is probably not installed) or `"app"` (the app opened the review). A hint for the pairing UI only, never authority |
| GET | `/sdk/keyala.js` | none | the web SDK (`Keyala.connect({app, vendor})` dialog and `<keyala-connect>` button), served by each server and talking to the server it was loaded from; see sdk/web/README.md |
| POST | `/v1/openai/chat/completions` | grant | OpenAI body passthrough; vendor response verbatim |
| POST | `/v1/anthropic/messages` | grant | Anthropic body passthrough; vendor response verbatim |
| POST | `/v1/gemini/chat/completions` | grant (app or agent) | OpenAI-shaped body for vendor `gemini`, sent to Gemini's OpenAI-compatible endpoint (fixed URL, key in `Authorization`). Parameter and model allowlists: § Keyala For Agents, **Gemini**. Not behind `KEYALA_AGENTS` |
| POST | `/v1/elevenlabs/text-to-speech/{voice_id}` | grant (app or agent) | ElevenLabs TTS body, answered with an audio summary; see § ElevenLabs TTS |
| GET | `/v1/requests/{id}/audio` | grant (the one that made the call) | the audio bytes (`Content-Type` from the provider, `audio/*`). Does not delete. 410 `audio_expired` once acked or past 24 h; 404 for other grants |
| POST | `/v1/requests/{id}/audio/ack` | grant (the one that made the call) | → `{request_id, deleted: bool}`; deletes the audio now. Repeats are harmless (`deleted: false`) |
| POST | `/v1/xai/responses` | grant (app or agent) | xAI Responses-API body for vendor `xai`, sent to `https://api.x.ai/v1/responses` (fixed URL, `Authorization: Bearer`, always `store:false`). See § xAI Grok. (`/v1/xai/chat/completions` was removed before xAI was released.) |
| POST | `/v1/agent/connect` | none (20/10 min per IP) | `{vendor: openai\|openrouter\|gemini\|xai, client_label}` (label 1-60 characters, no control characters; unknown fields 400) → `{connect_code, connect_url, connect_qr_url, expires_at, connect_secret}` (10 min). `connect_code` is `KY-` + **8** characters. Claim the grant with `GET /v1/connect/{code}` and `connect_secret`, as browser apps do |
| GET | `/v1/agent/grant` | agent grant | `{grant_id, vendor, client_label, account, key: {id, name, last4, key_version}\|null, models: [string], limits: {max_pending, calls_per_10_min, max_input_bytes, max_estimated_usd}, expires_at}`. `account` is the masked email (`a***@example.com`) so the person at the terminal can check the binding before the token is saved. Nothing secret. An app grant gets 403 `not_agent_grant` |
| GET | `/v1/agent/requests?idempotency_key=` | agent grant | `{request_id, status}` of this grant's request with that key (a `202` that never arrived), else 404. A 404 only means "not found now": never resubmit on it |
| POST | `/v1/openrouter/chat/completions` | grant | OpenAI-shaped body for vendor `openrouter`; exact slugs from the allowlist only (`openai/gpt-4o-mini`, `anthropic/claude-haiku-5.5`, ...); OpenRouter's `models` fallback, `provider` routing and `plugins` are rejected (`unsupported_option`) because they change the price |
| GET | `/v1/requests/{id}` | grant | `{status, response?}` |
| GET | `/v1/app` | app secret | `{app_id, name, homepage, icon_url, allowed_origins, created_at}` |
| POST | `/v1/app/secret` | app secret | rotate: `{app_secret}`; the old secret stops working at once |
| GET | `/v1/app/report?days=30` | app secret | usage report for the last `days` (1-365, UTC days, today included), see below |

**Browser (public) clients:** an app registered with `allowed_origins` (1-10 origins like `https://x.github.io`,
`http://` only for localhost; or declared by the operator in `KEYALA_PUBLIC_APPS`) can run entirely in a static page:
connect with its `app_id`, claim the grant with `connect_secret`, keep the grant in the browser. Developer endpoints
(`/v1/apps`, `/v1/app*`, `/v1/connect*`, proxy, and `/v1/requests/*`) answer CORS with
`Access-Control-Allow-Origin: *`. Authenticated developer routes use bearer tokens. `/v1/me/*` has no CORS.
The browser pairing preview shows `origin` because only browsers enforce that header.

**App secrets survive a database reset:** `app_secret` is opaque and carries the app record sealed
(AES-GCM) with the server's master key. If the server's database was wiped (Render free plan) but the master key
is unchanged, the first call with the secret re-creates the app with its name, homepage and origins. Rotation bumps a
generation: after a reset, a rotated secret supersedes older ones as soon as it is used. User grants, keys and report
history are not recoverable this way; users reconnect.

**Developer report** (`GET /v1/app/report`), aggregates only, never user ids, emails, prompts or responses:
```jsonc
{ "app_id", "days": 30, "from": "2026-10-17", "to": "2026-11-15",
  "totals":  { "requests", "completed", "denied", "expired", "failed", "uncertain", "pending",
               "cost_usd",        // sum of vendor-reported cost of completed calls
               "estimated_usd",   // sum of pre-call estimates of every approved call
               "unmetered",       // completed calls whose vendor response had no usage
               "input_tokens", "output_tokens", "users", "new_users" },
  "daily":     [{ "date": "2026-11-15", "requests", "completed", "cost_usd" }],      // every day, zeros included
  "models":    [{ "vendor", "model", "requests", "completed", "cost_usd", "input_tokens", "output_tokens" }],
  "hours_utc": [[0, 0, 3, ...24], ...7],   // requests by UTC weekday (row 0 = Sunday) x hour (0-23), zeros included
  "countries": [{ "country": "JP" | null, "users", "requests", "cost_usd" }] }  // most requests first
```
`country` is ISO 3166-1 alpha-2 of the user's phone when they approved the connect (from the header the
operator's trusted edge sets, `KEYALA_COUNTRY_HEADER`, e.g. `cf-ipcountry` on Render; null when unset or absent). Only the code is stored, never
the IP. `hours_utc` is when calls were made (request creation time, UTC); the console shifts it to the viewer's time zone. It reveals nothing a developer's own server does not already see, since every call passes through it. `users` = distinct users with a request in range; `new_users` = users whose first grant for this app was created in range.

Proxy responses carry `X-Keyala-Request-Id`. Every response also carries `X-Request-Id`, the id of its server log
line (quote it in support reports; it is not a request record id). Streaming (`stream: true`) → `400` in v1.
Optional `Idempotency-Key` header (≤128 chars, unique per grant): a repeat with the same body returns the
original request's outcome without sending again; a different body → `409 idempotency_conflict`. Once the
request's content is purged (30 days) the body is no longer compared: any repeat with that key returns the
original outcome.
Disable SDK retries or use this header; after `202`/`504` poll `GET /v1/requests/{id}`, never resubmit.

### User-facing (iOS app)
| Method | Path | Notes |
|---|---|---|
| POST | `/v1/auth/apple` | `{id_token}` → `{session_token, user}` |
| GET | `/v1/auth/methods` | no auth → `{google: bool, passkeys: bool, passkey_rp_id: string\|null, password: bool}`. `password` is true when `KEYALA_PASSWORD_LOGIN` or `KEYALA_MOCK_LOGIN` is set (an operator-provisioned account, e.g. the store-review account, can use `POST /v1/auth/password`); clients show the username/password form only then. Account web passwords do not set it. `google` is true when `KEYALA_GOOGLE_CLIENT_IDS` is non-empty. `passkeys` is true only when `KEYALA_PUBLIC_URL` is `https://` and its host equals the configured passkey RP ID (a passkey cannot work otherwise); `passkey_rp_id` is that RP ID, else `null`. Clients use it to hide Google / passkey buttons the server cannot serve |
| POST | `/v1/auth/google` | `{id_token}` (Google ID token, `aud` one of `KEYALA_GOOGLE_CLIENT_IDS`, comma-separated iOS/Android/web client IDs; issuer `accounts.google.com`) → `{session_token, user}`. 404 when no client ID is configured, 401 `invalid_token`, 502 `google_unreachable`. Identity = Google `sub`: a first Google sign-in **always creates a new account**, never linked to an Apple/password/dev account even with the same email. `email` is Google's only when `email_verified` and not already used by another account, else `{sub}@google.invalid` |
| POST | `/v1/auth/passkey/options` | no body → `{challenge_id, challenge, rp_id, expires_at}` (5 min, single use; 30 per 10 min per address) |
| POST | `/v1/auth/passkey` | `{challenge_id, credential_id, authenticator_data, client_data_json, signature, user_handle?}` (all base64url) → `{session_token, user}` (app session; `user.auth_provider` is the account's own provider, e.g. `google`). 400 `challenge_expired`, 401 `passkey_failed` (unknown credential, wrong origin/rp, bad signature, counter went backwards), 429 (20 per 10 min per address). Discoverable credentials: send no allow-list |
| POST | `/v1/auth/password` | only if `KEYALA_PASSWORD_LOGIN` is set (one operator-provisioned account, a fallback while Apple sign-in is unavailable; the staging sample account of `KEYALA_MOCK_LOGIN` signs in here too, see "Staging sample account"): `{username, password}` → `{session_token, user}`; 404 unconfigured, 401 `invalid_credentials`, 429 `rate_limited` (10 per 10 min per address). Identity `{username}@password.invalid`, never linked to Apple or email accounts |
| POST | `/v1/auth/dev` | only if `KEYALA_DEV_LOGIN=1`: `{email}` → `{session_token, user}` |
| POST | `/v1/me/passkeys/register/options` | session + fresh identity, body `{id_token? \| password? \| email? \| passkey?}` (same proof and checks as `/v1/me/delete`; a bad body, any other field or no proof → 401 `reauth_failed`; 429 `rate_limited`) → `{challenge_id, challenge, rp_id, user_id, user_name, exclude_credentials: [credential_id], expires_at}` (`user_id` base64url = WebAuthn `user.id`) |
| POST | `/v1/me/passkeys/register` | session, bound to the challenge from `register/options` (no second proof), `{challenge_id, credential_id, attestation_object, client_data_json, name?}` (base64url; `name` ≤ 60, default `Passkey`) → `Passkey {id, name, created_at, last_used_at}`. ES256 (P-256) only, else 400 `unsupported_passkey`; user verification required; `crossOrigin` must be absent or `false`; BS set without BE is invalid; attestation not checked. 400 `challenge_expired` / `passkey_rejected`, 409 `passkey_exists` / `too_many_passkeys` (10) |
| GET | `/v1/me/passkeys` | session → `[Passkey]` |
| DELETE | `/v1/me/passkeys/{id}` | session (owner only, else 404) → 204 |
| GET | `/v1/providers` | no auth, CORS `*` → `[{id, name, logo_url: null, key_pattern_hint, capabilities, console_url}]` for exactly `openai`, `anthropic`, `openrouter`, `elevenlabs`, `gemini`, `xai` (in this order); capabilities are fixed strings (`proxy`, `key_check`, `oauth`, `routing_target`, `usage_connection`). `elevenlabs` (`proxy`, `key_check`, `usage_connection`) carries text-to-speech calls only (§ ElevenLabs TTS); no OAuth. `gemini` and `xai` (`proxy`, `key_check`) carry app and agent calls; coupons refuse them and `elevenlabs` (coupons stay on `openai`, `anthropic`, `openrouter`) and they are never OpenRouter-routed. No other vendor exists; an unknown `vendor` anywhere is 400 |
| GET | `/v1/me/keys` | `[Key]` — ACTIVE keys only, ordered vendor, created_at, id (removed keys survive only as `KeyLabel`s) |
| POST | `/v1/me/keys` | `{vendor, api_key, name, purpose?, project?}` → **201** `Key` (key never returned). name 1-60, purpose ≤200, project ≤60 characters, no control characters, unknown fields 400. 400 `invalid_key` if the shape is wrong for the vendor (OpenAI `sk-…` not `sk-ant-`, Anthropic `sk-ant-…`; admin keys refused) or the provider's free model list answers 401. A 403 (restricted key) or an unreachable provider saves the key with `check.result` `unverified` / `unreachable`. 409 `too_many_keys` (20 active per vendor, 60 in total, 500 stored records including removed keys; the message says which). Mock: a key containing `KEYALA_MOCK_INVALID` is rejected, `KEYALA_MOCK_RESTRICTED` → 403 |
| PATCH | `/v1/me/keys/{id}` | any of `{name, purpose, project}` (null clears purpose/project; name never null) → `Key`; empty body or unknown field 400 |
| PUT | `/v1/me/keys/{id}/secret` | `{api_key}` → `Key` with `key_version`+1 and a new `check`; same checks as create, a rejected key changes nothing |
| POST | `/v1/me/keys/{id}/check` | no body → `Key` with a refreshed `check`; never rejects or deletes the key (401 → `invalid`) |
| DELETE | `/v1/me/keys/{id}` | → 204. Ciphertext and purpose wiped; a label row (name, vendor, last4, project) stays for history. Grants bound to it stay, and their calls fail `no_key` (reservation refunded), never falling back to another key; calls already `sending` finish |
Foreign, unknown or removed ids are 404 `not_found` for every `/v1/me/keys/{id}…` call. There are no vendor aliases (`/v1/me/keys/{vendor}` is gone).
| GET | `/v1/me/usage` | READ. `?from=YYYY-MM-DD&to=` (exclusive, UTC, 1-366 days, `to` ≤ tomorrow) `&bucket=day&group_by=vendor\|key\|app\|model&vendor=&key_id=&app_id=&project=` → `{period, generated_at, source: "keyala", bucket, group_by, totals, series, groups, unattributed}`. `Stats {requests, completed, failed, denied, expired, uncertain, pending, unmetered, cost_micro, cost_usd, computed_micro, computed_usd, input_tokens, output_tokens}`; `cost_micro` = sum of `actual_micro` of completed calls that reported usage, **null** when none (never 0 for unknown, never an estimate). `computed_micro` = sum of `computed_micro` of completed text-to-speech calls (priced from input characters; such a call also counts as `unmetered`), **null** when none; it is never added to `cost_micro`. `input_tokens` and `output_tokens` are sums of the tokens calls reported and are likewise **null** when no call in that bucket reported any (for example a day with only unmetered or waiting calls); a reported 0 stays 0. Counts are always numbers. Series are zero-filled per UTC day (counts 0, cost null). Calls with no `key_id` are `unattributed`. Coupon-funded calls are excluded; a key/app/project of someone else matches nothing |
| GET | `/v1/me/statements/options` | READ. `?from=&to=&scope_type=all\|vendor\|project\|key\|app&scope_id=` → `{period, scope: {type,id,label}, generated_at, apps: [{id,name,deleted,requests,metered,unmetered,uncertain,cost_micro,cost_usd,computed_micro,computed_usd}], totals}` (`computed_*` as in `/v1/me/usage`): only the caller's apps with statement-eligible calls (completed, failed, denied, expired, uncertain) in that period and scope. Foreign scope id 404 |
| POST | `/v1/me/statements` | ACT. `{period:{from,to}, scope:{type,id}, app_ids:[…], formats:["pdf","csv"?], language: en\|zh-Hant\|ja, granularity: key_app_model\|day\|request, user_label?}` → **201** `Statement`. `app_ids` non-empty (≤100), each an app with statement-eligible calls in THIS period and scope (else 404, nothing leaks; history elsewhere does not count); only those apps are ever read into the statement. 409 `statement_limit` (50 kept), 413 `statement_too_large` (>20000 rows), 503 `pdf_unavailable`, 503 `storage_low` (same KEYALA_MIN_FREE_MB guard as proxy calls), 503 `busy` (only 2 statements are generated at once; a full house is refused at once, never queued) |
| GET | `/v1/me/statements` and `/{id}` | READ. `?limit=1..50&cursor=` → `{items:[Statement], next_cursor}` newest first; `Statement` below |
| GET | `/v1/me/statements/{id}/files/pdf\|csv` | READ. Raw bytes, `Content-Disposition: attachment`, `X-Content-SHA256`, `no-store`. Missing format 404 |
| GET | `/v1/me/usage-connections` | ACT. → `[UsageConnection]` (`created_at`, `id`). Never calls a provider. `no-store` |
| GET | `/v1/me/inbox-summary` | ACT. → `{pending_count: int ≥ 0, as_of: RFC3339 UTC}`: the caller's requests with status `pending` that have not expired at `as_of` (the same instant used in the query); coupon-funded and every provider included; approved, sending, expired, denied, completed and other users excluded. No content, no provider call. Like the usage-connection routes, every response, errors included, is `no-store` |
| POST | `/v1/me/usage-connections` | ACT. `{key_id}` → **201** `UsageConnection` (**200** if that key is already connected). The user's explicit opt-in; no provider call, `latest` null. 404 key not found/foreign/removed, 422 `unsupported_vendor` (only `openrouter`, `elevenlabs`), 409 `too_many_connections` (20 per account) |
| POST | `/v1/me/usage-connections/{id}/sync` | ACT. → **200** `UsageConnection` with a new `latest`: one free metadata GET with the stored key. 429 `rate_limited` (one sync per connection per 60 s, failures count; `Retry-After` = seconds left, 1-60), 503 `upstream_paused` (the operator's pause switch; does not use up the gap), 422 `provider_permission_required` (provider 401/403) or `management_key_refused` (OpenRouter management/provisioning key; nothing stored), 502 `provider_unavailable` (network, 10 s timeout, 5xx/429, redirect, >64 KB or malformed answer; generic text), 404 if the connection or its key changed meanwhile. A failure leaves the previous `latest` |
| DELETE | `/v1/me/usage-connections/{id}` | ACT → 204: deletes the connection and its snapshot; the key and the provider account are untouched. Foreign/unknown 404 |
| DELETE | `/v1/me/statements/{id}` | ACT → 204, content wiped. Expired (90 days) or foreign = 404 |
| PUT | `/v1/me/grants/{id}/key` | ACT `{key_id}` → `Grant`. Same billing vendor, owned, active (409 `key_vendor_mismatch`, 404); coupon grant 409 `coupon_grant_key`; agent grant 409 `agent_grant_key` (revoke and pair again). Applies to every call not yet dispatched; a call already `sending` keeps the key it captured |
| POST | `/v1/me/devices` | native (app-scoped) session; body is exactly one of `{apns_token}` or `{fcm_token}` -> 204. See § Push notifications |
| GET | `/v1/me/connect/{code}` | preview `{app, vendor, billing_vendor, suggested_policy, expires_at, origin, requires_ask, coupon, coupon_auto_applied, key_billing_vendor, keys: [Key], kind: "app"\|"agent", client_label}` (`keys` = the user's active keys of `key_billing_vendor`, empty for explicit coupon connects) (`origin` null for server apps; `requires_ask` is true when this user has no prior grant for this app, and always for an agent or coupon). Codes are `KY-` + 4 (apps) or 8 (agents) characters |
| POST | `/v1/me/connect/{code}/approve` | `{policy, billing_vendor?, key_id?, coupon_batch_id?}` → `Grant`. `key_id` must be the user's active key of the billing vendor (404 / 409 `key_vendor_mismatch`); absent = their only key of that vendor (409 `key_required` if several, 409 `no_key` if none, 409 `coupon_unavailable` if this account ever claimed a coupon of this app and vendor: a personal key is then never implied, name it). Sponsored approval takes no `key_id` and needs no personal key. Explicit coupons reject a key (400). For auto-applied coupons see Sponsored connect below. Agent: only `ask` (400 `trust_not_allowed` for `trust`, 400 `policy_not_allowed_yet` for `count`/`budget`); the server sets `expires_at` to 24 h after this approval |
| POST | `/v1/me/connect/{code}/deny` | |

Code lookups (`GET`, `approve`, `deny` above): 10 unknown codes per account per 10 minutes, then 429 `rate_limited` for every code, the right one included, until the window passes.
| GET | `/v1/me/grants` | `[Grant]`, each with `blocked_30d` (§ Records) |
| PATCH | `/v1/me/grants/{id}` | `{policy}` → `Grant`. Agent grant: `ask`, `count` or `budget` (400 `trust_not_allowed`); its `expires_at` is kept, whatever the body says |
| DELETE | `/v1/me/grants/{id}` | revoke |
| GET | `/v1/me/requests?status=&limit=&before_id=` | `[Request]` without payload/response; newest first by created_at DESC,id DESC. Optional before_id is an exclusive cursor scoped to this user (foreign/missing ID: 404). |
| GET | `/v1/me/requests/{id}` | full `Request` |
| POST | `/v1/me/requests/{id}/approve` | `{policy?}` (omit = once) → `Request`. Agent grant: as `PATCH` (no `trust`, `expires_at` kept) |
| POST | `/v1/me/requests/{id}/deny` | → `Request` |
| GET | `/v1/me/events` | SSE: `request.created`, `request.updated`, `grant.updated` (data = object JSON) |

### Push notifications (iOS APNs, Android FCM)
`POST /v1/me/devices` registers this phone. The user and the session come from the bearer token only; the body never names
either.
- **Auth:** a native app-scoped session (`keyala_sess_…`). No token = `401`; a web-scoped session = `403 web_session_not_allowed`.
- **Body:** exactly one non-empty token, no other field: `{"apns_token": "<hex>"}` (iOS; 32-200 hex characters, stored lowercase)
  or `{"fcm_token": "<registration token>"}` (Android; 32-4096 characters of `A-Z a-z 0-9 - _ : .`). None, both, an empty or null
  value, a wrong type, a malformed or over-long token, or an unknown field = `400 invalid_request`, nothing stored. Success = `204`.
- **Ownership:** a (platform, token) pair belongs to one session at a time. Registering it again, from this session or another
  session or account, moves it (an account switch on the same phone rebinds the token). A session keeps one token per
  platform: a refreshed token replaces the session's previous one. Clients register after every sign-in and when the app
  returns to the foreground.
- **Lifetime:** the registration is deleted with its session (logout, `revoke-all`, expiry, account deletion). Delivery
  only reaches devices whose session is still a valid app session of the same user.
- **Messages:** on `request.created` and on a daily spend alert, never prompt, response, model, cost or provider.
  Tapping opens the authenticated detail view; nothing is approved from the notification.
  - **APNs:** generic alert (title `Keyala`, body `Open Keyala to review a request`; app/vendor/model text only when the
    operator sets `KEYALA_APNS_DETAILED=1`, and never for agent requests, which stay generic even then) plus category `KEYALA_REQUEST` + `request_id`, or `KEYALA_ALERT` + `grant_id`.
  - **FCM:** DATA ONLY, high priority, TTL 600 s, no `notification` block (so the system never shows a queued push after
    logout). String `data` keys, exactly: `category` (`KEYALA_REQUEST` or `KEYALA_ALERT`), `session_tag`, and `request_id`
    or `grant_id`. `session_tag` = `base64url(SHA-256(session token))` of the session that registered the device (the same
    hash the server stores); the app drops a push whose tag is not the SHA-256 of its current session token, then shows its
    own localized generic notification. The raw token or session is never sent.
- **Delivery:** best effort, one attempt per device, finite timeouts, no retry (a retry could show a notification twice). A
  push failure never changes or fails a request. A token the provider reports dead (APNs 410/BadDeviceToken, FCM
  `UNREGISTERED`) is removed only if it is still the exact registration the send used (each register call, even the same token from the
  same session, stores a new random `registration_id`), so a refreshed, re-registered or rebound token is not deleted by a
  stale send. Logs never contain tokens or credentials.
- **Operator config (all optional; unset = that platform's push is a no-op):** APNs `KEYALA_APNS_KEY_P8`, `KEYALA_APNS_KEY_ID`,
  `KEYALA_APNS_TEAM_ID` (+ `KEYALA_APNS_TOPIC`, `KEYALA_APNS_SANDBOX`, `KEYALA_APNS_DETAILED`); FCM HTTP v1
  `KEYALA_FCM_SERVICE_ACCOUNT_JSON` (service-account key file contents) and optional `KEYALA_FCM_PROJECT_ID` (default: the
  key's `project_id`). The FCM host and OAuth token URL are fixed Google HTTPS constants (the key file's `token_uri` is
  ignored; no environment override). The server exchanges the service account for an OAuth access token (scope
  `firebase.messaging`) and caches it for `expires_in` minus two minutes, not at all if that is zero or less.
- **Migration 0019:** `devices` is rebuilt as `(platform, token, user_id, session_hash, registration_id, created_at, updated_at)`. Old APNs rows had
  no session link and are dropped; iOS registers again on the next sign-in or foreground.

### One-tap OpenRouter (OAuth PKCE, run by the server)
OpenAI and Anthropic have no API that creates a personal key; OpenRouter does. The server keeps the PKCE verifier,
so the new key goes from OpenRouter to the server and never through the phone.
| Method | Path | Auth | Notes |
|---|---|---|---|
| POST | `/v1/me/oauth/openrouter` | session | `{limit_usd?, name?, purpose?, project?}` → `{flow_id, auth_url, expires_at}` (10 min). `limit_usd` prefills OpenRouter's spending cap (the user can change it). Open `auth_url` in `ASWebAuthenticationSession` with callback scheme `keyala` |
| GET | `/v1/me/oauth/openrouter/flows/{flow_id}` | session (owner only, else 404) | `{flow_id, provider, status: pending\|exchanging\|saved\|failed\|cancelled\|expired, reason, last4, key_id, expires_at}` (a saved flow always created a NEW key and names it in `key_id`; `reason` may be `too_many_keys`). This, not the callback URL, is the outcome |
| POST | `/v1/me/oauth/openrouter/flows/{flow_id}/cancel` | session (owner only) | pending → `cancelled` (later callbacks for it do nothing); other states unchanged; returns the flow |
| GET | `/oauth/openrouter/callback` | single-use `state` | OpenRouter redirects here; pending → exchanging exactly once, the server exchanges the code (verifier deleted first), stores the key as vendor `openrouter`, emits SSE `key.updated`, and answers a page that redirects to `keyala://oauth/openrouter?status=ok&flow={flow_id}` or `?status=error&reason=…[&flow=…]`. No key or last4 in the URL. Declined at OpenRouter = no state, so `reason=cancelled` without `flow`: the app cancels its own flow. A crash mid-exchange marks the flow `failed`/`interrupted` on restart (codes are single use; never retried) |
Mock mode: `auth_url` is the server's own `/oauth/openrouter/mock`, which approves at once (key `sk-or-v1-mock…`), so the
whole loop runs locally. OpenRouter keys can also be pasted (`sk-or-…`, checked with the free `GET /api/v1/key`).

### Add a key from a computer (enrollment)
The user is usually signed in to the provider's console on a computer, so the key is pasted there,
on the server's own page `{server}/add-key` (same origin as the API, no CORS; CSP, no-referrer, no-store); its provider choices are built from `GET /v1/providers`, the list the phone apps use).
| Method | Path | Auth | Notes |
|---|---|---|---|
| POST | `/v1/enroll` | none (10/10 min per IP) | `{vendor, name?, purpose?, project?}` → `{enroll_id, enroll_url, qr_url, enroll_secret, expires_at}` (10 min). `enroll_id` = `en_` + 22 random chars (unguessable; QR only, no typed code). `enroll_secret` (`keyala_es_…`) stays in the page's memory |
| GET | `/v1/enroll/{id}` | `enroll_secret` | `Enrollment` (the page polls) |
| POST | `/v1/enroll/{id}/key` | `enroll_secret` | `{api_key}` → `Enrollment`; only while `claimed`, exactly once (409 `not_claimed` otherwise); same checks as creating a key (400 `invalid_key`; response adds `checked`). The candidate is then immutable |
| GET | `/v1/me/enroll/{id}` | session | `Enrollment`. Any signed-in user while `pending`, afterwards only the claimer (else 404) |
| POST | `/v1/me/enroll/{id}/claim` | session | empty body → `Enrollment`; `pending` → `claimed`, binds this user; 409 `not_pending` if already claimed/expired |
| POST | `/v1/me/enroll/{id}/confirm` | session | empty body → **201** `Key`; `submitted` → `saved` and a NEW key stored (never an overwrite; default name `{Provider} ••••{last4}`), in one transaction; 409 `not_submitted`. Single use |
| POST | `/v1/me/enroll/{id}/cancel` | session | → 204; `claimed`/`submitted` → `cancelled`, candidate wiped |
`Enrollment { id, vendor, status: pending|claimed|submitted|saved|cancelled|expired, last4, expires_at, key_id }` (`key_id` null until `saved`).
SSE `enroll.updated` (data = Enrollment) goes to the claimer. Uploaded candidates are AES-GCM encrypted
(AAD `enroll|{id}`) and wiped on save, cancel or expiry. Wrong key after upload = cancel and start again.
`/enroll/{id}` (universal link, page with an "Open in app" link) and `/enroll/{id}/qr.svg`, `/connect/{code}/qr.svg`.
`/.well-known/apple-app-site-association` covers `/connect/*` and `/enroll/*` for `{KEYALA_APPLE_TEAM_ID}.{KEYALA_APPLE_BUNDLE_ID}`
(default `83APHP8F76.app.sorevan.masterkey`), plus `webcredentials` for passkeys (app entitlement `webcredentials:{server host}`).
**Passkeys** are bound to `KEYALA_PASSKEY_RP_ID` (default: host of `KEYALA_PUBLIC_URL`, e.g. `app.keyala.io`; changing it
orphans stored passkeys). Accepted origins: `https://{rp_id}`, `KEYALA_PASSKEY_ORIGINS`, and `android:apk-key-hash:…` derived
from each `KEYALA_ANDROID_CERT_SHA256`. **Android:** with `KEYALA_ANDROID_PACKAGE` + `KEYALA_ANDROID_CERT_SHA256` (`AB:CD:…`, comma
separated) the server answers `/.well-known/assetlinks.json` (`handle_all_urls` + `get_login_creds`); otherwise 404. An Android
client uses the same `/v1/auth/google` (its own client ID in `KEYALA_GOOGLE_CLIENT_IDS`) and passkey endpoints. Custom scheme `keyala://connect/{code}` and `keyala://enroll/{id}` remain.

### Web console (`/console`)

A page served by the server itself (same origin as the API, so no CORS; CSP `default-src 'self'`). Two ways in, both end in a
**web-scoped session**: `scope: "web"`, expires 12 h after creation (`expires_at`), never refreshed. App sessions
(`scope` app, no expiry) are unchanged.

**Web-session allowlist (fail closed).** Handlers opt in with `auth_level(READ)`; every other session route answers
`403 web_session_not_allowed`. Allowed: `GET /v1/me`, `GET /v1/me/keys`, `GET /v1/me/usage`, `GET /v1/me/statements*`, `GET /v1/me/grants`, `DELETE /v1/me/grants/{id}`
(revoke), `GET /v1/me/requests` (+ `/{id}`), `GET /v1/me/preferences`, `GET /v1/me/events`, `POST /v1/me/logout`, and
`/v1/me/apps*` below. Everything else is refused: approve/deny requests and connects, create/change/delete keys, rebind grant keys, create/delete statements, PATCH grants,
enroll, OAuth, devices, password set/delete, web-login preview/approve/deny, stop-all, revoke-all, delete account,
preferences PATCH. An expired web token is `401 unauthorized`.

**`GET /v1/me`** (any session) -> `{id, email, auth_provider: apple|google|password|dev, has_password, has_passkey}`.

**Phone sign-in for the web**
- `POST /v1/web/login` (no auth; 20 per 10 min per address, else 429) -> `{login_id, login_secret, qr_url, url, expires_at}`.
  `login_id` = `wl_` + 22 base64url chars (25 total); `login_secret` = `keyala_wl_...`; `url` = `{public_url}/login/{login_id}`
  (universal link, AASA `/login/*`; custom scheme `keyala://login/{login_id}`); `qr_url` = `{url}/qr.svg`; valid 5 minutes.
  The server records the browser's `User-Agent` (first 200 chars) and country (`KEYALA_COUNTRY_HEADER`, like grants).
- `GET /v1/web/login/{login_id}` with `Authorization: Bearer {login_secret}` (wrong/missing secret or unknown id: 401) ->
  `{status: pending|approved|denied|expired|used}`. Once approved, the FIRST poll returns
  `{status:"approved", session_token, expires_at, scope:"web", user:{id,email,auth_provider}}` and the row becomes `used`
  (later polls: `{status:"used"}`, no token). The session belongs to the user who approved.
- Phone (app session only; web sessions get 403): `GET /v1/me/web-login/{id}` -> `{id, status, created_at, expires_at,
  user_agent (nullable, max 200 chars), country (nullable, 2 letters)}`; unknown/malformed id: 404.
  `POST /v1/me/web-login/{id}/approve` and `/deny` (empty body) -> `{id, status: "approved"|"denied"}`; only while `pending`
  and unexpired, first decision wins, otherwise `409 not_pending`.
- `GET /login/{id}` (HTML, "Open in the Keyala app" -> `keyala://login/{id}`), `GET /login/{id}/qr.svg`.

**Web password.** `PUT /v1/me/password {password}` (app session; 8..=200 characters, any character, else 400; stored as an argon2id hash on the
user; -> `{has_password:true}`), `DELETE /v1/me/password` (-> `{has_password:false}`). Both end every web-scoped session of the account (password or phone
sign-in); app sessions stay (**behavior change**, KEYALA-33). Both also void any outstanding reset link.
Every set, reset or removal also mails a notice ("Your Keyala web password was changed|removed") after the answer,
from the same sender to the same verified address as the reset link below; no address or no mail transport: nothing.
**Emailed reset (KEYALA-33).** `POST /v1/auth/password/forgot {email}` (no auth) always answers `{sent:true}`; 429
`rate_limited` at 5 per hour per address. Only when the email matches an account (case-insensitive) that has a web
password, at most 3 per hour per account (silently), a mail goes out after the answer: from `Keyala <support@services.keyala.io>` (reply-to support@keyala.io)
to the account's verified address under the coupon-mail rules (`users.notify_email` for Apple/Google, never `.invalid`, never
an address the client chose; dev accounts only under `KEYALA_EMAIL_MOCK`), with `{public_url}/console#reset={token}`. Needs
`KEYALA_RESEND_API_KEY` (or the mock); otherwise nothing is sent. A new link replaces the older one (hash only on the user,
30 min). `POST /v1/auth/password/reset {token, password}` (no auth; 10 per 10 min per address) sets the password, uses the
link up, ends web sessions -> `{has_password:true}`; wrong, used or expired link `400 invalid_reset_link`; password length
as above (400). The app, and phone sign-in for the web, still work for a forgotten password. `POST /v1/auth/password
{username, password}` now has two meanings: the operator account (`KEYALA_PASSWORD_LOGIN`, unchanged: app-scoped session) or
`username` = an account's email (case-insensitive) with a password set -> web-scoped session (response adds `expires_at`,
`scope:"web"`). Unknown user and wrong password are the same `401 invalid_credentials` (an argon2 verify always runs); 10 per
10 min per address (429). **Behavior change:** the endpoint no longer answers 404 when `KEYALA_PASSWORD_LOGIN` is unset.

**Developer apps owned by accounts** (`apps.owner_user_id`, nullable; web or app session; non-owner = 404)
- `GET /v1/me/apps` -> `[{id, name, homepage, allowed_origins, created_at, requests_7d, cost_usd_7d}]` (7 UTC days, today included).
- `POST /v1/me/apps {name, homepage?, icon_url?, allowed_origins?}` -> `{app_id, app_secret}` (secret shown once; same validation as
  `POST /v1/apps`; 20 per hour per address).
- `POST /v1/me/apps/claim {app_secret}` -> the app summary above. Attaches an unowned app whose secret verifies (`401
  invalid_app_secret`; `409 already_owned` if another account owns it; idempotent for the owner). 10 per 10 min per address.
- `GET /v1/me/apps/{id}/report?days=` -> exactly the `/v1/app/report` shape. `POST /v1/me/apps/{id}/secret` -> `{app_secret}`
  (rotation; the old secret dies at once).
- `PUT /v1/me/apps/{id} {name, homepage?, allowed_origins?}` -> the app summary. Replaces name, homepage and allowed origins (null or
  empty = server app only; same validation as create). New connections use the new values; existing grants keep working; the
  secret is unchanged.
- `DELETE /v1/me/apps/{id}` -> `{deleted: true, grants_revoked, requests_denied}`. Soft delete (`apps.deleted_at`, migration 0015)
  in one transaction: every grant for the app is revoked, pending and approved-but-unsent calls are denied and refunded, pending
  connect codes become `denied`. Afterwards the secret is `401` everywhere (also for claim and sealed re-creation), browser connects
  are `403 origin_not_allowed`, and `/v1/me/apps*` answers `404`. Users keep their history. Calls already `sending` finish.
- Deleting the account detaches its apps (owner set to null); they keep working with their secret.

**Plaza** (KEYALA-3; opt-in, hand-reviewed public list of community apps; migration 0017; staging first, never auto-published)
- Off unless `KEYALA_PLAZA_ENABLED=1`: every route in this section, `/examples` and `/examples/plaza.js` answer `404 not_found`.
  Reviewers are stable verified identities in `KEYALA_PLAZA_REVIEWERS` (comma separated): `google:<google_sub>`,
  `apple:<apple_sub>`, or `password:<username>` for the operator account of `KEYALA_PASSWORD_LOGIN` only. Never emails or user
  ids (those change on an ephemeral deploy); dev-login accounts are never reviewers. Matched against the `google_sub`/`apple_sub`
  columns (Apple first, as `auth_provider`), so same email with another provider or subject never matches. Empty (default) =
  nobody can review, so nothing ever becomes public.
- Status per app, `apps.plaza_status`: `null` (not submitted) | `pending` | `approved` | `rejected`. Only `approved` apps that are not
  deleted and still have an owner are public, and only their `name` and `homepage`.
- `GET /v1/plaza` (public, `Access-Control-Allow-Origin: *`, `no-store`) -> `[{name, homepage}]`, newest approval first, max 200.
- `GET /v1/me/apps` and `PUT` responses gain `plaza` (`null|"pending"|"approved"|"rejected"`); `GET /v1/me` gains `plaza_enabled`
  and `plaza_reviewer` (booleans), and `plaza_review_id` (the caller's own identity string above, or `null` when Plaza is off or the
  account has none, e.g. dev login). The console shows the same value as `stable_id` (see Operator dashboard). No other field changes.
- `POST /v1/me/apps/{id}/plaza` -> `{status:"pending"}`. Owner only (else 404). The app needs an https homepage naming a public DNS
  host, as the WHATWG URL parser (`reqwest::Url`) reads it: valid port, no credentials, no IP in any spelling,
  no `localhost`/`.local`-style suffixes, no whitespace, control, backslash or `<>"'` characters, max 300 chars; Unicode paths and
  IDN hosts are allowed, else `400`. The raw string is stored and compared as typed; nothing is fetched. `409 already_listed`
  if pending or approved; a rejected app may resubmit. 20 per hour per address.
- `DELETE /v1/me/apps/{id}/plaza` -> `{status:null}` (owner withdraw; idempotent).
- A `PUT /v1/me/apps/{id}` that changes `name` or `homepage` sets the status to `null` in the same SQL statement; changing only
  origins keeps it. Deleting the app or the account hides it.
- Reviewer routes (web or app session; everyone else `404`): `GET /v1/plaza/review?status=pending|approved|rejected` ->
  `[{app_id, name, homepage, status, submitted_at}]` (no owner, keys or request content). `POST /v1/plaza/review/{app_id}
  {decision: approve|reject|withdraw, name, homepage}`: `name` and `homepage` are what the reviewer saw and must equal the current
  values, otherwise `409 stale_submission` and nothing changes. `approve`/`reject` need `pending`, `withdraw` needs `approved`
  (-> `rejected`); a wrong state is `409 not_pending`. The check and the change are one conditional UPDATE, so an owner edit and
  a decision cannot both win.
- The console shows "List in Plaza" / "Withdraw" per app and, for reviewers, a review panel.
- `GET /examples`, `/examples/` and `/examples/plaza.js` serve `backend/src/plaza.html` and `plaza.js` (copies of `site/examples/`,
  synchronised by the site owner) with a strict CSP, so staging can show the page before production has it.

### Account controls and operations (launch readiness)
| Method | Path | Auth | Notes |
|---|---|---|---|
| POST | `/v1/me/sessions/revoke-all` | session | `{keep_current?: true}` → `{revoked}`. Signs out every other device (and this one when `keep_current` is false). The push devices those sessions registered are removed with them |
| POST | `/v1/me/logout` | session | no body → `{signed_out: true}`. Deletes only the session whose token is sent, and the push devices that session registered (other sessions of the same or any other user, and their devices, are untouched). Calling it again, or with an unknown token, answers 401 `unauthorized` like any dead session, so a client treats 401 on logout as "already signed out" and clears local state either way. Grant tokens and keys are not affected (use stop-all for that) |
| POST | `/v1/me/stop-all` | session | no body → `{grants_revoked, requests_denied, requests_in_flight, enrollments_cancelled, flows_cancelled}`. Lost-device switch: every grant token dies at once; pending and approved-but-unsent requests become `denied` (reservations refunded; an unsent approved request is never sent afterwards); requests already `sending` cannot be recalled and are counted in `requests_in_flight`. Keys stay stored; sessions stay valid. New connects work normally afterwards |
| POST | `/v1/me/delete` | session + fresh identity | `{confirm: "DELETE", id_token?, authorization_code?, password?, email?, passkey?}` → `{deleted: true, apple_revoked: true\|false\|null}`. 400 `confirmation_required` (confirm is not exactly `DELETE`), 401 `reauth_failed`, 409 `request_in_flight` (a call is being sent to a provider; retry in about a minute), 429 `rate_limited`. Deletes in one transaction: sessions, devices, passkeys, stored provider keys, grants (tokens die), every request with its payload and response, enrollments (incl. uploaded candidates), OAuth flows, the user row. Developer reports are computed from stored requests, so a deleted account's calls also leave the app's report (nothing is retained). Irreversible |
**`user.auth_provider`:** every login response (`/v1/auth/apple|google|passkey|password|dev`) returns `user: {id, email, auth_provider}` with `auth_provider` one of `"apple"`, `"google"`, `"password"`, `"dev"` (passkey sign-in returns the account's own), set by the login route that verified the identity. Native should choose the fresh-reauth UI from it (Apple: new Apple sign-in sheet and send `id_token` + `authorization_code`; password: ask for the password; dev: email). It is display/UX only; authorization uses the stored identity (Apple `sub`, operator password account, dev email), never the email text and never links accounts by email. `email` is whatever Apple supplied at first sign-in (possibly a private relay, or the placeholder `{sub}@apple.invalid`); it changes only by changing it with Apple, Keyala has no editable profile. `/v1/auth/dev` refuses any email ending `.invalid`.
**Deletion durability:** the deletion is recorded as `deleted <user_id> <time>` in `deleted-accounts.log` and fsynced BEFORE the database transaction commits. If that file cannot be written the request fails with `503 deletion_unavailable`, nothing is deleted and the session stays valid (retry later). If the commit itself fails after the record was written, an `undeleted <user_id> <time>` line cancels it. `docs/ops/replay-deletions.sh` uses the last line per id after a restore. Apple revocation runs after the commit, so a refused deletion never revokes Apple access. Backups are NOT erased on deletion; they roll off by retention, and a restore re-applies the recorded deletions.
Fresh identity, by how the account signs in: any account with a passkey may instead send `passkey` = a `/v1/auth/passkey` body for a fresh `/v1/auth/passkey/options` challenge (must be this account's passkey); Apple accounts send a **fresh Apple `id_token`** (its `sub` must equal the account's, `iat` within 5 minutes, same audience as sign-in); Google accounts the same with a fresh Google `id_token`; password accounts send `password`; dev-login accounts send their `email` (only exists when `KEYALA_DEV_LOGIN=1`). A session token alone never deletes an account.
Apple revocation: if the app also sends the `authorization_code` from that same Apple sign-in and the operator configured `KEYALA_APPLE_SIGNIN_KEY_P8` (+ `KEYALA_APPLE_SIGNIN_KEY_ID`, team `KEYALA_APPLE_TEAM_ID`), the server exchanges the code at `appleid.apple.com/auth/token` and revokes the refresh token at `/auth/revoke` before deleting; `apple_revoked` is `true`. If not configured or Apple refuses, deletion still completes with `apple_revoked: false` (non-Apple accounts: `null`) and the app should tell the user they can also remove Keyala under Settings > Apple Account > Sign in with Apple. The `.p8` is never in git or logs.
**Operator switches (not user API):** `KEYALA_PAUSE_UPSTREAM=1`, or the file `PAUSE_UPSTREAM` created next to the database, makes new proxy calls answer `503 upstream_paused` with no reservation, and holds approved-but-unsent requests (still `approved`, sent after unpausing). Disk headroom: with less than
`KEYALA_MIN_FREE_MB` (default 100, `0` = off) free beside the database, new proxy calls answer `503 storage_low`
(nothing stored) and in-process backups are skipped with an error line until space is back. `GET /v1/status` (public, no secrets) → `{ok, paused, db, version}`; `/healthz` stays `ok`. Consistent backup, restore drill and runbook: `docs/ops/`.
**Operator dashboard (not user API):** `KEYALA_OPERATORS` lists stable identities in the `KEYALA_PLAZA_REVIEWERS` format
(`google:<sub>`, `apple:<sub>`, `password:<operator username>`); empty = nobody. `GET /v1/me` gains `operator` (boolean; the console shows an Ops tab
when it is true) and `stable_id` (the caller's own identity in that format whether or not Plaza is on, `null` for dev login;
the console's Apps tab shows it with a copy button so an operator or reviewer can find their own entry). `GET /v1/ops/stats` (session, phone or web) answers operators only; anyone else
gets the same `404 not_found` as an unknown route. Operators can also add operators from the console's Ops tab: `GET /v1/ops/operators` → `[{stable_id, source:"env"|"console", added_at}]` (`KEYALA_OPERATORS` first, `added_at` null); `POST /v1/ops/operators {id}` adds `id` when it is a stable identity, otherwise treats it as an account email and stores that account's stable identity (`404 not_found` no such email, `400 no_stable_id` e.g. a dev-login or sample account); `POST /v1/ops/operators/remove {id}` removes a console entry (`409 env_operator` for a `KEYALA_OPERATORS` entry). Both answer the new list, same 404 for non-operators, web sessions allowed. Stats return aggregates only, never an email, id, key or content:
`{at, users:{total,new_24h,new_7d,with_ios_device,with_android_device}, online_5m, active:{"24h","7d"},
requests:{"24h":{status:n},"7d":{status:n}}, apps, grants_active, keys, coupons:{batches_open,claimed},
storage:{db_bytes,wal_bytes,free_bytes,min_free_mb,backups,backup_bytes}, service:{version,paused,plaza}, daily:[...]}`.
`online_5m` and `active` count distinct users with a proxy call in the window. `daily` is the newest 30 rows of
`metrics_daily`: one row of totals per finished UTC day (users, new_users, active_users, requests, completed, denied,
expired, failed, uncertain, db_bytes), written by the sweeper soon after 00:00 UTC, numbers only, kept indefinitely.
`GET /v1/status` (public) -> `{ok, paused, db, version}`, HTTP 503 when the database does not answer. `KEYALA_BACKUP_DIR` (+ `KEYALA_BACKUP_KEEP`, default 7; `KEYALA_BACKUP_INTERVAL_SECS`, default 86400) writes `VACUUM INTO` backups in-process, counted from the newest file. Each deletion appends `deleted <user_id> <time>` (no email) to `deleted-accounts.log` beside the database for restore replay. See docs/ops/.

### Records (KEYALA-37 Phase 1, migration `0029_records.sql`)
Metadata only, from fixed lists; nothing a caller wrote (model strings, labels beyond `client_label`, error text) is
stored. Definitions: Notion "Keyala Logs 與紀錄設計" §6-7 and docs/keyala-for-agents.md §9, §12.
- **Audit id.** Every session gets `audit_id` (`aud_…`, random, not a credential; existing sessions got one in the
  migration). It is written with the decision (`decided_audit_id`) and on grants (`created_audit_id` at connect
  approval, `revoked_audit_id`), and stays after sign-out. It shows which signed-in session acted, not who held the phone.
- **Request fields** (Request JSON above): set in the same statement as the transition they describe. `decided_source`
  `policy` = auto-approved by the stored policy; `claim_refused` = the send claim found the grant revoked or expired,
  the coupon closed, or agents switched off. `price_version` is set at creation.
- **Grant fields:** `revoked_source` is the revoking session's scope (`app`|`web`) for `DELETE /v1/me/grants/{id}`,
  `stop_all`, or `app_deleted` (the developer deleted the app; no audit id).
- **Counters** (`counters`, 30 days, hourly rows counted up): a proxy call refused before a request row exists
  (`kind=rejected`, reason = the response's error type, server faults not counted) and push failures (`push_failed`,
  `apns_*`/`fcm_*` reason codes, no user, device or token; an APNs `400 BadDeviceToken`/`DeviceTokenNotForTopic`
  counts too, since a wrong APNs environment or topic looks the same, while APNs 410 and FCM `UNREGISTERED`
  (app removed) do not). The server log has one line per push attempt: accepted, dead token dropped, or rejected
  with the bounded reason. Refusals before the grant token is verified have no user
  or grant. `GET /v1/me/grants` adds `blocked_30d: {since, total, by_reason}` to every grant: refusals for that grant
  since `since` = the latest of 30 days ago, the grant's `created_at` and when counting started (migration 0029). The
  total is complete from `since`; an absent field (older servers) means unknown, never 0.
- **Estimate log** (`estimate_log`, 13 months): one row per token pricing refusal (`model_not_allowed`, `model_not_priced`,
  `model_not_routable`, `cost_over_limit`, `cost_not_estimable`; `outcome=rejected`) and per finished token call
  (`completed`, `unmetered` = no usage reported, `uncertain`), with token ceilings, estimate, reported usage and
  `deviation_ppm` ((actual − estimate) × 1,000,000 / estimate, truncated toward zero, null without a positive
  estimate or reported cost, or on overflow). Missing usage records `usage_missing`; uncertain calls use `timeout`, `network`,
  `response_cut`, `stuck` or `startup_recovery`. Writes are best effort. Retain UTC days from the date 13 calendar months
  before today (inclusive). `model` is a registry id or null, `endpoint` a Keyala route constant. No user, grant
  or request id. Text-to-speech calls are not logged here (priced from input, nothing to calibrate).
- **Review of an uncertain call:** `POST /v1/ops/requests/{id}/review {verdict: executed|not_executed|still_unknown}`
  (operators only, same 404 as an unknown route otherwise; 404 if the request is not `uncertain`) records the verdict,
  the operator's user id (not returned to the user) and the time. The status stays `uncertain`; nothing is resent,
  refunded or settled. A later review replaces an earlier one.
- Dogfood queries: `docs/ops/records.sql`.

### ElevenLabs TTS (vendor `elevenlabs`, app and agent grants)
Design: `docs/vendors-plan.md` §3 and `docs/keyala-for-agents.md` §6.
- `POST /v1/elevenlabs/text-to-speech/{voice_id}` (grant token as `Authorization: Bearer`). `voice_id`: 1-64 letters or
  digits. Upstream `POST https://api.elevenlabs.io/v1/text-to-speech/{voice_id}?output_format=mp3_44100_128` with
  `xi-api-key`; the output format is fixed by Keyala. The voice is frozen in the request's `endpoint`
  (`/v1/elevenlabs/text-to-speech/{voice_id}`) and is part of the idempotency hash (voice + full body), so the same
  `Idempotency-Key` with another voice or any other body field is 409 `idempotency_conflict`.
- Body keys: `text` (required, 1-5,000 characters), `model_id` (required: `eleven_multilingual_v2`, `eleven_v3`
  US$0.08 / 1K characters; `eleven_flash_v2_5` US$0.04), `voice_settings` (`stability`, `similarity_boost`, `style`
  0-1, `use_speaker_boost` bool), `language_code`, `seed` (0-2^32-1). Anything else is 400 `unsupported_option`
  (including `previous_text`, `next_text`, `output_format`).
- A voice whose credit rate is not confirmed is 400 `cost_not_estimable`; the confirmed list is empty until gate G4.
  All three models are **gated** until G4 (400 `model_not_allowed`). So outside mock mode no TTS call is sent yet.
- Accounting: the request has `unit: "character"`, `est_qty` = characters of `text`, and on completion
  `qty_method: "computed_from_input"`, `computed_usd` = characters x price. `actual_qty` and `actual_usd` stay null:
  ElevenLabs reports no per-call usage and its plans deduct credits at unpublished rates. A completed TTS call counts
  as an unmetered call, and its price appears as the separate `computed_*` figure in usage, statement options,
  statements (PDF line and CSV column), never in the reported cost total.
- Usage connection snapshots of an ElevenLabs key add `overage_limit` (`max_credit_limit_extension`, null when not
  reported): above 0 means the account may run past its plan and be billed extra, which the TTS review warns about.
  Token requests have `unit: "token"`, `est_qty`/`actual_qty`/`qty_method`/`computed_usd` null.
- Answer: 200 `{audio: {bytes, content_type, expires_at, download_url: "/v1/requests/{id}/audio"}}` (also in the
  `response` of `GET /v1/requests/{id}` and the phone's request detail). The audio is read capped at 10 MB; larger, or
  cut off, is `uncertain` (504), never retried, nothing stored. A repeat of the call never generates audio again: it
  returns the same summary, and the download is 410 once the audio is gone.
- Storage: at most 5 live audio results per user and 500 MB per server; beyond that a new TTS call is 429
  `audio_storage_full` before anything is stored or sent.
- Phone: `GET /v1/me/requests/{id}/audio` (session, owner only, READ) plays it. It never acks or deletes, so viewing on
  the phone cannot remove audio an agent has not downloaded yet.
- Coupons refuse `elevenlabs`; it is never OpenRouter-routed.

### xAI Grok (vendor `xai`, app and agent grants)
Design: `docs/vendors-plan.md` §2.
- Upstream `POST https://api.x.ai/v1/responses` (the Responses API; xAI calls Chat Completions deprecated) with
  `Authorization: Bearer`; key check `GET https://api.x.ai/v1/models`. Keys: 8-512 printable ASCII, not another
  vendor's (`sk-`, `sk_`); xAI documents no prefix, so none is assumed. Keyala endpoint `POST /v1/xai/responses`.
- Body keys `model, input, instructions, max_output_tokens, temperature, top_p, store`. `input` is a non-empty
  string or a non-empty array of `{role: user|assistant|system, content: string}` (text only; content parts are
  400 `unsupported_content`). `store` may only be `false`; Keyala always forwards `store:false`, so xAI does not keep the
  conversation for later retrieval (otherwise 30 days). This is not zero retention: xAI still keeps request data up
  to 30 days for safety review unless the account has Zero Data Retention; Keyala never claims more. `max_output_tokens` is injected (default 1024, cap 4096) when missing. Everything else is
  400 `unsupported_option`, notably `tools` (web/X search are billed per call), `search_parameters`, `service_tier`
  (priority is 2x), `reasoning`, `previous_response_id`, `include`, `text`, `stream`, `max_tokens`, `messages`.
- The answer is xAI's Response object as is (`output[]` items, `output[].content[].text` with type `output_text`,
  `status` `completed` or `incomplete`). Before approval the estimate is the token ceiling (request JSON bytes + 16 per message + 64 + 256) times the model's rates.
  After the call, `actual_micro` is the cost xAI reports (`usage.cost_in_usd_ticks`, 1e10 ticks per US$, rounded up
  to the micro-USD); only when it is missing is it `usage.input_tokens` + (`usage.output_tokens` +
  `usage.output_tokens_details.reasoning_tokens`) at the model's rates. Stored `output_tokens` is the reported value.
- Model (standard tier, checked 2026-12-12 at docs.grok.com/developers/pricing): `grok-4.20-0309-non-reasoning`
  ($1.25 / $2.50 per 1M). xAI bills every token of a 200K+ prompt at a higher rate ($2.50 / $5); Keyala applies it
  from 100K (its one threshold) and bills cached input at the full rate: both overestimate. Reasoning models
  (`grok-4.7`) are 400 `model_not_allowed`: xAI's `max_output_tokens` does not cap reasoning tokens, so their cost
  cannot be bounded.
- Gate GX passed 2026-12-14 (one real call: `completed`, `store:false` echoed, 0 reasoning tokens, reported cost
  below the token computation), so the model is open to app and agent grants. xAI adds a hidden prompt (a 9-token
  message was billed 191 input tokens), so the input ceiling adds 256 tokens.
- Never OpenRouter-routed; coupons refuse `xai`.

### Route OpenAI / Anthropic apps through OpenRouter (optional, per account)
Lets an app written for the OpenAI or Anthropic API work for a user who only has an OpenRouter key.
- `GET /v1/me/preferences` -> `{openrouter_for_direct_apis: false}` (default OFF); `PATCH /v1/me/preferences` `{openrouter_for_direct_apis: bool}` -> same shape. Per user, stored on the server that answers (not synced across servers). Session auth, owner only.
- The setting only affects NEW connects. At approval, the grant freezes `billing_vendor`: `openrouter` when the setting is ON and the app's `vendor` is `openai` or `anthropic`, otherwise the vendor itself. Turning the setting on or off later never changes an existing grant, and the user must reconnect an app to change its route. Existing grants (pre-feature) are direct.
- `GET /v1/me/connect/{code}` adds `billing_vendor` (what approval would use). `POST /v1/me/connect/{code}/approve` accepts optional `billing_vendor` (the value the phone showed); if it no longer matches, `409 route_changed` and nothing is consumed. A routed approval requires an OpenRouter key (`409 no_key` naming `openrouter`, `409 key_required` when several) and binds that key; the user's direct key is never a fallback.
- `Grant` gains `billing_vendor`. `Request` gains `billing_vendor` and `upstream_model` (the exact OpenRouter slug, null when direct); `vendor`/`model`/`payload` keep the ORIGINAL protocol, model and body, so the review shows both. Native must show original model, `upstream_model` and `billing_vendor` before Allow.
- Wire behaviour: the app keeps its protocol, auth and response shape. OpenAI protocol -> `POST https://openrouter.ai/api/v1/chat/completions`; Anthropic protocol -> OpenRouter's native Anthropic Messages `POST https://openrouter.ai/api/v1/messages` (no conversion; source: OpenRouter's official `openapi.json`, `POST /messages` "Create a message using Anthropic Messages API format", checked 2026-11-20), `Authorization: Bearer <OpenRouter key>` plus `anthropic-version: 2023-06-01`. Only the `model` field is rewritten, using a static verified table (`pricing::or_slug`): gpt-4o, gpt-4o-mini, gpt-4.1, gpt-4.1-mini, gpt-6.1-terra -> `openai/<same>`; claude-opus-5-5 / sonnet-5-5 / haiku-5-5 -> `anthropic/claude-<tier>-5.5`. Any model without a mapping: `400 model_not_routable`, nothing stored or sent, no fallback. OpenRouter's `models`/`provider`/`plugins` are not reachable.
- Money: the reservation and the settlement use the OpenRouter table's prices for the mapped slug, from the response `usage` (OpenAI `prompt/completion_tokens`, Anthropic `input/output_tokens`). Missing usage keeps `actual_usd: null` with the reservation retained, never zero or the estimate presented as actual. It is still an estimate of OpenRouter's invoice, not the invoice.
- Limits (not all API features are claimed to work): same text-only, no streaming, required output cap and at-most-once/`Idempotency-Key` rules as direct. Additionally rejected when routed (`400 unsupported_option`) because they were not verified on OpenRouter: OpenAI `max_completion_tokens`, `n`, role `developer`; Anthropic `metadata`, `top_k`. Key replacement/deletion, revocation, stop-all, deletion and session ownership use the existing paths (a deleted OpenRouter key makes routed calls fail `no_key`).
- Migration `0012_openrouter_routing.sql`: `users.openrouter_for_direct`, `grants.billing_vendor`, `requests.billing_vendor`, `requests.upstream_model`. Mock mode adds `mock_url` to responses so tests can see which fixed upstream URL was chosen.

### Keyala Coupon (sponsored calls, migration `0018_coupons.sql`)
An app owner funds calls for their users with a **dedicated batch key**; each recipient claims a fixed slice and still approves every call on their phone. Money is integer micro-USD in the database and USD floats in JSON.
- **Objects.** `Coupon` `{id, batch_id, app:{id,name,homepage,icon_url}, vendor, models:[string], remaining_usd, expires_at, status}` (`id` = the claimed coupon; `status` is derived: `revoked` | `expired` | `exhausted` | `active`). `CouponPreview` `{batch_id, app, vendor, models, per_coupon_usd, validity_days, claim_deadline, claimable, coupon: Coupon|null}`. `Grant` and `Request` gain `coupon: Coupon|null`. `GET /v1/me/connect/{code}` gains `coupon: CouponPreview|null`. The batch code is `KC-` followed by 22 base64url characters (16 random bytes) and is **case-sensitive**: it is never trimmed or case-folded anywhere (API, landing page, QR). It is a shareable identifier, not a credential. Error `type`s (the native app switches on them): `coupon_not_found` (404; also for a code of another app or vendor, or someone else's coupon: nothing is revealed), `coupon_revoked` (410), `coupon_expired` (410), `coupon_exhausted` (402; used up, too little for this call, or the batch was stopped), `coupon_claim_limit` (409, no coupon left in the batch), `coupon_model_not_allowed` (403), `coupon_policy_required` (403). Terminal coupon errors are never 401.
- **Recipient API (session).** `GET /v1/me/coupons` -> `[Coupon]`; `GET /v1/me/coupons/{code}` -> `CouponPreview` (web sessions allowed); `POST /v1/me/coupons/{code}/claim` -> `Coupon` (phone session only; idempotent for the same account; one claim per account and batch, forever: an expired coupon is returned as is, never reissued). Claim reserves the full per-coupon amount from the batch's free budget in one guarded UPDATE, so racing claims cannot exceed the budget. Errors: `409 coupon_claim_limit`, `410 coupon_expired` (claim deadline), `410 coupon_revoked`, `402 coupon_exhausted` (batch stopped), `404 coupon_not_found` (also when the app was deleted).
- **Links.** `keyala://coupon/{code}` and `https://{server}/coupon/{code}` (landing page, `/coupon/{code}/qr.svg`; AASA lists `/coupon/*`). A bare `KC-` code is accepted by scanners. The landing page shows nothing about the batch. Claiming does not grant developer authority: connecting still goes through the normal connect approval.
- **Sponsored connect.** Apps need not know about coupons: when an app connect (`kind: "app"`, never an agent) carries no `coupon_code` and the user already holds a coupon of this app and vendor that is open, unexpired, has balance left and whose batch is neither revoked nor stopped (soonest to expire first), the preview shows it as `coupon` with `coupon_auto_applied: true`, plus the user's own active keys in `keys`. Only this case offers a choice when `keys` is nonempty. Default to the coupon. For sponsored approval send its `coupon_batch_id` (the preview’s `coupon.batch_id`), `billing_vendor` and ask policy, omitting `key_id`. A supplied batch must still match and cannot accompany a key (409 `coupon_unavailable`, nothing is created or charged: fetch the preview again). Apps that do not send `coupon_batch_id` still get the coupon while it lasts; once it is expired, used up, revoked or stopped, an approval without `key_id` is refused with the same 409 and never falls back to a personal key. To opt out, send a listed `key_id` and the preview’s `key_billing_vendor` as `billing_vendor`, omitting the batch. These active personal keys follow ordinary routing, which may use OpenRouter even when sponsored billing is direct. All other previews set `coupon_auto_applied: false`. An explicit coupon returns `keys: []` and refuses personal keys. Existing grants are never switched. `POST /v1/connect` also accepts `coupon_code` (must belong to the same app and vendor, otherwise `404 coupon_not_found`). Approving that connect claims (or finds) the account's coupon in the same transaction and creates a grant with `coupon_id`; **no personal key is needed or used**, and OpenRouter routing never applies. The policy of a sponsored grant is `ask` forever: the connect approval, `PATCH /v1/me/grants/{id}` and `POST /v1/me/requests/{id}/approve` all refuse any other policy with `403 coupon_policy_required`, and the proxy treats sponsored grants as `ask` whatever is stored.
- **Spending.** At request creation the coupon must be this user's, bound to this app and vendor, unexpired, unrevoked, cover the model (`403 coupon_model_not_allowed`) and the estimate (`402 coupon_exhausted`). Nothing is reserved while the call is pending (a pending call keeps its full prompt visible for review). Approving it moves the estimate from the coupon's `remaining` to `held` once (ledger key `hold:{request}`; expiry, revoke, binding and balance are re-checked in that UPDATE, failure leaves the call pending). The send claim re-checks the same conditions, and the call is sent only with the batch key (AAD `batch|{id}|{vendor}`); there is no fallback to the user's keys. Completion settles to the provider-reported cost; with no usage block the estimate is charged; failure/denial/revoke before sending releases the hold; `uncertain` keeps it held and is never retried. If its outcome later becomes known, an internal reconciliation (by request id, no HTTP surface) records the money movement once in the ledger. It never rewrites the call: its status and 504 body still say the delivery was uncertain, while reports show the settled cost separately (delivery unknown vs accounting known). If an actual cost ever exceeds its held estimate, the overshoot is recorded truthfully (taken from the coupon, then the batch's free budget), `overshoot_usd` rises and the batch **stops** (no claims or calls). Keyala does not claim a provider-side hard limit on the batch key.
- **Expiry and revoke.** A coupon expires `validity_days` after its claim. A restart-safe sweep (every 30 s and at start) cancels waiting calls of expired/revoked/stopped coupons, releases holds, and returns each coupon's unused `remaining` to the batch exactly once (`closed_at` + ledger key `return:{coupon}`). Holds of `sending`/`uncertain` calls stay held; their late settlement returns the leftover straight to the batch. Revoking a batch wipes its key and does the same immediately. Deleting an app revokes its batches. Deleting a recipient account denies its waiting calls, returns the unused balance and deletes its coupons, requests and content. A call whose outcome is **unknown stays held, never classified as spent**: its coupon loses its user (`user_id` NULL) and keeps only money (reconciliation by request id still works, the row disappears once it holds nothing). Deleting an issuer revokes its batches (key wiped, other users' waiting calls denied), detaches them from the account and erases every stored mail address. The batch, coupon and ledger tables hold no user id or address. `docs/ops/replay-deletions.sh` repeats exactly this after a restore (tested against the real script, with backups from before and after migration 0018).
- **Issuer API (owner of the app; web console sessions allowed).** `GET|POST /v1/me/apps/{app_id}/coupons`; `POST` body `{vendor, models:[string], api_key, per_coupon_usd, total_usd, validity_days (default 7), claim_deadline}`; models must be priced allowlist entries for the vendor; the key goes through the same shape and liveness check as personal keys and is stored encrypted. Batch JSON `{id, coupon_code, claim_url, app, vendor, models, per_coupon_usd, total_usd, available_usd, spent_usd, claimed, validity_days, claim_deadline, revoked_at, stopped_at, key_last4, email_enabled}` (`claimed` counts claims from the ledger, so it survives recipient deletion; `spent_usd` is the batch's settled spend); the key is never returned again. `DELETE /v1/me/apps/{app_id}/coupons/{batch_id}` revokes (returns the batch JSON). `GET .../{batch_id}/report` returns aggregates only, read in one transaction snapshot: `coupons` (claimed from the ledger, active/expired/revoked/exhausted), `first_successful_users`, `money` (`total_usd`, `available_usd`, `unspent_in_coupons_usd`, `held_usd` = `uncertain_held_usd` + `in_flight_held_usd`, `spent_usd` = `actual_cost_usd` (provider usage) + `completed_estimated_cost_usd` (completed without usage, estimate charged), `returned_usd` (incl. late leftovers), `overshoot_usd`), `requests` (zero-filled counts for pending/approved/sending/completed/failed/denied/expired/uncertain of requests still stored, `uncertain_requests_accounted`), tokens, and `models[]` (`requests`, `actual_cost_usd`, `completed_estimated_cost_usd`, `cost_usd` from the ledger). Uncertain money is held with unknown amount, never counted as spent. No prompts, responses, user ids or emails.
- **Ledger.** `coupon_ledger` is append-only with a UNIQUE key per movement (`claim:`, `hold:`, `close:` (kind `settle` = provider usage, `estimate` = no usage, `release`), `return:`/`refund:`, `overshoot:`, `first:`); hold and close rows carry the model name so reports survive the deletion of request rows, so a retry cannot apply twice. Invariant per batch: `total = available + sum(remaining + held) + spent`.
- **Email (optional).** Three events to the issuer's verified address: `capacity` (free budget below one full coupon: no claim slot left; claimed coupons stay valid), `exhausted` (spent, i.e. settled or charged at estimate, reached the total: held or merely unallocated money never counts) and `stopped` (a call cost more than its held estimate and stopped the batch, below or beyond the total: the text says it stopped unexpectedly and never claims the budget is unspent; a stopped batch never also raises `exhausted`). The address is the one of the last **verified** Apple/Google identity token (`users.notify_email`, written only by sign-in; accounts that have not signed in since, and Apple tokens without `email_verified`, have none and fail closed). Dev-login accounts count only under the mock transport; `.invalid` placeholders and anything but one plain address never do; clients cannot choose a recipient. One outbox row per episode (`{kind}:{batch}:{episode}`). The message (from, to, subject, text) is bound once before the first attempt and then immutable (trigger); the outbox id is the provider `Idempotency-Key`, so every retry is the same message. The transport (`mock`/`resend`) is pinned in the row at that bind; a retry under another transport is skipped and erased (mock-bound mail never reaches a real provider), and before every attempt the issuer's current verified address must equal the stored recipient (marker removed, address changed or issuer deleted: skipped and erased). Attempts are claimed atomically only when due, below 5 attempts and within 23 h of the first attempt (Resend de-duplicates keys for 24 h), results apply only to the attempt that owns the row (never resurrecting a skipped one); 429/409/5xx/network retry with backoff 1 min, 5 min, 30 min, 2 h, other 4xx fail at once; a restart resumes only inside those limits. Finished rows keep no address or text; deleting the issuer erases them too. Transport: `POST https://api.resend.com/emails` (fixed in code) with bearer key and JSON `{from,to,subject,text}`, or `KEYALA_EMAIL_MOCK=1` (records the would-be requests in memory, no network). Without either, `email_enabled` is false and `GET /v1/status` shows `coupon_email: off|mock|resend`. No address, text or token is logged.
- **Web SDK.** `Keyala.connect({app, vendor, coupon})` / `<keyala-connect coupon="KC-...">` sends `coupon_code`.

**Server pages:** `/about` and `/privacy` (same page, English / 繁體中文 / 日本語, picked by browser language) state who runs the server (a personal experimental project, no SLA), what is stored and sent where, retention, deletion and backups, and support contact. `/add-key`, `/connect/{code}`, `/enroll/{id}` and the OpenRouter result page link to it. They make no claim about production disk or backups; update the text when production persistence is actually applied.

Auth header everywhere: `Authorization: Bearer <token>`. Token prefixes: `keyala_app_`, `keyala_grant_`,
`keyala_sess_` (so a leaked token is identifiable).

**First-grant protection:** For a user and app pair, the first grant can only be approved with
policy mode `ask`. Any earlier grant counts, including revoked grants and grants for another
vendor. Other policy modes return `400 policy_not_allowed_yet`; the pending connect remains
available to retry with `ask`. After approval, the user can deliberately widen the policy with
`PATCH /v1/me/grants/{id}`. The preview's `requires_ask` reflects this same user+app history rule;
approval checks it again transactionally, so the preview is guidance and the server remains
authoritative if another grant is created concurrently.

### Keys, usage and statements (KEYALA-28, migration `0021_multi_key.sql`)
- **Keys.** A user keeps several named keys per provider, each with a stable `key_…` id. A grant is bound to one key of its billing vendor (`grants.key_id`; routed OpenRouter grants bind an OpenRouter key). At dispatch (`approved → sending`) the request's `key_id` and that key's `key_version` are frozen in the same statement and transaction that reads the ciphertext, so attribution and secret cannot diverge; calls that wait for approval use whatever the grant is bound to at that moment. A removed or missing key fails the call with `no_key` and refunds its reservation; nothing falls back to another key. Old requests, denied/expired calls and coupon calls have null `key_id`. Coupon calls use only their batch key and need no personal key.
- **Migration.** Existing `api_keys` rows become `keys` rows (name `{Provider} ••••{last4}`, `check.result` `unknown`) and their grants are bound by billing vendor, in one startup transaction. A grant whose user had no key then stays without one: its calls fail `no_key` until the user rebinds it with `PUT /v1/me/grants/{id}/key`. Creating a key never binds or rebinds any grant; only the migration binds, once.
- **Statement** `{id, number, status: "ready", created_at, issued_at, expires_at, period, provisional, scope, app_ids, available_app_count, apps:[{id,name,deleted}], formats, language, granularity, user_label, price_version, totals:{requests, metered, unmetered, uncertain, failed, denied, expired, known_cost_micro, known_cost_usd, computed_micro, computed_usd, fee_micro: 0, fee_usd: 0}, files:[{format, filename, content_type, bytes, sha256}]}`. `number` is `KS-YYYY-MM-NNNN` (UTC issue month, per-account sequence from a counter that survives deleting statements, never reused); it is a statement number, not an invoice number. `provisional` = the period includes an unfinished UTC day. Everything is frozen at generation (labels, rows, totals, price version); `known_cost_micro` sums only metered rows, unmetered and uncertain calls are counted and never priced, the Keyala fee is a separate USD 0 line outside the total. Text-to-speech calls priced from their input characters add `computed_micro` and, only when it is above 0, a separate PDF summary line "Computed from input characters" that is not in the total. `available_app_count` (optional addition) = how many apps were eligible in that period and scope, so the PDF can say `1/2` while naming only the selected apps. Removed keys appear as `{name} (removed)`, calls without a key as `Unknown key`.
- **CSV** (UTF-8 BOM, CRLF, RFC 4180, USD with six decimals, null cost = empty cell, text starting `= + - @`, tab or CR prefixed with `'`, deterministic order): `statement_no, period_start_utc, period_end_utc, [date_utc (day, request)], [request_id, created_at_utc, status (request)], provider, account_scope, project, key_id, key_name, key_last4, app_id, app, model, requests, metered_requests, unmetered_requests, uncertain_requests, input_tokens, output_tokens, cost_usd_calculated, cost_usd_computed_from_input, price_table, source` (`cost_usd_computed_from_input` from statements generated after vendors plan V2b; empty for token calls). The canonical CSV is always generated (the PDF prints its full SHA-256); it is stored and downloadable only when `formats` has `csv`.
- **PDF**: A4, tagged (PDF/UA-1), searchable, rendered by Typst pinned to 0.15.1 (subprocess, `KEYALA_TYPST_BIN`, fonts from `KEYALA_FONT_DIR`; Docker bundles Noto Sans CJK, SIL OFL) from a fixed template; user text is data, never markup. Localized (en, zh-Hant, ja). A bold boxed notice under the title says it is not a receipt or tax invoice; notes say amounts are Keyala's records (token usage × price table), not the provider's invoice, that the summary total and the fee (`0.00`) are rounded to cents with integer arithmetic while rows and CSV keep six decimals, and that historical amounts are as recorded, never recalculated, with the price version of earlier requests not tracked (`price_version` is the table in force at generation). The header shows `selected/available` app counts with only the selected names. The render scratch directory is private (0700) and removed on success, error or cancellation. No prompts or responses ever.
- **Storage.** Snapshot and files are sealed with the user's data key (AAD `stm|{id}|snapshot`, `stm|{id}|file|{format}`), kept 90 days (the sweeper and every start delete expired ones; expired reads as 404 at once) and removed with the account (also in `docs/ops/replay-deletions.sh`). Not in v1: monthly or single-request statements, revisions, JPY.
- **Tests.** `backend/tests/flow.rs` (KEYALA-28 block) and `backend/tests/api/keyala28.sh` (rerunnable curl requests against a local mock server). PDF tests need Typst (CI installs 0.15.1; locally they skip with a message if none is found).

### Provider usage connections (KEYALA-42, migration `0022_usage_connections.sql`)
CONTRACT CHANGE (additive). An ordinary stored key can be opted in to show what its provider says about usage. Only OpenRouter and ElevenLabs; no admin/management credential, arbitrary endpoint, background sync, widget or history series.
- **`UsageConnection`** `{id: "uc_…", key_id, vendor: openrouter|elevenlabs, key_name, key_last4, scope: "key"|"account", created_at, latest: UsageSnapshot|null}`; **`UsageSnapshot`** `{synced_at, period_start: null, period_end: string|null, unit: "usd"|"characters", used, limit, remaining: number|null, reset_at: string|null, source: "openrouter:key"|"elevenlabs:subscription", overage_limit: number|null}` (`overage_limit`: ElevenLabs `max_credit_limit_extension`; always null for OpenRouter and for snapshots synced before vendors plan V2b). Timestamps RFC3339 UTC. `null` is unknown, never 0; numbers outside 0..1e15 or non-numeric become null. A snapshot is an observation at `synced_at`, not a historical series or an invoice.
- **OpenRouter** `GET https://openrouter.ai/api/v1/key` with `Authorization: Bearer`: reads only `data.usage` (the key's cumulative USD usage, no period), `data.limit`, `data.limit_remaining` (the key's spending limit, **not** the account credit balance), and refuses `is_management_key`/`is_provisioning_key`. `scope` `key`.
- **ElevenLabs** `GET https://api.elevenlabs.io/v1/user/subscription` with `xi-api-key`: reads `character_count` (used), `character_limit`, `next_character_count_reset_unix` (→ `reset_at` = `period_end`); `remaining` = `max(limit-used, 0)` only when both are known. `scope` `account` (the whole subscription; two keys of one account show the same number, never summed). Storing an ElevenLabs key goes through `POST /v1/me/keys`; shape: 8-512 printable ASCII, not starting `sk-`; key check = the same subscription endpoint.
- **Responses.** Every response of the connection routes and `inbox-summary` (success, 204, errors, 429) carries `Cache-Control: no-store`.
- **Management keys.** OpenRouter's key endpoint reports `is_management_key`/`is_provisioning_key`; such a key is refused as an ordinary key on create, rotate (400 `invalid_key`) and marked `invalid` on re-check, as well as on sync (422 `management_key_refused`).
- **Safety.** Fixed URLs (a sync also honours the operator pause switch; key checks behave as before), no redirects, 10 s timeout, body ≤ 64 KB; no provider text, JSON or label is stored, logged or returned. Only the normalized snapshot is stored, sealed with the user's data key (AAD `usc|{connection_id}|{snapshot_id}`); `synced_at` and `key_version` are clear. The snapshot is written only if the connection exists and the key is active at the same `key_version` the call used, and is read only at the key's current version, so a disconnect, key removal or secret replacement during a sync cannot resurrect it. The 60 s gap is claimed atomically before the provider is asked, so syncs of one connection never overlap. One snapshot per connection, kept exactly **396 days** (a little over 13 months) from `synced_at` (the sweeper and reads). Removing a key deletes its connections; replacing its secret deletes the snapshot; account deletion and `docs/ops/replay-deletions.sh` remove both tables.
- **Tests.** `backend/tests/flow.rs` (KEYALA-42 block) with `KEYALA_VENDOR_MOCK=1` canned answers selected by markers in the fake key; no external call.

### Keyala For Agents (thin slice, migration `0023_agent.sql`)
CONTRACT CHANGE (additive). A local agent (Claude Code or Codex through the `keyala-agent` MCP server in `sdk/agent-mcp/`) pairs without an app
secret and submits calls through the ordinary proxy; the phone approves each one. Design and the parts not built yet:
`docs/keyala-for-agents.md`.
- **Switch.** `KEYALA_AGENTS=1` turns this on; unset = off. Off: `/v1/agent/*` is
  404 and any agent grant is refused
  (403 `agents_disabled`). Staging sets it; production does not until supporting app versions are out. The switch
  also governs requests that already exist when it is turned off (restart with `KEYALA_AGENTS` unset): the phone cannot
  approve a pending agent request (403 `agents_disabled`, it stays pending), and an agent request that is `approved` but
  not yet `sending` (startup resume, sweeper, any send) is never sent: it is denied and its reservation refunded once,
  the same path as a revoked or expired agent grant. A request already `sending` cannot be recalled. Ordinary App and
  Coupon requests are unaffected.
- **Pairing.** `POST /v1/agent/connect` creates a `kind=agent` code (`KY-` + 8 characters, 10 min) for the built-in
  app `app_local_agent` ("Local agent", no owner, no usable secret). The phone reviews it like an app connect
  (`kind`, `client_label` in the preview) and approves with a key of that vendor. Agents are never routed through
  OpenRouter and never use coupons. The agent claims the token once with `connect_secret`, then shows the binding
  from `GET /v1/agent/grant`.
- **Grant.** Pairs at `ask`, like a first app connection; approving a call or `PATCH` can then set `count` or `budget`
  with the app rules ("next N calls" counts the approved one), never `trust` (400 `trust_not_allowed`). `expires_at`
  is 24 h after the pairing approval and no policy moves it. Unlike an app grant, where an expired policy only means "ask again", an agent grant really ends:
  proxy and `/v1/agent/*` answer 403 `grant_expired` (or 403 `grant_revoked` after a revoke), and a call
  approved after the expiry is not sent (`denied`, reservation refunded), checked in the statement that claims the send.
- **Calls.** Vendors `openai`, `openrouter`, `gemini` (OpenAI chat-completions shape) and `xai` (Responses API, § xAI Grok). Fixed limits, checked before
  anything is stored and also for auto-approved calls: `Idempotency-Key` required (400 `idempotency_key_required`), request JSON ≤ 32 KB after
  normalization (400 `input_too_large`), estimate ≤ US$0.50 (400 `cost_over_limit`), 20 calls per grant per 10 min
  (429 `rate_limited`, repeats included), at most 3 `pending` per grant (429 `too_many_pending`). An agent grant
  never takes `KEYALA_PRICES_VERIFIED=1`: an unverified model is 400 `model_not_priced` except in mock mode.
- **Gemini.** Upstream `POST https://generativelanguage.googleapis.com/v1beta/openai/chat/completions` with
  `Authorization: Bearer`; key check `GET …/v1beta/openai/models`. Keys: 8-512 printable ASCII, not another vendor's
  (`sk-`, `sk_`); no prefix is assumed. Body keys allowed: `model, messages, max_tokens, temperature, top_p, stop,
  seed`; roles `user, assistant, system`; message keys `role, content` (text only). Models `gemini-3.5-flash-lite`
  ($0.30 / $2.50 per 1M) and `gemini-3.6-flash` ($1.50 / $7.50, its 2027 price), output cap and default 8192
  (thinking included). Gate G1 passed for both on 2026-12-13: `max_tokens` caps thinking plus output, but
  `gemini-3.6-flash` leaves thinking out of `usage.completion_tokens`, so the actual cost of a Gemini call bills output
  as `max(completion_tokens, total_tokens - prompt_tokens)`. App grants use the same rules (vendors plan V1).
- **Not in this slice** (see the design): key-version binding (`409 key_changed`), push throttling, `sending_at`
  sweeper, streamed 1 MB response cap, `estimate_log`, `price_version` on requests, counters
  and the other Logs Phase 1 fields, app UI for agent grants.
- **Muse connector.** `sdk/muse/` is a second client of these same routes (KEYALA-56), no API change. The user pairs on
  their own computer and stores the grant token in Muse's Secure Credentials Store, so Meta's cloud holds it until the
  grant ends. Tests: `sdk/muse/test_keyala.py`, with a mock vendor. Run inside Muse on 2026-12-24
  (approve, deny, pending then `get`, token replacement, pairing again after a
  revoke); the 24-hour expiry itself is tested on the local server only.
- **Tests.** `backend/tests/flow.rs` (Keyala For Agents block), mock vendor only.

### Extended Access (KEYALA-67, migration `0030_extended_access.sql`)
CONTRACT CHANGE (additive). An account may opt in to longer approval waits and, per agent pairing, a longer agent
connection. Spec of record: Notion KEYALA-64. Dev only; not a 1.0 gate. The server is the only authority for values,
deadlines and permissions.
- **Switch and capability.** `KEYALA_EXTENDED_ACCESS=1`, honoured only when `KEYALA_PUBLIC_URL` is staging or a local
  address (production is always off). Off: `/v1/me/extended-access*` is 404, every new request waits 600 s, a pairing
  with `connection_secs` other than 86400 is 400 `extended_access_unavailable`, an existing long agent grant is refused
  (403 `extended_access_disabled`, and an approved-unsent call of it is denied at the send claim), and at startup
  pending requests created with a longer wait are clamped to `created_at + 600 s`. **Clients show any entry point only
  when `GET /v1/me/extended-access` answers 200 with `capability: "extended_access_v1"`**; 404, any other answer, an
  old server or no network = hidden.
- **`GET /v1/me/extended-access`** (app or web session) →
  `{capability, server_time, enabled, wait_secs, revision, wait_options: [600,1800,3600,86400],
  connection_options: [86400,604800,1209600,2592000], defaults: {wait_secs: 600, connection_secs: 86400},
  affected_on_disable: {connections: [{grant_id, client_label, expires_at}], requests: [{request_id, app_name,
  client_label, created_at, expires_at}]}}`. `revision` is an opaque string that changes on every change; send it back
  with every change. `server_time` lets a client run its countdown from server time (sample it with a monotonic clock).
  Defaults: off, 600 s. Account-level, kept across devices.
- **`POST /v1/me/extended-access/challenge`** (app session) `{op, value?, code?, revision}` →
  `{challenge_id, expires_at, op, value, revision}`. Only for changes that lengthen a deadline: `enable` (while off),
  `wait` with a value longer than now, `pair` with `value` > 86400 and `code` = the agent connect code. 5 minutes,
  single use, bound to the account, **the session that asked** (another phone or a session from before a device change
  cannot use it), the op, the value, the code and the revision. 409 `extended_access_stale` if the revision is old;
  400 `invalid_request` if no proof is needed or allowed for that change now; 10 per 10 minutes.
- **`POST /v1/me/extended-access`** (app session) `{op: enable|disable|wait, value?, revision, challenge_id?, ...proof}`
  → the GET object plus `revoked_connections`, `cancelled_requests`. `enable` and a longer `wait` need `challenge_id`
  plus a fresh owner proof in the same body (the fields of account deletion: `passkey` assertion — user verification
  required — or an Apple/Google `id_token` at most 5 minutes old, or the operator `password`; `email` on dev servers).
  The challenge is deleted by the first attempt that names it, whatever the outcome. `disable` and a shorter `wait`
  need only the revision (no added friction). Errors: 401 `proof_required` / `challenge_invalid` / `reauth_failed`,
  409 `extended_access_stale` (revision or state changed: reload, never retry blindly), 400 `invalid_request` for
  unknown ops or values. `enable` only unlocks the options (wait stays as it was, 600 s from off). A new `wait` applies
  only to requests created afterwards.
- **Disable is atomic.** One transaction: off, wait 600 s, revision +1; every agent grant with `connection_secs` >
  86400 revoked (`revoked_source` `extended_access_off`); every pending request created with a wait > 600 s and every
  pending or approved-unsent request of those grants denied (`decided_source` `extended_access_off`, reservations
  refunded). Ordinary grants and 24 h agent grants stay. A request already `sending` cannot be recalled.
- **Request deadline.** A new request's `expires_at` = creation + the account's wait (600 s when off for the server or
  the account, always 600 s for coupon calls), never later than the agent connection's end or the coupon's
  `expires_at`. Approving checks `expires_at` > server time in the deciding statement; the sweeper expires it after.
  Requests (user and developer JSON) now carry `expires_at` and `wait_secs`; the developer `202` body,
  `GET /v1/requests/{id}` and `GET /v1/agent/requests?idempotency_key=` carry `expires_at`. Pairing codes stay 10
  minutes; login, push, vendor and stall timeouts are unchanged.
- **Long agent connection.** `POST /v1/me/connect/{code}/approve` on an agent code takes `connection_secs` (one of
  `connection_options`, default 86400). Longer needs Extended Access on, `revision`, `challenge_id` (op `pair`, this
  code, this value) and a fresh proof in the same body; the revision and `enabled` are re-checked under the write lock
  of the approval (409 `extended_access_stale`). The grant's `expires_at` is approval + `connection_secs` (grant JSON
  has `connection_secs`, null = 24 h). It never auto-approves: policy stays `ask` (400 `ask_only` on approve-with-policy
  or `PATCH`) and a stored count/budget is ignored. Existing connections never lengthen; a longer one needs a new
  pairing. The 3-pending, rate and per-call limits are unchanged.
- **Recovery.** Keep the `request_id` (or the `Idempotency-Key`) and look it up later instead of holding the HTTP
  connection or resubmitting: `GET /v1/requests/{id}` with the grant token, or for agents `GET /v1/agent/requests?
  idempotency_key=`. A repeat POST with the same key returns the same request, never a second one. `sdk/web/README.md`
  and `keyala-agent` (`keyala_get`, which now reports `expires_at` while pending) document this.
- **Audit.** `users.ext_updated_at` / `ext_updated_audit_id` (session audit id); grants and requests use the existing
  `revoked_*` / `decided_*` fields. No prompt, proof or credential is stored.
- **Tests.** `backend/tests/flow.rs` (Extended Access block): off by default, consent and bound one-time proof
  (wrong proof, other session, other account, other value, stale revision), shortening without proof, request
  deadlines and caps, ask-only long connection, atomic disable, disable-vs-approve and revoke-vs-approve races,
  deadline boundary on server time, recovery by id without a second request, restart with the switch on and off.

### Staging sample account (`KEYALA_MOCK_LOGIN`, migrations `0025_mock_transport.sql`, `0028_mock_fixtures.sql`)
CONTRACT CHANGE (additive; inert unless configured). One account that is always there lets a phone or tester see
history, usage, key, coupon and Plaza screens without a real key. It is a separate account, not a mode of any real one.
Staging now keeps its database on a persistent disk, so the account's data is created once and kept (below).
- **Config.** `KEYALA_MOCK_LOGIN=username:sha256hex(password)` (same format and checks as `KEYALA_PASSWORD_LOGIN`; a
  different username). Accepted only when `KEYALA_PUBLIC_URL` is `https://staging.keyala.io` (no port) or a local
  address (`localhost`, `127.0.0.1`, `[::1]`). Anything else, production `https://app.keyala.io` included, makes the
  server refuse to start; a `Config` built by hand for another host seeds nothing and signs nobody in. Only staging
  declares it (`render.yaml`, `sync: false`); production does not. Unset = nothing happens.
- **Sign-in.** `POST /v1/auth/password {username, password}` (unchanged shape, same limits and constant-time compare) now
  also accepts this pair and answers an app-scoped session for `{username}@mock.invalid` with
  `user.auth_provider: "mock"` (`GET /v1/me` reports `auth_provider: "mock"`). The identity is its own: never an
  Apple, Google, operator or dev-login account, and never an operator, reviewer or Plaza identity (it has no stable id,
  so listing it in `KEYALA_OPERATORS` / `KEYALA_PLAZA_REVIEWERS` grants nothing). The configured username appears in no
  public status and no log line.
- **Transport.** `users.transport` is `live` (default, every existing account) or `mock`. It is written once, when the
  row is created, by the startup seed only; a trigger refuses every later change and no endpoint writes it. For a `mock`
  account these are answered by the built-in mock and never reach a provider: key checks (`POST /v1/me/keys`, `PUT
  .../secret`, `POST .../check`, and the upload of a key enrollment claimed by it), usage sync, the OpenRouter OAuth
  consent page and code exchange, proxy dispatch, and the pricing/release gates that follow the transport (a `gated`
  model is allowed because the call is mocked). The global `KEYALA_VENDOR_MOCK` still fakes everything; otherwise every
  other account keeps the real transport. The stored column, not the env var, decides: unsetting `KEYALA_MOCK_LOGIN`
  later closes the sign-in but leaves the account mock.
- **Restrictions.** A `mock` account cannot issue a coupon (`POST /v1/me/apps/{id}/coupons` answers `403
  mock_account_restricted`). Coupon money never crosses transports. `coupon_batches.funding` is `live` (default: every batch
  an app owner creates) or `mock` (a sample batch only the seed writes, with a fake key and a fake budget); it is fixed
  when the row is created (trigger), so it does not depend on the issuer, who may delete the account. A claim (`POST
  /v1/me/coupons/{code}/claim`, a sponsored connect approval), the coupon preview, `check_use` at call time and the claim
  of a send all require `funding` to equal the claimant's `users.transport`. A live account asking about a `mock` batch
  gets `404 coupon_not_found` (it does not exist for it); a `mock` account on a `live` batch gets `403
  mock_account_restricted`. A refused claim rolls its reservation back, so no balance, ledger row or coupon changes. The
  account never receives email (its `.invalid` address is never a recipient) and the seed sends no push.
- **Sample data, versioned.** `users.mock_fixtures` is the version of the data an account holds. At start, an account
  below `FIXTURE_VERSION` (2) gets what it lacks in ONE transaction with `INSERT OR IGNORE` and no delete, then the marker
  is raised; at the current version a start does nothing. A new account gets everything; an account that holds the
  original data (version 0, rebuilt on every start until now) gets v2 beside it, keeping every row, edit, key or request
  added since (a row of the original set that was deleted is added back by that one upgrade). Later starts never reset it
  and the account is never rebuilt: delete it (`POST /v1/me/delete`, confirmed with its login password) and sign in again
  for a fresh copy. Nothing in an account is ever deleted by the seed, and no other account is read or written.
  - v1 (ids carry the username): three `[Mock]` keys (OpenAI, OpenRouter, ElevenLabs, fake key text), three `[Mock]` apps
    with an `ask`, a `count` (5 left) and a revoked grant (no app secret, no grant token), 36 history requests (newest
    about a minute old, oldest about 28 days: `completed`, some with usage unknown or zero, `denied`, `failed`,
    `uncertain`, `expired`; costs from the server's own price table), ONE `pending` `ask` request (`[Mock] Please approve
    this sample request`, open for an hour from the first start, then `expired` for good), and two usage connections.
  - v2 (ids carry a hash of the username and the account id, so a recreated account gets new ids and what the old one left
    stays: orphaned batches, its unlisted apps, other accounts' coupons and grants): three `[Mock]` apps owned by the
    account, approved for Plaza (`[Mock] Resume Tailor`, `[Mock] Flashcards`, `[Mock] Daily Reflection`; homepage
    `https://keyala.io/examples/{resume-tailor|flashcards|daily-reflection}/?server=staging&app=<app id>`, registered
    `allowed_origins` `https://keyala.io` and `https://iamjoseph331.github.io`, so a page can `POST /v1/connect` with
    `app_id` from those origins and no secret). Note: the published examples read `app` only on localhost today, so off
    localhost they connect their own app id until they honour it for `server=staging`. Four `funding = mock` batches of $0.25
    coupons, codes `KC-` + 22 characters derived from the scope (shown to the account as issuer in
    `GET /v1/me/apps/{id}/coupons`): `open` (unclaimed, claimable), `live` (claimed, active, two settled calls and one
    pending coupon request to approve; approval holds, the mock answers, the estimate settles), `lapsed` (expired,
    closed, balance returned) and `pulled` (batch revoked, key wiped). Batch totals obey total = free + coupon
    remaining/held + spent, with matching ledger rows. Listings stay only while `KEYALA_PLAZA_ENABLED` is on (the public
    list is 404 otherwise); production seeds nothing. No `approved` or `sending` request is written, and the seed
    notifies no one.
- **Fail closed.** `mock_transport` of an account that is not in the table is an error, never "live" (the global
  `KEYALA_VENDOR_MOCK` still answers true).
- **Not covered.** The sample apps have no secret, so a new request from a server app needs a real test app (a browser page
  connects by origin as above); push tokens a tester registers from their own phone work as for any account.
- **Tests.** `backend/tests/mock_account.rs`: every outbound request of the server is sent to a local trap
  (`HTTPS_PROXY`) and counted, with an ordinary account on the same server as the control.

## Milestones
- **M0** plan + contract (this file) — both agents ACK.
- **M1 backend core** — dev login, keys, grants, requests, proxy with hold/poll, mock vendor,
  SSE. `cargo test` covers the policy + approval path end to end.
- **M2 iOS core** — dev login, add key, live pending list, approve sheet (payload + est. cost +
  4 scopes), history + detail (payload/response), grants list with revoke.
- **M3 connect pairing** — QR / universal link + code entry; `sdk/` example app ("Chat with your
  own key") demonstrating the full loop.
- **M4 real-world** — Sign in with Apple, APNs (owner has a paid Apple Developer account),
  Dockerfile + repo-root `render.yaml`: free-plan `masterkey-prod` (branch `main`) and
  `masterkey-staging` (branch `staging`), real vendors, deploy after CI passes. No disk on free plan:
  data resets on every deploy/restart.
- **M5 launch page** — `site/` with hero, 30-s demo video (simulator recording of the example
  app + phone approval side by side), quickstart, trust model. README mirrors it.

## Open questions (owner)
Answered 2026-11-14: paid Apple Developer account = yes; login = Sign in with Apple + dev
login (Google later; 2026-11-24, KEYALA-9: Google = its own new account, no binding/merging with Apple; passkeys for fast sign-in and Android readiness); hosting = local + Docker, owner deploys to Render; ownership split approved.
