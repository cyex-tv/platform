-- What else follows the person when their account is erased (ADR 0019), beside the restrictions
-- `identity_holds` keeps already: the roles that only take something away, that staff revoked an
-- app of theirs, and the scopes staff took off one. IDs, a date and scope names: no role or app
-- name and no reason. `privacy::erase` writes them, and the next account that signs in with the
-- login, or links it, gets them back and uses the row up. Additive.
ALTER TABLE identity_holds
    ADD COLUMN denied_role_ids    uuid[],
    ADD COLUMN app_revoked_at     timestamptz,
    ADD COLUMN app_blocked_scopes text[];
ALTER TABLE identity_holds DROP CONSTRAINT identity_holds_some;
ALTER TABLE identity_holds ADD CONSTRAINT identity_holds_some
    CHECK (restricted_at IS NOT NULL OR blocked_at IS NOT NULL OR tickets_blocked_at IS NOT NULL
           OR bug_reports_blocked_at IS NOT NULL OR denied_role_ids IS NOT NULL
           OR app_revoked_at IS NOT NULL OR app_blocked_scopes IS NOT NULL);
