-- Validates the check 20270121000101 added NOT VALID, in a transaction of its own.
ALTER TABLE accounts VALIDATE CONSTRAINT accounts_set_slots_unlocked_check;
