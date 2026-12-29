-- Who may edit an account is something its owner always hears of (ADR 0014): `editor.added`,
-- `editor.changed` and `editor.removed` can't be switched off any more, so nobody has them off.
UPDATE account_prefs
   SET notify_off = array(SELECT k FROM unnest(notify_off) WITH ORDINALITY AS t (k, n)
                           WHERE k NOT IN ('editor.added', 'editor.changed', 'editor.removed')
                           ORDER BY n)
 WHERE notify_off && ARRAY['editor.added', 'editor.changed', 'editor.removed'];
