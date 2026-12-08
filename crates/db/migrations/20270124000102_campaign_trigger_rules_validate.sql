-- Validates the check 20270124000101 added NOT VALID, in a transaction of its own.
ALTER TABLE campaigns VALIDATE CONSTRAINT campaigns_trigger_check;
