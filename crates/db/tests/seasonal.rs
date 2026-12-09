//! Seasonal links (ADR 0063) against a real Postgres: the seeded seasons and permissions, the
//! constraints (one live link per version and season, two different moderators, one family per
//! emote, season keys and windows, one open report per reporter), families, the similarity
//! query, the served rule, the shared report cap and what an emote merge does to links. Runs
//! when `CYEX_TV_TEST_DATABASE_URL` is set and skips otherwise.

mod common;

use chrono::{Duration, NaiveDate, Utc};
use common::TestDb;
use cyex_tv_db::accounts::{self, Profile};
use cyex_tv_db::emotes::{self, NewEmote};
use cyex_tv_db::seasonal::{self as db, LinkChange, NewLink, NewSeason, SeasonYear, Section};
use cyex_tv_db::{files, ids, reports};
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
    let login = format!("season{twitch_id}");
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

/// An emote with a file of its own (`n` makes the sha256, `dhash` the hash), its listing
/// approved when `listed`.
async fn emote(
    conn: &mut PgConnection,
    owner: Uuid,
    name: &str,
    n: u8,
    dhash: Option<i64>,
    listed: bool,
) -> Uuid {
    let sha = [n; 32];
    let key = format!("originals/season{n}");
    let (file, _) = files::insert_or_get(
        conn,
        &files::NewFile {
            sha256: &sha,
            dhash,
            mime: "image/png",
            width: 32,
            height: 32,
            frame_count: 1,
            storage_key: &key,
        },
    )
    .await
    .unwrap();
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

async fn season(conn: &mut PgConnection, key: &str) -> Uuid {
    db::season_by_key(conn, key).await.unwrap().unwrap().id
}

fn link<'a>(
    version: Uuid,
    family: Uuid,
    original: Uuid,
    season: Uuid,
    sha: &'a [u8],
    by: Uuid,
) -> NewLink<'a> {
    NewLink {
        version,
        family,
        original,
        season,
        file_sha256: sha,
        similarity: Some(80),
        source: "suggestion",
        created_by: by,
    }
}

async fn fails(conn: &mut PgConnection, sql: &str) -> bool {
    let mut tx = sqlx::Connection::begin(&mut *conn).await.unwrap();
    let failed = sqlx::query(sql).execute(&mut *tx).await.is_err();
    tx.rollback().await.unwrap();
    failed
}

#[tokio::test]
async fn seasons_and_permissions_are_seeded() {
    let db = db!();
    let mut c = db.conn().await;
    let all = db::seasons(&mut c, false).await.unwrap();
    let keys: Vec<&str> = all.iter().map(|s| s.key.as_str()).collect();
    // Fixed ones by their start (pride, halloween, christmas), then the moving ones by name.
    assert_eq!(
        keys,
        [
            "pride",
            "halloween",
            "christmas",
            "easter",
            "lunar_new_year"
        ]
    );
    let christmas = &all[2];
    assert_eq!(
        (christmas.default_start, christmas.default_end),
        (Some(1201), Some(1226))
    );
    assert_eq!(all[3].default_start, None);

    // Admin holds both; every role naming emotes.review got seasonal.review the same way.
    let admin: Vec<String> = sqlx::query_scalar(
        "SELECT rp.permission FROM role_permissions rp JOIN roles r ON r.id = rp.role_id
         WHERE r.system = 'admin' AND rp.permission IN ('seasons.manage', 'seasonal.review')
         ORDER BY 1",
    )
    .fetch_all(&mut *c)
    .await
    .unwrap();
    assert_eq!(admin, ["seasonal.review", "seasons.manage"]);
    drop(c);
    db.close().await;
}

#[tokio::test]
async fn seasonal_review_mirrors_emotes_review_on_existing_roles() {
    let Some(db) = TestDb::before(20270128000101).await else {
        return;
    };
    let mut c = db.conn().await;
    let (allow, deny) = (ids::new_id(), ids::new_id());
    for (id, name, effect) in [(allow, "Mods", "allow"), (deny, "Muted mods", "deny")] {
        sqlx::query("INSERT INTO roles (id, name, position) VALUES ($1, $2, 5)")
            .bind(id)
            .bind(name)
            .execute(&mut *c)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO role_permissions (role_id, permission, effect) VALUES ($1, 'emotes.review', $2)",
        )
        .bind(id)
        .bind(effect)
        .execute(&mut *c)
        .await
        .unwrap();
    }
    drop(c);
    db.migrate().await;
    let mut c = db.conn().await;
    for (id, effect) in [(allow, "allow"), (deny, "deny")] {
        let got: String = sqlx::query_scalar(
            "SELECT effect FROM role_permissions WHERE role_id = $1 AND permission = 'seasonal.review'",
        )
        .bind(id)
        .fetch_one(&mut *c)
        .await
        .unwrap();
        assert_eq!(got, effect);
    }
    drop(c);
    db.close().await;
}

