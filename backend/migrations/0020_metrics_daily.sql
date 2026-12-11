-- Operator dashboard history: one row of totals per UTC day, written once the day is over.
-- Numbers only: no user id, email, app, key or content, so account deletion has nothing to remove here.
CREATE TABLE metrics_daily (
  day TEXT PRIMARY KEY,                 -- UTC date, YYYY-MM-DD
  users INTEGER NOT NULL,               -- accounts created before the end of the day that still existed when the row was written
  new_users INTEGER NOT NULL,
  active_users INTEGER NOT NULL,        -- distinct users with at least one call that day
  requests INTEGER NOT NULL,
  completed INTEGER NOT NULL,
  denied INTEGER NOT NULL,
  expired INTEGER NOT NULL,
  failed INTEGER NOT NULL,
  uncertain INTEGER NOT NULL,
  db_bytes INTEGER NOT NULL,            -- database size when the row was written
  created_at TEXT NOT NULL);
-- time-window counts (online, last 24 h / 7 days, daily rows) without scanning every request
CREATE INDEX requests_created ON requests(created_at);
