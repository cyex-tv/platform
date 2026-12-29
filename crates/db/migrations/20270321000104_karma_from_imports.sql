-- Points from imports don't count towards instant approval (ADR 0041, amendment 4). Additive: how
-- many of an account's points came from imports.
ALTER TABLE uploader_karma
    ADD COLUMN from_imports integer NOT NULL DEFAULT 0 CHECK (from_imports >= 0);

-- What imports gave since the last reset, as far as the points still hold it: time took some off,
-- and the history doesn't say from which.
UPDATE uploader_karma k SET from_imports = least(i.given, greatest(k.points, 0))
  FROM (SELECT e.account_id, sum(e.delta)::integer AS given
          FROM uploader_karma_events e
         WHERE e.kind = 'imported'
           AND NOT EXISTS (SELECT 1 FROM uploader_karma_events r
                            WHERE r.account_id = e.account_id AND r.kind = 'reset' AND r.at >= e.at)
         GROUP BY e.account_id) i
 WHERE i.account_id = k.account_id AND i.given > 0;
