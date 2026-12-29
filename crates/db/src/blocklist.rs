//! The emote image blocklist. See `20261118000003_blocklist.sql`.
//!
//! An entry blocks the file itself (its sha256), any file that decodes to the same pixels
//! (`pixel_hash`), and pictures whose dHash is close. The dHash follows the rule of
//! [`crate::similar`]: one with next to nothing set says nothing about a picture (a blank frame, a
//! flat colour and dark text on a see-through ground all hash to about zero), so it neither blocks
//! anything nor is kept.

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::error::DbResult;
use crate::ids::new_id;
use crate::similar::{SET_BITS_MIN, SET_BITS_PER_DIFFERENCE};
use sqlx::{FromRow, PgConnection};

/// How many dHash bits may differ for an upload to count as a blocked image.
pub const DHASH_DISTANCE: i32 = 4;

/// The reason, if a picture is blocked: its sha256 or decoded pixels are on the list, or any of
/// its frame hashes is within [`DHASH_DISTANCE`] bits of a blocked one.
pub async fn check_picture(
    conn: &mut PgConnection,
    sha256: &[u8; 32],
    pixel_hash: Option<&[u8; 32]>,
    dhashes: &[i64],
) -> DbResult<Option<String>> {
    Ok(sqlx::query_scalar(&format!(
        "SELECT reason FROM blocked_images b
         WHERE b.sha256 = $1 OR b.pixel_hash = $2
            OR (b.dhash IS NOT NULL AND EXISTS (
                SELECT 1 FROM unnest($3::bigint[]) AS h
                WHERE bit_count((b.dhash # h)::bit(64)) <= $4
                  AND bit_count((b.dhash | h)::bit(64)) >= greatest({SET_BITS_MIN},
                      {SET_BITS_PER_DIFFERENCE} * bit_count((b.dhash # h)::bit(64)))))
         ORDER BY (b.sha256 = $1) DESC NULLS LAST
         LIMIT 1"
    ))
    .bind(&sha256[..])
    .bind(pixel_hash.map(|p| &p[..]))
    .bind(dhashes)
    .bind(DHASH_DISTANCE)
    .fetch_optional(conn)
    .await?)
}

/// [`check_picture`] without the pixel hash.
pub async fn check_frames(
    conn: &mut PgConnection,
    sha256: &[u8; 32],
    dhashes: &[i64],
) -> DbResult<Option<String>> {
    check_picture(conn, sha256, None, dhashes).await
}

/// Whether the file itself is on the list. A takedown puts every file it takes down there.
pub async fn blocks_file(conn: &mut PgConnection, sha256: &[u8]) -> DbResult<bool> {
    Ok(
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM blocked_images WHERE sha256 = $1)")
            .bind(sha256)
            .fetch_one(conn)
            .await?,
    )
}

/// A dHash worth keeping: with fewer bits set it is never close to another.
fn telling(dhash: i64) -> bool {
    dhash.count_ones().cast_signed() >= SET_BITS_MIN
}

/// Adds an entry by its hashes.
pub async fn add(
    conn: &mut PgConnection,
    sha256: Option<&[u8; 32]>,
    dhash: Option<i64>,
    reason: &str,
    created_by: Option<Uuid>,
) -> DbResult<Uuid> {
    Ok(sqlx::query_scalar(
        "INSERT INTO blocked_images (id, sha256, dhash, reason, created_by)
         VALUES ($1, $2, $3, $4, $5)
         RETURNING id",
    )
    .bind(new_id())
    .bind(sha256.map(|s| &s[..]))
    .bind(dhash.filter(|h| telling(*h)))
    .bind(reason)
    .bind(created_by)
    .fetch_one(conn)
    .await?)
}

/// Blocks a stored file by everything known of it, whatever else is on the list. The caller (a
/// takedown) writes the audit row around this.
pub async fn block_file(
    conn: &mut PgConnection,
    file_id: Uuid,
    reason: &str,
    created_by: Uuid,
) -> DbResult<()> {
    sqlx::query(&format!(
        "INSERT INTO blocked_images (id, sha256, pixel_hash, dhash, reason, created_by)
         SELECT $1, f.sha256, f.pixel_hash,
                CASE WHEN bit_count(f.dhash::bit(64)) >= {SET_BITS_MIN} THEN f.dhash END, $3, $4
           FROM files f WHERE f.id = $2
         ON CONFLICT (sha256) DO UPDATE
            SET pixel_hash = excluded.pixel_hash, dhash = excluded.dhash"
    ))
    .bind(new_id())
    .bind(file_id)
    .bind(reason)
    .bind(created_by)
    .execute(conn)
    .await?;
    Ok(())
}

/// An entry as staff see it, with an emote made from the file when there is one.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct Block {
    pub id: Uuid,
    /// None for an entry that only knows how the picture looks.
    pub sha256: Option<Vec<u8>>,
    pub reason: String,
    pub created_by: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub emote_id: Option<Uuid>,
    pub emote_name: Option<String>,
}

const BLOCK: &str = "b.id, b.sha256, b.reason, b.created_by, b.created_at,
    e.id AS emote_id, e.name AS emote_name";
/// The oldest emote made from the blocked file.
const ITS_EMOTE: &str = "LEFT JOIN files f ON f.sha256 = b.sha256
    LEFT JOIN LATERAL (SELECT x.id, x.name FROM emotes x
                       WHERE x.file_id = f.id AND x.state = 'taken_down'
                       ORDER BY x.id LIMIT 1) e ON true";

/// The entries, newest first, and how many there are; with `sha256`, only that file's.
pub async fn list(
    conn: &mut PgConnection,
    sha256: Option<&[u8; 32]>,
    limit: i64,
    offset: i64,
) -> DbResult<(Vec<Block>, i64)> {
    let sha256 = sha256.map(|s| &s[..]);
    let rows = sqlx::query_as(&format!(
        "SELECT {BLOCK} FROM blocked_images b {ITS_EMOTE}
          WHERE $1::bytea IS NULL OR b.sha256 = $1
          ORDER BY b.created_at DESC, b.id DESC LIMIT $2 OFFSET $3"
    ))
    .bind(sha256)
    .bind(limit)
    .bind(offset)
    .fetch_all(&mut *conn)
    .await?;
    let total = sqlx::query_scalar(
        "SELECT count(*) FROM blocked_images WHERE $1::bytea IS NULL OR sha256 = $1",
    )
    .bind(sha256)
    .fetch_one(conn)
    .await?;
    Ok((rows, total))
}

/// Takes an entry off the list: the same picture may be uploaded again. The entry, or `None` when
/// there was none.
pub async fn lift(conn: &mut PgConnection, id: Uuid) -> DbResult<Option<Block>> {
    let found: Option<Block> = sqlx::query_as(&format!(
        "SELECT {BLOCK} FROM blocked_images b {ITS_EMOTE} WHERE b.id = $1 FOR UPDATE OF b"
    ))
    .bind(id)
    .fetch_optional(&mut *conn)
    .await?;
    if found.is_some() {
        sqlx::query("DELETE FROM blocked_images WHERE id = $1")
            .bind(id)
            .execute(conn)
            .await?;
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hash_with_next_to_nothing_set_is_not_kept() {
        for blank in [0, 0b1, 0b1_1111, i64::MIN] {
            assert!(!telling(blank), "{blank:b}");
        }
        assert!(telling(0b11_1111) && telling(-1));
    }
}
