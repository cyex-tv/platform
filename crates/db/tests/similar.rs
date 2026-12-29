//! The duplicate check against a real Postgres: identical files and pixels, the 6-of-64-bit
//! edge, the uploader's own emotes, seasonal families, what an upload may be told about, and
//! that the slice indexes find what a full scan would. Runs when `CYEX_TV_TEST_DATABASE_URL`
//! is set and skips otherwise.

mod common;

use common::TestDb;
use cyex_tv_db::accounts::{self, Profile};
use cyex_tv_db::emotes::{self, NewEmote};
use cyex_tv_db::files;
use cyex_tv_db::seasonal as fam;
use cyex_tv_db::similar::{self, Lookup, WARN_BITS};
use cyex_tv_shared::model::{ApprovalState, Platform};
use sqlx::PgConnection;
use uuid::Uuid;

macro_rules! db {
    () => {
        match TestDb::new().await {
            Some(db) => db,
            None => return,
        }
    };
}

async fn account(conn: &mut PgConnection, twitch_id: &str) -> Uuid {
    let login = format!("dupe{twitch_id}");
    accounts::sign_in(
        conn,
        Profile {
            platform: Platform::Twitch,
            platform_user_id: twitch_id,
            login: &login,
            display_name: &login,
            avatar: None,
        },
    )
    .await
    .unwrap()
    .account
    .id
}

/// An emote with a file of its own: `n` makes the sha256, `pixels` the pixel hash.
async fn emote(
    conn: &mut PgConnection,
    owner: Uuid,
    name: &str,
    n: u8,
    dhash: i64,
    pixels: Option<u8>,
    listed: bool,
) -> Uuid {
    let sha = [n; 32];
    let key = format!("originals/dupe{n}");
    let (file, _) = files::insert_or_get(
        conn,
        &files::NewFile {
            sha256: &sha,
            dhash: Some(dhash),
            mime: "image/png",
            width: 32,
            height: 32,
            frame_count: 1,
            storage_key: &key,
        },
    )
    .await
    .unwrap();
    if let Some(p) = pixels {
        files::set_pixel_hash(conn, file.id, &[p; 32])
            .await
            .unwrap();
    }
    let e = emotes::create(
        conn,
        &NewEmote {
            owner_account_id: owner,
            file_id: Some(file.id),
            name,
            ..NewEmote::default()
        },
    )
    .await
    .unwrap();
    if listed {
        emotes::decide_listing(conn, e.id, ApprovalState::Approved, owner, None, false)
            .await
            .unwrap()
            .unwrap();
    }
    e.id
}

/// `dhash` with its lowest `bits` bits flipped.
fn flipped(dhash: i64, bits: u32) -> i64 {
    dhash ^ ((1i64 << bits) - 1)
}

#[allow(clippy::too_many_arguments)]
fn lookup<'a>(
    sha: &'a [u8],
    pixels: Option<&'a [u8]>,
    dhash: i64,
    own: &'a [Uuid],
    related_to: Option<Uuid>,
    reveal_all: bool,
) -> Lookup<'a> {
    Lookup {
        sha256: sha,
        pixel_hash: pixels,
        dhash: Some(dhash),
        own,
        related_to,
        reveal_all,
        limit: 3,
    }
}

const BASE: i64 = 0x0F0F_3C3C_A5A5_1234;

