-- Checks the existing rows against the constraints 20270116000101 added NOT VALID. VALIDATE
-- takes a lock that lets reads and writes go on while it scans.
ALTER TABLE reports VALIDATE CONSTRAINT reports_kind_check;
ALTER TABLE reports VALIDATE CONSTRAINT reports_avatar_fkey;
ALTER TABLE reports VALIDATE CONSTRAINT reports_avatar_sha_check;
ALTER TABLE reports VALIDATE CONSTRAINT reports_target_check;
