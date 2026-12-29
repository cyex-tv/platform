-- An event set staff took back stays taken back (ADR 0044): its row is kept with the time, so a
-- claim or a code doesn't give it again and only a staff grant does. Such a row is no holder.
-- Additive.
ALTER TABLE event_set_holders ADD COLUMN revoked_at timestamptz;
