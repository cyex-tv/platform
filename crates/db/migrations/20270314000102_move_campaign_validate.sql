-- Checks the constraint 20270314000101 added against the existing rows, without blocking writes.
ALTER TABLE campaigns VALIDATE CONSTRAINT campaigns_trigger_check;
