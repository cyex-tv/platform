-- Whether a free-trial checkout's subscription renews after the trial, as promised when the
-- checkout was made (ADR 0056): the campaign's or the code batch's `auto_renew` at that time.
-- The webhook reads this, not the campaign or batch as it is later. Null: not a trial checkout,
-- or one made before this column (then a campaign's trial doesn't renew and a code's follows
-- its batch). Additive.
ALTER TABLE polar_subscriptions ADD COLUMN auto_renew boolean;
