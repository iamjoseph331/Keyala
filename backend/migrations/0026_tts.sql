-- ElevenLabs text-to-speech (docs/vendors-plan.md §3). Non-token accounting columns (names from
-- docs/keyala-for-agents.md §12) and short-lived encrypted audio.
-- `unit` says what `est_qty`/`actual_qty` count. A TTS call is priced from its validated input characters:
-- `qty_method='computed_from_input'`, `computed_micro` = that price, `actual_qty`/`actual_micro` stay NULL because
-- the provider reports no per-call usage. Token rows keep using input_tokens/output_tokens and actual_micro.
ALTER TABLE requests ADD COLUMN unit TEXT NOT NULL DEFAULT 'token' CHECK (unit IN ('token','character'));
ALTER TABLE requests ADD COLUMN est_qty INTEGER;
ALTER TABLE requests ADD COLUMN actual_qty INTEGER;
ALTER TABLE requests ADD COLUMN qty_method TEXT CHECK (qty_method IN ('reported','computed_from_input'));
ALTER TABLE requests ADD COLUMN computed_micro INTEGER;
-- One audio result per request, encrypted with the user's data key (AAD `user|request_id|audio`). Removed on ack by
-- the calling grant, on read after `expires_at` (24 h), by the sweeper, and with the account.
CREATE TABLE request_audio (
  request_id TEXT PRIMARY KEY REFERENCES requests(id),
  user_id TEXT NOT NULL,
  grant_id TEXT NOT NULL,
  ciphertext BLOB NOT NULL,
  nonce BLOB NOT NULL,
  content_type TEXT NOT NULL,
  bytes INTEGER NOT NULL,
  created_at TEXT NOT NULL,
  expires_at TEXT NOT NULL
);
CREATE INDEX request_audio_expires ON request_audio(expires_at);
CREATE INDEX request_audio_user ON request_audio(user_id);
