-- Account-scoped mock transport (staging sample account). `transport` decides, per account, whether key checks,
-- usage syncs, OAuth exchanges and proxy calls reach the real providers (`live`) or are answered by the built-in
-- mock (`mock`). It is set once, when the account row is created, and only by the server's own startup seed
-- (`mockseed.rs`): no endpoint writes it, and the trigger below refuses any later change, so a mock account can
-- never be turned live (or the other way round) by a bug or a stray UPDATE. Every account that exists today is live.
ALTER TABLE users ADD COLUMN transport TEXT NOT NULL DEFAULT 'live' CHECK (transport IN ('live','mock'));
CREATE TRIGGER users_transport_fixed BEFORE UPDATE OF transport ON users
WHEN NEW.transport IS NOT OLD.transport
BEGIN SELECT RAISE(ABORT, 'users.transport is fixed when the account is created'); END;
