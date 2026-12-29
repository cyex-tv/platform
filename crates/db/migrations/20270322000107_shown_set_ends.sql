-- Whether a set that `for_account`'s channels show, or go back to after a set schedule, goes when
-- `for_editor` loses the place that let them pick it (ADR 0014, ADR 0048): `for_editor`'s own set,
-- and a third account's once nobody left there manages it, neither `for_account` nor an editor of
-- it who may pick a channel's set. Whoever owns a set decides what the chat shows.
CREATE FUNCTION shown_set_ends(for_account uuid, for_editor uuid, shown uuid) RETURNS boolean
    LANGUAGE sql STABLE AS $$
    SELECT s.owner_account_id <> for_account
           AND (s.owner_account_id = for_editor
                OR NOT EXISTS (
                    SELECT 1
                      FROM (SELECT for_account AS id
                            UNION ALL
                            SELECT a.editor_id FROM account_editors a
                             WHERE a.account_id = for_account
                               AND a.permissions && ARRAY['sets', 'channels']) picker
                     WHERE picker.id = s.owner_account_id
                        OR EXISTS (
                            SELECT 1 FROM account_editors e
                             WHERE e.account_id = s.owner_account_id AND e.editor_id = picker.id
                               AND 'sets' = ANY (e.permissions)
                               AND (e.all_sets OR EXISTS (
                                       SELECT 1 FROM account_editor_sets l
                                        WHERE l.account_id = e.account_id
                                          AND l.editor_id = e.editor_id
                                          AND l.set_id = s.id)))))
      FROM emote_sets s
     WHERE s.id = shown
$$;
