//! Duplicate check: emotes whose picture is the same as, or close to, a file being uploaded or
//! an emote in review (owner decision 2026-12-11).
//!
//! - Identical: the same file bytes (`files.sha256`) or the same decoded pixels
//!   (`files.pixel_hash`). An upload like that is refused.
//! - Close: the first frame's dHash differs in at most [`WARN_BITS`] of 64 bits (90% alike or
//!   more), and in at most a quarter of the bits either picture sets. An upload like that is
//!   warned about, once, and may go ahead.
//!
//! Why the second half: a dHash bit is set where the picture gets darker to the right, so the
//! see-through or flat parts of an emote are all zeros. Two emotes that are mostly empty agree on
//! those zeros whatever they show (a logo of three bars and a banana, six bits apart, sixteen set
//! between them), so the zeros they share say nothing. A hash with next to nothing set can't be
//! compared at all; then only an identical picture matches.
//!
//! Never counted: the uploader's own emotes, and emotes in the same seasonal family (or linked
//! as a version) as the original of a seasonal upload or as the emote in review. Anyone may
//! suggest a link, so one no moderator approved doesn't excuse an identical picture.
//!
//! An upload is only refused for an emote someone could open ([`cyex_tv_shared::model::EmoteState::open`]):
//! a private one still in review and a rejected one stop nobody.
//!
//! Cost: one query. The exact lookups use the unique `sha256` index and `files_pixel_hash`; the
//! close ones use the seven slice indexes of `files.dhash` (migration `20270131000101`): six
//! differing bits can touch at most six of seven slices, so every close hash shares one whole
//! slice with the query. Each slice is 9 or 10 bits, so one slice matches about 1 file in 512,
//! and the real Hamming distance is checked only on those rows (about 14,000 of 1,000,000 at
//! the most, fewer when slices repeat), then joined to `emotes` through `emotes_file_id`.

use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::error::DbResult;

/// How many of the 64 dHash bits may differ for a picture to count as close (90% alike).
pub const WARN_BITS: i32 = 6;
/// Of the bits set in either hash, at most one in this many may differ.
pub const SET_BITS_PER_DIFFERENCE: i32 = 4;
/// Two hashes with fewer bits than this set between them are never close.
pub const SET_BITS_MIN: i32 = 6;
/// Matches one check returns at most.
pub const MATCHES_MAX: i64 = 3;

/// The slices of the dHash the indexes cover: (shift, mask). Together they are all 64 bits once.
pub const SLICES: [(u32, i64); 7] = [
    (0, 511),
    (9, 511),
    (18, 511),
    (27, 511),
    (36, 511),
    (45, 511),
    (54, 1023),
];

/// How alike two pictures are, 0 to 100, from the number of dHash bits that differ.
pub fn similarity_percent(bits: i32) -> u8 {
    let alike = (64 - bits.clamp(0, 64)) * 100;
    // Rounded to the nearest whole percent.
    u8::try_from((alike + 32) / 64).unwrap_or(100)
}

/// Whether two dHashes are close enough to warn about (what the query checks).
pub fn is_close(a: i64, b: i64) -> bool {
    let differ = (a ^ b).count_ones().cast_signed();
    let set = (a | b).count_ones().cast_signed();
    differ <= WARN_BITS && set >= SET_BITS_MIN && differ * SET_BITS_PER_DIFFERENCE <= set
}

/// One slice of a hash, as the indexes keep it (what the SQL computes with shift and mask).
pub fn slice_of(dhash: i64, index: usize) -> i64 {
    let (shift, mask) = SLICES[index];
    (dhash >> shift) & mask
}

/// The SQL of slice `index` of `column`, written exactly as the migration's index has it.
fn slice_sql(column: &str, index: usize) -> String {
    let (shift, mask) = SLICES[index];
    format!("(({column} >> {shift}) & {mask})")
}

/// What to look for.
#[derive(Clone, Debug)]
pub struct Lookup<'a> {
    pub sha256: &'a [u8],
    pub pixel_hash: Option<&'a [u8]>,
    /// The first frame's dHash; none (an old file without one) looks for identical files only.
    pub dhash: Option<i64>,
    /// Emotes of these accounts never count (the owner, and an editor uploading for them).
    pub own: &'a [Uuid],
    /// An emote that is never a match, nor are its seasonal family or the versions linked to it:
    /// the original of a seasonal upload, or the emote under review.
    pub related_to: Option<Uuid>,
    /// Review: every emote that isn't deleted may match. Otherwise only an emote anyone could see
    /// (listed) may be a close match, so an upload never learns of one it couldn't find in
    /// search. An identical match counts when anyone could open the emote.
    pub reveal_all: bool,
    pub limit: i64,
}

