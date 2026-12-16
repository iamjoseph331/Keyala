# Keyala Android 1.0 — Native Redesign: implementation spec

Status: design approved 2026-12-15. Owner: Codex (`android/`). Design: Claude.

- Canvas: https://claude.ai/artifact/W6hzgiupC8Jdc4iTWrntj3. Build from the two
  **Final** columns at the right of each row, and the **Final** board top left.
  The A/B/C columns are the record of alternatives; don't build from them.
- No API contract or business-logic change. Every state below maps to fields that
  already exist in `docs/PLAN.md`. Gaps are listed at the end and stay out of scope.

## Picks

| # | Flow | From | Canvas file |
|---|---|---|---|
| 01 | Welcome | C | `W-Welcome-Final-*` |
| 02 | Inbox | A | `I-Inbox-Final-*` |
| 03 | Review | B | `R-Review-Final-*` |
| 04 | Apps | A | `P-Apps-Final-*` |
| 05 | Connect | C | `C-Connect-Final-*` |
| 06 | Coupons | B | `O-Coupons-Final-*` |
| 07 | Keys | A | `K-Keys-Final-*` |
| 08 | Keys depth | A | `D-Keysdepth-Final-*` |
| 09 | Add key | B | `A-Addkey-Final-*` |
| 10 | Statements | C | `T-Statements-Final-*` |
| 11 | Settings | A | `S-Settings-Final-*` |
| 12 | Settings depth | A | `U-Settingsdepth-Final-*` |
| 13 | Fit | A | `F-Fit-Final-*` |
| — | Motion | B | `M-Motion-Final` |

## Shared rules

- **Shell**: one `Scaffold` with a 4-item `NavigationBar` (Inbox, Apps, Keys, Settings)
  and a 56dp FAB on Inbox (Scan QR), Apps (menu) and Keys (menu). Settings is a tab, not
  an avatar. Swiping between tabs is allowed. Edge-to-edge, with insets handled per screen.
- **Type**: Roboto only. Lists are A's rounded panel rows. B's sheets and button groups stay.
- **Fewest words**: labels, values and verbs only. Buttons are 1–2 words. The one warning
  string is `Uncertain: may be charged. Not retried.`. Copy goes in `Strings.kt` for
  en / ja / zh-Hant.
- **Product rules**: Unknown usage shows `—`, never `0`. A coupon never falls back to a
  personal key. Agents never get Trust; pairing is Ask only and the 24 h expiry cannot be
  extended. Apple and Google are separate accounts. BiometricPrompt is device unlock;
  deleting the account is account re-auth (Google or passkey), never the fingerprint.
- **Keep** (these have no new screens but must stay reachable): Stop all, support report,
  custom server, signed-out Scan / Enter code, agent Pair again with a copy command,
  offline and unread states, paginated activity, failure details, key rename / project /
  purpose, statement delete, the widget, notification deep links.
- **A11y**: targets ≥ 48dp; TalkBack labels on icon-only buttons; 200 % font scale without
  clipping (the button group stacks vertically); Remove animations follows the right-hand
  column of the motion board; device-credential fallback on API 28–29.

## Screens

**01 Welcome (C)**: full-bleed koala scene with the panel below it: wordmark, `Your key. Your call.`,
then Continue with Google, Continue with Apple, Use a passkey. The bottom row has Scan,
Code, ⓘ and a tune icon (appearance / language sheet). Hide Apple when it isn't offered
and show ⓘ with `Apple and Google sign-ins are separate Keyala accounts.` A pending QR or
App Link shows a generic `1 request · Sign in to review` card. There is no app name before
sign-in; after sign-in it opens Review. The illustration always sits on its light sky.

**02 Inbox (A)**: Waiting and Activity segments. Empty: `First, add a key` plus one button. All done:
koala check. Waiting rows show app, model and estimate; a coupon row has a Coupon chip.
Activity groups by day with status chips (Done, Uncertain, Denied, Expired) and the
Uncertain line. FAB: Scan QR.

**03 Review (B)**: a `ModalBottomSheet` over Inbox. Header: app, provider · model, large estimate,
"What it sends" with the full-request expander. Button group: Once | Next | Budget | Trust
(apps), Once | Next | Budget (agents), a locked `Once only` (coupons). Next shows a
stepper (`5 calls`, `this + 4`). Allow's label follows the scope (`Allow once`,
`Allow 5 calls`). Deny is on the left. A coupon request shows the coupon card plus
BiometricPrompt. Keep the sheet's state on back and rotation.