#[tokio::test]
async fn season_rows_are_checked() {
    let db = db!();
    let mut c = db.conn().await;
    let staff = account(&mut c, "1").await;
    let new = |key: &'static str, name: &'static str| NewSeason {
        key,
        name,
        default_start: Some(305),
        default_end: Some(320),
        created_by: staff,
    };
    let made = db::create_season(&mut c, &new("spring", "Spring"))
        .await
        .unwrap()
        .unwrap();
    // The key and the name (any case) are taken.
    assert!(
        db::create_season(&mut c, &new("spring", "Other"))
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        db::create_season(&mut c, &new("spring2", "SPRING"))
            .await
            .unwrap()
            .is_none()
    );
    for sql in [
        "INSERT INTO seasons (id, key, name) VALUES (gen_random_uuid(), 'Bad Key', 'X')",
        "INSERT INTO seasons (id, key, name) VALUES (gen_random_uuid(), 'x', 'X')",
        "INSERT INTO seasons (id, key, name, default_start, default_end) VALUES (gen_random_uuid(), 'odd', 'Odd', 1301, 101)",
        "INSERT INTO seasons (id, key, name, default_start) VALUES (gen_random_uuid(), 'half', 'Half', 101)",
        "INSERT INTO seasons (id, key, name) VALUES (gen_random_uuid(), 'empty', '')",
    ] {
        assert!(fails(&mut c, sql).await, "{sql}");
    }

    // Retiring keeps its first time; bringing it back clears it.
    let change = |retired| db::SeasonChange {
        name: "Spring",
        default_start: Some(305),
        default_end: Some(320),
        retired,
    };
    let retired = db::update_season(&mut c, made.id, &change(true))
        .await
        .unwrap()
        .unwrap();
    let at = retired.retired_at.unwrap();
    let again = db::update_season(&mut c, made.id, &change(true))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(again.retired_at, Some(at));
    assert!(
        !db::seasons(&mut c, false)
            .await
            .unwrap()
            .iter()
            .any(|s| s.id == made.id)
    );
    let back = db::update_season(&mut c, made.id, &change(false))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(back.retired_at, None);

    // Years: upserted, checked, cleared.
    let day = |y, m, d| NaiveDate::from_ymd_opt(y, m, d).unwrap();
    let year = SeasonYear {
        season_id: made.id,
        year: 2027,
        starts_on: day(2027, 3, 28),
        ends_on: day(2027, 4, 5),
    };
    assert_eq!(db::set_year(&mut c, &year, staff).await.unwrap(), None);
    let moved = SeasonYear {
        starts_on: day(2027, 3, 29),
        ..year.clone()
    };
    assert_eq!(
        db::set_year(&mut c, &moved, staff).await.unwrap(),
        Some((day(2027, 3, 28), day(2027, 4, 5)))
    );
    assert_eq!(db::years_of(&mut c, &[made.id]).await.unwrap(), [moved]);
    for (starts, ends) in [
        ("2027-04-05", "2027-03-28"),
        ("2026-12-01", "2027-01-01"),
        ("2027-01-01", "2027-06-01"),
    ] {
        let sql = format!(
            "INSERT INTO season_years (season_id, year, starts_on, ends_on)
             VALUES ('{}', 2027, '{starts}', '{ends}')",
            made.id
        );
        assert!(fails(&mut c, &sql).await, "{sql}");
    }
    assert!(
        db::clear_year(&mut c, made.id, 2027)
            .await
            .unwrap()
            .is_some()
    );
    assert!(
        db::clear_year(&mut c, made.id, 2027)
            .await
            .unwrap()
            .is_none()
    );
    drop(c);
    db.close().await;
}

