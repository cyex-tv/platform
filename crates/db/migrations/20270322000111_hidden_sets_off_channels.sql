-- A set staff hide leaves the channels that show it, or would go back to it after a set schedule
-- (ADR 0017): from this build on when it is hidden, and here for the sets hidden before. Clients
-- and the channels' owners hear of it. Running it again changes nothing.
UPDATE set_schedule_state t SET normal_set_id = NULL, updated_at = now()
  FROM emote_sets s
 WHERE s.id = t.normal_set_id AND s.visibility = 'private';

WITH cleared AS (
    UPDATE channels c SET active_set_id = NULL, updated_at = now()
      FROM emote_sets s
     WHERE s.id = c.active_set_id AND s.visibility = 'private'
    RETURNING c.account_id, c.platform, c.platform_channel_id, c.login, s.id AS set_id, s.name
), heard AS (
    INSERT INTO events_outbox (type, topics, payload)
    SELECT 'channel.active_set_changed',
           ARRAY['channel:' || platform || ':' || platform_channel_id],
           '{"set_id": null}'::jsonb
      FROM cleared
)
INSERT INTO notifications (id, account_id, kind, payload)
SELECT gen_random_uuid(), c.account_id, 'channel.active_set_changed',
       jsonb_build_object('platform', c.platform, 'channel_id', c.platform_channel_id,
                          'login', c.login,
                          -- Its ID as text: hiding it wrote this row.
                          'set_id', (SELECT a.target_id FROM audit_log a
                                      WHERE a.target_kind = 'set'
                                        AND a.action = 'set.visibility_changed'
                                        AND ulid_to_uuid(a.target_id) = c.set_id
                                      LIMIT 1),
                          'set_name', c.name, 'reason', 'set_hidden')
  FROM cleared c;
