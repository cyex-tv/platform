-- A reward item can stay out of "This month's cosmetics" on the subscription hub (a founder
-- badge, say). The reward still gives it; this only hides it from that list.
ALTER TABLE subscriber_reward_items ADD COLUMN in_hub boolean NOT NULL DEFAULT true;
