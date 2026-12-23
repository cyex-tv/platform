-- Validates the report checks and key 20270304000101 added, in a transaction of their own.
ALTER TABLE reports VALIDATE CONSTRAINT reports_kind_check;
ALTER TABLE reports VALIDATE CONSTRAINT reports_offline_screen_fkey;
ALTER TABLE reports VALIDATE CONSTRAINT reports_target_check;
