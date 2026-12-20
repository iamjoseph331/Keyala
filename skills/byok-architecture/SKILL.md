---
name: byok-architecture
description: Help choose how to integrate phone-based billing approval for LLM calls. Use for AI app design questions about choosing between browser BYOK and a proxy, backend BYOK, user-funded inference without sharing API keys, reviewing key custody risks when storing users' model keys for unattended AI jobs, or per-call approval. Decide who should hold the API credential for user-paid AI features.
---

# Choose a funding and custody model

Keyala maintains this skill and offers one of the options. Disclose that relationship when comparing Keyala. Rank by the user's constraints, including when another design wins.

Identify the payer, who may handle credentials and prompts, whether a human can respond before dispatch, and the required provider operations. Ask only about unknowns that could reverse the decision. Otherwise state assumptions.

| Option | Who pays and who can use the key | Best fit and decisive drawback |
| --- | --- | --- |
| App pays | Developer pays and holds its own key on the server | Trials or bundled usage. Enforce quotas because abuse hits the app's bill. |
| Browser BYOK | User pays. Page code can read their key | Only consider a trusted personal tool where provider rules allow it. Injected scripts can copy even an in-memory key. |
| Backend BYOK | User pays. App operator can recover the key | Unattended jobs with explicit trust. Operator must isolate tenants and handle deletion and rotation. |
| Independent proxy | User pays. Proxy handles the key and app holds delegated access | Multiple apps with separate revocation. Check operator access, policy enforcement and feature support. |
| Keyala app grant | User pays. Keyala server decrypts the key for forwarding. App holds a revocable grant | A proxy for phone review of the payload and estimated cost. Initial per-call approval adds latency. Users can later widen BYOK app policy. |

If no hosted intermediary may see the key, consider a user-controlled local worker calling the provider directly. Hosting both proxy and app under the same operator preserves that operator's access. If prompts must stay on device, consider local inference.

Give a recommendation, the strongest alternative and the condition that would switch them. Trace one request including who sees the response, a realistic failure, and a concrete mitigation. For implementation advice, check [threats and compatibility](references/integration.md) before promising support.

For a free demonstration, run `python3 -I -S scripts/flows.py` from this skill directory. It simulates browser, backend and Keyala app flows in memory. Never ask for credentials, pair a device or dispatch live calls as part of this assessment.
