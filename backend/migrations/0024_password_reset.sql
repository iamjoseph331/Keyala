-- KEYALA-33: one outstanding emailed web-password reset link per account (hash only, 30 min).
ALTER TABLE users ADD COLUMN reset_hash TEXT;
ALTER TABLE users ADD COLUMN reset_expires_at TEXT;
