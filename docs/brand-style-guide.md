# Keyala brand style guide

For anyone (or any tool) making Keyala videos, images and pages.
Source of truth for the look: keyala.io (homepage design "warm receipt", November 2026).

---

## 1. What Keyala is, in one breath

**Use AI apps with your own key. Pay only for what you use.**

AI apps ask Keyala. Keyala asks you on your iPhone, showing the exact prompt and the price.
You say yes, the call runs on your own OpenAI, Anthropic or OpenRouter key, and you get a receipt.
The app never sees your key.

- **For users:** no subscription per app; every call has a receipt; you set the limits.
- **For developers:** launch an AI app without carrying everyone's token bill; change one line (the base URL).
- **Status:** free beta, open source, iPhone app in TestFlight. An experimental personal project.

### The three roles (use this structure in any explainer)

| Role | One line |
|---|---|
| **The builder** makes the app | One line of code to connect. No keys to guard, no token bill. |
| **Keyala** asks you first | Shows the request and its price, waits for your yes, keeps the receipt. |
| **You** decide and pay | Approve on your iPhone. Your provider bills only the calls you allowed. |

---

## 2. Personality

Friendly, honest, calm, quietly energetic. A trustworthy local shop, not a fintech or crypto product.

| We are | We are not |
|---|---|
| Warm, plain-spoken, a little playful | Corporate, cold, "enterprise" |
| Honest about limits and prices | Hype, urgency, "10x", fake scarcity |
| Light, airy, natural (sage, leaves) | Dark, neon, glowing grids, hacker terminals |
| Grown-up friendly | Childish, meme-y, startup-pitch loud |
| Clear about money: who pays, how much | Vague about cost, "free" without the fine print |

**Core idea:** fairness. Fair for people who use AI apps, fair for people who build them.

---

## 3. Voice and copy

- Short sentences. Everyday words. Second person ("you", "your key").
- Say what happens, in order: *the app asks → you see it → you decide → you get a receipt.*
- Be exact about money: "Your provider bills you at their price. Keyala adds no markup during the beta."
- Never invent numbers (users, savings, uptime). Example data must be labelled **"example"**.
- Don't promise roadmap items. Coupons and creator rewards are "exploring", not features.

**Approved lines**

- Use AI apps. Pay only for what you use.
- Per call, not per month.
- Every AI call comes with a receipt.
- The app never sees your key.
- Who pays? Whoever uses it.
- Fair for people who use it. Fair for people who build it.
- Launch without a token bill.
- Join the beta TestFlight today.

**Translations used on the site**

| English | 繁體中文 | 日本語 |
|---|---|---|
| Use AI apps. Pay only for what you use. | 使用 AI 應用，用多少付多少。 | AIアプリを、使った分だけ。 |
| Per call, not per month | 按次計費，不是按月 | 月額ではなく、1回ごと |
| Join the beta TestFlight today | 立即加入 TestFlight 測試 | 今すぐTestFlightベータに参加 |
| Fair for people who use it. Fair for people who build it. | 對使用的人公平，對開發的人也公平。 | 使う人にも、作る人にも、フェアに。 |

**Avoid:** "revolutionary", "unlock", "supercharge", "game-changer", "secure your crypto", "earn", "passive income", any wording that sounds like we want users' money.

---

## 4. Colour

Light only. Never place the koala on a dark background.

| Token | Hex | Use |
|---|---|---|
| Sage paper | `#F1F5EE` | Main background |
| White card | `#FFFFFF` | Cards, receipts, phone screens |
| Leaf green | `#245E3E` | Primary buttons, headlines accents, the "Keyala" role |
| Koala green | `#3D7A57` | Logo tile, icon backgrounds |
| Soft green | `#E4EFE0` | Chips, light panels, success states |
| Ink | `#1D2B22` | Text |
| Muted ink | `#4F5F54` | Secondary text |
| Sunny cream | `#FBEFD5` | Notes, "good to know", the builder role |
| Warm amber | `#E8961F` | Small accents, the secondary beta button |
| Gentle red | `#A8553C` | Only for "×", deny, revoke |
| Line | `#E2E9DF` | Dividers, dashed receipt lines |

Ratio guide: ~70% sage/white, ~20% green, ~10% cream/amber. No gradients washes, no neon, no glow.

---

## 5. Typography

| Role | Font | Notes |
|---|---|---|
| Headlines | **Fraunces** (600–700) | Soft serif. Tight letter-spacing (−2%). Sentence case. |
| Body, UI, buttons | **Figtree** (400–800) | Friendly geometric sans. |
| Numbers on receipts, code | Monospace (SF Mono / IBM Plex Mono) | Prices, model names, `base_url`. |
| Chinese / Japanese | System sans (PingFang TC, Hiragino Sans, Noto Sans CJK) | Keep the same weights. |

