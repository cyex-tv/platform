-- Which website session allowed an app sign-in (ADR 0021, ADR 0083): a code or a device grant is
-- traded for tokens only while that session is signed in, so signing it out ends what it allowed
-- and the app hasn't picked up. Additive.
--
-- The session's public ID (`sessions.id`), on purpose without a foreign key: the session may be
-- gone, which is the point. NULL on rows from before, which can't be traded any more (a code
-- lives 2 minutes, a device grant 10).
ALTER TABLE app_auth_codes ADD COLUMN approved_by uuid;
ALTER TABLE app_device_grants ADD COLUMN approved_by uuid;