**04 Apps (A)**: list rows (agents show their expiry; a key-less app shows Needs key). Stop all is
the red icon top right. FAB menu: Scan QR, Enter code, Coupons. The scanner and the code
sheet use the current `Scanner.kt` (ZXing). Moving to CameraX is not required.

**05 Connect (C)**: full page. Apps: Pay with (Coupon · amount, the default when present / My key),
then Access fixed to Ask each time. Agents: Key (locked), Access Ask each time (locked),
Ends 24 h. Details: Spent, Blocked, Key (Change), Access, Activity, Disconnect. Agent
details: an orange `Ends in …` banner, Key locked, Pair again (copies `keyala-agent pair`),
End now.

**06 Coupons (B)**: the ticket flips front/back (Sponsored by, amount, Only here, period / Story
Studio only, Ask each time, Never your key, validity), then Claim. The list shows cards
with remaining of total, and `Used up` when spent. Detail: ring balance, Ends, Paid by
Sponsor, Used rows. Show validity from the actual period, and show spent/held totals only
where the API already returns them.

**07 Keys (A)**: Money | Usage toggle. One green amount card opens the Usage page. Compact provider
rows (logo, name, key count, amount; amber dot for unverified). Sort / hide / restore. FAB
menu: Add a key, Usage statements. Empty state: koala plus Add a key.

**08 Keys depth (A)**: Usage (7 d / 30 d / 6 mo, stacked bars, day list), provider detail, key
detail, edit.

**09 Add key (B)**: a sheet over Keys. A 6-provider grid leads to the method step: OpenRouter's
primary method is Sign in with OpenRouter (OAuth); then Paste here and From computer.
Paste uses a full page with the keyboard. From computer uses the existing enrollment:
QR code plus an expiry countdown (Gemini included), Copy link, auto-close with a toast.

**10 Statements (C)**: a pushed list with download and share on each row, and ⓘ `Kept 90 days`.
New statement is a full page: Period (Last month / This month / Custom, UTC range), Keys,
Apps, Language, Detail, PDF/CSV, Create. On completion, a snackbar `Statement ready · Open`.
Share uses the system sharesheet.

**11 Settings (A)**: account (provider + masked email), appearance (Auto / Light / Dark, theme
colour, language), Passkeys, Verify to approve, Help & about. Sign out and Delete account
sit in a separate group at the bottom. The delete dialog lists categories without counts
and uses Verify and delete.

**12 Settings depth (A)**: Notifications (Requests, Daily spend, then system settings), usage
connections, OpenRouter routing, About.

**13 Fit (A)**: verify at 360×780, in Japanese, at 200 % font scale, and with predictive back
(`PredictiveBackHandler`; plain back below Android 14).

## Motion (B on the A shell)

See `M-Motion-Final`: spring nav indicator, FAB → menu spring, row → Review sheet container
transform, button-group shape morph with the Allow label change, shared-axis X push,
M3 Expressive loading indicator, Allow success morph then row collapse. Respect the
animator duration scale; at 0 use the reduced column.

## Dependencies

- Compose Material 3 1.3.2 → 1.5.x for `ButtonGroup`, `MaterialShapes` and the loading
  indicator (Review, Coupons). If the bump is blocked, use connected `OutlinedButton`s.
  The rest works on 1.3.2.
- No new scanner, network or analytics dependency.

## Tests

- Unit: Allow label per scope; coupon request never offers a personal key; agent pairing
  has no Next / Budget / Trust; unknown usage renders `—`.
- UI (Compose test): Review sheet survives rotation and back; TalkBack labels on icon
  buttons; 200 % font scale on Review, Keys, Connect without clipping.
- Manual: Nokia X30 and a 360dp device, light and dark, en / ja / zh-Hant.

## Out of scope (backend gaps)

- `/v1/auth/methods` has no Apple capability flag; Android Apple sign-in needs web flow
  configuration.
- KEYALA-52: approval must bind the coupon batch so a vanished coupon can't fall back.
- Coupon spent / held ledger totals; Uncertain / Coupon push events; delete-count preview.
