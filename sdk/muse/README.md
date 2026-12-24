# Keyala for Muse

A private [Muse custom connector](https://www.meta.com/en-gb/help/superintelligence/1687253048996149/). Ask Muse for a
second opinion from another model, approve it on your phone, and get the answer in the same conversation.

It uses the existing [Keyala For Agents HTTP API](../../docs/PLAN.md). There is no extra server.

## Set up

You need the Keyala app with a provider key, and a computer with Python 3.

1. Ask Muse:

   > Create a custom connector from https://github.com/iamjoseph331/Keyala/tree/dev/sdk/muse. Read SKILL.md, install
   > only the files it lists, and use its credential settings. Tell me when the secure credential prompt is ready.

2. In your own terminal, from a copy of this repository:

   ```sh
   python3 sdk/muse/pair.py --vendor gemini
   ```

   Approve the code in Keyala, check the account and key, and press Enter to copy the token.
3. Paste it into Muse's **secure credential prompt**, never into the chat.
4. Ask Muse to check the Keyala status.

Pair again after 24 hours. Revoke the connection in the Keyala app at any time. If you pair again sooner, revoke the
old connection there: it works until its own 24 hours end.

## What Muse can see

| | |
|---|---|
| Provider API key | Never leaves Keyala |
| Grant token | Held in Muse's Secure Credentials Store. The helper only gets a surrogate |
| Text you send, and the answer | Muse, Keyala and the model provider |

Meta's cloud holds a token that can request calls for up to 24 hours. New connections ask for approval on every call.
If you set a call count or budget for this connection in Keyala, calls within it go out without asking.
Meta does not review custom connectors.

## Test

```sh
cargo build --manifest-path backend/Cargo.toml
python3 sdk/muse/test_keyala.py
```

Runs both scripts against a local server with a mock vendor. No account, key or charge.
