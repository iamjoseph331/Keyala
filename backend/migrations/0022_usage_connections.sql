-- KEYALA-42: opt-in provider usage connections (OpenRouter key, ElevenLabs subscription).
-- A connection reads ONE stored key with a free metadata call when the user taps sync. The latest normalized
-- snapshot is sealed with the user's data key (AAD usc|{connection_id}|{snapshot_id}); synced_at and key_version
-- stay in clear for the sweeper and so a snapshot of an older key secret is never shown. No raw provider JSON.
CREATE TABLE usage_connections (
  id TEXT PRIMARY KEY, user_id TEXT NOT NULL REFERENCES users(id),
  key_id TEXT NOT NULL UNIQUE, vendor TEXT NOT NULL,
  created_at TEXT NOT NULL, last_sync_at TEXT);
CREATE INDEX usage_connections_user ON usage_connections(user_id, created_at, id);
CREATE TABLE usage_snapshots (
  connection_id TEXT PRIMARY KEY, snapshot_id TEXT NOT NULL, user_id TEXT NOT NULL,
  key_version INTEGER NOT NULL, synced_at TEXT NOT NULL, content BLOB NOT NULL, nonce BLOB NOT NULL);
