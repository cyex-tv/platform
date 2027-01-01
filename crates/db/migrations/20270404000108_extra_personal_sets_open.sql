-- `emote_sets_one_main_personal` keeps the one main personal set now (ADR 0120).
ALTER TABLE emote_sets VALIDATE CONSTRAINT emote_sets_extra_is_personal;
DROP INDEX emote_sets_one_personal;

-- The new permission `sets.personal` is part of `sets.edit_any`: every role that names that one
-- gets it, saying the same (allow or deny).
INSERT INTO role_permissions (role_id, permission, effect)
SELECT role_id, 'sets.personal', effect FROM role_permissions WHERE permission = 'sets.edit_any'
ON CONFLICT DO NOTHING;
