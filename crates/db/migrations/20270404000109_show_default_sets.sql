-- New accounts show their default set in chat from sign-up (ADR 0121). The same for accounts that
-- never picked a set: no channel of theirs shows one, none runs a set schedule, and neither the
-- audit log nor a notification says that a set was ever picked, cleared or taken off there. Anyone
-- who chose to show no set keeps that.
WITH touched AS (
    SELECT DISTINCT c.account_id
      FROM audit_log a
      JOIN channels c ON c.id = ulid_to_uuid(a.target_id)
     WHERE a.target_kind = 'channel'
       AND a.before_json ->> 'active_set_id' IS DISTINCT FROM a.after_json ->> 'active_set_id'
    UNION
    SELECT account_id FROM notifications WHERE kind = 'channel.active_set_changed'
    UNION
    SELECT c.account_id FROM channels c
     WHERE c.active_set_id IS NOT NULL OR c.separate_sets
        OR EXISTS (SELECT 1 FROM set_schedule_state t WHERE t.channel_id = c.id)
), shown AS (
    UPDATE channels c SET active_set_id = s.id, updated_at = now()
      FROM emote_sets s
      JOIN accounts a ON a.id = s.owner_account_id AND a.deleted_at IS NULL
     WHERE s.owner_account_id = c.account_id
       AND s.is_default AND s.kind = 'channel' AND s.visibility <> 'private'
       AND NOT EXISTS (SELECT 1 FROM touched t WHERE t.account_id = c.account_id)
    RETURNING c.platform, c.platform_channel_id
)
-- The cached reads of those channels are dropped; chats show the set from their next load.
INSERT INTO events_outbox (type, topics, payload)
SELECT 'cache.forget', ARRAY['internal:cache'],
       jsonb_build_object('keys', jsonb_build_array('channel:' || platform || ':' || platform_channel_id))
  FROM shown;
