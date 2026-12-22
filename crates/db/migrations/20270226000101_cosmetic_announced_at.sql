-- When a badge or paint was first announced as released (`cosmetic.released` on the `cosmetics`
-- topic): set once, the first time it is held or for sale, so it is announced once ever.
ALTER TABLE badges ADD COLUMN announced_at timestamptz;
ALTER TABLE paints ADD COLUMN announced_at timestamptz;

-- Those released already were in effect announced (their `cosmetic.updated` went out): no
-- announcement for them now.
UPDATE badges c SET announced_at = c.created_at
 WHERE EXISTS (SELECT 1 FROM badge_entitlements e WHERE e.badge_id = c.id)
    OR EXISTS (SELECT 1 FROM cosmetic_selections w WHERE w.badge_id = c.id)
    OR EXISTS (SELECT 1 FROM shop_item_cosmetics s WHERE s.badge_id = c.id);
UPDATE paints c SET announced_at = c.created_at
 WHERE EXISTS (SELECT 1 FROM paint_entitlements e WHERE e.paint_id = c.id)
    OR EXISTS (SELECT 1 FROM cosmetic_selections w WHERE w.paint_id = c.id)
    OR EXISTS (SELECT 1 FROM shop_item_cosmetics s WHERE s.paint_id = c.id);

-- Webhooks may ask for `cosmetic.released` too: the fan-out learns the new type.
CREATE OR REPLACE FUNCTION webhooks_fan_out() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF NEW.type NOT IN ('set.emote_added', 'set.emote_removed', 'set.emote_renamed',
                        'channel.active_set_changed', 'emote.updated',
                        'cosmetic.created', 'cosmetic.updated', 'cosmetic.released',
                        'cosmetic.deleted') THEN
        RETURN NULL;
    END IF;
    WITH matched AS (
        SELECT w.id, w.channel_id FROM webhooks w
         WHERE w.enabled AND w.topic = ANY (NEW.topics) AND NEW.type = ANY (w.event_types)
        UNION ALL
        SELECT w.id, w.channel_id FROM webhooks w
         WHERE NEW.type LIKE 'cosmetic.%' AND 'cosmetics' = ANY (NEW.topics)
           AND w.enabled
           AND w.event_types && ARRAY['cosmetic.created', 'cosmetic.updated', 'cosmetic.released',
                                          'cosmetic.deleted']
           AND NEW.type = ANY (w.event_types)
    ), judged AS (
        SELECT m.id,
               (SELECT count(*) FROM webhook_deliveries d
                 WHERE d.webhook_id = m.id AND d.state = 'pending') >= 100
            OR (SELECT count(*) FROM webhook_deliveries d JOIN webhooks c ON c.id = d.webhook_id
                 WHERE c.channel_id = m.channel_id AND d.state = 'pending') >= 300 AS full
          FROM matched m
    ), made AS (
        INSERT INTO webhook_deliveries (webhook_id, event_id, event_type, body, state, error, finished_at)
        SELECT j.id, NEW.id, NEW.type,
               jsonb_build_object('id', NEW.id::text, 'type', NEW.type,
                                  'created_at', NEW.created_at, 'data', NEW.payload),
               CASE WHEN j.full THEN 'failed' ELSE 'pending' END,
               CASE WHEN j.full THEN 'dropped: too many deliveries waiting' END,
               CASE WHEN j.full THEN now() END
          FROM judged j
        RETURNING id, state
    )
    INSERT INTO jobs (kind, payload, max_attempts)
    SELECT 'webhook.deliver', jsonb_build_object('delivery_id', made.id), 8
      FROM made WHERE made.state = 'pending';
    RETURN NULL;
END;
$$;
