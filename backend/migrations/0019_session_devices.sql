-- Push devices are bound to the session that registered them (platform = apns | fcm).
-- Old rows had no session link, so they cannot be trusted to belong to a live sign-in and are
-- dropped; clients re-register after sign-in and on foreground. A token is owned globally by one
-- (user, session): registering it again rebinds it (account switch, refreshed session).
-- Ending a session (logout, revoke, expiry, account deletion) deletes its devices via the cascade.
DROP TABLE devices;
CREATE TABLE devices (
  platform TEXT NOT NULL CHECK (platform IN ('apns','fcm')),
  token TEXT NOT NULL,
  user_id TEXT NOT NULL REFERENCES users(id),
  session_hash TEXT NOT NULL REFERENCES sessions(token_hash) ON DELETE CASCADE,
  -- random value written on every registration (insert or rebind); a push result may only delete the exact
  -- registration it was sent to, so a fresh registration of the same token is never lost to a stale send
  registration_id TEXT NOT NULL,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  PRIMARY KEY (platform, token));
CREATE INDEX devices_user ON devices (user_id);
CREATE INDEX devices_session ON devices (session_hash);
