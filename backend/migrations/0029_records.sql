-- Logs and records Phase 1 (KEYALA-37, Logs design §6-7, docs/keyala-for-agents.md §9, §12).
-- Metadata only: no prompt, response, key, token, email or IP in any column below.

-- A random, non-credential id per session. It stays on the requests and grants it decided after the session ends,
-- so "which signed-in session approved this" can be answered without keeping the token.
ALTER TABLE sessions ADD COLUMN audit_id TEXT;
UPDATE sessions SET audit_id = 'aud_' || lower(hex(randomblob(9))) WHERE audit_id IS NULL;

-- Grant origin, to explain an unexpected call.
ALTER TABLE grants ADD COLUMN created_audit_id TEXT;
ALTER TABLE grants ADD COLUMN revoked_source TEXT;   -- app | web | stop_all | app_deleted
ALTER TABLE grants ADD COLUMN revoked_audit_id TEXT;

-- Approval evidence, written in the same statement as the decision.
ALTER TABLE requests ADD COLUMN decided_source TEXT; -- app | policy | stop_all | grant_revoked | app_deleted | expiry | claim_refused | coupon_revoked | coupon_closed | account_deleted
ALTER TABLE requests ADD COLUMN decided_audit_id TEXT;
-- Execution.
ALTER TABLE requests ADD COLUMN sending_at TEXT;     -- set by the statement that claims the send
ALTER TABLE requests ADD COLUMN outcome_reason TEXT; -- completed | usage_missing | upstream_error | upstream_unreachable | no_key | uncertain
ALTER TABLE requests ADD COLUMN upstream_status INTEGER;
ALTER TABLE requests ADD COLUMN upstream_request_id TEXT; -- only when it matches a strict id shape
ALTER TABLE requests ADD COLUMN uncertain_reason TEXT;    -- startup_recovery | timeout | network | response_cut | stuck
ALTER TABLE requests ADD COLUMN uncertain_at TEXT;
-- Operator review of an uncertain call. Not proof of success and never a reason to resend.
ALTER TABLE requests ADD COLUMN review_verdict TEXT;      -- executed | not_executed | still_unknown
ALTER TABLE requests ADD COLUMN reviewed_by TEXT;         -- the operator's user id
ALTER TABLE requests ADD COLUMN reviewed_at TEXT;
-- Price table version the estimate was made with.
ALTER TABLE requests ADD COLUMN price_version TEXT;
CREATE INDEX requests_sending ON requests(status, sending_at);

-- Calls stopped before any request row existed, and push failures. One row per hour and key, counted up.
-- user_id/grant_id are set only once the grant token was verified; earlier refusals have both NULL ('' in the key).
-- Kept 30 days.
CREATE TABLE counters (
  hour TEXT NOT NULL,        -- UTC, YYYY-MM-DDTHH
  user_id TEXT,
  grant_id TEXT NOT NULL DEFAULT '',
  kind TEXT NOT NULL,        -- rejected | push_failed
  reason TEXT NOT NULL,      -- a server-defined error type or reason code
  vendor TEXT NOT NULL DEFAULT '',
  model TEXT NOT NULL DEFAULT '',  -- a registry model id or ''
  n INTEGER NOT NULL,
  bytes INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (hour, grant_id, kind, reason, vendor, model));
CREATE INDEX counters_grant ON counters(grant_id, hour);
CREATE INDEX counters_user ON counters(user_id);

-- Estimate calibration (KEYALA-35). No user, grant or request id, no caller string: model only when it is a
-- registry id, outcome and reason from fixed lists. UTC day only. Kept 13 months.
CREATE TABLE estimate_log (
  day_utc TEXT NOT NULL,
  vendor TEXT NOT NULL,
  model TEXT,
  endpoint TEXT NOT NULL,
  input_bytes INTEGER NOT NULL,
  est_input_tokens INTEGER,
  est_output_tokens INTEGER,
  est_micro INTEGER,
  actual_input_tokens INTEGER,
  actual_output_tokens INTEGER,
  actual_micro INTEGER,
  deviation_ppm INTEGER,
  outcome TEXT NOT NULL,     -- rejected | completed | unmetered | uncertain
  reason_code TEXT,
  price_version TEXT NOT NULL);
CREATE INDEX estimate_log_day ON estimate_log(day_utc);