Both fonts are free (SIL Open Font License). Headlines large and confident; body text never below 16 px on screen.

---

## 6. The koala

The mascot is a friendly koala face: white head, sage inner ears, round dark nose, small dark eyes.
The app icon puts it on a rounded koala-green (`#3D7A57`) tile.

- **Personality:** calm host and gatekeeper. Kind, attentive, never mischievous or sneaky.
- **Good poses:** peeking over the top of a receipt; sitting on a paper plane (the beta button); in the centre of the three roles, between builder and user.
- **Do:** keep it on light backgrounds; leave space around it; small blush cheeks are fine.
- **Don't:** dark backgrounds, sunglasses, money bags, coins, crypto symbols, aggressive or sly expressions, realistic fur.

Files: `site/brand/koala.svg` (logo tile), `site/keyala-koala.svg`.

---

## 7. Signature motifs

1. **The receipt.** White card, rounded corners, dashed dividers, monospace rows:
   App · Approved by: you, 12:38 · Key shared with app: never · **You paid $0.0169** · Keyala fee $0.00.
   Always marked "example". This is the hero image of the brand.
2. **The approval card.** App name, estimated cost, the exact prompt in a soft box, two pill buttons: Deny (outline) and Allow (leaf green).
3. **Three roles in a row.** Three circles joined by a dashed line: builder (cream, code icon) → Keyala (green, koala) → you (soft green, phone icon).
4. **Two-way comparison.** Left: grey card, "A subscription per app", red ×. Right: green card, "Your key, billed per call", amber ✓.
5. **Koala on a paper plane.** The beta call to action: "Join the beta TestFlight today".

Shapes: big rounded corners (22–40 px), pill buttons, soft shadows, plenty of white space.

---

## 8. Motion (for video)

- **Tempo:** calm and warm, with light bounce. Think 0.4–0.6 s eases, ease-out. No glitch, no fast cuts, no shaking.
- **Signature moves:**
  - Receipt rows appear one by one, then the total "lands" with a small settle.
  - The koala bobs gently (a few px) while peeking.
  - The paper plane drifts and tilts slightly.
  - The dashed line between the three roles draws left to right.
  - A phone buzzes softly; the approval card slides up; a finger taps **Allow**; a receipt prints.
- **Transitions:** soft slide or fade on sage. Cards lift slightly on entry.
- **Music:** light acoustic or soft electronic, optimistic, unhurried. No epic trailer drums, no dark synths.
- **Voice-over:** warm, conversational, mid-pace; feels like a helpful friend explaining.

### Suggested 30-second story

| Time | Scene | On-screen text |
|---|---|---|
| 0–4 s | A person tries a new AI app; a "subscribe monthly" wall appears and fades | Another subscription? |
| 4–9 s | Their iPhone buzzes: the approval card with prompt and "$0.002" | You see the prompt and the price first. |
| 9–14 s | Tap Allow; the answer appears in the app | One tap. It runs on your own key. |
| 14–19 s | A receipt prints, the koala peeks over it | Every AI call comes with a receipt. |
| 19–24 s | Three roles: builder → Keyala → you | Who pays? Whoever uses it. |
| 24–30 s | Logo, line, koala on paper plane | Keyala. Pay only for what you use. · Join the beta TestFlight today |

---

## 9. Facts that must stay true

- Keyala is free during the beta and adds no markup. Model usage is billed by the user's provider at the provider's price.
- Providers today: OpenAI, Anthropic, OpenRouter. Text requests only.
- Approval happens on iPhone (TestFlight beta). The web console can view history and revoke apps, but never approve calls.
- Spending modes: ask each time, next N calls, up to a budget, trust (with a daily alert).
- Keys are encrypted; only the last 4 characters are ever shown; apps and developers never receive them.
- Prompts and responses are encrypted per user and deleted after 30 days; costs stay.
- Honest limit: the Keyala server decrypts the key to forward calls the user approved, so users trust its operator. The code is open source and self-hostable.
- Do not show real API keys, real emails or real user data. Use "you@example.com" and fictional apps (e.g. "Paperplane", "Interview Prepper").

---

## 10. Quick checklist

- [ ] Light sage/white background, koala never on dark
- [ ] Fraunces headlines, Figtree body
- [ ] The receipt or the approval card appears at least once
- [ ] Money is explained honestly; example data is labelled
- [ ] No hype words, no crypto or "earn" imagery
- [ ] Ends with: **Use AI apps. Pay only for what you use.** and **Join the beta TestFlight today**

Website: https://keyala.io · Contact: support@keyala.io
