-- What places taken away before this build left behind (ADR 0014): since then it ends with the
-- place. Running it again changes nothing.

-- 1. Editors of one set who were added by an account editor of its owner who may no longer add any
--    there (`editors` and `emotes`, for that set). Those staff added stay: only account editors
--    have an `account.editor_added` row.
DELETE FROM set_editors g
 USING emote_sets s
 WHERE s.id = g.set_id AND g.granted_by <> s.owner_account_id
   AND EXISTS (
        SELECT 1 FROM audit_log a
         WHERE a.target_kind = 'account' AND a.action = 'account.editor_added'
           AND ulid_to_uuid(a.target_id) = s.owner_account_id
           AND ulid_to_uuid(a.after_json ->> 'editor_id') = g.granted_by)
   AND NOT EXISTS (
        SELECT 1 FROM account_editors e
         WHERE e.account_id = s.owner_account_id AND e.editor_id = g.granted_by
           AND e.permissions @> ARRAY['editors', 'emotes']
           AND (e.all_sets OR EXISTS (
                   SELECT 1 FROM account_editor_sets l
                    WHERE l.account_id = e.account_id AND l.editor_id = e.editor_id
                      AND l.set_id = s.id)));

-- 2. Sets on a channel that someone put there who may no longer pick its set. Who did is in the
--    audit log; one the channel's owner picked stays. Clients and the owner hear of it.
WITH put AS (
    SELECT DISTINCT ON (c.account_id, a.after_json ->> 'active_set_id')
           c.account_id, ulid_to_uuid(a.after_json ->> 'active_set_id') AS set_id,
           a.after_json ->> 'active_set_id' AS set_text, a.actor_account_id AS editor
      FROM audit_log a
      JOIN channels c ON c.id = ulid_to_uuid(a.target_id)
     WHERE a.target_kind = 'channel' AND a.action = 'channel.settings_changed'
       AND a.after_json ->> 'active_set_id' IS NOT NULL
       AND a.before_json ->> 'active_set_id' IS DISTINCT FROM a.after_json ->> 'active_set_id'
     ORDER BY c.account_id, a.after_json ->> 'active_set_id', a.created_at DESC, a.id DESC
), gone AS (
    SELECT p.account_id, p.set_id, p.set_text, s.name
      FROM put p JOIN emote_sets s ON s.id = p.set_id
     WHERE p.editor <> p.account_id
       AND NOT EXISTS (
            SELECT 1 FROM account_editors e
             WHERE e.account_id = p.account_id AND e.editor_id = p.editor
               AND e.permissions && ARRAY['sets', 'channels'])
       AND shown_set_ends(p.account_id, p.editor, p.set_id)
), back AS (
    UPDATE set_schedule_state t SET normal_set_id = NULL, updated_at = now()
      FROM channels c, gone g
     WHERE c.id = t.channel_id AND g.account_id = c.account_id AND t.normal_set_id = g.set_id
), cleared AS (
    UPDATE channels c SET active_set_id = NULL, updated_at = now()
      FROM gone g
     WHERE g.account_id = c.account_id AND c.active_set_id = g.set_id
    RETURNING c.account_id, c.platform, c.platform_channel_id, c.login, g.set_text, g.name
), heard AS (
    INSERT INTO events_outbox (type, topics, payload)
    SELECT 'channel.active_set_changed',
           ARRAY['channel:' || platform || ':' || platform_channel_id],
           '{"set_id": null}'::jsonb
      FROM cleared
)
INSERT INTO notifications (id, account_id, kind, payload)
SELECT gen_random_uuid(), account_id, 'channel.active_set_changed',
       jsonb_build_object('platform', platform, 'channel_id', platform_channel_id,
                          'login', login, 'set_id', set_text, 'set_name', name,
                          'reason', 'editor_removed')
  FROM cleared;

-- 3. A webhook is whoever's set its URL (ADR 0034), but one whose URL an editor changed used to
--    stay its maker's. It is that editor's now: the worker turns it off, and tells the owner, when
--    they may no longer manage the channel. The log keeps a URL's host only, so a change that shows
--    nothing counts as one of the rest of the URL.
UPDATE webhooks w SET created_by = last.editor
  FROM (SELECT DISTINCT ON (h.id) h.id, a.actor_account_id AS editor
          FROM webhooks h
          JOIN channels c ON c.id = h.channel_id AND c.account_id = h.created_by
          JOIN audit_log a ON a.target_kind = 'webhook' AND a.action = 'channel.webhook_updated'
                          AND ulid_to_uuid(a.target_id) = h.id
         WHERE a.before_json ->> 'url' <> a.after_json ->> 'url' OR a.before_json = a.after_json
         ORDER BY h.id, a.created_at DESC, a.id DESC) last
 WHERE w.id = last.id AND last.editor <> w.created_by;
