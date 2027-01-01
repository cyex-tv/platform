-- Only the owners may change a locked role (ADR 0116). Off for every role there is.
ALTER TABLE roles ADD COLUMN IF NOT EXISTS locked boolean NOT NULL DEFAULT false;