#[tokio::test]
async fn the_threshold_is_six_bits_and_own_emotes_never_count() {
    let db = db!();
    let mut c = db.conn().await;
    let me = account(&mut c, "1").await;
    let them = account(&mut c, "2").await;
    let near = emote(
        &mut c,
        them,
        "near",
        1,
        flipped(BASE, WARN_BITS as u32),
        None,
        true,
    )
    .await;
    let far = emote(
        &mut c,
        them,
        "far",
        2,
        flipped(BASE, WARN_BITS as u32 + 1),
        None,
        true,
    )
    .await;
    let mine = emote(&mut c, me, "mine", 3, BASE, None, true).await;
    let new_sha = [99u8; 32];

    let found = similar::find(&mut c, &lookup(&new_sha, None, BASE, &[me], None, false))
        .await
        .unwrap();
    let ids: Vec<Uuid> = found.iter().map(|m| m.emote_id).collect();
    assert_eq!(
        ids,
        vec![near],
        "6 bits is close, 7 isn't, mine never counts"
    );
    assert_eq!(found[0].bits, 6);
    assert_eq!(found[0].similarity(), 91);
    assert!(!found[0].identical);
    assert!(!ids.contains(&far) && !ids.contains(&mine));

    // Someone else uploading the same picture sees mine too, closest first.
    let found = similar::find(&mut c, &lookup(&new_sha, None, BASE, &[them], None, false))
        .await
        .unwrap();
    assert_eq!(found[0].emote_id, mine);
    assert_eq!(found[0].bits, 0);
    db.close().await;
}

#[tokio::test]
async fn identical_files_and_pixels_match_whatever_the_hash_says() {
    let db = db!();
    let mut c = db.conn().await;
    let me = account(&mut c, "1").await;
    let them = account(&mut c, "2").await;
    // A different dHash on purpose: the exact lookups don't depend on it.
    let same_bytes = emote(&mut c, them, "bytes", 1, !BASE, None, true).await;
    let same_pixels = emote(&mut c, them, "pixels", 2, !BASE, Some(7), false).await;

    let sha = [1u8; 32];
    let found = similar::find(
        &mut c,
        &lookup(&sha, Some(&[7u8; 32]), BASE, &[me], None, false),
    )
    .await
    .unwrap();
    assert_eq!(found.len(), 2);
    assert!(found.iter().all(|m| m.identical && m.similarity() == 100));
    let by = |id: Uuid| found.iter().find(|m| m.emote_id == id).unwrap();
    assert!(by(same_bytes).listed);
    assert!(
        !by(same_pixels).listed,
        "an unlisted emote still blocks, but isn't named"
    );

    // A deleted emote is gone from the check.
    sqlx::query("UPDATE emotes SET deleted_at = now() WHERE id = $1")
        .bind(same_bytes)
        .execute(&mut *c)
        .await
        .unwrap();
    let found = similar::find(&mut c, &lookup(&sha, None, BASE, &[me], None, false))
        .await
        .unwrap();
    assert!(found.is_empty());
    db.close().await;
}

#[tokio::test]
async fn an_upload_is_only_told_about_listed_close_emotes_but_review_sees_all() {
    let db = db!();
    let mut c = db.conn().await;
    let me = account(&mut c, "1").await;
    let them = account(&mut c, "2").await;
    let hidden = emote(&mut c, them, "pending", 1, flipped(BASE, 2), None, false).await;
    let sha = [50u8; 32];

    let upload = similar::find(&mut c, &lookup(&sha, None, BASE, &[me], None, false))
        .await
        .unwrap();
    assert!(upload.is_empty());
    let review = similar::find(&mut c, &lookup(&sha, None, BASE, &[me], None, true))
        .await
        .unwrap();
    assert_eq!(
        review.iter().map(|m| m.emote_id).collect::<Vec<_>>(),
        vec![hidden]
    );
    db.close().await;
}

