-- The emote block list compares decoded pixels too (additive).
ALTER TABLE blocked_images
    ADD COLUMN pixel_hash bytea CHECK (pixel_hash IS NULL OR length(pixel_hash) = 32);
CREATE INDEX blocked_images_pixels ON blocked_images (pixel_hash) WHERE pixel_hash IS NOT NULL;

UPDATE blocked_images b SET pixel_hash = f.pixel_hash
  FROM files f WHERE f.sha256 = b.sha256 AND f.pixel_hash IS NOT NULL;

-- A dHash with next to nothing set says nothing about a picture (`similar::SET_BITS_MIN`), so it
-- is no longer kept or compared.
UPDATE blocked_images SET dhash = NULL
 WHERE sha256 IS NOT NULL AND bit_count(dhash::bit(64)) < 6;

-- A takedown whose picture looked like one on the list already added no entry of its own. Each file
-- taken down gets one, so the same bytes stay refused whatever the other entry says.
INSERT INTO blocked_images (id, sha256, pixel_hash, reason)
SELECT gen_random_uuid(), f.sha256, f.pixel_hash, 'takedown'
  FROM files f
 WHERE EXISTS (SELECT 1 FROM emotes e WHERE e.file_id = f.id AND e.state = 'taken_down')
ON CONFLICT (sha256) DO NOTHING;

-- emotes.blocks_view and emotes.blocks_lift: the built-in Admin role.
INSERT INTO role_permissions (role_id, permission, effect)
SELECT r.id, p.name, 'allow'
  FROM roles r CROSS JOIN (VALUES ('emotes.blocks_view'), ('emotes.blocks_lift')) AS p (name)
 WHERE r.system = 'admin'
ON CONFLICT DO NOTHING;
