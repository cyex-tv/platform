-- Accounts erased before the clean-up covered them: the upload country of emotes that lost their
-- owner, the texts and addresses of their developer apps in the audit log, and the IDs their
-- imported emotes had elsewhere. The same as erasing an account does now.
UPDATE emotes SET upload_country = NULL
 WHERE owner_account_id IS NULL AND upload_country IS NOT NULL;

WITH erased AS (
    SELECT id FROM accounts WHERE deleted_at IS NOT NULL AND erase_after IS NULL
), apps AS (
    SELECT DISTINCT a.target_id
      FROM audit_log a JOIN erased e ON e.id = a.actor_account_id
     WHERE a.target_kind = 'developer_app' AND a.action LIKE 'account.app\_%'
       AND a.target_id IS NOT NULL
), found AS (
    SELECT a.id FROM audit_log a JOIN apps ON apps.target_id = a.target_id
     WHERE a.target_kind = 'developer_app'
    UNION
    SELECT a.id FROM audit_log a JOIN erased e ON e.id = a.actor_account_id
     WHERE a.action = 'emote.imported'
)
UPDATE audit_log l
   SET before_json = CASE WHEN jsonb_typeof(l.before_json) = 'object'
                          THEN l.before_json - k.keys ELSE l.before_json END,
       after_json = CASE WHEN jsonb_typeof(l.after_json) = 'object'
                         THEN l.after_json - k.keys ELSE l.after_json END
  FROM found, (SELECT ARRAY['body', 'reason', 'note', 'description', 'homepage', 'redirect_path',
                           'redirect_uris', 'app', 'external_id'] AS keys) k
 WHERE l.id = found.id;
