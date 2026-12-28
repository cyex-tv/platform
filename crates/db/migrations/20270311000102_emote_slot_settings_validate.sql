-- Validates the check 20270311000101 added, without blocking writes to accounts.
ALTER TABLE accounts VALIDATE CONSTRAINT accounts_set_slots_unlocked_check;