#[tokio::test]
async fn families_hold_each_emote_once() {
    let db = db!();
    let mut c = db.conn().await;
    let owner = account(&mut c, "2").await;
    let mod_ = account(&mut c, "3").await;
    let a = emote(&mut c, owner, "peepoHappy", 1, Some(0), true).await;
    let b = emote(&mut c, owner, "peepoHappy2", 2, Some(0b111), true).await;
    let other = emote(&mut c, owner, "Kappa", 3, Some(-1), true).await;

    let family = db::ensure_family(&mut c, a, None).await.unwrap();
    assert_eq!(db::ensure_family(&mut c, a, None).await.unwrap(), family);
    assert!(db::add_member(&mut c, family, b, mod_).await.unwrap());
    assert!(!db::add_member(&mut c, family, b, mod_).await.unwrap());
    let second = db::ensure_family(&mut c, other, None).await.unwrap();
    assert_ne!(second, family);
    // In a family already: refused, by the index too.
    assert!(!db::add_member(&mut c, second, b, mod_).await.unwrap());
    let sql = format!(
        "INSERT INTO emote_family_members (family_id, emote_id) VALUES ('{second}', '{a}')"
    );
    assert!(fails(&mut c, &sql).await);
    assert_eq!(db::members(&mut c, family).await.unwrap(), [a, b]);

    // Closeness: same file, and the fewest bits apart.
    let near = db::closeness(&mut c, family, &[9; 32], Some(0b1), other)
        .await
        .unwrap();
    assert_eq!(
        near,
        db::Closeness {
            same_file: false,
            distance: Some(1)
        }
    );
    let same = db::closeness(&mut c, family, &[2; 32], None, other)
        .await
        .unwrap();
    assert_eq!(
        same,
        db::Closeness {
            same_file: true,
            distance: None
        }
    );

    // Suggestions: the same file first, then a similar name within 8 bits; never members of a
    // family, a far picture or an unrelated name.
    let copy = emote(&mut c, owner, "peepoHappyCopy", 1, Some(0), false).await;
    let close = emote(&mut c, owner, "peepoHappy3", 5, Some(0b11), true).await;
    emote(&mut c, owner, "peepoHappy4", 6, Some(0x0fff), true).await;
    emote(&mut c, owner, "zzzz", 7, Some(0), true).await;
    let found = db::family_suggestions(&mut c, b, 0.5, 8, 24).await.unwrap();
    let ids: Vec<(Uuid, bool, Option<i32>)> = found
        .iter()
        .map(|s| (s.emote_id, s.same_file, s.distance))
        .collect();
    assert_eq!(ids, [(copy, true, Some(0)), (close, false, Some(1))]);
    // Merging families moves members and links.
    let season = season(&mut c, "christmas").await;
    let v = emote(&mut c, owner, "peepoXmas", 4, Some(0b1111), false).await;
    let l = db::create_link(&mut c, &link(v, second, other, season, &[4; 32], owner))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        db::merge_families(&mut c, family, second).await.unwrap(),
        (1, 1)
    );
    assert_eq!(db::family_of(&mut c, other).await.unwrap(), Some(family));
    assert_eq!(
        db::link(&mut c, l).await.unwrap().unwrap().family_id,
        family
    );
    assert!(!db::lock_family(&mut c, second).await.unwrap());
    assert!(db::remove_member(&mut c, family, other).await.unwrap());
    assert!(!db::remove_member(&mut c, family, other).await.unwrap());
    drop(c);
    db.close().await;
}

