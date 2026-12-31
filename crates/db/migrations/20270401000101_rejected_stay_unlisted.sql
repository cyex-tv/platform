-- A reviewer lists an emote, keeps it unlisted, or deletes it (ADR 0113). There is no verdict in
-- between any more, so emotes rejected before become unlisted ones: open by link, addable, and in
-- the sets they are still in. Both approvals stay denied, with who decided it and why. The
-- triggers on emotes keep `unlisted` right and move the versions of the sets that hold one.
--
-- One whose picture was taken down since stays closed.
UPDATE emotes e
   SET state = 'approved', listing_review = 'denied', updated_at = now()
 WHERE e.state = 'rejected'
   AND NOT EXISTS (SELECT 1 FROM files f JOIN blocked_images b
                             ON b.sha256 = f.sha256 OR b.pixel_hash = f.pixel_hash
                    WHERE f.id = e.file_id);
