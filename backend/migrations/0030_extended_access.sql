-- Extended Access (KEYALA-67, docs/PLAN.md "Extended Access"): an account may opt in to longer approval waits and,
-- per agent pairing, a longer connection. Off by default; the server flag KEYALA_EXTENDED_ACCESS gates it all.
-- Audit metadata only: no prompt, credential or proof is stored.
ALTER TABLE users ADD COLUMN ext_enabled INTEGER NOT NULL DEFAULT 0;
ALTER TABLE users ADD COLUMN ext_wait_secs INTEGER NOT NULL DEFAULT 600;     -- 600 | 1800 | 3600 | 86400
ALTER TABLE users ADD COLUMN ext_revision INTEGER NOT NULL DEFAULT 0;        -- +1 on every change (stale-screen guard)
ALTER TABLE users ADD COLUMN ext_updated_at TEXT;
ALTER TABLE users ADD COLUMN ext_updated_audit_id TEXT;
-- agent grants only: the connection length chosen at pairing (NULL = the fixed 24 h)
ALTER TABLE grants ADD COLUMN connection_secs INTEGER;
-- the approval window this request was created with (NULL = 600, rows from before this migration)
ALTER TABLE requests ADD COLUMN wait_secs INTEGER;
-- One-time challenges: bound to the account, the session that asked, the operation, its value, its target (a connect
-- code for `pair`) and the revision shown. Deleted when used; at most 5 minutes old.
CREATE TABLE ext_challenges (
  id TEXT PRIMARY KEY,
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  session_hash TEXT NOT NULL,
  op TEXT NOT NULL,          -- enable | wait | pair
  value INTEGER,
  target TEXT,
  revision INTEGER NOT NULL,
  expires_at TEXT NOT NULL
);
CREATE INDEX ext_challenges_user ON ext_challenges(user_id);