#[tokio::test]
async fn links_take_one_live_per_season_and_two_different_moderators() {
    let db = db!();
    let mut c = db.conn().await;
    let owner = account(&mut c, "4").await;
    let (m1, m2) = (account(&mut c, "5").await, account(&mut c, "6").await);
    let o = emote(&mut c, owner, "catJam", 10, Some(0), true).await;
    let v = emote(&mut c, owner, "catJamXmas", 11, Some(0b11), true).await;
    let family = db::ensure_family(&mut c, o, None).await.unwrap();
    let xmas = season(&mut c, "christmas").await;
    let halloween = season(&mut c, "halloween").await;

    let id = db::create_link(&mut c, &link(v, family, o, xmas, &[11; 32], owner))
        .await
        .unwrap()
        .unwrap();
    assert!(
        db::create_link(&mut c, &link(v, family, o, xmas, &[11; 32], owner))
            .await
            .unwrap()
            .is_none(),
        "one live link per version and season"
    );
    let other = db::create_link(&mut c, &link(v, family, o, halloween, &[11; 32], owner))
        .await
        .unwrap()
        .unwrap();
    // A version can't be its own original.
    let sql = format!(
        "INSERT INTO seasonal_links (id, version_emote_id, family_id, original_emote_id, season_id,
                                     file_sha256, source)
         VALUES (gen_random_uuid(), '{o}', '{family}', '{o}', '{xmas}', '\\x{}', 'upload')",
        "00".repeat(32)
    );
    assert!(fails(&mut c, &sql).await);

    // Two approvals: the first holds it, the same moderator can't be the second.
    assert!(db::first_approve(&mut c, id, m1).await.unwrap());
    assert!(!db::first_approve(&mut c, id, m2).await.unwrap());
    assert!(!db::approve(&mut c, id, m1, true).await.unwrap());
    let sql = format!(
        "UPDATE seasonal_links SET state = 'approved', second_reviewer_id = first_reviewer_id,
                decided_at = now() WHERE id = '{id}'"
    );
    assert!(
        fails(&mut c, &sql).await,
        "the CHECK refuses one moderator twice"
    );
    assert!(db::approve(&mut c, id, m2, true).await.unwrap());
    let row = db::link(&mut c, id).await.unwrap().unwrap();
    assert_eq!(row.state, "approved");
    assert_eq!(
        (
            row.first_reviewer_id,
            row.second_reviewer_id,
            row.decided_by
        ),
        (Some(m1), Some(m2), Some(m2))
    );
    assert!(row.served());
    assert!(!db::approve(&mut c, id, m2, false).await.unwrap());

    // A change sends it back with every approval gone; to a taken season it is refused.
    let to_halloween = LinkChange {
        season: halloween,
        original: o,
        family,
        similarity: Some(50),
    };
    assert_eq!(db::change(&mut c, id, &to_halloween).await.unwrap(), None);
    let to_pride = LinkChange {
        season: season(&mut c, "pride").await,
        ..to_halloween
    };
    assert_eq!(db::change(&mut c, id, &to_pride).await.unwrap(), Some(()));
    let row = db::link(&mut c, id).await.unwrap().unwrap();
    assert_eq!(row.state, "pending");
    assert_eq!(
        (
            row.first_reviewer_id,
            row.second_reviewer_id,
            row.decided_at
        ),
        (None, None, None)
    );

    // Rejected links free the season.
    assert!(
        db::reject(&mut c, other, m1, Some("Not a version."))
            .await
            .unwrap()
    );
    assert!(!db::reject(&mut c, other, m1, None).await.unwrap());
    assert!(
        db::create_link(&mut c, &link(v, family, o, halloween, &[11; 32], owner))
            .await
            .unwrap()
            .is_some()
    );
    let (pending, today) = db::creator_counts(&mut c, owner).await.unwrap();
    assert_eq!((pending, today), (2, 3));
    drop(c);
    db.close().await;
}

