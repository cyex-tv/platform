# 0003: File storage and CDN

- Status: accepted
- Date: 2026/11/16

## Context
Emote files are small, immutable once processed, and read far more often than written. Egress cost is the main cost.

## Decision
- **Cloudflare R2**, served through `cdn.cyex.tv` (custom domain on the bucket).
- Key layout:
  - `emotes/{sha256}/{variant}` with variants `1x.webp … 4x.webp`, `1x.avif … 4x.avif`, `1x_static.webp …` for animated emotes;
  - `originals/{sha256}`, never public;
  - `cosmetics/` reserved for the later cosmetics phase (used since ADR 0015: `cosmetics/{badges,paints}/{sha256}/`, originals at `originals/cosmetics/{sha256}`).
- Content-addressed by the hash of the original, so a duplicate upload reuses the files and URLs never change.
- `Cache-Control: public, max-age=31536000, immutable` on derivatives. A takedown deletes the objects and purges their folder on the CDN.
- The files of an emote stay while it can be restored (7 days after its deletion). Then the worker's clean-up deletes and purges them, unless another emote uses them. The same bytes uploaded again are stored and processed anew.
- A job that removes files (`files.delete`, `avatar.delete`, `offline_screen.delete`) never gives up for good: one that ran out of attempts goes back in the queue at the next clean-up, with an error in the log. So it can run long after it was asked for, and looks again first, under the lock an upload of the same bytes takes: a file that was uploaded again since staff lifted its block stays.
- Local dev uses an S3-compatible server with the same API (MinIO first; Versity Gateway since MinIO stopped publishing images, 2026/11/16).
- The API and the worker use the same key, which reads and writes the whole bucket: the API stores the originals people upload, the worker makes the derivatives and removes files. Browsers get signed links only to upload (ADR 0036, 0093), never to read an original.

## Consequences
- No egress fees, and the same Cloudflare account as DNS.
- Takedowns need a purge call as well as a delete. That is part of the takedown flow (Phase 7).
