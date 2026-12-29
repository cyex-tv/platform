-- An event remembers that its claim has a role condition (ADR 0044): deleting that role sets
-- claim_role_id to null, and the claim is then closed instead of open to everyone. Additive.
ALTER TABLE events ADD COLUMN claim_needs_role boolean NOT NULL DEFAULT false;
UPDATE events SET claim_needs_role = true WHERE claim_role_id IS NOT NULL;
