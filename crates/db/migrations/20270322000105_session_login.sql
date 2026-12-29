-- A website session remembers how long the login it came in with has been on the account
-- (`identities.linked_at`): it can disconnect that login and later ones, not an older one
-- (ADR 0009). NULL for sessions from before, which keep the rule they had, and for the sessions of
-- apps and API tokens, which disconnect nothing. Additive.
ALTER TABLE sessions ADD COLUMN login_linked_at timestamptz;