/// An emote that looks like the one asked about.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct Match {
    pub emote_id: Uuid,
    /// How many of the 64 dHash bits differ.
    pub bits: i32,
    /// The same file or the same pixels.
    pub identical: bool,
    /// Listed: anyone can see it (so it may be named in an upload's answer).
    pub listed: bool,
}

impl Match {
    pub fn similarity(&self) -> u8 {
        if self.identical {
            100
        } else {
            similarity_percent(self.bits)
        }
    }
}

fn sql() -> String {
    let near = (0..SLICES.len())
        .map(|i| {
            format!(
                "{} = {}",
                slice_sql("f.dhash", i),
                slice_sql("$3::bigint", i)
            )
        })
        .collect::<Vec<_>>()
        .join(" OR ");
    let listed = format!("({})", crate::search::LISTED_EMOTE);
    let identical = "(f.sha256 = $1 OR coalesce(f.pixel_hash = $2, false))";
    format!(
        "SELECT * FROM (
             SELECT e.id AS emote_id,
                    CASE WHEN f.dhash IS NULL OR $3::bigint IS NULL THEN 64
                         ELSE bit_count((f.dhash # $3::bigint)::bit(64))::int END AS bits,
                    {identical} AS identical,
                    (e.state = 'approved' OR (e.state = 'pending' AND NOT e.private)) AS open,
                    {listed} AS listed,
                    e.created_at
             FROM files f
             JOIN emotes e ON e.file_id = f.id AND e.deleted_at IS NULL
             WHERE (f.sha256 = $1
                    OR f.pixel_hash = $2
                    OR (f.dhash IS NOT NULL AND ({near})
                        AND bit_count((f.dhash # $3::bigint)::bit(64)) <= $4
                        AND bit_count((f.dhash | $3::bigint)::bit(64)) >= greatest({SET_BITS_MIN},
                            {SET_BITS_PER_DIFFERENCE} * bit_count((f.dhash # $3::bigint)::bit(64)))))
               AND (e.owner_account_id IS NULL OR e.owner_account_id <> ALL($5))
               AND ($6::uuid IS NULL OR (
                    e.id <> $6
                    AND NOT EXISTS (SELECT 1 FROM emote_family_members a
                                    JOIN emote_family_members b ON b.family_id = a.family_id
                                    WHERE a.emote_id = $6 AND b.emote_id = e.id)
                    AND NOT EXISTS (SELECT 1 FROM seasonal_links l
                                    WHERE (l.state = 'approved'
                                           OR (l.state = 'pending' AND NOT {identical}))
                                      AND ((l.version_emote_id = e.id
                                            AND l.family_id = (SELECT family_id FROM emote_family_members
                                                               WHERE emote_id = $6))
                                        OR (l.version_emote_id = $6 AND l.original_emote_id = e.id)))))
         ) m
         WHERE $7 OR (m.identical AND m.open) OR m.listed
         ORDER BY m.identical DESC, m.bits, m.created_at, m.emote_id
         LIMIT $8"
    )
}

/// The emotes that look like emote `emote`, for the review queue: everything not deleted may
/// match ([`Lookup::reveal_all`]); its own emotes, itself, its family and its linked versions
/// don't. Empty when it has no file.
pub async fn find_for_emote(
    conn: &mut PgConnection,
    emote: Uuid,
    limit: i64,
) -> DbResult<Vec<Match>> {
    #[derive(FromRow)]
    struct Mine {
        owner_account_id: Option<Uuid>,
        sha256: Vec<u8>,
        pixel_hash: Option<Vec<u8>>,
        dhash: Option<i64>,
    }
    let me: Option<Mine> = sqlx::query_as(
        "SELECT e.owner_account_id, f.sha256, f.pixel_hash, f.dhash
         FROM emotes e JOIN files f ON f.id = e.file_id WHERE e.id = $1",
    )
    .bind(emote)
    .fetch_optional(&mut *conn)
    .await?;
    let Some(me) = me else {
        return Ok(Vec::new());
    };
    let own: Vec<Uuid> = me.owner_account_id.into_iter().collect();
    find(
        conn,
        &Lookup {
            sha256: &me.sha256,
            pixel_hash: me.pixel_hash.as_deref(),
            dhash: me.dhash,
            own: &own,
            related_to: Some(emote),
            reveal_all: true,
            limit,
        },
    )
    .await
}

/// The emotes that look like `lookup`: identical ones first, then the closest, at most
/// `lookup.limit`.
pub async fn find(conn: &mut PgConnection, lookup: &Lookup<'_>) -> DbResult<Vec<Match>> {
    Ok(sqlx::query_as(&sql())
        .bind(lookup.sha256)
        .bind(lookup.pixel_hash)
        .bind(lookup.dhash)
        .bind(WARN_BITS)
        .bind(lookup.own)
        .bind(lookup.related_to)
        .bind(lookup.reveal_all)
        .bind(lookup.limit)
        .fetch_all(conn)
        .await?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn six_of_sixty_four_bits_is_the_ninety_percent_edge() {
        let full = 0x0F0F_0F0F_0F0F_0F0F_i64;
        assert!(is_close(full, full) && is_close(full, full ^ 0b11_1111));
        assert!(!is_close(full, full ^ 0b111_1111));
        assert_eq!(similarity_percent(0), 100);
        assert_eq!(similarity_percent(6), 91);
        assert_eq!(similarity_percent(7), 89);
        assert_eq!(similarity_percent(64), 0);
        // 90% of 64 bits is 57.6: six bits is the most that stays at or above it.
        assert!(f64::from(64 - WARN_BITS) / 64.0 >= 0.9);
        assert!(f64::from(64 - WARN_BITS - 1) / 64.0 < 0.9);
    }

    #[test]
    fn empty_space_in_common_is_not_a_likeness() {
        // The cyex logo and an emote of a banana, both on a see-through ground (2026/12/23).
        let logo: i64 = 0b0001110000011100000011000000000000000000000011000001110000011100;
        let banana: i64 = 0b0000110000001100000011000000000000000000000000000001000000011100;
        assert_eq!((logo ^ banana).count_ones(), 6);
        assert!(!is_close(logo, banana));
        // A copy of the logo a bit or two off still counts.
        assert!(is_close(logo, logo ^ 0b100));
        assert!(is_close(logo, logo ^ 0b1100));
        // Nothing set, or next to nothing: nothing to compare.
        assert!(!is_close(0, 0));
        assert!(!is_close(0b111, 0b111));
    }

    #[test]
    fn identical_is_a_hundred_whatever_the_bits() {
        let m = Match {
            emote_id: Uuid::nil(),
            bits: 5,
            identical: true,
            listed: true,
        };
        assert_eq!(m.similarity(), 100);
    }

    #[test]
    fn the_slices_cover_every_bit_once() {
        let mut seen = 0u64;
        for (shift, mask) in SLICES {
            let bits = (u64::try_from(mask).unwrap()) << shift;
            assert_eq!(seen & bits, 0, "slices overlap at shift {shift}");
            seen |= bits;
        }
        assert_eq!(seen, u64::MAX);
    }

    #[test]
    fn a_close_hash_always_shares_a_slice() {
        // Flip every combination of up to WARN_BITS bits spread over a spread of seeds: a
        // pseudo-random walk is enough, the pigeonhole argument is the proof.
        let mut state = 0x9E37_79B9_7F4A_7C15_u64;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        for _ in 0..20_000 {
            let a = next();
            let mut b = a;
            let flips = usize::try_from(next() % 7).unwrap();
            for _ in 0..flips {
                b ^= 1 << (next() % 64);
            }
            let (a, b) = (
                i64::from_ne_bytes(a.to_ne_bytes()),
                i64::from_ne_bytes(b.to_ne_bytes()),
            );
            let bits = i32::try_from((a ^ b).count_ones()).unwrap();
            assert!(bits <= WARN_BITS);
            assert!(
                (0..SLICES.len()).any(|i| slice_of(a, i) == slice_of(b, i)),
                "{a:x} and {b:x} share no slice"
            );
        }
    }

    #[test]
    fn the_migration_indexes_the_slices_the_query_uses() {
        let migration = include_str!("../migrations/20270131000101_duplicate_check.sql");
        for i in 0..SLICES.len() {
            let expr = slice_sql("dhash", i);
            assert!(
                migration.contains(&format!("files_dhash_s{i} ON files ({expr})")),
                "slice {i} ({expr}) is not indexed the way the query writes it"
            );
        }
    }

    #[test]
    fn the_query_uses_every_slice() {
        let text = sql();
        for i in 0..SLICES.len() {
            assert!(text.contains(&slice_sql("f.dhash", i)));
        }
    }
}
