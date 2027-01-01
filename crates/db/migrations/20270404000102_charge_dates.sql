-- A renewing subscription's next charge that waits for free days (ADR 0117). Additive: nullable
-- columns only, in a file of their own so the lock on this table is held for nothing else.

-- charge_moved_*: when the charge was due before, and when it is due now. Over once
-- `current_period_end` is no longer `charge_moved_to`.
-- charge_move_*: what the worker is about to ask the provider for, written before it does: its
-- answer may never come. `charge_move_from` is null for a move back to the first date.
-- charge_switch_to: the product of a switch of plan that a move takes away at the provider, until
-- it is planned there again.
-- charge_sync_until: a short lease on the subscription while somebody changes it at the provider,
-- so two never do at once.
ALTER TABLE polar_subscriptions
    ADD COLUMN charge_moved_from timestamptz,
    ADD COLUMN charge_moved_to timestamptz,
    ADD COLUMN charge_move_from timestamptz,
    ADD COLUMN charge_move_to timestamptz,
    ADD COLUMN charge_switch_to text,
    ADD COLUMN charge_sync_until timestamptz;