#[tokio::test]
async fn only_served_links_show_and_reports_pull_them() {
    let db = db!();
    let mut c = db.conn().await;
    let owner = account(&mut c, "7").await;
    let m = account(&mut c, "8").await;
    let reporter = account(&mut c, "9").await;
    let o = emote(&mut c, owner, "pog", 20, Some(0), true).await;
    let copy = emote(&mut c, owner, "pog2", 21, Some(0), true).await;
    let v = emote(&mut c, owner, "pogXmas", 22, Some(1), true).await;
    let family = db::ensure_family(&mut c, o, None).await.unwrap();
    db::add_member(&mut c, family, copy, m).await.unwrap();
    let xmas = season(&mut c, "christmas").await;
    let id = db::create_link(&mut c, &link(v, family, o, xmas, &[22; 32], owner))
        .await
        .unwrap()
        .unwrap();
    // Pending: not served.
    assert!(db::served_versions(&mut c, copy).await.unwrap().is_empty());
    assert!(!db::is_served(&mut c, id).await.unwrap());
    db::approve(&mut c, id, m, false).await.unwrap();
    // Approved: every member of the family shows it, the version shows its original.
    for member in [o, copy] {
        let shown = db::served_versions(&mut c, member).await.unwrap();
        assert_eq!(shown.len(), 1);
        assert_eq!((shown[0].link_id, shown[0].emote_id), (id, v));
    }
    let of = db::served_originals(&mut c, v).await.unwrap();
    assert_eq!((of[0].link_id, of[0].emote_id), (id, o));
    assert!(db::is_served(&mut c, id).await.unwrap());

    // A report pulls it; one open report per reporter; the shared hourly count sees it.
    assert!(
        db::create_report(&mut c, id, reporter, "Not christmas")
            .await
            .unwrap()
            .is_some()
    );
    assert!(
        db::create_report(&mut c, id, reporter, "Again")
            .await
            .unwrap()
            .is_none()
    );
    db::pull(&mut c, id).await.unwrap();
    assert!(db::served_versions(&mut c, o).await.unwrap().is_empty());
    let since = Utc::now() - Duration::hours(1);
    assert_eq!(
        reports::count_by_since(&mut c, reporter, since)
            .await
            .unwrap(),
        1
    );
    let (rows, total) = db::queue(&mut c, Section::Reported, 10, 0).await.unwrap();
    assert_eq!((rows.len(), total), (1, 1));
    assert_eq!(rows[0].open_reports, 1);
    assert_eq!(
        db::counts(&mut c).await.unwrap(),
        db::Counts {
            pending: 0,
            second_approval: 0,
            reported: 1
        }
    );
    // Kept: served again, the report closed.
    db::keep(&mut c, id).await.unwrap();
    assert_eq!(db::resolve_reports(&mut c, id, "kept", m).await.unwrap(), 1);
    assert!(db::is_served(&mut c, id).await.unwrap());
    assert_eq!(db::reports_of(&mut c, id).await.unwrap()[0].state, "kept");

    // The version's file changed: not served (the lock).
    sqlx::query("UPDATE seasonal_links SET file_sha256 = $2 WHERE id = $1")
        .bind(id)
        .bind(&[0u8; 32][..])
        .execute(&mut *c)
        .await
        .unwrap();
    let row = db::link(&mut c, id).await.unwrap().unwrap();
    assert!(row.file_changed() && !row.served());
    assert!(db::served_versions(&mut c, o).await.unwrap().is_empty());
    sqlx::query("UPDATE seasonal_links SET file_sha256 = $2 WHERE id = $1")
        .bind(id)
        .bind(&[22u8; 32][..])
        .execute(&mut *c)
        .await
        .unwrap();

    // The version made private, or an unlisted original: nothing shows.
    sqlx::query("UPDATE emotes SET private = true WHERE id = $1")
        .bind(v)
        .execute(&mut *c)
        .await
        .unwrap();
    assert!(db::served_versions(&mut c, o).await.unwrap().is_empty());
    sqlx::query("UPDATE emotes SET private = false WHERE id = $1")
        .bind(v)
        .execute(&mut *c)
        .await
        .unwrap();
    assert_eq!(db::served_versions(&mut c, o).await.unwrap().len(), 1);
    sqlx::query("UPDATE emotes SET listing_review = 'denied' WHERE id = $1")
        .bind(o)
        .execute(&mut *c)
        .await
        .unwrap();
    assert!(db::served_originals(&mut c, v).await.unwrap().is_empty());
    drop(c);
    db.close().await;
}

#[tokio::test]
async fn a_merge_moves_families_and_links() {
    let db = db!();
    let mut c = db.conn().await;
    let owner = account(&mut c, "10").await;
    let staff = account(&mut c, "11").await;
    let o = emote(&mut c, owner, "wave", 30, Some(0), true).await;
    let dup = emote(&mut c, owner, "wave2", 31, Some(0), true).await;
    let v = emote(&mut c, owner, "waveXmas", 32, Some(3), true).await;
    let v_copy = emote(&mut c, owner, "waveXmas2", 33, Some(3), true).await;
    let family = db::ensure_family(&mut c, dup, None).await.unwrap();
    let xmas = season(&mut c, "christmas").await;
    let id = db::create_link(&mut c, &link(v_copy, family, dup, xmas, &[33; 32], owner))
        .await
        .unwrap()
        .unwrap();

    // The original's copy `dup` merges into `o`: `o` takes its place in the family and the link.
    let moves = db::emote_merged(&mut c, dup, o, staff).await.unwrap();
    assert_eq!(moves.originals, [id]);
    assert_eq!(db::family_of(&mut c, o).await.unwrap(), Some(family));
    assert_eq!(db::family_of(&mut c, dup).await.unwrap(), None);

    // The version's copy merges into `v` (another file): the link follows, back in review,
    // locked to `v`'s file, without a score.
    let moves = db::emote_merged(&mut c, v_copy, v, staff).await.unwrap();
    assert_eq!(moves.requeued, [id]);
    let row = db::link(&mut c, id).await.unwrap().unwrap();
    assert_eq!(
        (row.version_emote_id, row.state.as_str(), row.similarity),
        (v, "pending", None)
    );
    assert_eq!(row.file_sha256, vec![32u8; 32]);

    // The version merges into the original: the link can't stand.
    let moves = db::emote_merged(&mut c, v, o, staff).await.unwrap();
    assert_eq!(moves.rejected, [id]);
    let row = db::link(&mut c, id).await.unwrap().unwrap();
    assert_eq!(row.state, "rejected");
    assert_eq!(row.reason.as_deref(), Some(db::MERGE_REASON));
    drop(c);
    db.close().await;
}
