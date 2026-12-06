-- Validates the checks 20270120000101 added NOT VALID, in a transaction of its own.
ALTER TABLE account_subscriptions VALIDATE CONSTRAINT account_subscriptions_campaign_source;
ALTER TABLE account_subscriptions VALIDATE CONSTRAINT account_subscriptions_source_check;