#[tokio::test]
async fn the_seasonal_family_and_the_emote_itself_are_left_out() {
    let db = db!();
    let mut c = db.conn().await;
    let me = account(&mut c, "1").await;
    let them = account(&mut c, "2").await;
    let original = emote(&mut c, them, "orig", 1, BASE, None, true).await;
    let sibling = emote(&mut c, them, "sibling", 2, flipped(BASE, 1), None, true).await;
    let other = emote(&mut c, them, "other", 3, flipped(BASE, 2), None, true).await;
    let family = fam::ensure_family(&mut c, original, None).await.unwrap();
    assert!(
        fam::add_member(&mut c, family, sibling, them)
            .await
            .unwrap()
    );
    let sha = [60u8; 32];

    // A seasonal upload of `original`: its family doesn't count, other emotes do.
    let found = similar::find(
        &mut c,
        &lookup(&sha, None, BASE, &[me], Some(original), false),
    )
    .await
    .unwrap();
    assert_eq!(
        found.iter().map(|m| m.emote_id).collect::<Vec<_>>(),
        vec![other]
    );

    // Review of `sibling`: itself, its family and nothing else but `other`.
    let found = similar::find(
        &mut c,
        &lookup(
            &[2u8; 32],
            None,
            flipped(BASE, 1),
            &[them],
            Some(sibling),
            true,
        ),
    )
    .await
    .unwrap();
    assert!(
        found.is_empty(),
        "same owner; and the family is left out anyway"
    );
    let found = similar::find(
        &mut c,
        &lookup(
            &[2u8; 32],
            None,
            flipped(BASE, 1),
            &[me],
            Some(sibling),
            true,
        ),
    )
    .await
    .unwrap();
    assert_eq!(
        found.iter().map(|m| m.emote_id).collect::<Vec<_>>(),
        vec![other]
    );
    db.close().await;
}

#[tokio::test]
async fn review_looks_up_an_emote_by_its_own_file() {
    let db = db!();
    let mut c = db.conn().await;
    let a = account(&mut c, "1").await;
    let b = account(&mut c, "2").await;
    let reviewed = emote(&mut c, a, "reviewed", 1, BASE, None, false).await;
    let theirs = emote(&mut c, b, "theirs", 2, flipped(BASE, 3), None, false).await;
    let mine = emote(&mut c, a, "mine", 3, BASE, None, false).await;
    let found = similar::find_for_emote(&mut c, reviewed, 12).await.unwrap();
    // Not itself, not the owner's other emote; an unlisted one of someone else is shown to staff.
    assert_eq!(
        found.iter().map(|m| m.emote_id).collect::<Vec<_>>(),
        vec![theirs]
    );
    assert!(!found.iter().any(|m| m.emote_id == mine));
    db.close().await;
}

