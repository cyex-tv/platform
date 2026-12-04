-- Checks the existing entitlement rows against the source constraints 20270115000102 added
-- NOT VALID. VALIDATE takes a lock that lets reads and writes go on while it scans.
ALTER TABLE badge_entitlements VALIDATE CONSTRAINT badge_entitlements_source_check;
ALTER TABLE paint_entitlements VALIDATE CONSTRAINT paint_entitlements_source_check;
