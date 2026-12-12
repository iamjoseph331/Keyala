-- Staging sample account, second step (see 0025 and `mockseed.rs`).
--
-- `coupon_batches.funding` says whose money a batch is: `live` (every batch an app owner creates, the default) or
-- `mock` (a sample batch seeded for the staging sample account: fake key, fake budget). It is written once, when the
-- batch row is created, and a trigger refuses any later change. It is a property of the batch itself, not inferred from
-- its issuer (who can delete the account, leaving `owner_user_id` NULL). A claim, a connect and the send of a call all
-- require it to equal the claimant's `users.transport`, so fake and real money never meet in either direction.
ALTER TABLE coupon_batches ADD COLUMN funding TEXT NOT NULL DEFAULT 'live' CHECK (funding IN ('live','mock'));
CREATE TRIGGER coupon_batches_funding_fixed BEFORE UPDATE OF funding ON coupon_batches
WHEN NEW.funding IS NOT OLD.funding
BEGIN SELECT RAISE(ABORT, 'coupon_batches.funding is fixed when the batch is created'); END;

-- Version of the sample data an account holds (0 = none, or the original data that was rebuilt on every start).
-- The seed adds what is missing up to the current version once, then leaves the account alone on later starts.
-- It lives on the account row, so deleting the account also resets it.
ALTER TABLE users ADD COLUMN mock_fixtures INTEGER NOT NULL DEFAULT 0;
