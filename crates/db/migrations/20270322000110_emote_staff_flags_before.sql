-- The flags staff set on emotes before this build (ADR 0024), read from the audit log: the last
-- change of the flag was made in review or with `setEmoteFlags`, on someone else's emote. Running
-- it again changes nothing.
UPDATE emotes e SET staff_private = true
  FROM (SELECT DISTINCT ON (a.target_id) ulid_to_uuid(a.target_id) AS id, a.action,
               a.actor_account_id AS actor
          FROM audit_log a
         WHERE a.target_kind = 'emote'
           AND ((a.action IN ('emote.flags_changed', 'emote.approved')
                 AND a.before_json ->> 'visibility' <> 'private'
                 AND a.after_json ->> 'visibility' = 'private')
                OR (a.action = 'emote.updated'
                    AND a.before_json ->> 'private' = 'false'
                    AND a.after_json ->> 'private' = 'true'))
         ORDER BY a.target_id, a.created_at DESC, a.id DESC) last
 WHERE e.id = last.id AND e.private AND NOT e.staff_private
   AND last.action <> 'emote.updated' AND last.actor <> e.owner_account_id;

UPDATE emotes e SET staff_zero_width = true
  FROM (SELECT DISTINCT ON (a.target_id) ulid_to_uuid(a.target_id) AS id, a.action,
               a.actor_account_id AS actor
          FROM audit_log a
         WHERE a.target_kind = 'emote' AND a.action IN ('emote.flags_changed', 'emote.updated')
           AND a.before_json ->> 'zero_width' <> a.after_json ->> 'zero_width'
         ORDER BY a.target_id, a.created_at DESC, a.id DESC) last
 WHERE e.id = last.id AND NOT e.staff_zero_width
   AND last.action <> 'emote.updated' AND last.actor <> e.owner_account_id;