#[tokio::test]
async fn the_slice_lookup_finds_what_a_full_scan_finds() {
    let db = db!();
    let mut c = db.conn().await;
    let me = account(&mut c, "1").await;
    let them = account(&mut c, "2").await;
    // Hashes with 0 to 8 bits flipped, each flip at a different place, so every slice gets used.
    for (i, flips) in (0..40u8).zip((0..9u32).cycle()) {
        let mut h = BASE;
        for k in 0..flips {
            h ^= 1 << ((u32::from(i) * 7 + k * 11) % 64);
        }
        emote(&mut c, them, &format!("e{i}"), i + 1, h, None, true).await;
    }
    let sha = [200u8; 32];
    let found = similar::find(
        &mut c,
        &Lookup {
            limit: 100,
            ..lookup(&sha, None, BASE, &[me], None, false)
        },
    )
    .await
    .unwrap();
    let scan: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM files WHERE dhash IS NOT NULL AND bit_count((dhash # $1)::bit(64)) <= $2",
    )
    .bind(BASE)
    .bind(WARN_BITS)
    .fetch_one(&mut *c)
    .await
    .unwrap();
    assert_eq!(i64::try_from(found.len()).unwrap(), scan);
    assert!(found.windows(2).all(|w| w[0].bits <= w[1].bits));
    db.close().await;
}

#[tokio::test]
async fn two_mostly_empty_pictures_are_not_alike_for_their_empty_space() {
    let db = db!();
    let mut c = db.conn().await;
    let me = account(&mut c, "1").await;
    let them = account(&mut c, "2").await;
    // The hashes of the cyex logo and of an emote of a banana: 6 bits apart, 16 set in all.
    let logo = 0x1C1C_0C00_000C_1C1C;
    let banana = 0x0C0C_0C00_0000_101C;
    emote(&mut c, them, "banana", 1, banana, None, true).await;
    let copy = emote(&mut c, them, "logocopy", 2, logo ^ 0b1100, None, true).await;
    // Nothing set at all: nothing to compare.
    emote(&mut c, them, "blank", 3, 0, None, true).await;

    let sha = [99u8; 32];
    let found = similar::find(&mut c, &lookup(&sha, None, logo, &[me], None, false))
        .await
        .unwrap();
    let ids: Vec<Uuid> = found.iter().map(|m| m.emote_id).collect();
    assert_eq!(ids, vec![copy]);
    let found = similar::find(&mut c, &lookup(&sha, None, 0, &[me], None, false))
        .await
        .unwrap();
    assert!(found.is_empty());
    db.close().await;
}

#[tokio::test]
async fn a_link_nobody_approved_excuses_no_identical_picture() {
    let db = db!();
    let mut c = db.conn().await;
    let me = account(&mut c, "1").await;
    let them = account(&mut c, "2").await;
    let original = emote(&mut c, them, "orig", 1, BASE, None, true).await;
    let version = emote(&mut c, them, "version", 2, flipped(BASE, 1), None, true).await;
    let family = fam::ensure_family(&mut c, original, None).await.unwrap();
    let season: Uuid = sqlx::query_scalar("SELECT id FROM seasons ORDER BY key LIMIT 1")
        .fetch_one(&mut *c)
        .await
        .unwrap();
    fam::create_link(
        &mut c,
        &fam::NewLink {
            version,
            family,
            original,
            season,
            file_sha256: &[2u8; 32],
            similarity: None,
            source: "suggestion",
            created_by: me,
        },
    )
    .await
    .unwrap()
    .unwrap();

    let same = [2u8; 32];
    let alike = [60u8; 32];
    let ask = |sha| lookup(sha, None, flipped(BASE, 1), &[], Some(original), false);
    let found = similar::find(&mut c, &ask(&same)).await.unwrap();
    assert_eq!(
        found.iter().map(|m| m.emote_id).collect::<Vec<_>>(),
        [version]
    );
    // It still says that two pictures that only look alike belong together.
    assert!(
        similar::find(&mut c, &ask(&alike))
            .await
            .unwrap()
            .is_empty()
    );

    sqlx::query(
        "UPDATE seasonal_links SET state = 'approved', first_reviewer_id = $1,
                first_reviewed_at = now(), decided_by = $1, decided_at = now()",
    )
    .bind(them)
    .execute(&mut *c)
    .await
    .unwrap();
    assert!(similar::find(&mut c, &ask(&same)).await.unwrap().is_empty());
    db.close().await;
}

#[tokio::test]
async fn an_emote_nobody_could_open_stops_no_identical_picture() {
    let db = db!();
    let mut c = db.conn().await;
    let me = account(&mut c, "1").await;
    let them = account(&mut c, "2").await;
    let theirs = emote(&mut c, them, "theirs", 1, BASE, None, false).await;
    let sha = [1u8; 32];
    for (state, private, counts) in [
        ("pending", false, true),
        ("pending", true, false),
        ("approved", true, true),
        ("rejected", false, false),
    ] {
        sqlx::query("UPDATE emotes SET state = $2, private = $3 WHERE id = $1")
            .bind(theirs)
            .bind(state)
            .bind(private)
            .execute(&mut *c)
            .await
            .unwrap();
        let found = similar::find(&mut c, &lookup(&sha, None, BASE, &[me], None, false))
            .await
            .unwrap();
        assert_eq!(!found.is_empty(), counts, "{state}, private: {private}");
        // Reviewers see it whatever its state.
        let seen = similar::find(&mut c, &lookup(&sha, None, BASE, &[me], None, true))
            .await
            .unwrap();
        assert_eq!(seen.len(), 1, "{state}, private: {private}");
    }
    db.close().await;
}
