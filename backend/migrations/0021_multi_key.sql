-- KEYALA-28: several named keys per provider, stable key ids, usage by key, manual statements.
-- `keys` replaces api_keys. Rows of api_keys are moved (and re-encrypted, AAD user|vendor -> user|vendor|key_id) by
-- one startup transaction in lib.rs (`migrate_legacy_keys`); the emptied api_keys table is left for a later migration.
-- A removed key keeps its row (name, vendor, last4, project) so history and statements can still label it; its
-- ciphertext is wiped and its purpose cleared.
CREATE TABLE keys (
  id TEXT PRIMARY KEY, user_id TEXT NOT NULL REFERENCES users(id), vendor TEXT NOT NULL,
  name TEXT NOT NULL, purpose TEXT, project TEXT, last4 TEXT NOT NULL,
  status TEXT NOT NULL DEFAULT 'active', -- active | removed
  key_version INTEGER NOT NULL DEFAULT 1,
  ciphertext BLOB, nonce BLOB,
  check_result TEXT NOT NULL DEFAULT 'unknown', check_endpoint TEXT, checked_at TEXT,
  last_used_at TEXT, -- set in the dispatch transaction when this key's secret is captured for a call; history is not backfilled
  created_at TEXT NOT NULL, updated_at TEXT NOT NULL, secret_updated_at TEXT NOT NULL, removed_at TEXT);
CREATE INDEX keys_user ON keys(user_id, status, vendor, created_at);
-- Which key a grant uses (its billing vendor's key). NULL = coupon grant, or an old grant whose user had no key.
-- requests.key_id/key_version are frozen when the call is dispatched (approved -> sending); NULL before that,
-- for coupon calls and for every call older than this migration. No foreign keys: history outlives rows.
ALTER TABLE grants ADD COLUMN key_id TEXT;
ALTER TABLE requests ADD COLUMN key_id TEXT;
ALTER TABLE requests ADD COLUMN key_version INTEGER;
CREATE INDEX requests_user_created ON requests(user_id, created_at);
CREATE INDEX requests_key ON requests(key_id);
-- Enroll and OAuth create a NEW key: the metadata is chosen when the flow starts, the id is known once saved.
ALTER TABLE enrollments ADD COLUMN name TEXT;
ALTER TABLE enrollments ADD COLUMN purpose TEXT;
ALTER TABLE enrollments ADD COLUMN project TEXT;
ALTER TABLE enrollments ADD COLUMN key_id TEXT;
ALTER TABLE enrollments ADD COLUMN check_result TEXT;
ALTER TABLE oauth_flows ADD COLUMN name TEXT;
ALTER TABLE oauth_flows ADD COLUMN purpose TEXT;
ALTER TABLE oauth_flows ADD COLUMN project TEXT;
ALTER TABLE oauth_flows ADD COLUMN key_id TEXT;
-- Manual usage statements. Content (the frozen snapshot JSON and the files) is sealed with the user's data key
-- (AAD stm|{id}|snapshot / stm|{id}|file|{format}); only what listing, expiry and numbering need is in clear.
CREATE TABLE statements (
  id TEXT PRIMARY KEY, user_id TEXT NOT NULL REFERENCES users(id), number TEXT NOT NULL,
  created_at TEXT NOT NULL, expires_at TEXT NOT NULL,
  snapshot BLOB NOT NULL, snapshot_nonce BLOB NOT NULL,
  UNIQUE (user_id, number));
CREATE INDEX statements_user ON statements(user_id, created_at, id);
CREATE TABLE statement_files (
  statement_id TEXT NOT NULL REFERENCES statements(id) ON DELETE CASCADE, user_id TEXT NOT NULL,
  format TEXT NOT NULL, content BLOB NOT NULL, nonce BLOB NOT NULL,
  PRIMARY KEY (statement_id, format));
-- Statement numbers KS-YYYY-MM-NNNN come from this counter, per account and UTC month, and are never reused
-- (the counter survives deleting statements; it goes with the account).
CREATE TABLE statement_counters (
  user_id TEXT NOT NULL REFERENCES users(id), ym TEXT NOT NULL, next INTEGER NOT NULL,
  PRIMARY KEY (user_id, ym));
