-- Duplicate check for uploads and the review queue. Additive.
--
-- `files.pixel_hash`: a SHA-256 of the decoded frames (cyex_tv_media::pixel_hash), so two files
-- that show exactly the same picture match whatever format they are saved in. Filled when a
-- file is uploaded (or uploaded again); older files have none and are found by `sha256` and
-- the dHash only.
ALTER TABLE files ADD COLUMN pixel_hash bytea CHECK (pixel_hash IS NULL OR length(pixel_hash) = 32);

CREATE INDEX files_pixel_hash ON files (pixel_hash) WHERE pixel_hash IS NOT NULL;

-- "At most 6 of 64 dHash bits differ" without reading every file: cut the hash into 7 slices
-- (six of 9 bits, one of 10). Six differing bits touch at most six slices, so a close hash
-- always shares a whole slice with the query. `db::similar` looks the slices up here and checks
-- the real distance on the few rows that come back. The expressions are written out exactly as
-- `crates/db/src/similar.rs` builds them (a test keeps the two in step).
CREATE INDEX files_dhash_s0 ON files (((dhash >> 0) & 511)) WHERE dhash IS NOT NULL;
CREATE INDEX files_dhash_s1 ON files (((dhash >> 9) & 511)) WHERE dhash IS NOT NULL;
CREATE INDEX files_dhash_s2 ON files (((dhash >> 18) & 511)) WHERE dhash IS NOT NULL;
CREATE INDEX files_dhash_s3 ON files (((dhash >> 27) & 511)) WHERE dhash IS NOT NULL;
CREATE INDEX files_dhash_s4 ON files (((dhash >> 36) & 511)) WHERE dhash IS NOT NULL;
CREATE INDEX files_dhash_s5 ON files (((dhash >> 45) & 511)) WHERE dhash IS NOT NULL;
CREATE INDEX files_dhash_s6 ON files (((dhash >> 54) & 1023)) WHERE dhash IS NOT NULL;
