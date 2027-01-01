-- A badge file may be as large for everyone who may upload one (ADR 0115), so a role no longer
-- stores a size. The API already reads the key as unset, so this is housekeeping. Runs safely again
-- (a role without it is not touched).
UPDATE roles
SET limits = limits - 'badge_max_bytes'
WHERE limits ? 'badge_max_bytes';
