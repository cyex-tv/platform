-- Polar's `modified_at` of the newest subscription state stored (ADR 0049). Additive. An event
-- older than it is ignored: Polar may deliver events out of order, and a late `updated` after
-- a `revoked` must not make the subscription live again.
ALTER TABLE polar_subscriptions ADD COLUMN polar_modified_at timestamptz;
