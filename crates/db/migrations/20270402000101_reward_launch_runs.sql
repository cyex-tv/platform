-- A run of one step the moment it launches (ADR 0114), beside the two runs a day and staff's own.
ALTER TABLE subscriber_reward_runs DROP CONSTRAINT subscriber_reward_runs_trigger_check;
ALTER TABLE subscriber_reward_runs ADD CONSTRAINT subscriber_reward_runs_trigger_check
    CHECK (trigger IN ('schedule', 'manual', 'push', 'launch'));
