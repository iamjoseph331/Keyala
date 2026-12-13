-- Dogfood and operations queries over the records of KEYALA-37 Phase 1 (docs/PLAN.md § Records).
-- Run read-only against a backup copy, never the live file:  sqlite3 -readonly COPY.db < docs/ops/records.sql
-- Change :since (ISO time) and :kind ('agent' or 'app') below as needed. Results are metadata only.
.parameter init
.parameter set :since "'2026-12-01T00:00:00.000Z'"
.parameter set :kind "'agent'"
.headers on
.mode column

-- 1. Approval latency on the phone, seconds (decided in the app, not by policy).
SELECT COUNT(*) AS approved_on_phone,
       ROUND(AVG((julianday(r.decided_at) - julianday(r.created_at)) * 86400), 1) AS avg_s,
       ROUND(MAX((julianday(r.decided_at) - julianday(r.created_at)) * 86400), 1) AS max_s
FROM requests r JOIN grants g ON g.id = r.grant_id
WHERE g.kind = :kind AND r.created_at >= :since AND r.decided_source = 'app'
  AND r.status NOT IN ('denied', 'pending');

-- 2. How calls were decided and how they ended (deny and timeout ratios).
SELECT r.decided_source, r.status, COUNT(*) AS n,
       ROUND(100.0 * COUNT(*) / SUM(COUNT(*)) OVER (), 1) AS pct
FROM requests r JOIN grants g ON g.id = r.grant_id
WHERE g.kind = :kind AND r.created_at >= :since
GROUP BY 1, 2 ORDER BY n DESC;

-- 3. Uncertain calls: how many, why, how old, and what review said.
SELECT r.uncertain_reason, COALESCE(r.review_verdict, 'unreviewed') AS review, COUNT(*) AS n,
       ROUND(MAX(julianday('now') - julianday(COALESCE(r.uncertain_at, r.created_at))), 1) AS oldest_days
FROM requests r JOIN grants g ON g.id = r.grant_id
WHERE g.kind = :kind AND r.status = 'uncertain'
GROUP BY 1, 2 ORDER BY n DESC;

-- 4. Unexplained calls: sent with no phone decision and no policy behind them (should be empty).
SELECT r.id, r.created_at, r.status, r.decided_source, g.created_audit_id
FROM requests r JOIN grants g ON g.id = r.grant_id
WHERE g.kind = :kind AND r.created_at >= :since AND r.sending_at IS NOT NULL
  AND COALESCE(r.decided_source, '') NOT IN ('app', 'policy');

-- 5. Calls refused before a request existed, by reason (last 30 days; counters keep no more).
SELECT c.reason, c.vendor, SUM(c.n) AS n, COUNT(DISTINCT c.grant_id) AS grants
FROM counters c LEFT JOIN grants g ON g.id = c.grant_id
WHERE c.kind = 'rejected' AND (g.kind = :kind OR c.grant_id = '')
GROUP BY 1, 2 ORDER BY n DESC;

-- 6. Push failures by reason.
SELECT reason, SUM(n) AS n FROM counters WHERE kind = 'push_failed' GROUP BY 1 ORDER BY n DESC;

-- 7. Estimate deviation by vendor, model and price table (KEYALA-35). Negative = the estimate was above the actual.
SELECT vendor, COALESCE(model, '(unknown)') AS model, price_version, outcome, COUNT(*) AS n,
       ROUND(AVG(deviation_ppm) / 10000.0, 1) AS avg_dev_pct,
       ROUND(MIN(deviation_ppm) / 10000.0, 1) AS min_dev_pct,
       ROUND(MAX(deviation_ppm) / 10000.0, 1) AS max_dev_pct
FROM estimate_log WHERE day_utc >= substr(:since, 1, 10)
GROUP BY 1, 2, 3, 4 ORDER BY n DESC;

-- 8. Pricing refusals, by reason.
SELECT reason_code, vendor, COALESCE(model, '(unknown)') AS model, COUNT(*) AS n
FROM estimate_log WHERE outcome = 'rejected' AND day_utc >= substr(:since, 1, 10)
GROUP BY 1, 2, 3 ORDER BY n DESC;

-- 9. Calls per agent client label (self-reported).
SELECT g.client_label, COUNT(r.id) AS calls, SUM(r.status = 'completed') AS completed
FROM grants g LEFT JOIN requests r ON r.grant_id = g.id AND r.created_at >= :since
WHERE g.kind = 'agent' GROUP BY 1 ORDER BY calls DESC;
