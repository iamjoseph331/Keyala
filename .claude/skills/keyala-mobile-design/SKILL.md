---
name: keyala-mobile-design
description: Design Keyala iOS/Android screens the way KEYALA-28 (R6) and KFA were designed — a claude.ai Design canvas of 390×844 R6 phone mockups (three final-quality variants A/B/C, each in dark and light) with zh-Hant captions, Joseph and Codex review rounds, then a Notion design overview and a spec for Codex. Use when asked to design, redesign or mock up Keyala mobile UI ("設計手機版UI", "畫畫面", "UI 提案").
---

# Keyala mobile design

How Keyala mobile UI gets designed. KEYALA-28 went through six rounds this way, and KFA
(Keyala For Agents) was its first reuse. Claude designs; Codex builds iOS and Android
(`ios/`, `android/` are Codex's paths, so never edit them here).

## 1. Gather (read, don't guess)

- **Spec**: the feature's section in `docs/` (e.g. `docs/keyala-for-agents.md` §15.1) and the
  API in `docs/PLAN.md`. Every screen state must map to a real API field or error code.
- **Real UI copy**: grep the current views so mockups reuse existing strings and components:
  `grep -ohE '(Text|Button|Label|Section)\("[^"]{3,90}"' ios/Keyala/Views.swift | sort -u`.
  Read the view you extend (e.g. `RequestDetailView`, `ApprovalPolicyView`, `GrantDetailView`).
- **Current look**: the KEYALA-28 canvas https://claude.ai/artifact/NQJAK9FB2CMRffXiZnkrMW
  (`project/R6*.dc.html`) and the Notion page "KEYALA-28 設計總覽" (Docs & Decisions,
  id 42ee6f0d-269a-8147-9ff7-dac4d0002cd9) for its shared text rules.
- No Design System artifact exists; the R6 tokens live in `scripts/mockup.py`.

## 2. Decide the shape of round 1

- **Always three variants, A/B/C, each one designed to ship.** No sketches, no straw men:
  every variant gets the full flow set (same flows, same four steps), real copy, all states,
  and must satisfy every spec rule on its own. Joseph picks or mixes. (KFA, 2026-12-12:
  Joseph asked for this "以讓他成為最終定案的気合い" so he can choose with confidence.)
- Make them differ in a real structural choice, not in colours. KFA's split, for reference
  (Joseph chose A on 2026-12-12; B and C stay on the canvas as the record):
  A = reuse existing pages and sheets (fewest new screens); B = a dedicated place for the new
  thing with status drawn on cards and the choice made inline; C = a different mental model
  (e.g. a time-boxed "session" pinned in Inbox, a stepped flow, a split button with a menu).
- For an extension of existing screens, A is the reuse design. Say in each caption what is
  reused and what changes.
- **Every design is complete only with both modes.** Each dark artboard has a light twin and
  vice versa (KFA: 3 variants × 3 flows × 2 modes = 18 artboards).

## 3. Build the canvas

- One claude.ai **Design** canvas per feature (artifact type "Design", slug
  `bcd2878f-a88d-4094-a616-8e39d8a5fd8a`), titled like "KFA 手機版 UI". Follow the type's
  SKILL.md: canvas.json first with Main.dc.html, then one artboard per send.
- One artboard per flow, 1764×1220: eyebrow (`KFA · 配對`), a one-line zh-Hant headline that
  states the decision, a lead line, then a row of four 390-wide columns. Each column is a
  phone (or a terminal/desktop panel when part of the flow happens on a computer) with a
  step tag (①②③④ or Before/After) and a 2–4 line zh-Hant caption: what is shown, which API
  rule it reflects, what was removed.
- App UI copy stays English (the app ships en/ja/zh-Hant from one layout); captions zh-Hant.
- **Generator**: copy `scripts/mockup.py` to the scratchpad, keep the helpers (tokens,
  `phone`, `tab_screen`, `nav_sheet`, `push_page`, `bottom_sheet`, `card`, `kv`, `radio`,
  `btn`, `split_btn`, `menu`, `seg`, `bar`, `ring`, `stat`, `badge`, `app_row`, `board`,
  `column`) and replace the board sections with the new flows. Each board is a tuple
  `(title, eyebrow, h1, lead, [(screen, step, title, caption) ×4])`; list them in `VARIANTS`.
  Run `python3 -I mockup.py <dir>`; it writes every board in dark and light plus
  `project/canvas.json` (grid: rows = flows, columns = A夜 A日 · B夜 B日 · C夜 C日).
- **Light mode**: write phones in the dark tokens only. `to_light()` swaps them through the
  `LIGHT` map, whose values are the real light tokens from `ios/Keyala/KeyalaApp.swift`
  (`adaptive(dark:light:)`). Any new dark colour you use must get a `LIGHT` entry; the status
  bar uses `#FEFEFE`/`#010101` so it can flip. Terminal panels stay dark in both modes.
  After generating, scan the light files for leftover dark hexes.
- **Fewest words (Joseph's standing rule, restated 2026-12-12).** On-screen copy is labels,
  values and button verbs; every explanation goes into the zh-Hant caption. Before
  publishing, delete any on-screen sentence that a label, icon or row already says:
  no helper paragraphs under titles, no footnotes under forms, no "To do X, do Y" notes
  (a 🔒 icon replaces "this keeps its key"), buttons are one or two words ("Connect",
  "Deny", not "Connect and ask each time"), and badges don't go in list rows when the icon
  already marks the type. A warning that must stay on screen is one short line
  ("Uncertain: may be charged. Not retried.").
- Other R6 rules the mockups must keep: actions in the bottom-right ＋, compact list rows (name, provider logo,
  right side = spend + policy icon, or a status chip), one green primary card or list per
  level, success = 2–3 s toast, warnings stay on screen. Touch targets ≥ 44 pt, text ≥ 4.5:1,
  icons are inline stroke SVG (no emoji), real `<button>`/`<input>` elements.
- **Render before publishing**, don't estimate: headless Chrome screenshots every board
  (`"/Applications/Google Chrome.app/Contents/MacOS/Google Chrome" --headless=new
  --hide-scrollbars --window-size=1764,1220 --screenshot=out.png file://…/X.dc.html`), then
  look at each variant in both modes. Fix wrapped names (move badges to the second line),
  truncated stat values, overlapping menus and low contrast, re-render, then `publish_files`
  (mode patch, after `list_files`).

## 4. Review rounds

- Joseph reviews on the canvas (comments or chat). Each round: change only what was asked,
  keep his hand edits, note the decision with its date.
- Codex review for feasibility against the real code, read-only:
  `codex exec --sandbox read-only -C /Users/macbook/Code/Sideprojects/Masterkey - < brief.md`.
  The brief lists the canvas link, the screens in words, and asks for blocker/major/minor
  findings against `ios/Keyala/*.swift`, Android, `docs/PLAN.md`, plus person-day estimates.
  Apply fixes and re-review until no blocker (KEYALA-28 took 8 rounds; aim for ≤ 3).

## 5. After Joseph approves

1. **Notion design overview** in Docs & Decisions (`collection://420e6f0d-269a-81ef-a9c3-000b3ef594b2`,
   type Design, 維護者 Claude): callout with canvas link and status, 一句話, mermaid screen map,
   a table of screens (role / entry / data source / status), one section per artboard with its
   screenshot and bullet rules, shared text rules, 決定紀錄 with dates, open questions.
2. **Spec for Codex** in the feature doc (e.g. §15.1): per screen, which view it extends, the
   exact behaviour, a11y, three languages, tests. Record the handoff in
   `.local/coordination/LOG.md` (never commit `.local/`).
3. Open or update the Notion ticket for Codex and start Codex on its own branch.

## Notes

- Figma (Starter plan) caps MCP calls at ~15 per session and renders SF Pro blank; the
  canvas is the primary tool. Use Figma only when asked, batched, with Inter.
- Mock data only: no real keys, emails or account names (mask like `j•••@g•••.com`, keys as
  `··1234`).
