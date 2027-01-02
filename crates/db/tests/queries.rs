//! The query modules against a real Postgres. Each test gets its own migrated database.

mod common;

use chrono::{Duration, Utc};
use common::TestDb;
use cyex_tv_db::accounts::{self, Profile};
use cyex_tv_db::app_auth;
use cyex_tv_db::emotes::{self, EmotePatch, NewEmote};
use cyex_tv_db::files::NewFile;
use cyex_tv_db::imports::Remembered;
use cyex_tv_db::sessions::{self, SessionKind};
use cyex_tv_db::sets::{self, NewMember};
use cyex_tv_db::{DbError, audit, channels, files, ids, outbox, roles, search};
use cyex_tv_shared::model::{ApprovalState, EmoteState, EventType, Platform, SetKind};
use cyex_tv_shared::permissions;
use serde_json::json;
use sqlx::postgres::PgListener;
use sqlx::{Executor, PgConnection};
use uuid::Uuid;

macro_rules! db {
    () => {
        match TestDb::new().await {
            Some(db) => db,
            None => return,
        }
    };
}

fn twitch<'a>(id: &'a str, login: &'a str) -> Profile<'a> {
    Profile {
        platform: Platform::Twitch,
        platform_user_id: id,
        login,
        display_name: login,
        avatar: None,
    }
}

fn kick<'a>(id: &'a str, login: &'a str) -> Profile<'a> {
    Profile {
        platform: Platform::Kick,
        ..twitch(id, login)
    }
}

async fn account(conn: &mut PgConnection, twitch_id: &str) -> Uuid {
    accounts::sign_in(conn, twitch(twitch_id, &format!("user{twitch_id}")))
        .await
        .unwrap()
        .account
        .id
}

async fn emote(conn: &mut PgConnection, owner: Uuid, name: &str, state: EmoteState) -> Uuid {
    let emote = emotes::create(
        conn,
        &NewEmote {
            owner_account_id: owner,
            name,
            ..NewEmote::default()
        },
    )
    .await
    .unwrap();
    if state != EmoteState::Pending {
        emotes::set_state(conn, emote.id, state).await.unwrap();
    }
    emote.id
}

fn member(emote_id: Uuid) -> NewMember<'static> {
    NewMember {
        emote_id,
        name: None,
        added_by: None,
    }
}

/// A big set is read a part at a time, all of it in the order one read has.
#[tokio::test]
async fn a_sets_members_come_in_parts_and_its_changed_slots_are_counted() {
    use cyex_tv_db::reads;
    let db = db!();
    let mut c = db.conn().await;
    let owner = account(&mut c, "1").await;
    let set = sets::create(&mut c, owner, "Main", SetKind::Channel)
        .await
        .unwrap();
    let other = sets::create(&mut c, owner, "Other", SetKind::Channel)
        .await
        .unwrap();
    let mut made = Vec::new();
    for name in ["Wave", "Pog", "Kek", "Hey"] {
        let id = emote(&mut c, owner, name, EmoteState::Approved).await;
        sets::add_member(&mut c, set.id, member(id)).await.unwrap();
        sets::add_member(&mut c, other.id, member(id))
            .await
            .unwrap();
        made.push(id);
    }
    let before = sets::get(&mut c, set.id).await.unwrap().unwrap().version;
    // The same emote under more names, and all of them added at one moment.
    for name in ["Hello", "Bye"] {
        let mut alias = member(made[0]);
        alias.name = Some(name);
        sets::add_member(&mut c, set.id, alias).await.unwrap();
    }
    sqlx::query("UPDATE emote_set_members SET added_at = now() WHERE set_id = $1")
        .bind(set.id)
        .execute(&mut *c)
        .await
        .unwrap();
    let access = reads::MemberAccess::default();
    let all = reads::members(&mut c, &[set.id], &access).await.unwrap();
    assert_eq!(all.len(), 6);
    for size in [1, 4, 6, 10] {
        let mut read = Vec::new();
        let mut after = None;
        loop {
            let part = reads::members_part(&mut c, set.id, &access, after.as_ref(), size)
                .await
                .unwrap();
            let Some(last) = part.last() else { break };
            assert!(part.len() as i64 <= size);
            after = Some((last.added_at, last.emote_id, last.name.clone()));
            read.extend(part);
        }
        assert_eq!(read, all, "{size} at a time");
    }

    // One emote changed, which has three slots; one that is gone counts too.
    let changed = sets::changed_slots(&mut c, set.id, before, 100)
        .await
        .unwrap();
    assert!(changed >= 3, "{changed}");
    let version = sets::get(&mut c, set.id).await.unwrap().unwrap().version;
    sets::remove_member(&mut c, set.id, made[1], None)
        .await
        .unwrap();
    for (since, slots) in [(version, 1), (version + 1, 0), (1_000_000, 0)] {
        let changed = sets::changed_slots(&mut c, set.id, since, 100)
            .await
            .unwrap();
        assert_eq!(changed, slots, "since {since}");
    }
    drop(c);
    db.close().await;
}

/// The emotes a reader may not see aren't read, so a set is as big for them as it is counted.
#[tokio::test]
async fn a_sets_members_are_read_by_who_may_see_them() {
    use cyex_tv_db::reads::{self, MemberAccess};
    let db = db!();
    let mut c = db.conn().await;
    let owner = account(&mut c, "1").await;
    let uploader = account(&mut c, "2").await;
    let set = sets::create(&mut c, owner, "Main", SetKind::Channel)
        .await
        .unwrap();
    for (name, state, private) in [
        ("Open", EmoteState::Approved, false),
        ("OpenPrivate", EmoteState::Approved, true),
        ("Waiting", EmoteState::Pending, false),
        ("Hidden", EmoteState::Pending, true),
        ("Rejected", EmoteState::Rejected, false),
        ("TakenDown", EmoteState::TakenDown, false),
    ] {
        let id = emote(&mut c, uploader, name, EmoteState::Approved).await;
        sets::add_member(&mut c, set.id, member(id)).await.unwrap();
        sqlx::query("UPDATE emotes SET state = $2, private = $3 WHERE id = $1")
            .bind(id)
            .bind(state)
            .bind(private)
            .execute(&mut *c)
            .await
            .unwrap();
    }
    let public = ["Open", "OpenPrivate", "Waiting"];
    let with_hidden = ["Hidden", "Open", "OpenPrivate", "Waiting"];
    let sets = [set.id];
    let of = |account, reviewer, edit_sets| MemberAccess {
        account,
        reviewer,
        edit_sets,
    };
    for (who, access, want) in [
        ("signed out", of(None, false, &[]), &public[..]),
        ("someone", of(Some(owner), false, &[]), &public[..]),
        ("reviewer", of(None, true, &[]), &with_hidden[..]),
        ("editor", of(Some(owner), false, &sets), &with_hidden[..]),
        ("uploader", of(Some(uploader), false, &[]), &with_hidden[..]),
    ] {
        let all = reads::members(&mut c, &sets, &access).await.unwrap();
        let mut names: Vec<&str> = all.iter().map(|m| m.name.as_str()).collect();
        names.sort_unstable();
        assert_eq!(names, want, "{who}");
        let counted = reads::visible_counts(&mut c, &sets, &access).await.unwrap();
        assert_eq!(counted[&set.id], want.len() as i64, "{who}");
        // A part is full until the last one, whatever is hidden between its emotes.
        let part = reads::members_part(&mut c, set.id, &access, None, 3)
            .await
            .unwrap();
        assert_eq!(part, all[..3], "{who}");
        let last = &part[2];
        let after = (last.added_at, last.emote_id, last.name.clone());
        let rest = reads::members_part(&mut c, set.id, &access, Some(&after), 3)
            .await
            .unwrap();
        assert_eq!(rest, all[3..], "{who}");
    }
    drop(c);
    db.close().await;
}

#[tokio::test]
async fn sampling_transfers_expired_or_released_leases_and_never_replays() {
    use cyex_tv_db::sampling::{Turn, dashboard, report};
    let db = db!();
    let mut c = db.conn().await;
    let owner = account(&mut c, "1").await;
    let ch = channels::upsert(&mut c, owner, Platform::Twitch, "1", "user1")
        .await
        .unwrap();
    let set = sets::create(&mut c, owner, "Main", SetKind::Channel)
        .await
        .unwrap();
    channels::set_active_set(&mut c, ch.id, Some(set.id))
        .await
        .unwrap();
    let id = emote(&mut c, owner, "Wave", EmoteState::Approved).await;
    sets::add_member(&mut c, set.id, member(id)).await.unwrap();
    // A second name in the same set: its uses still count once.
    let mut second = member(id);
    second.name = Some("Hello");
    sets::add_member(&mut c, set.id, second).await.unwrap();
    let key: i64 = sqlx::query_scalar("SELECT public_id FROM emotes WHERE id=$1")
        .bind(id)
        .fetch_one(&mut *c)
        .await
        .unwrap();
    let pool = &db.pool;
    let claim = || report(pool, "twitch", "1", None, false, &[]);
    assert!(matches!(claim().await.unwrap(), Turn::Off));
    assert!(
        dashboard(pool, Uuid::nil(), "twitch", "1", "start")
            .await
            .unwrap()
            .is_none()
    );
    dashboard(pool, owner, "twitch", "1", "start")
        .await
        .unwrap();
    let (a, b) = tokio::join!(claim(), claim());
    let first = match (a.unwrap(), b.unwrap()) {
        (Turn::Count(t), Turn::Wait) | (Turn::Wait, Turn::Count(t)) => t,
        _ => panic!("expected exactly one reporter"),
    };
    let hits = [(key, 2), (1, 50)];
    let Turn::Count(second) = report(pool, "twitch", "1", Some(first), false, &hits)
        .await
        .unwrap()
    else {
        panic!("renewal")
    };
    assert!(matches!(
        report(pool, "twitch", "1", Some(first), false, &hits)
            .await
            .unwrap(),
        Turn::Wait
    ));
    report(pool, "twitch", "1", Some(second), true, &hits)
        .await
        .unwrap();
    let Turn::Count(third) = claim().await.unwrap() else {
        panic!("release")
    };
    sqlx::query("UPDATE channel_sampling SET expires=now() - interval '1 second'")
        .execute(&mut *c)
        .await
        .unwrap();
    assert!(matches!(claim().await.unwrap(), Turn::Count(_)));
    assert!(matches!(
        report(pool, "twitch", "1", Some(third), false, &hits)
            .await
            .unwrap(),
        Turn::Wait
    ));
    let paused = dashboard(pool, owner, "twitch", "1", "pause")
        .await
        .unwrap()
        .unwrap();
    assert!(!paused.active && !paused.enabled);
    assert_eq!(paused.totals.iter().map(|h| h.uses).sum::<i64>(), 4);
    assert!(matches!(claim().await.unwrap(), Turn::Off));
    assert!(
        dashboard(pool, owner, "twitch", "1", "clear")
            .await
            .unwrap()
            .unwrap()
            .totals
            .is_empty()
    );
    drop(c);
    db.close().await;
}

// Accounts and identities

#[tokio::test]
async fn sign_in_creates_then_reuses_the_account() {
    let db = db!();
    let mut c = db.conn().await;

    let first = accounts::sign_in(&mut c, twitch("100", "alice"))
        .await
        .unwrap();
    assert!(first.created);
    assert_eq!(first.identity.login, "alice");

    let mut renamed = twitch("100", "alice_2");
    renamed.avatar = Some("https://example.com/a.png");
    let second = accounts::sign_in(&mut c, renamed).await.unwrap();
    assert!(!second.created);
    assert_eq!(second.account.id, first.account.id);
    assert_eq!(second.identity.login, "alice_2");
    assert_eq!(
        second.identity.avatar.as_deref(),
        Some("https://example.com/a.png")
    );
    assert!(second.identity.refreshed_at >= first.identity.refreshed_at);

    // The same numeric ID on another platform is a different person.
    let other = accounts::sign_in(&mut c, kick("100", "alice"))
        .await
        .unwrap();
    assert!(other.created);
    assert_ne!(other.account.id, first.account.id);

    drop(c);
    db.close().await;
}

#[tokio::test]
async fn concurrent_first_sign_ins_share_one_account() {
    let db = db!();
    let mut tasks = Vec::new();
    for _ in 0..6 {
        let pool = db.pool.clone();
        tasks.push(tokio::spawn(async move {
            let mut c = pool.acquire().await.unwrap();
            accounts::sign_in(&mut c, twitch("777", "racer"))
                .await
                .unwrap()
        }));
    }
    let mut ids = Vec::new();
    for task in tasks {
        ids.push(task.await.unwrap().account.id);
    }
    ids.dedup();
    assert_eq!(ids.len(), 1);
    db.close().await;
}

/// Bulk reads asked for nothing answer nothing without a round trip: here the connection is in
/// a failed transaction, where any statement errors.
#[tokio::test]
async fn bulk_reads_of_no_ids_do_not_query() {
    use cyex_tv_db::{cosmetics, reads};
    use sqlx::Connection;

    let db = db!();
    let mut c = db.conn().await;
    let mut tx = c.begin().await.unwrap();
    sqlx::query("SELECT 1/0")
        .execute(&mut *tx)
        .await
        .unwrap_err();
    // The connection really refuses work now.
    let id = ids::new_id();
    assert!(channels::get_many(&mut tx, &[id]).await.is_err());
    assert!(reads::tags(&mut tx, &[id]).await.is_err());
    // `None` means every badge or paint, so it still asks.
    assert!(cosmetics::badges(&mut tx, None).await.is_err());
    assert!(cosmetics::paints(&mut tx, None).await.is_err());

    assert!(channels::get_many(&mut tx, &[]).await.unwrap().is_empty());
    assert!(sets::get_many(&mut tx, &[]).await.unwrap().is_empty());
    assert!(reads::emotes(&mut tx, &[]).await.unwrap().is_empty());
    assert!(reads::tags(&mut tx, &[]).await.unwrap().is_empty());
    assert!(reads::summaries(&mut tx, &[]).await.unwrap().is_empty());
    assert!(
        reads::channel_counts(&mut tx, &[])
            .await
            .unwrap()
            .is_empty()
    );
    let none: &[Uuid] = &[];
    assert!(
        cosmetics::badges(&mut tx, Some(none))
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        cosmetics::paints(&mut tx, Some(none))
            .await
            .unwrap()
            .is_empty()
    );
    tx.rollback().await.unwrap();
    drop(c);
    db.close().await;
}

#[tokio::test]
async fn linking_and_unlinking_identities() {
    let db = db!();
    let mut c = db.conn().await;
    let alice = account(&mut c, "1").await;
    let bob = account(&mut c, "2").await;

    let linked = accounts::link(&mut c, alice, kick("10", "alice_k"))
        .await
        .unwrap();
    assert_eq!(linked.identity.account_id, alice);
    assert!(linked.added);
    assert_eq!(accounts::identities(&mut c, alice).await.unwrap().len(), 2);

    // Linking again is a refresh.
    let again = accounts::link(&mut c, alice, kick("10", "alice_k2"))
        .await
        .unwrap();
    assert_eq!(again.identity.login, "alice_k2");
    assert!(!again.added);

    // Already on another account.
    assert!(matches!(
        accounts::link(&mut c, bob, kick("10", "alice_k")).await,
        Err(DbError::IdentityTaken)
    ));
    // A second Twitch identity on the same account.
    assert!(matches!(
        accounts::link(&mut c, alice, twitch("3", "alt")).await,
        Err(DbError::PlatformAlreadyLinked)
    ));

    let removed = accounts::unlink(&mut c, alice, Platform::Twitch)
        .await
        .unwrap();
    assert_eq!(removed.platform_user_id, "1");
    assert!(matches!(
        accounts::unlink(&mut c, alice, Platform::Twitch).await,
        Err(DbError::NotFound)
    ));
    assert!(matches!(
        accounts::unlink(&mut c, alice, Platform::Kick).await,
        Err(DbError::LastIdentity)
    ));

    // The unlinked identity can sign in again, as a new account.
    let back = accounts::sign_in(&mut c, twitch("1", "alice"))
        .await
        .unwrap();
    assert!(back.created);

    drop(c);
    db.close().await;
}

#[tokio::test]
async fn restricting_an_account() {
    let db = db!();
    let mut c = db.conn().await;
    let id = account(&mut c, "1").await;

    let restricted = accounts::set_restricted(&mut c, id, true).await.unwrap();
    let at = restricted.restricted_at.unwrap();
    // Restricting twice keeps the first time.
    let again = accounts::set_restricted(&mut c, id, true).await.unwrap();
    assert_eq!(again.restricted_at, Some(at));
    let lifted = accounts::set_restricted(&mut c, id, false).await.unwrap();
    assert_eq!(lifted.restricted_at, None);
    assert!(matches!(
        accounts::set_restricted(&mut c, Uuid::nil(), true).await,
        Err(DbError::NotFound)
    ));

    drop(c);
    db.close().await;
}

#[tokio::test]
async fn timed_holds_end_and_follow_the_person() {
    use accounts::Hold;
    use chrono::{Duration, Utc};
    let db = db!();
    let mut c = db.conn().await;
    let id = account(&mut c, "71").await;
    accounts::link(&mut c, id, kick("72", "kick72"))
        .await
        .unwrap();

    // Tickets for a week, uploads for good.
    let week = Utc::now() + Duration::days(7);
    let a = accounts::set_hold(&mut c, id, Hold::Tickets, true, Some(week))
        .await
        .unwrap();
    assert!(a.tickets_blocked_at.is_some());
    assert!(a.tickets_blocked_until.is_some());
    let a = accounts::set_hold(&mut c, id, Hold::Uploads, true, None)
        .await
        .unwrap();
    assert!(a.restricted_at.is_some() && a.restricted_until.is_none());
    assert!(a.held());

    // Unlinking leaves a hold with the end; the next account with that identity gets both.
    accounts::unlink(&mut c, id, Platform::Kick).await.unwrap();
    let fresh = accounts::sign_in(&mut c, kick("72", "kick72"))
        .await
        .unwrap();
    assert!(fresh.created);
    assert!(fresh.account.restricted_at.is_some());
    assert_eq!(fresh.account.restricted_until, None);
    let until = fresh.account.tickets_blocked_until.unwrap();
    assert!((until - week).num_seconds().abs() <= 1, "{until} vs {week}");
    assert_eq!(fresh.account.blocked_at, None);

    // An end in the past reads as no hold at all, without anything sweeping it away.
    sqlx::query(
        "UPDATE accounts SET tickets_blocked_until = now() - interval '1 second' WHERE id = $1",
    )
    .bind(id)
    .execute(&mut *c)
    .await
    .unwrap();
    let a = accounts::get(&mut c, id).await.unwrap().unwrap();
    assert_eq!(a.tickets_blocked_at, None);
    assert_eq!(a.tickets_blocked_until, None);
    assert!(a.restricted_at.is_some());
    // Lifted: gone, end and all.
    let a = accounts::set_hold(&mut c, id, Hold::Uploads, false, None)
        .await
        .unwrap();
    assert!(!a.held());

    // The history keeps every hold; a newer one of the same kind ends the running one.
    let first = accounts::record_hold(&mut c, id, Hold::Account, Some("spam"), None, None)
        .await
        .unwrap();
    let second = accounts::record_hold(&mut c, id, Hold::Account, Some("worse"), Some(week), None)
        .await
        .unwrap();
    let rows = accounts::restrictions(&mut c, id, 10).await.unwrap();
    assert_eq!(rows.len(), 2);
    let old = rows.iter().find(|r| r.id == first.id).unwrap();
    assert!(old.lifted_at.is_some());
    let new = rows.iter().find(|r| r.id == second.id).unwrap();
    assert!(new.lifted_at.is_none());
    assert_eq!(
        accounts::end_records(&mut c, id, Hold::Account, None)
            .await
            .unwrap(),
        1
    );

    drop(c);
    db.close().await;
}

#[tokio::test]
async fn the_schema_rejects_bad_rows() {
    let db = db!();
    let mut c = db.conn().await;
    let id = account(&mut c, "1").await;

    // Logins are not IDs.
    let bad_id = accounts::link(&mut c, id, kick("not-a-number", "x")).await;
    assert!(matches!(bad_id, Err(DbError::Sqlx(_))));
    // Whitespace in emote names.
    let bad_name = emotes::create(
        &mut c,
        &NewEmote {
            owner_account_id: id,
            name: "two words",
            ..NewEmote::default()
        },
    )
    .await;
    assert!(bad_name.is_err());
    // A global set always has no owner.
    let owned_global = sqlx::query(
        "INSERT INTO emote_sets (id, owner_account_id, name, kind, capacity)
         VALUES ($1, $2, 'x', 'global', 10)",
    )
    .bind(cyex_tv_db::ids::new_id())
    .bind(id)
    .execute(&mut *c)
    .await;
    assert!(owned_global.is_err());

    drop(c);
    db.close().await;
}

// Sessions

#[tokio::test]
async fn sessions_expire_slide_and_sign_out() {
    let db = db!();
    let mut c = db.conn().await;
    let id = account(&mut c, "1").await;
    let a = [1u8; 32];
    let b = [2u8; 32];
    let c_hash = [3u8; 32];

    let session = sessions::create(&mut c, &a, id, SessionKind::Site, Duration::days(30))
        .await
        .unwrap();
    assert_eq!(session.kind, SessionKind::Site);
    assert!(session.expires_at > Utc::now() + Duration::days(29));
    // An app session names its client (ADR 0021).
    app_auth::create_session(
        &mut c,
        &b,
        id,
        "cyex-deck",
        Duration::days(1),
        Duration::days(90),
        None,
    )
    .await
    .unwrap();
    sessions::create(&mut c, &c_hash, id, SessionKind::Site, Duration::days(30))
        .await
        .unwrap();

    assert!(sessions::find_active(&mut c, &a).await.unwrap().is_some());
    assert!(
        sessions::find_active(&mut c, &[9u8; 32])
            .await
            .unwrap()
            .is_none()
    );

    // Touch never shortens: the app session keeps its 90 days.
    let touched = sessions::touch(&mut c, &b, Duration::days(30))
        .await
        .unwrap()
        .unwrap();
    assert!(touched.expires_at > Utc::now() + Duration::days(89));

    // Expired sessions are invisible and get cleaned up.
    sqlx::query("UPDATE sessions SET created_at = now() - interval '2 days', expires_at = now() - interval '1 day' WHERE id_hash = $1")
        .bind(&a[..])
        .execute(&mut *c)
        .await
        .unwrap();
    assert!(sessions::find_active(&mut c, &a).await.unwrap().is_none());
    assert!(
        sessions::touch(&mut c, &a, Duration::days(30))
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(sessions::delete_expired(&mut c).await.unwrap(), 1);

    // Sign out everywhere but here.
    assert_eq!(
        sessions::delete_for_account(&mut c, id, Some(&b))
            .await
            .unwrap(),
        1
    );
    assert!(sessions::find_active(&mut c, &b).await.unwrap().is_some());
    assert!(sessions::delete(&mut c, &b).await.unwrap());
    assert!(!sessions::delete(&mut c, &b).await.unwrap());

    drop(c);
    db.close().await;
}

#[tokio::test]
async fn unscoped_app_sessions_are_retired() {
    let db = db!();
    let mut c = db.conn().await;
    let id = account(&mut c, "1").await;

    // No new unscoped app session: the CHECK refuses it.
    assert!(
        sessions::create(&mut c, &[1u8; 32], id, SessionKind::App, Duration::days(1))
            .await
            .is_err()
    );

    // The migration itself: put the old shape back, then run its SQL.
    sqlx::query("ALTER TABLE sessions DROP CONSTRAINT sessions_app_has_client")
        .execute(&mut *c)
        .await
        .unwrap();
    let (unscoped, site, scoped) = ([2u8; 32], [3u8; 32], [4u8; 32]);
    sessions::create(&mut c, &unscoped, id, SessionKind::App, Duration::days(1))
        .await
        .unwrap();
    sessions::create(&mut c, &site, id, SessionKind::Site, Duration::days(1))
        .await
        .unwrap();
    app_auth::create_session(
        &mut c,
        &scoped,
        id,
        "cyex-deck",
        Duration::days(1),
        Duration::days(30),
        None,
    )
    .await
    .unwrap();
    let migration = cyex_tv_db::MIGRATOR
        .iter()
        .find(|m| m.version == 20_261_210_005_001)
        .expect("the retire migration");
    c.execute(&*migration.sql).await.unwrap();

    assert!(
        sessions::find_active(&mut c, &unscoped)
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        sessions::find_active(&mut c, &site)
            .await
            .unwrap()
            .is_some()
    );
    assert!(
        sessions::find_active(&mut c, &scoped)
            .await
            .unwrap()
            .is_some()
    );
    // The constraint is back.
    assert!(
        sessions::create(&mut c, &[5u8; 32], id, SessionKind::App, Duration::days(1))
            .await
            .is_err()
    );
    drop(c);
    db.close().await;
}

#[tokio::test]
async fn sessions_of_deleted_accounts_are_inactive() {
    let db = db!();
    let mut c = db.conn().await;
    let id = account(&mut c, "1").await;
    let hash = [7u8; 32];
    sessions::create(&mut c, &hash, id, SessionKind::Site, Duration::days(30))
        .await
        .unwrap();
    sqlx::query("UPDATE accounts SET deleted_at = now() WHERE id = $1")
        .bind(id)
        .execute(&mut *c)
        .await
        .unwrap();
    assert!(
        sessions::find_active(&mut c, &hash)
            .await
            .unwrap()
            .is_none()
    );
    drop(c);
    db.close().await;
}

/// An app's session can have thousands of used refresh tokens. Whatever signs it out leaves them to
/// the clean-up, which takes them in batches.
#[tokio::test]
async fn signing_out_leaves_refresh_tokens_to_the_clean_up() {
    use cyex_tv_db::developer_apps::{self, AppFields};

    let db = db!();
    let mut c = db.conn().await;
    let dev = account(&mut c, "9121").await;
    let user = account(&mut c, "9122").await;
    let app = developer_apps::create(
        &mut c,
        dev,
        "cyex_app_aaaaaaaaaaaaaaaaaaaa",
        &AppFields {
            name: "Tool",
            description: None,
            homepage: None,
            scopes: &["sets.emotes".to_owned()],
            device_sign_in: true,
            redirect_path: None,
            redirect_uris: &[],
        },
        5,
    )
    .await
    .unwrap()
    .unwrap();
    let add_tokens = "INSERT INTO app_refresh_tokens (token_hash, session_id, used_at)
                      SELECT sha256(convert_to($1::uuid::text || n::text, 'UTF8')), $1::uuid, now()
                        FROM generate_series($2::int, $3::int) n";
    let mut ended = Vec::new();
    for way in 1..=5u8 {
        let hash = [way; 32];
        let (hour, days) = (Duration::hours(1), Duration::days(60));
        let session =
            app_auth::create_session(&mut c, &hash, user, &app.client_id, hour, days, None)
                .await
                .unwrap()
                .id;
        sqlx::query(add_tokens)
            .bind(session)
            .bind(1)
            .bind(3)
            .execute(&mut *c)
            .await
            .unwrap();
        let signed_out = match way {
            1 => developer_apps::end_sign_ins(&mut c, &app.client_id)
                .await
                .unwrap(),
            2 => developer_apps::end_sign_ins_for_owner(&mut c, dev)
                .await
                .unwrap(),
            3 => sessions::delete_for_account(&mut c, user, None)
                .await
                .unwrap(),
            4 => u64::from(app_auth::delete_session(&mut c, session).await.unwrap()),
            _ => {
                let gone = developer_apps::delete(&mut c, dev, app.id).await.unwrap();
                u64::from(gone.is_some())
            }
        };
        assert_eq!(signed_out, 1, "way {way}");
        // Neither its access token nor a refresh works any more.
        let active = sessions::find_active(&mut c, &hash).await.unwrap();
        assert_eq!(active, None, "way {way}");
        let rotated = app_auth::rotate_session(&mut c, session, &[99; 32], hour, days)
            .await
            .unwrap();
        assert_eq!(rotated, None, "way {way}");
        ended.push(session);
    }
    let count = "SELECT (SELECT count(*) FROM sessions), (SELECT count(*) FROM app_refresh_tokens)";
    let kept: (i64, i64) = sqlx::query_as(count).fetch_one(&mut *c).await.unwrap();
    assert_eq!(kept, (5, 15));

    // More of them than one batch takes, and a session that is signed in.
    sqlx::query(add_tokens)
        .bind(ended[0])
        .bind(4)
        .bind(12_000)
        .execute(&mut *c)
        .await
        .unwrap();
    let live = app_auth::create_session(
        &mut c,
        &[6; 32],
        user,
        "cyex-deck",
        Duration::hours(1),
        Duration::days(60),
        None,
    )
    .await
    .unwrap()
    .id;
    app_auth::create_refresh(&mut c, &[7; 32], live)
        .await
        .unwrap();
    assert_eq!(sessions::delete_expired(&mut c).await.unwrap(), 5);
    let kept: (i64, i64) = sqlx::query_as(count).fetch_one(&mut *c).await.unwrap();
    assert_eq!(kept, (1, 1));
    drop(c);
    db.close().await;
}

/// A request can wait for a sign-out that began after it: the session is over for it, too.
#[tokio::test]
async fn a_sign_out_counts_for_requests_that_began_before_it() {
    use sqlx::Connection;

    let db = db!();
    let mut c = db.conn().await;
    let me = account(&mut c, "9131").await;
    let hash = [8u8; 32];
    sessions::create(&mut c, &hash, me, SessionKind::Site, Duration::days(30))
        .await
        .unwrap();
    let mut waiting = db.conn().await;
    let mut tx = waiting.begin().await.unwrap();
    assert!(sessions::delete(&mut c, &hash).await.unwrap());
    let live = sessions::lock_live(&mut tx, me, &hash).await.unwrap();
    assert_eq!(live, None);
    drop(tx);
    drop(waiting);
    drop(c);
    db.close().await;
}

// Channels

#[tokio::test]
async fn channels_upsert_and_look_up() {
    let db = db!();
    let mut c = db.conn().await;
    let owner = account(&mut c, "1").await;

    let ch = channels::upsert(&mut c, owner, Platform::Twitch, "1", "Streamer")
        .await
        .unwrap();
    assert!(ch.allow_personal_emotes);
    assert_eq!(ch.active_set_id, None);

    let again = channels::upsert(&mut c, owner, Platform::Twitch, "1", "streamer_new")
        .await
        .unwrap();
    assert_eq!(again.id, ch.id);
    assert_eq!(again.login, "streamer_new");

    let by_login = channels::find_by_login(&mut c, Platform::Twitch, "STREAMER_NEW")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(by_login.id, ch.id);
    assert!(
        channels::find_by_login(&mut c, Platform::Kick, "streamer_new")
            .await
            .unwrap()
            .is_none()
    );

    let set = sets::create(&mut c, owner, "main", SetKind::Channel)
        .await
        .unwrap();
    let active = channels::set_active_set(&mut c, ch.id, Some(set.id))
        .await
        .unwrap();
    assert_eq!(active.active_set_id, Some(set.id));
    let off = channels::set_allow_personal_emotes(&mut c, ch.id, false)
        .await
        .unwrap();
    assert!(!off.allow_personal_emotes);

    // Deleting the active set clears it on the channel.
    assert!(sets::delete(&mut c, set.id).await.unwrap());
    let cleared = channels::find(&mut c, Platform::Twitch, "1")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(cleared.active_set_id, None);
    assert_eq!(
        channels::list_for_account(&mut c, owner)
            .await
            .unwrap()
            .len(),
        1
    );

    drop(c);
    db.close().await;
}

/// A channel showing another account's set (ADR 0048) hears when that account is hidden,
/// restored and erased, and loses the set with it.
#[tokio::test]
async fn a_channel_showing_another_accounts_set_follows_that_account() {
    use sqlx::Connection;
    let db = db!();
    let mut c = db.conn().await;
    let owner = account(&mut c, "1").await;
    let other = account(&mut c, "2").await;
    let ch = channels::upsert(&mut c, owner, Platform::Twitch, "1", "streamer")
        .await
        .unwrap();
    let theirs = sets::create(&mut c, other, "theirs", SetKind::Channel)
        .await
        .unwrap();
    channels::set_active_set(&mut c, ch.id, Some(theirs.id))
        .await
        .unwrap();
    assert_eq!(
        channels::using_set(&mut c, theirs.id).await.unwrap()[0].id,
        ch.id
    );
    let topic = outbox::channel_topic(Platform::Twitch, "1");
    async fn changes(c: &mut PgConnection, topic: &str) -> Vec<Option<Uuid>> {
        outbox::since(c, 0, &[topic.to_owned()], 50)
            .await
            .unwrap()
            .into_iter()
            .filter(|e| e.event_type == "channel.active_set_changed")
            .map(|e| e.set_id)
            .collect()
    }

    // Hidden while its deletion is pending, then shown again.
    cyex_tv_db::privacy::schedule_erase(&mut c, other, Utc::now() + Duration::days(30))
        .await
        .unwrap();
    assert_eq!(changes(&mut c, &topic).await, [None]);
    assert!(cyex_tv_db::privacy::restore(&mut c, other).await.unwrap());
    assert_eq!(changes(&mut c, &topic).await, [None, Some(theirs.id)]);

    // Erased: its set goes, and the channel hears it.
    let mut tx = c.begin().await.unwrap();
    cyex_tv_db::privacy::erase_account(&mut tx, other)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(changes(&mut c, &topic).await, [None, Some(theirs.id), None]);
    let cleared = channels::find(&mut c, Platform::Twitch, "1")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(cleared.active_set_id, None);

    drop(c);
    db.close().await;
}

// Emotes and files

#[tokio::test]
async fn emotes_states_patches_and_tags() {
    let db = db!();
    let mut c = db.conn().await;
    let owner = account(&mut c, "1").await;
    let id = emote(&mut c, owner, "wave", EmoteState::Pending).await;

    let row = emotes::get(&mut c, id).await.unwrap().unwrap();
    assert_eq!(row.state, EmoteState::Pending);

    let patched = emotes::update(
        &mut c,
        id,
        &EmotePatch {
            name: Some("waving"),
            zero_width: Some(true),
            ..EmotePatch::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(patched.name, "waving");
    assert!(patched.zero_width);
    assert!(!patched.nsfw);

    emotes::set_tags(&mut c, id, &["hello".into(), "hand".into(), "hello".into()])
        .await
        .unwrap();
    assert_eq!(emotes::tags(&mut c, id).await.unwrap(), ["hand", "hello"]);
    emotes::set_tags(&mut c, id, &[]).await.unwrap();
    assert!(emotes::tags(&mut c, id).await.unwrap().is_empty());

    let other = emote(&mut c, owner, "nod", EmoteState::Pending).await;
    emotes::set_state(&mut c, other, EmoteState::Approved)
        .await
        .unwrap();
    let (pending, total) = emotes::list_by_state(&mut c, EmoteState::Pending, 10, 0)
        .await
        .unwrap();
    assert_eq!(total, 1);
    assert_eq!(pending[0].id, id);
    assert_eq!(
        emotes::list_by_owner(&mut c, owner, 10, 0)
            .await
            .unwrap()
            .len(),
        2
    );

    assert!(emotes::delete(&mut c, id).await.unwrap());
    assert!(!emotes::delete(&mut c, id).await.unwrap());
    assert!(emotes::get(&mut c, id).await.unwrap().is_none());
    assert!(matches!(
        emotes::set_state(&mut c, id, EmoteState::Approved).await,
        Err(DbError::NotFound)
    ));

    drop(c);
    db.close().await;
}

#[tokio::test]
async fn linking_to_a_deleted_account_is_refused() {
    let db = db!();
    let mut c = db.conn().await;
    let alice = account(&mut c, "71").await;
    sqlx::query("UPDATE accounts SET deleted_at = now() WHERE id = $1")
        .bind(alice)
        .execute(&mut *c)
        .await
        .unwrap();
    assert!(matches!(
        accounts::link(&mut c, alice, kick("72", "late")).await,
        Err(DbError::NotFound)
    ));
    assert_eq!(
        accounts::find_identity(&mut c, Platform::Kick, "72")
            .await
            .unwrap(),
        None
    );
    drop(c);
    db.close().await;
}

async fn file_row(conn: &mut PgConnection, n: u8) -> Uuid {
    let sha = [n; 32];
    let key = format!("originals/{n}");
    let new = files::NewFile {
        sha256: &sha,
        dhash: None,
        mime: "image/png",
        width: 32,
        height: 32,
        frame_count: 1,
        storage_key: &key,
    };
    files::insert_or_get(conn, &new).await.unwrap().0.id
}

#[tokio::test]
async fn files_only_deleted_emotes_use_are_purged_and_revived() {
    let db = db!();
    let mut c = db.conn().await;
    let gone = account(&mut c, "81").await;
    let other = account(&mut c, "82").await;
    let shared = file_row(&mut c, 61).await;
    let only_theirs = file_row(&mut c, 62).await;
    let mut make = async |owner: Uuid, file_id: Uuid, name: &str| {
        emotes::create(
            &mut c,
            &NewEmote {
                owner_account_id: owner,
                file_id: Some(file_id),
                name,
                ..NewEmote::default()
            },
        )
        .await
        .unwrap()
        .id
    };
    let a = make(gone, shared, "a").await;
    let b = make(gone, only_theirs, "b").await;
    let _live = make(other, shared, "c").await;
    for id in [a, b] {
        assert!(emotes::delete(&mut c, id).await.unwrap());
    }
    // The shared file stays: another account's live emote uses the same bytes.
    assert_eq!(
        files::mark_orphans_purged(&mut c, gone).await.unwrap(),
        [only_theirs]
    );
    // Once only.
    assert!(
        files::mark_orphans_purged(&mut c, gone)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(files::in_use(&mut c, shared).await.unwrap());
    assert!(!files::in_use(&mut c, only_theirs).await.unwrap());
    let purged = files::get(&mut c, only_theirs).await.unwrap().unwrap();
    assert!(purged.purged_at.is_some());
    // An upload of the same bytes brings it back, once.
    assert!(files::revive(&mut c, only_theirs).await.unwrap());
    assert!(!files::revive(&mut c, only_theirs).await.unwrap());
    let back = files::get(&mut c, only_theirs).await.unwrap().unwrap();
    assert_eq!(back.purged_at, None);
    // The pictures made from it are gone with the purge, except when an emote uses the file: then
    // nothing was deleted.
    let made = json!([{ "name": "1x.webp" }]);
    for (id, left) in [(only_theirs, json!([])), (shared, made.clone())] {
        files::set_variants(&mut c, id, &made).await.unwrap();
        sqlx::query("UPDATE files SET purged_at = now() WHERE id = $1")
            .bind(id)
            .execute(&mut *c)
            .await
            .unwrap();
        assert!(files::revive(&mut c, id).await.unwrap());
        let file = files::get(&mut c, id).await.unwrap().unwrap();
        assert_eq!((file.purged_at, file.variants), (None, left));
    }
    drop(c);
    db.close().await;
}

/// So the account that uploaded it again, after staff lifted the block, takes it along.
#[tokio::test]
async fn a_taken_down_emote_keeps_no_file() {
    let db = db!();
    let mut c = db.conn().await;
    let other = account(&mut c, "83").await;
    let gone = account(&mut c, "84").await;
    let file = file_row(&mut c, 63).await;
    let mut made = Vec::new();
    for owner in [other, gone] {
        let new = NewEmote {
            owner_account_id: owner,
            file_id: Some(file),
            name: "a",
            ..NewEmote::default()
        };
        made.push(emotes::create(&mut c, &new).await.unwrap().id);
    }
    emotes::take_down(&mut c, &made[..1]).await.unwrap();
    assert!(files::in_use(&mut c, file).await.unwrap());
    assert!(emotes::delete(&mut c, made[1]).await.unwrap());
    assert!(!files::in_use(&mut c, file).await.unwrap());
    assert_eq!(
        files::mark_orphans_purged(&mut c, gone).await.unwrap(),
        [file]
    );
    drop(c);
    db.close().await;
}

/// An emote in very many sets comes back a few at a time, and can be deleted again before it is in
/// all of them.
#[tokio::test]
async fn a_second_deletion_loses_none_of_the_sets_still_to_come() {
    let db = db!();
    let mut c = db.conn().await;
    let owner = account(&mut c, "85").await;
    let id = emote(&mut c, owner, "wave", EmoteState::Approved).await;
    for name in ["one", "two", "three"] {
        let set = sets::create(&mut c, owner, name, SetKind::Channel)
            .await
            .unwrap();
        sets::add_member(&mut c, set.id, member(id)).await.unwrap();
    }
    for _ in 0..2 {
        emotes::keep_memberships(&mut c, id).await.unwrap();
        emotes::remove_from_all_sets(&mut c, id).await.unwrap();
        assert!(emotes::delete(&mut c, id).await.unwrap());
        assert!(emotes::undelete(&mut c, id).await.unwrap());
        let done = emotes::restore_next_sets(&mut c, id, 1).await.unwrap();
        assert_eq!((done.back, done.skipped, done.more), (1, 0, true));
    }
    let done = emotes::restore_next_sets(&mut c, id, 10).await.unwrap();
    assert_eq!((done.back, done.skipped, done.more), (2, 0, false));
    drop(c);
    db.close().await;
}

#[tokio::test]
async fn files_are_shared_by_hash() {
    let db = db!();
    let mut c = db.conn().await;
    let sha = [5u8; 32];
    let new = files::NewFile {
        sha256: &sha,
        dhash: Some(-42),
        mime: "image/png",
        width: 112,
        height: 112,
        frame_count: 1,
        storage_key: "emotes/0505",
    };
    let (file, created) = files::insert_or_get(&mut c, &new).await.unwrap();
    assert!(created);
    let (same, created) = files::insert_or_get(&mut c, &new).await.unwrap();
    assert!(!created);
    assert_eq!(same.id, file.id);
    assert_eq!(same.dhash, Some(-42));

    let variants = json!([{ "name": "1x.webp" }]);
    assert!(
        files::set_variants(&mut c, file.id, &variants)
            .await
            .unwrap()
    );
    let found = files::find_by_sha256(&mut c, &sha).await.unwrap().unwrap();
    assert_eq!(found.variants, variants);

    drop(c);
    db.close().await;
}

// Sets

#[tokio::test]
async fn set_kinds_and_the_global_set() {
    let db = db!();
    let mut c = db.conn().await;
    let owner = account(&mut c, "1").await;

    let channel = sets::create(&mut c, owner, "main", SetKind::Channel)
        .await
        .unwrap();
    assert_eq!(channel.capacity, sets::CHANNEL_CAPACITY);
    let personal = sets::create(&mut c, owner, "mine", SetKind::Personal)
        .await
        .unwrap();
    assert_eq!(personal.capacity, sets::PERSONAL_CAPACITY);
    assert!(matches!(
        sets::create(&mut c, owner, "again", SetKind::Personal).await,
        Err(DbError::PersonalSetExists)
    ));
    assert!(matches!(
        sets::create(&mut c, owner, "g", SetKind::Global).await,
        Err(DbError::InvalidSetKind)
    ));

    let global = sets::ensure_global(&mut c).await.unwrap();
    assert_eq!(global.kind, SetKind::Global);
    assert_eq!(global.owner_account_id, None);
    assert_eq!(sets::ensure_global(&mut c).await.unwrap().id, global.id);
    assert!(!sets::delete(&mut c, global.id).await.unwrap());

    assert_eq!(sets::list_for_owner(&mut c, owner).await.unwrap().len(), 2);
    assert_eq!(
        sets::personal_for(&mut c, owner).await.unwrap().unwrap().id,
        personal.id
    );
    let renamed = sets::rename(&mut c, channel.id, "main 2").await.unwrap();
    assert_eq!(renamed.name, "main 2");

    drop(c);
    db.close().await;
}

#[tokio::test]
async fn set_membership_rules() {
    let db = db!();
    let mut c = db.conn().await;
    let alice = account(&mut c, "1").await;
    let bob = account(&mut c, "2").await;
    let alice_set = sets::create(&mut c, alice, "a", SetKind::Channel)
        .await
        .unwrap();
    let bob_set = sets::create(&mut c, bob, "b", SetKind::Channel)
        .await
        .unwrap();
    let alice_personal = sets::create(&mut c, alice, "p", SetKind::Personal)
        .await
        .unwrap();

    let approved = emote(&mut c, bob, "approved", EmoteState::Approved).await;
    let pending = emote(&mut c, alice, "pending", EmoteState::Pending).await;
    let rejected = emote(&mut c, alice, "rejected", EmoteState::Rejected).await;
    let taken = emote(&mut c, bob, "taken", EmoteState::TakenDown).await;

    // Approved emotes go anywhere.
    let m = sets::add_member(&mut c, alice_set.id, member(approved))
        .await
        .unwrap();
    assert_eq!(m.name, "approved");
    sets::add_member(&mut c, alice_personal.id, member(approved))
        .await
        .unwrap();

    // Pending: any channel set, a private one only its owner's (ADR 0092); no other kind of set.
    sets::add_member(&mut c, alice_set.id, member(pending))
        .await
        .unwrap();
    sets::add_member(&mut c, bob_set.id, member(pending))
        .await
        .unwrap();
    let private = emote(&mut c, alice, "privatePending", EmoteState::Pending).await;
    sqlx::query("UPDATE emotes SET private = true WHERE id = $1")
        .bind(private)
        .execute(&mut *c)
        .await
        .unwrap();
    sets::add_member(&mut c, alice_set.id, member(private))
        .await
        .unwrap();
    sets::remove_member(&mut c, alice_set.id, private, None)
        .await
        .unwrap();
    assert!(matches!(
        sets::add_member(&mut c, bob_set.id, member(private)).await,
        Err(DbError::NotApproved)
    ));
    assert!(matches!(
        sets::add_member(&mut c, alice_personal.id, member(pending)).await,
        Err(DbError::NotApproved)
    ));
    let global = sets::ensure_global(&mut c).await.unwrap();
    assert!(matches!(
        sets::add_member(&mut c, global.id, member(pending)).await,
        Err(DbError::NotApproved)
    ));

    for gone in [rejected, taken, Uuid::nil()] {
        assert!(matches!(
            sets::add_member(&mut c, alice_set.id, member(gone)).await,
            Err(DbError::EmoteUnavailable)
        ));
    }
    assert!(matches!(
        sets::add_member(&mut c, Uuid::nil(), member(approved)).await,
        Err(DbError::NotFound)
    ));

    // Duplicates and name clashes.
    assert!(matches!(
        sets::add_member(&mut c, alice_set.id, member(approved)).await,
        Err(DbError::AlreadyInSet)
    ));
    let other = emote(&mut c, bob, "other", EmoteState::Approved).await;
    let clash = NewMember {
        name: Some("approved"),
        ..member(other)
    };
    assert!(matches!(
        sets::add_member(&mut c, alice_set.id, clash).await,
        Err(DbError::NameTaken)
    ));
    let renamed_in = NewMember {
        name: Some("other2"),
        added_by: Some(alice),
        ..member(other)
    };
    let added = sets::add_member(&mut c, alice_set.id, renamed_in)
        .await
        .unwrap();
    assert_eq!(added.name, "other2");
    assert_eq!(added.added_by, Some(alice));

    // Rename inside the set.
    assert!(matches!(
        sets::update_member(&mut c, alice_set.id, other, None, "pending").await,
        Err(DbError::NameTaken)
    ));
    let moved = sets::update_member(&mut c, alice_set.id, other, None, "other3")
        .await
        .unwrap();
    assert_eq!(moved.name, "other3");

    let names: Vec<_> = sets::members(&mut c, alice_set.id)
        .await
        .unwrap()
        .into_iter()
        .map(|m| m.name)
        .collect();
    assert_eq!(names, ["approved", "pending", "other3"]);

    // The same emote again under another name (ADR 0071): a second slot. Writes that don't name
    // the slot are then ambiguous; naming it changes that slot only.
    let alias = sets::add_member(
        &mut c,
        alice_set.id,
        NewMember {
            name: Some("other4"),
            ..member(other)
        },
    )
    .await
    .unwrap();
    assert_eq!((alias.emote_id, alias.name.as_str()), (other, "other4"));
    assert!(matches!(
        sets::update_member(&mut c, alice_set.id, other, None, "x").await,
        Err(DbError::MemberAmbiguous)
    ));
    assert!(matches!(
        sets::remove_member(&mut c, alice_set.id, other, None).await,
        Err(DbError::MemberAmbiguous)
    ));
    assert!(matches!(
        sets::remove_member(&mut c, alice_set.id, other, Some("approved")).await,
        Err(DbError::NotFound)
    ));
    let renamed = sets::update_member(&mut c, alice_set.id, other, Some("other4"), "other5")
        .await
        .unwrap();
    assert_eq!(renamed.name, "other5");
    sets::remove_member(&mut c, alice_set.id, other, Some("other5"))
        .await
        .unwrap();

    sets::remove_member(&mut c, alice_set.id, other, None)
        .await
        .unwrap();
    assert!(matches!(
        sets::remove_member(&mut c, alice_set.id, other, None).await,
        Err(DbError::NotFound)
    ));

    drop(c);
    db.close().await;
}

#[tokio::test]
async fn set_capacity_is_enforced() {
    let db = db!();
    let mut c = db.conn().await;
    let owner = account(&mut c, "1").await;
    let personal = sets::create(&mut c, owner, "p", SetKind::Personal)
        .await
        .unwrap();

    for i in 0..sets::PERSONAL_CAPACITY {
        let id = emote(&mut c, owner, &format!("e{i}"), EmoteState::Approved).await;
        sets::add_member(&mut c, personal.id, member(id))
            .await
            .unwrap();
    }
    let extra = emote(&mut c, owner, "extra", EmoteState::Approved).await;
    assert!(matches!(
        sets::add_member(&mut c, personal.id, member(extra)).await,
        Err(DbError::SetFull)
    ));
    assert!(matches!(
        sets::set_capacity(&mut c, personal.id, 2).await,
        Err(DbError::CapacityTooLow)
    ));
    // On a personal set this is the staff override: it counts, and `capacity` reads it back.
    let raised = sets::set_capacity(&mut c, personal.id, 6).await.unwrap();
    assert_eq!((raised.capacity, raised.capacity_override), (6, Some(6)));
    sets::add_member(&mut c, personal.id, member(extra))
        .await
        .unwrap();
    assert_eq!(sets::count(&mut c, personal.id).await.unwrap(), 4);
    let reset = sets::set_capacity_or_reset(&mut c, personal.id, None)
        .await
        .unwrap();
    assert_eq!((reset.capacity, reset.capacity_override), (3, None));

    drop(c);
    db.close().await;
}

async fn give_role(conn: &mut PgConnection, owner: Uuid, name: &str, limits: serde_json::Value) {
    let role = roles::create(
        conn,
        &roles::NewRole {
            name,
            description: None,
            position: 5,
            permissions: &[],
            created_by: None,
        },
    )
    .await
    .unwrap();
    roles::set_limits(conn, role.id, &limits).await.unwrap();
    roles::assign(conn, owner, role.id, None).await.unwrap();
}

/// A personal set's capacity is read from the override, the owner's roles, then the default of 3
/// (ADR 0038), and `ensure_personal` makes the set once.
#[tokio::test]
async fn personal_set_capacity_comes_from_override_roles_then_default() {
    let db = db!();
    let mut c = db.conn().await;
    let owner = account(&mut c, "1").await;

    let set = sets::ensure_personal(&mut c, owner).await.unwrap();
    assert_eq!(set.kind, SetKind::Personal);
    assert_eq!((set.capacity, set.capacity_override), (3, None));
    assert_eq!(
        sets::ensure_personal(&mut c, owner).await.unwrap().id,
        set.id
    );

    // The most generous `personal_set_slots` among the roles; junk values count for nothing.
    give_role(
        &mut c,
        owner,
        "junk",
        json!({ "personal_set_slots": "ten", "prefs": 5 }),
    )
    .await;
    assert_eq!(
        sets::personal_for(&mut c, owner)
            .await
            .unwrap()
            .unwrap()
            .capacity,
        3
    );
    give_role(
        &mut c,
        owner,
        "supporter",
        json!({ "personal_set_slots": 10 }),
    )
    .await;
    give_role(&mut c, owner, "smaller", json!({ "personal_set_slots": 4 })).await;
    let found = sets::personal_for(&mut c, owner).await.unwrap().unwrap();
    assert_eq!(found.capacity, 10);
    assert_eq!(
        sets::list_for_owner(&mut c, owner).await.unwrap()[0].capacity,
        10
    );

    // An override beats the roles; taking it away gives the roles back.
    let set = sets::set_capacity(&mut c, set.id, 6).await.unwrap();
    assert_eq!((set.capacity, set.capacity_override), (6, Some(6)));
    let set = sets::set_capacity_or_reset(&mut c, set.id, None)
        .await
        .unwrap();
    assert_eq!((set.capacity, set.capacity_override), (10, None));
    // Channel sets have no override to reset.
    let channel = sets::create(&mut c, owner, "main", SetKind::Channel)
        .await
        .unwrap();
    assert!(matches!(
        sets::set_capacity_or_reset(&mut c, channel.id, None).await,
        Err(DbError::InvalidSetKind)
    ));

    drop(c);
    db.close().await;
}

/// The "Subscriber" role the migration makes gives 10 personal set slots, is public, holds no
/// permission and no colour, and sits just above the User role (ADR 0038).
#[tokio::test]
async fn subscriber_role_gives_ten_personal_set_slots() {
    let db = db!();
    let mut c = db.conn().await;
    let owner = account(&mut c, "1").await;
    let set = sets::ensure_personal(&mut c, owner).await.unwrap();
    assert_eq!(set.capacity, 3);

    let role = roles::list(&mut c)
        .await
        .unwrap()
        .into_iter()
        .find(|r| r.name == "Subscriber")
        .expect("the migration makes a Subscriber role");
    assert_eq!(role.position, 1);
    assert!(role.public && role.color.is_none());
    assert!(
        roles::permissions(&mut c, role.id)
            .await
            .unwrap()
            .is_empty()
    );

    roles::assign(&mut c, owner, role.id, None).await.unwrap();
    let found = sets::personal_for(&mut c, owner).await.unwrap().unwrap();
    assert_eq!(found.capacity, 10);

    drop(c);
    db.close().await;
}

#[tokio::test]
async fn concurrent_adds_respect_capacity() {
    let db = db!();
    let mut c = db.conn().await;
    let owner = account(&mut c, "1").await;
    let set = sets::create(&mut c, owner, "p", SetKind::Personal)
        .await
        .unwrap();
    let mut ids = Vec::new();
    for i in 0..12 {
        ids.push(emote(&mut c, owner, &format!("e{i}"), EmoteState::Approved).await);
    }
    drop(c);

    let mut tasks = Vec::new();
    for id in ids {
        let pool = db.pool.clone();
        tasks.push(tokio::spawn(async move {
            let mut c = pool.acquire().await.unwrap();
            sets::add_member(&mut c, set.id, member(id)).await.is_ok()
        }));
    }
    let mut ok = 0;
    for task in tasks {
        ok += i32::from(task.await.unwrap());
    }
    assert_eq!(ok, sets::PERSONAL_CAPACITY);
    let mut c = db.conn().await;
    assert_eq!(
        sets::count(&mut c, set.id).await.unwrap(),
        i64::from(sets::PERSONAL_CAPACITY)
    );
    drop(c);
    db.close().await;
}

#[tokio::test]
async fn set_editors_and_can_edit() {
    let db = db!();
    let mut c = db.conn().await;
    let owner = account(&mut c, "1").await;
    let editor = account(&mut c, "2").await;
    let stranger = account(&mut c, "3").await;
    let set = sets::create(&mut c, owner, "main", SetKind::Channel)
        .await
        .unwrap();

    assert!(sets::can_edit(&mut c, owner, set.id).await.unwrap());
    assert!(!sets::can_edit(&mut c, editor, set.id).await.unwrap());

    assert!(
        sets::add_editor(&mut c, set.id, editor, Some(owner))
            .await
            .unwrap()
    );
    assert!(
        !sets::add_editor(&mut c, set.id, editor, Some(owner))
            .await
            .unwrap()
    );
    assert!(sets::can_edit(&mut c, editor, set.id).await.unwrap());
    assert!(!sets::can_edit(&mut c, stranger, set.id).await.unwrap());

    let list = sets::editors(&mut c, set.id).await.unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].granted_by, Some(owner));
    assert_eq!(
        sets::list_editable(&mut c, editor).await.unwrap()[0].id,
        set.id
    );
    // Not while its owner is blocked: nobody works on their sets then.
    for blocked in [true, false] {
        accounts::set_hold(&mut c, owner, accounts::Hold::Account, blocked, None)
            .await
            .unwrap();
        let listed = sets::list_editable(&mut c, editor).await.unwrap();
        assert_eq!(listed.is_empty(), blocked);
    }

    assert!(sets::remove_editor(&mut c, set.id, editor).await.unwrap());
    assert!(!sets::can_edit(&mut c, editor, set.id).await.unwrap());

    drop(c);
    db.close().await;
}

#[tokio::test]
async fn personal_sets_for_chatters() {
    let db = db!();
    let mut c = db.conn().await;
    let with = account(&mut c, "11").await;
    let empty = account(&mut c, "12").await;
    let _none = account(&mut c, "13").await;

    let set = sets::create(&mut c, with, "p", SetKind::Personal)
        .await
        .unwrap();
    sets::create(&mut c, empty, "p", SetKind::Personal)
        .await
        .unwrap();
    let id = emote(&mut c, with, "hi", EmoteState::Approved).await;
    sets::add_member(&mut c, set.id, member(id)).await.unwrap();

    let users = ["11", "12", "13", "99"].map(String::from);
    let found = sets::personal_for_users(&mut c, Platform::Twitch, &users)
        .await
        .unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].platform_user_id, "11");
    assert_eq!(found[0].set.id, set.id);
    // Same IDs on Kick are other people.
    assert!(
        sets::personal_for_users(&mut c, Platform::Kick, &users)
            .await
            .unwrap()
            .is_empty()
    );

    drop(c);
    db.close().await;
}

// Roles

#[tokio::test]
async fn roles_and_their_permissions() {
    let db = db!();
    let mut c = db.conn().await;
    let admin = account(&mut c, "1").await;
    let modr = account(&mut c, "2").await;

    let moderator = roles::create(
        &mut c,
        &roles::NewRole {
            name: "Moderator",
            description: Some("reviews uploads"),
            position: 10,
            permissions: &[permissions::EMOTES_REVIEW, permissions::EMOTES_TAKEDOWN],
            created_by: Some(admin),
        },
    )
    .await
    .unwrap();
    let staff = roles::create(
        &mut c,
        &roles::NewRole {
            name: "Staff",
            description: None,
            position: 50,
            permissions: &[permissions::ROLES_MANAGE, permissions::EMOTES_REVIEW],
            created_by: Some(admin),
        },
    )
    .await
    .unwrap();

    let dup = roles::NewRole {
        name: "MODERATOR",
        description: None,
        position: 1,
        permissions: &[],
        created_by: None,
    };
    assert!(matches!(
        roles::create(&mut c, &dup).await,
        Err(DbError::RoleNameTaken)
    ));
    let unknown = roles::NewRole {
        name: "x",
        permissions: &["emotes.everything"],
        ..dup
    };
    assert!(matches!(
        roles::create(&mut c, &unknown).await,
        Err(DbError::UnknownPermission(p)) if p == "emotes.everything"
    ));

    assert!(
        roles::assign(&mut c, modr, moderator.id, Some(admin))
            .await
            .unwrap()
    );
    assert!(
        !roles::assign(&mut c, modr, moderator.id, Some(admin))
            .await
            .unwrap()
    );
    roles::assign(&mut c, admin, staff.id, None).await.unwrap();
    roles::assign(&mut c, admin, moderator.id, None)
        .await
        .unwrap();

    assert_eq!(
        roles::permissions_of(&mut c, admin).await.unwrap(),
        // The User role's everyday permissions (migration `role_deny_invisible`) included.
        [
            "apps.register",
            "emotes.review",
            "emotes.takedown",
            "emotes.upload",
            "reports.file",
            "roles.manage"
        ]
    );
    assert_eq!(
        roles::highest_position(&mut c, admin).await.unwrap(),
        Some(50)
    );
    assert_eq!(
        roles::highest_position(&mut c, modr).await.unwrap(),
        Some(10)
    );
    let nobody = account(&mut c, "3").await;
    assert_eq!(roles::highest_position(&mut c, nobody).await.unwrap(), None);
    assert_eq!(
        roles::permissions_of(&mut c, nobody).await.unwrap(),
        ["apps.register", "emotes.upload", "reports.file"]
    );

    let mut reviewers = vec![admin, modr];
    reviewers.sort();
    assert_eq!(
        roles::holders_of(&mut c, permissions::EMOTES_REVIEW)
            .await
            .unwrap(),
        reviewers
    );
    assert_eq!(
        roles::holders_of(&mut c, permissions::ROLES_MANAGE)
            .await
            .unwrap(),
        [admin]
    );

    let names: Vec<_> = roles::list(&mut c)
        .await
        .unwrap()
        .into_iter()
        .map(|r| r.name)
        .collect();
    // With the built-in roles (migration default_roles) and the Subscriber role around them.
    assert_eq!(
        names,
        ["Owner", "Admin", "Staff", "Moderator", "Subscriber", "User"]
    );
    assert_eq!(
        roles::roles_of(&mut c, admin).await.unwrap()[0].id,
        staff.id
    );

    // Edit, then replace the permissions.
    let edited = roles::update(
        &mut c,
        moderator.id,
        &roles::RolePatch {
            description: Some(None),
            position: Some(20),
            ..roles::RolePatch::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(edited.description, None);
    assert_eq!(edited.position, 20);
    assert_eq!(edited.name, "Moderator");
    assert!(matches!(
        roles::update(
            &mut c,
            moderator.id,
            &roles::RolePatch {
                name: Some("staff"),
                ..roles::RolePatch::default()
            }
        )
        .await,
        Err(DbError::RoleNameTaken)
    ));

    roles::set_permissions(&mut c, moderator.id, &[permissions::AUDIT_VIEW])
        .await
        .unwrap();
    assert_eq!(
        roles::permissions(&mut c, moderator.id).await.unwrap(),
        ["audit.view"]
    );
    assert!(matches!(
        roles::set_permissions(&mut c, Uuid::nil(), &[]).await,
        Err(DbError::NotFound)
    ));
    assert!(matches!(
        roles::set_permissions(&mut c, moderator.id, &["nope.nope"]).await,
        Err(DbError::UnknownPermission(_))
    ));

    assert_eq!(roles::members(&mut c, moderator.id).await.unwrap().len(), 2);
    assert!(roles::unassign(&mut c, modr, moderator.id).await.unwrap());
    assert!(!roles::unassign(&mut c, modr, moderator.id).await.unwrap());
    assert!(roles::delete(&mut c, staff.id).await.unwrap());
    assert!(
        roles::holders_of(&mut c, permissions::ROLES_MANAGE)
            .await
            .unwrap()
            .is_empty()
    );

    drop(c);
    db.close().await;
}

// Audit

#[tokio::test]
async fn audit_entries_page_newest_first() {
    let db = db!();
    let mut c = db.conn().await;
    let actor = account(&mut c, "1").await;

    let mut ids = Vec::new();
    for i in 0..5 {
        let target = format!("r{i}");
        ids.push(
            audit::write(
                &mut c,
                &audit::NewEntry {
                    actor: Some(actor),
                    action: "roles.create",
                    target_kind: "role",
                    target_id: &target,
                    before: None,
                    after: Some(json!({ "n": i })),
                },
            )
            .await
            .unwrap(),
        );
    }
    audit::write(
        &mut c,
        &audit::NewEntry {
            actor: None,
            action: "emotes.approve",
            target_kind: "emote",
            target_id: "e1",
            before: Some(json!({ "state": "pending" })),
            after: Some(json!({ "state": "approved" })),
        },
    )
    .await
    .unwrap();

    let roles_only = audit::Filter {
        target_kind: Some("role"),
        ..audit::Filter::default()
    };
    let page = audit::list(&mut c, &roles_only, 2).await.unwrap();
    assert_eq!(page.len(), 2);
    assert_eq!(page[0].id, ids[4]);
    let next = audit::Filter {
        before_id: Some(page[1].id),
        ..roles_only.clone()
    };
    let page2 = audit::list(&mut c, &next, 10).await.unwrap();
    assert_eq!(
        page2.iter().map(|e| e.id).collect::<Vec<_>>(),
        [ids[2], ids[1], ids[0]]
    );

    let by_actor = audit::Filter {
        actor: Some(actor),
        ..audit::Filter::default()
    };
    assert_eq!(audit::list(&mut c, &by_actor, 100).await.unwrap().len(), 5);
    let by_action = audit::Filter {
        action: Some("emotes.approve"),
        ..audit::Filter::default()
    };
    assert_eq!(audit::list(&mut c, &by_action, 100).await.unwrap().len(), 1);
    let future = audit::Filter {
        since: Some(chrono::Utc::now() + chrono::Duration::days(1)),
        ..audit::Filter::default()
    };
    assert!(audit::list(&mut c, &future, 100).await.unwrap().is_empty());
    let past = audit::Filter {
        until: Some(chrono::Utc::now() - chrono::Duration::days(1)),
        ..audit::Filter::default()
    };
    assert!(audit::list(&mut c, &past, 100).await.unwrap().is_empty());
    let window = audit::Filter {
        since: Some(chrono::Utc::now() - chrono::Duration::days(1)),
        until: Some(chrono::Utc::now() + chrono::Duration::days(1)),
        ..audit::Filter::default()
    };
    assert_eq!(audit::list(&mut c, &window, 100).await.unwrap().len(), 6);
    let one = audit::Filter {
        target_kind: Some("emote"),
        target_id: Some("e1"),
        ..audit::Filter::default()
    };
    let entry = &audit::list(&mut c, &one, 10).await.unwrap()[0];
    assert_eq!(entry.actor_account_id, None);
    assert_eq!(entry.after_json, Some(json!({ "state": "approved" })));

    // Billing actions are left out for staff without billing access; look-alikes stay.
    for action in [
        "shop.order_paid",
        "subscription.granted",
        "campaign.claimed",
        "campaign.claim_refused",
        "shop_item.deleted",
        "campaign.created",
    ] {
        audit::write(
            &mut c,
            &audit::NewEntry {
                actor: Some(actor),
                action,
                target_kind: "billing_test",
                target_id: "b1",
                before: None,
                after: None,
            },
        )
        .await
        .unwrap();
    }
    let billing = audit::Filter {
        target_kind: Some("billing_test"),
        ..audit::Filter::default()
    };
    assert_eq!(audit::list(&mut c, &billing, 100).await.unwrap().len(), 6);
    let hidden = audit::Filter {
        hide: &audit::BILLING_ACTIONS,
        ..billing.clone()
    };
    let mut kept: Vec<String> = audit::list(&mut c, &hidden, 100)
        .await
        .unwrap()
        .into_iter()
        .map(|e| e.action)
        .collect();
    kept.sort();
    assert_eq!(kept, ["campaign.created", "shop_item.deleted"]);
    let top = audit::top_people(&mut c, &hidden, audit::AuditSide::Actor, 10)
        .await
        .unwrap();
    assert_eq!(top[0].count, 2, "top people count only what is shown");

    drop(c);
    db.close().await;
}

#[tokio::test]
async fn audit_rolls_back_with_the_change() {
    let db = db!();
    let mut c = db.conn().await;
    {
        use sqlx::Connection;
        let mut tx = c.begin().await.unwrap();
        audit::write(
            &mut tx,
            &audit::NewEntry {
                actor: None,
                action: "roles.delete",
                target_kind: "role",
                target_id: "x",
                before: None,
                after: None,
            },
        )
        .await
        .unwrap();
        tx.rollback().await.unwrap();
    }
    assert!(
        audit::list(&mut c, &audit::Filter::default(), 10)
            .await
            .unwrap()
            .is_empty()
    );
    drop(c);
    db.close().await;
}

// Outbox

#[tokio::test]
async fn outbox_ids_topics_and_notify() {
    let db = db!();
    let mut listener = PgListener::connect_with(&db.pool).await.unwrap();
    listener.listen(outbox::NOTIFY_CHANNEL).await.unwrap();

    let mut c = db.conn().await;
    let set_id = cyex_tv_db::ids::new_id();
    let twitch_topic = outbox::channel_topic(Platform::Twitch, "1");
    let first = outbox::publish(
        &mut c,
        &outbox::NewEvent {
            event_type: EventType::SetEmoteAdded,
            topics: vec![twitch_topic.clone(), outbox::set_topic(set_id)],
            set_id: Some(set_id),
            payload: json!({ "name": "wave" }),
        },
    )
    .await
    .unwrap();
    let second = outbox::publish(
        &mut c,
        &outbox::NewEvent {
            event_type: EventType::PersonalUpdated,
            topics: vec![outbox::user_topic(Platform::Kick, "5")],
            set_id: None,
            payload: json!({}),
        },
    )
    .await
    .unwrap();
    assert!(second > first);

    let note = tokio::time::timeout(std::time::Duration::from_secs(5), listener.recv())
        .await
        .expect("a notification")
        .unwrap();
    assert_eq!(note.payload(), first.to_string());

    let replay = outbox::since(&mut c, 0, std::slice::from_ref(&twitch_topic), 10)
        .await
        .unwrap();
    assert_eq!(replay.len(), 1);
    assert_eq!(replay[0].event_type, "set.emote_added");
    assert_eq!(replay[0].set_id, Some(set_id));
    assert!(
        outbox::since(&mut c, first, &[twitch_topic], 10)
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(outbox::oldest_id(&mut c).await.unwrap(), Some(first));
    assert!(outbox::get(&mut c, second).await.unwrap().is_some());

    // Empty topic lists are refused by the schema.
    let none = outbox::publish(
        &mut c,
        &outbox::NewEvent {
            event_type: EventType::Resync,
            topics: vec![],
            set_id: None,
            payload: json!({}),
        },
    )
    .await;
    assert!(none.is_err());

    assert_eq!(
        outbox::delete_older_than(&mut c, Utc::now() + Duration::seconds(1))
            .await
            .unwrap(),
        2
    );
    assert_eq!(outbox::oldest_id(&mut c).await.unwrap(), None);

    drop(c);
    drop(listener);
    db.close().await;
}

// Trending rollup

async fn event(c: &mut PgConnection, kind: &str, topics: &[&str], emote: &str, hours_ago: i32) {
    let topics: Vec<String> = topics.iter().map(|t| (*t).to_owned()).collect();
    sqlx::query(
        "INSERT INTO events_outbox (type, topics, payload, created_at)
         VALUES ($1, $2, $3, date_trunc('hour', now()) - make_interval(hours => $4)
                             + interval '10 minutes')",
    )
    .bind(kind)
    .bind(&topics)
    .bind(json!({ "emote_id": emote }))
    .bind(hours_ago)
    .execute(c)
    .await
    .unwrap();
}

async fn buckets(c: &mut PgConnection, emote: Uuid) -> Vec<(i32, i32)> {
    sqlx::query_as("SELECT adds, removes FROM emote_channel_adds WHERE emote_id = $1 ORDER BY hour")
        .bind(emote)
        .fetch_all(c)
        .await
        .unwrap()
}

#[tokio::test]
async fn rollup_counts_distinct_channels_per_hour_and_is_idempotent() {
    let db = db!();
    let mut c = db.conn().await;
    let owner = account(&mut c, "1").await;
    let x = emote(&mut c, owner, "xx", EmoteState::Approved).await;
    let x_text = ids::to_text(x);
    let gone = ids::to_text(ids::new_id());

    // Three hours ago: two channels add it, one of them twice (counted once), one removes it.
    // The set topic is no channel.
    event(
        &mut c,
        "set.emote_added",
        &["channel:twitch:1", "channel:kick:2", "set:abc"],
        &x_text,
        3,
    )
    .await;
    event(&mut c, "set.emote_added", &["channel:twitch:1"], &x_text, 3).await;
    event(
        &mut c,
        "set.emote_removed",
        &["channel:twitch:1", "set:abc"],
        &x_text,
        3,
    )
    .await;
    // Two hours ago: one channel.
    event(&mut c, "set.emote_added", &["channel:twitch:3"], &x_text, 2).await;
    // Ignored: personal sets, events without a channel, unparsable or unknown emotes.
    event(
        &mut c,
        "personal.updated",
        &["channel:twitch:9"],
        &x_text,
        2,
    )
    .await;
    event(&mut c, "set.emote_added", &["set:abc"], &x_text, 2).await;
    event(&mut c, "set.emote_added", &["channel:twitch:1"], "nope", 2).await;
    event(&mut c, "set.emote_added", &["channel:twitch:1"], &gone, 2).await;

    assert_eq!(search::rollup_channel_adds(&mut c).await.unwrap(), 2);
    assert_eq!(buckets(&mut c, x).await, [(2, 1), (1, 0)]);

    // Again: the same table. Only the newest hour is redone, so one bucket is written.
    assert_eq!(search::rollup_channel_adds(&mut c).await.unwrap(), 1);
    assert_eq!(buckets(&mut c, x).await, [(2, 1), (1, 0)]);
    let total: i64 = sqlx::query_scalar("SELECT count(*) FROM emote_channel_adds")
        .fetch_one(&mut *c)
        .await
        .unwrap();
    assert_eq!(total, 2);

    // A later event in the newest hour updates that bucket and leaves the older one.
    event(&mut c, "set.emote_added", &["channel:twitch:4"], &x_text, 2).await;
    assert_eq!(search::rollup_channel_adds(&mut c).await.unwrap(), 1);
    assert_eq!(buckets(&mut c, x).await, [(2, 1), (2, 0)]);

    drop(c);
    db.close().await;
}

/// A set may give an emote several names (ADR 0071): only the first one in and the last one out
/// count for its channel.
#[tokio::test]
async fn rollup_counts_a_set_once_however_many_names_an_emote_has_there() {
    let db = db!();
    let mut c = db.conn().await;
    let owner = account(&mut c, "1").await;
    let x = emote(&mut c, owner, "xx", EmoteState::Approved).await;
    let set = sets::create(&mut c, owner, "main", SetKind::Channel)
        .await
        .unwrap()
        .id;
    // Events carry the Snowflake.
    let public = cyex_tv_db::public_ids::public_text(&mut c, x)
        .await
        .unwrap()
        .unwrap();
    let heard = async |c: &mut PgConnection, kind: &str, name: &str, hours_ago: i32| {
        sqlx::query(
            "INSERT INTO events_outbox (type, topics, set_id, payload, created_at)
             VALUES ($1, '{channel:twitch:1}', $2, $3,
                     date_trunc('hour', now()) - make_interval(hours => $4)
                         + interval '10 minutes')",
        )
        .bind(kind)
        .bind(set)
        .bind(json!({ "emote_id": public, "name": name }))
        .bind(hours_ago)
        .execute(c)
        .await
        .unwrap();
    };
    heard(&mut c, "set.emote_added", "one", 4).await;
    heard(&mut c, "set.emote_added", "two", 3).await;
    heard(&mut c, "set.emote_removed", "one", 2).await;
    let two = NewMember {
        emote_id: x,
        name: Some("two"),
        added_by: None,
    };
    sets::add_member(&mut c, set, two).await.unwrap();
    search::rollup_channel_adds(&mut c).await.unwrap();
    assert_eq!(buckets(&mut c, x).await, [(1, 0)]);

    sqlx::query("DELETE FROM emote_set_members WHERE set_id = $1")
        .bind(set)
        .execute(&mut *c)
        .await
        .unwrap();
    heard(&mut c, "set.emote_removed", "two", 1).await;
    search::rollup_channel_adds(&mut c).await.unwrap();
    assert_eq!(buckets(&mut c, x).await, [(1, 0), (0, 1)]);
    drop(c);
    db.close().await;
}

#[tokio::test]
async fn name_words_and_initials_are_generated() {
    let db = db!();
    let mut c = db.conn().await;
    let owner = account(&mut c, "1").await;
    for (name, words, initials) in [
        ("PepePoint", "pepe point", "pp"),
        ("KEKWait", "kek wait", "kw"),
        ("Emote2Fast", "emote 2 fast", "e2f"),
        ("snake_case-name.x", "snake case name x", "scnx"),
        ("pog", "pog", "p"),
    ] {
        let id = emote(&mut c, owner, name, EmoteState::Approved).await;
        let got: (String, String) =
            sqlx::query_as("SELECT name_words, name_initials FROM emotes WHERE id = $1")
                .bind(id)
                .fetch_one(&mut *c)
                .await
                .unwrap();
        assert_eq!(got, (words.to_owned(), initials.to_owned()), "{name}");
    }
}

#[tokio::test]
async fn quick_search_ranks_by_tier_then_use() {
    let db = db!();
    let mut c = db.conn().await;
    let owner = account(&mut c, "1").await;
    let mut by_name = std::collections::HashMap::new();
    for name in [
        "xpogx",
        "KEKPog",
        "PogChamp",
        "POG",
        "pog",
        "PepePoint",
        ":)Smile",
        "Smile_:)",
        "Hidden",
    ] {
        let state = if name == "Hidden" {
            EmoteState::Pending
        } else {
            EmoteState::Approved
        };
        by_name.insert(name, emote(&mut c, owner, name, state).await);
    }
    let names = |ids: Vec<Uuid>| -> Vec<&'static str> {
        ids.iter()
            .map(|id| *by_name.iter().find(|(_, v)| *v == id).unwrap().0)
            .collect()
    };
    let got = cyex_tv_db::search::quick(&mut c, "pog", 10).await.unwrap();
    assert_eq!(names(got), ["pog", "POG", "PogChamp", "KEKPog", "xpogx"]);
    let got = cyex_tv_db::search::quick(&mut c, "pp", 10).await.unwrap();
    assert_eq!(names(got), ["PepePoint"]);
    let got = cyex_tv_db::search::quick(&mut c, "PepePiont", 10)
        .await
        .unwrap();
    assert_eq!(names(got), ["PepePoint"]);
    let got = cyex_tv_db::search::quick(&mut c, "pog", 2).await.unwrap();
    assert_eq!(got.len(), 2);
    // Without three letters in a row a name is found by its start, never read through.
    let got = cyex_tv_db::search::quick(&mut c, ":)", 10).await.unwrap();
    assert_eq!(names(got), [":)Smile"]);
    let got = cyex_tv_db::search::quick(&mut c, "e_:)", 10).await.unwrap();
    assert!(got.is_empty());
    assert!(
        cyex_tv_db::search::quick(&mut c, "  ", 5)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        cyex_tv_db::search::quick(&mut c, "hidden", 5)
            .await
            .unwrap()
            .is_empty()
    );
}

/// One listed-emote rule for every search: `search` (relevance and the trending sort), `quick`
/// and `trending_top` all find the public emote and none of the unlisted, private, NSFW (not even
/// asked), pending-deletion owner's or blocked owner's ones; an ended block lists them again.
#[tokio::test]
async fn every_search_uses_the_listed_emote_rule() {
    use cyex_tv_shared::model::{EmoteSort, TrendingWindow};
    let db = db!();
    let mut c = db.conn().await;
    let owner = account(&mut c, "1").await;
    let leaving = account(&mut c, "2").await;
    let blocked = account(&mut c, "3").await;
    let expired = account(&mut c, "4").await;
    let make = |name: &'static str, patch: EmotePatch<'static>, by: Uuid| (name, patch, by);
    let cases = [
        make("vispublic", EmotePatch::default(), owner),
        make(
            "visunlisted",
            EmotePatch {
                // ADR 0039: `unlisted` follows the listing approval (a trigger), so deny it.
                listing_review: Some(ApprovalState::Denied),
                ..EmotePatch::default()
            },
            owner,
        ),
        make(
            "visprivate",
            EmotePatch {
                private: Some(true),
                ..EmotePatch::default()
            },
            owner,
        ),
        make(
            "visnsfw",
            EmotePatch {
                nsfw: Some(true),
                ..EmotePatch::default()
            },
            owner,
        ),
        make("visleaving", EmotePatch::default(), leaving),
        make("visblocked", EmotePatch::default(), blocked),
        make("visunblocked", EmotePatch::default(), expired),
    ];
    let mut by_name = Vec::new();
    for (name, patch, by) in &cases {
        let id = emote(&mut c, *by, name, EmoteState::Approved).await;
        emotes::update(&mut c, id, patch).await.unwrap();
        // Every one is trending, so only the rule can keep it out.
        sqlx::query(
            "INSERT INTO emote_channel_adds (emote_id, hour, adds, removes)
             VALUES ($1, date_trunc('hour', now()) - interval '1 hour', 5, 0)",
        )
        .bind(id)
        .execute(&mut *c)
        .await
        .unwrap();
        by_name.push((*name, id));
    }
    cyex_tv_db::privacy::schedule_erase(&mut c, leaving, Utc::now() + Duration::days(30))
        .await
        .unwrap();
    // A running block (for good) hides the owner's emotes; one that has ended shows them again.
    accounts::set_blocked(&mut c, blocked, true).await.unwrap();
    sqlx::query(
        "UPDATE accounts SET blocked_at = now() - interval '2 days',
                             blocked_until = now() - interval '1 day' WHERE id = $1",
    )
    .bind(expired)
    .execute(&mut *c)
    .await
    .unwrap();
    let names = |ids: &[Uuid]| -> Vec<&'static str> {
        let mut out: Vec<&'static str> = ids
            .iter()
            .filter_map(|id| by_name.iter().find(|(_, v)| v == id).map(|(n, _)| *n))
            .collect();
        out.sort_unstable();
        out
    };

    for sort in [EmoteSort::Relevance, EmoteSort::Trending] {
        for (nsfw, want) in [
            (false, vec!["vispublic", "visunblocked"]),
            // NSFW emotes aren't allowed: an old flag keeps one out even when asked for.
            (true, vec!["vispublic", "visunblocked"]),
        ] {
            let hits = search::search(
                &mut c,
                &search::Query {
                    text: "vis",
                    nsfw,
                    sort,
                    window: TrendingWindow::Week,
                    limit: 50,
                    ..search::Query::default()
                },
            )
            .await
            .unwrap();
            assert_eq!(names(&hits.ids), want, "search {sort:?} nsfw={nsfw}");
        }
    }
    let quick = search::quick(&mut c, "vis", 50).await.unwrap();
    assert_eq!(names(&quick), ["vispublic", "visunblocked"], "quick");
    let top = search::trending_top(&mut c, 7, 100).await.unwrap();
    for (name, id) in &by_name {
        let ranked = top.iter().any(|(emote, _)| emote == id);
        let listed = matches!(*name, "vispublic" | "visunblocked");
        assert_eq!(ranked, listed, "trending_top {name}");
    }
    drop(c);
    db.close().await;
}

/// Erasing an account drops staff notes on it, blanks its restriction reasons and takes the free
/// text out of the audit rows about it; other accounts' rows keep theirs. The identity hold of a
/// restricted account stays (ban evasion), with no reason in it.
#[tokio::test]
async fn erasure_scrubs_notes_reasons_and_audit_text() {
    use sqlx::Connection;
    let db = db!();
    let mut c = db.conn().await;
    let gone = account(&mut c, "1").await;
    let other = account(&mut c, "2").await;
    let staff = account(&mut c, "3").await;
    let channel_set = sets::create(&mut c, other, "main", SetKind::Channel)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO set_activity(set_id,actor,action,name) VALUES ($1,$2,'added','Hello')",
    )
    .bind(channel_set.id)
    .bind(gone)
    .execute(&mut *c)
    .await
    .unwrap();
    let task = Uuid::from_u128(42);
    sqlx::query("INSERT INTO planner_tasks(id,title,notes,milestone,assignee_id,assignee_name,status) VALUES ($1,'Test','','',$2,'','todo')")
        .bind(task).bind(gone).execute(&mut *c).await.unwrap();
    for who in [gone, other] {
        cyex_tv_db::staff::add_note(&mut c, who, staff, "private remark")
            .await
            .unwrap();
        accounts::record_hold(
            &mut c,
            who,
            accounts::Hold::Uploads,
            Some("spam uploads"),
            None,
            Some(staff),
        )
        .await
        .unwrap();
        accounts::set_restricted(&mut c, who, true).await.unwrap();
        let tid = ids::to_text(who);
        audit::write(
            &mut c,
            &audit::NewEntry {
                actor: Some(staff),
                action: "account.note_added",
                target_kind: "account",
                target_id: &tid,
                before: None,
                after: Some(json!({ "note_id": "x", "body": "private remark" })),
            },
        )
        .await
        .unwrap();
        audit::write_for(
            &mut c,
            &audit::NewEntry {
                actor: Some(staff),
                action: "emote.taken_down",
                target_kind: "emote",
                target_id: "e1",
                before: Some(json!({ "reason": "old reason", "name": "x" })),
                after: Some(json!({ "reason": "spam", "name": "x" })),
            },
            Some(who),
        )
        .await
        .unwrap();
    }

    let mut tx = c.begin().await.unwrap();
    cyex_tv_db::privacy::erase_account(&mut tx, gone)
        .await
        .unwrap();
    tx.commit().await.unwrap();

    assert_eq!(
        sqlx::query_as::<_, (Option<Uuid>, i32)>(
            "SELECT assignee_id,revision FROM planner_tasks WHERE id=$1"
        )
        .bind(task)
        .fetch_one(&mut *c)
        .await
        .unwrap(),
        (None, 2)
    );
    assert_eq!(
        sqlx::query_scalar::<_, Option<Uuid>>("SELECT actor FROM set_activity WHERE set_id=$1")
            .bind(channel_set.id)
            .fetch_one(&mut *c)
            .await
            .unwrap(),
        None
    );
    let notes = |who: Uuid| {
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM staff_notes WHERE account_id = $1")
            .bind(who)
    };
    assert_eq!(notes(gone).fetch_one(&mut *c).await.unwrap(), 0);
    assert_eq!(notes(other).fetch_one(&mut *c).await.unwrap(), 1);
    let reasons = |who: Uuid| {
        sqlx::query_scalar::<_, Option<String>>(
            "SELECT reason FROM account_restrictions WHERE account_id = $1",
        )
        .bind(who)
    };
    assert_eq!(reasons(gone).fetch_all(&mut *c).await.unwrap(), [None]);
    assert_eq!(
        reasons(other).fetch_all(&mut *c).await.unwrap(),
        [Some("spam uploads".to_owned())]
    );
    let texts = |who: Uuid| {
        sqlx::query_scalar::<_, String>(
            "SELECT concat(before_json::text, after_json::text) FROM audit_log
              WHERE action IN ('account.note_added', 'emote.taken_down')
                AND (subject_account_id = $1 OR target_id = $2)",
        )
        .bind(who)
        .bind(ids::to_text(who))
    };
    let mine = texts(gone).fetch_all(&mut *c).await.unwrap();
    assert_eq!(mine.len(), 2, "{mine:?}");
    for row in &mine {
        for word in ["private remark", "spam", "old reason"] {
            assert!(!row.contains(word), "{row}");
        }
    }
    // What happened stays: the note's ID, the emote's name.
    assert!(mine.iter().any(|r| r.contains("note_id")), "{mine:?}");
    let theirs = texts(other).fetch_all(&mut *c).await.unwrap().join(" ");
    for word in ["private remark", "spam", "old reason"] {
        assert!(theirs.contains(word), "{theirs}");
    }
    // The hold on the identity stays, so a fresh sign-in is still restricted.
    let held: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM identity_holds WHERE platform = 'twitch' AND platform_user_id = '1'",
    )
    .fetch_one(&mut *c)
    .await
    .unwrap();
    assert_eq!(held, 1);
    drop(c);
    db.close().await;
}

/// Erasing an account takes the descriptions and addresses of its developer apps out of the audit
/// log, also of apps deleted before (asking for deletion ends them); other owners' stay.
#[tokio::test]
async fn erasure_scrubs_the_apps_an_account_had() {
    use sqlx::Connection;
    let db = db!();
    let mut c = db.conn().await;
    let gone = account(&mut c, "1").await;
    let other = account(&mut c, "2").await;
    let staff = account(&mut c, "3").await;
    for (who, app) in [(gone, "app-gone"), (other, "app-other")] {
        let text =
            json!({ "name": "Bot", "description": "by me", "homepage": "https://me.example" });
        for (actor, action, after) in [
            (
                who,
                "account.app_created",
                json!({ "client_id": "c", "app": text.clone() }),
            ),
            (who, "account.app_updated", text.clone()),
            (staff, "developer_app.revoked", text.clone()),
        ] {
            audit::write(
                &mut c,
                &audit::NewEntry {
                    actor: Some(actor),
                    action,
                    target_kind: "developer_app",
                    target_id: app,
                    before: None,
                    after: Some(after),
                },
            )
            .await
            .unwrap();
        }
    }
    let mut tx = c.begin().await.unwrap();
    cyex_tv_db::privacy::erase_account(&mut tx, gone)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    for (app, kept) in [("app-gone", false), ("app-other", true)] {
        let rows: Vec<String> =
            sqlx::query_scalar("SELECT after_json::text FROM audit_log WHERE target_id = $1")
                .bind(app)
                .fetch_all(&mut *c)
                .await
                .unwrap();
        assert_eq!(rows.len(), 3);
        for row in rows {
            assert_eq!(row.contains("by me"), kept, "{app}: {row}");
            assert_eq!(row.contains("me.example"), kept, "{app}: {row}");
        }
    }
    drop(c);
    db.close().await;
}

/// Accounts erased before the clean-up covered them lose the same texts; the others keep theirs.
#[tokio::test]
async fn accounts_erased_earlier_lose_their_texts_too() {
    use sqlx::Executor;
    let db = db!();
    let mut c = db.conn().await;
    let gone = account(&mut c, "1").await;
    let leaving = account(&mut c, "2").await;
    let staff = account(&mut c, "3").await;
    for (who, id) in [(gone, "gone"), (leaving, "leaving")] {
        for (actor, action, kind) in [
            (who, "account.app_updated", "developer_app"),
            (staff, "developer_app.revoked", "developer_app"),
            (who, "emote.imported", "emote"),
        ] {
            audit::write(
                &mut c,
                &audit::NewEntry {
                    actor: Some(actor),
                    action,
                    target_kind: kind,
                    target_id: id,
                    before: None,
                    after: Some(json!({ "name": "kept", "reason": "x", "external_id": "x" })),
                },
            )
            .await
            .unwrap();
        }
    }
    sqlx::query(
        "UPDATE accounts SET deleted_at = now(),
                             erase_after = CASE WHEN id = $2 THEN now() + interval '9 days' END
          WHERE id IN ($1, $2)",
    )
    .bind(gone)
    .bind(leaving)
    .execute(&mut *c)
    .await
    .unwrap();
    c.execute(include_str!(
        "../migrations/20270331000103_erased_accounts_texts.sql"
    ))
    .await
    .unwrap();
    for (id, left) in [("gone", 0), ("leaving", 3)] {
        let (rows, texts): (i64, i64) = sqlx::query_as(
            "SELECT count(*) FILTER (WHERE after_json ->> 'name' = 'kept'),
                    count(*) FILTER (WHERE after_json ?| ARRAY['reason', 'external_id'])
               FROM audit_log WHERE target_id = $1",
        )
        .bind(id)
        .fetch_one(&mut *c)
        .await
        .unwrap();
        assert_eq!((rows, texts), (3, left), "{id}");
    }
    drop(c);
    db.close().await;
}

/// Erasing keeps the account row, so no foreign key's ON DELETE ever fires: erase has to deal
/// with every column that points at an account itself. Each one in the schema is either handled
/// by erase (with what it does) or kept on purpose, with the reason. A new column that
/// references accounts fails this test until it is put in one of the two lists.
#[tokio::test]
async fn every_reference_to_an_account_is_handled_by_erase() {
    let db = db!();
    let mut c = db.conn().await;
    let found: Vec<(String, String)> = sqlx::query_as(
        "SELECT kcu.table_name::text, kcu.column_name::text
           FROM information_schema.referential_constraints rc
           JOIN information_schema.key_column_usage kcu
             ON kcu.constraint_name = rc.constraint_name
            AND kcu.constraint_schema = rc.constraint_schema
           JOIN information_schema.constraint_column_usage ccu
             ON ccu.constraint_name = rc.unique_constraint_name
            AND ccu.constraint_schema = rc.unique_constraint_schema
          WHERE ccu.table_name = 'accounts' AND ccu.column_name = 'id'
          ORDER BY 1, 2",
    )
    .fetch_all(&mut *c)
    .await
    .unwrap();
    // Erased by `privacy::erase_account`: deleted, set to NULL, or the row closed.
    let handled: &[(&str, &str, &str)] = &[
        ("set_activity", "actor", "anonymized"),
        ("planner_tasks", "assignee_id", "unassigned"),
        ("identities", "account_id", "deleted"),
        ("sessions", "account_id", "deleted"),
        ("api_keys", "account_id", "deleted"),
        ("issued_tokens", "account_id", "deleted"),
        ("issued_tokens", "created_by", "set to NULL"),
        ("developer_apps", "owner_id", "deleted"),
        ("developer_apps", "revoked_by", "set to NULL"),
        ("app_device_grants", "account_id", "deleted"),
        ("app_device_code_misses", "account_id", "deleted"),
        ("uploader_karma", "account_id", "deleted"),
        ("uploader_karma_events", "account_id", "deleted"),
        ("uploader_karma_events", "actor", "set to NULL"),
        ("account_subscriptions", "account_id", "deleted"),
        ("polar_subscriptions", "account_id", "deleted"),
        ("emote_imports", "account_id", "deleted"),
        ("imported_emotes", "account_id", "deleted"),
        (
            "direct_uploads",
            "account_id",
            "open ones expired; the worker deletes them, finalized rows within a day",
        ),
        ("webhooks", "created_by", "set to NULL"),
        ("set_schedules", "created_by", "set to NULL"),
        ("set_themes", "created_by", "set to NULL"),
        ("set_theme_versions", "picked_by", "set to NULL"),
        ("accounts", "all_cosmetics_by", "set to NULL"),
        ("accounts", "instant_approval_by", "set to NULL"),
        (
            "account_avatars",
            "account_id",
            "deleted; files queued (avatar.delete)",
        ),
        ("avatar_restrictions", "account_id", "deleted"),
        ("avatar_upload_attempts", "account_id", "deleted"),
        ("paint_studio_history", "account_id", "deleted"),
        (
            "offline_screens",
            "account_id",
            "deleted; files queued (offline_screen.delete), open uploads expired for the clean-up",
        ),
        ("offline_screen_restrictions", "account_id", "deleted"),
        ("offline_screen_upload_attempts", "account_id", "deleted"),
        ("offline_screen_restrictions", "created_by", "set to NULL"),
        ("offline_screen_restrictions", "lifted_by", "set to NULL"),
        ("offline_screen_blocked_hashes", "created_by", "set to NULL"),
        ("avatar_restrictions", "created_by", "set to NULL"),
        ("avatar_restrictions", "lifted_by", "set to NULL"),
        ("avatar_blocked_hashes", "created_by", "set to NULL"),
        ("emotes", "owner_account_id", "deleted or disowned (NULL)"),
        ("emotes", "uploaded_by", "set to NULL"),
        ("emote_sets", "owner_account_id", "the sets are deleted"),
        ("emote_set_members", "added_by", "set to NULL"),
        ("emote_deleted_members", "added_by", "set to NULL"),
        ("set_editors", "account_id", "deleted"),
        ("set_editors", "granted_by", "deleted"),
        ("channels", "account_id", "deleted"),
        ("account_roles", "account_id", "deleted"),
        ("notifications", "account_id", "deleted"),
        ("announcement_reads", "account_id", "deleted"),
        (
            "staff_message_recipients",
            "account_id",
            "deleted, with messages that went to nobody else",
        ),
        ("hidden_emotes", "account_id", "deleted"),
        ("hidden_creators", "account_id", "deleted"),
        (
            "hidden_creators",
            "creator_id",
            "deleted (others' hides of the erased account)",
        ),
        ("emote_favorites", "account_id", "deleted"),
        ("emote_favorite_versions", "account_id", "deleted"),
        ("account_prefs", "account_id", "deleted"),
        ("account_editors", "account_id", "deleted"),
        ("account_editors", "editor_id", "deleted"),
        ("badge_entitlements", "account_id", "deleted"),
        ("paint_entitlements", "account_id", "deleted"),
        ("subscriber_reward_grants", "account_id", "deleted"),
        ("event_gift_goal_grants", "account_id", "deleted"),
        ("event_set_holders", "account_id", "deleted"),
        ("cosmetic_selections", "account_id", "deleted"),
        ("staff_notes", "account_id", "deleted"),
        ("account_seen", "account_id", "deleted"),
        ("ip_restrictions", "created_by", "set to NULL"),
        ("ip_restrictions", "lifted_by", "set to NULL"),
        ("reports", "reporter_id", "set to NULL"),
        ("bug_reports", "reporter_id", "set to NULL"),
        ("bug_reports", "assignee_id", "set to NULL"),
        ("seasonal_links", "created_by", "set to NULL"),
        ("seasonal_link_reports", "reporter_id", "set to NULL"),
        ("oauth_states", "link_account_id", "deleted"),
        ("app_auth_codes", "account_id", "deleted"),
        ("idempotency_keys", "account_id", "deleted"),
        (
            "emote_transfer_requests",
            "from_account_id",
            "open ones closed",
        ),
        (
            "emote_transfer_requests",
            "to_account_id",
            "open ones closed",
        ),
        (
            "emote_transfer_requests",
            "requested_by",
            "open ones closed",
        ),
        ("audit_log", "subject_account_id", "free text removed"),
        ("account_restrictions", "account_id", "reasons removed"),
        ("campaign_rule_fires", "account_id", "deleted"),
        ("campaign_rule_fire_keys", "account_id", "deleted"),
        (
            "campaign_claims",
            "account_id",
            "deleted unless claimed; a claim keeps its dates only, so it can't be had twice",
        ),
        (
            "code_redemptions",
            "account_id",
            "deleted unless done; a use counts for its code, without the payment",
        ),
    ];
    // Kept on purpose: they record what someone did (the erased account shows as a deleted
    // user, with no name), or are records that must outlive the account.
    let kept: &[(&str, &str, &str)] = &[
        (
            "audit_log",
            "actor_account_id",
            "who did it; the trail stays",
        ),
        (
            "account_editors",
            "granted_by",
            "who granted an editor of another account",
        ),
        (
            "account_roles",
            "granted_by",
            "who gave another account a role",
        ),
        ("roles", "created_by", "who made a role"),
        ("emotes", "reviewed_by", "who reviewed an upload"),
        (
            "emotes",
            "personal_reviewed_by",
            "who decided an upload's personal use (ADR 0039)",
        ),
        (
            "emotes",
            "merged_by",
            "who merged an emote into another (ADR 0040)",
        ),
        ("blocked_images", "created_by", "who blocked an image"),
        ("reports", "resolved_by", "who resolved a report"),
        (
            "cosmetic_images",
            "created_by",
            "who uploaded a cosmetic image",
        ),
        ("badges", "created_by", "who made a badge"),
        ("paints", "created_by", "who made a paint"),
        (
            "subscriber_rewards",
            "created_by",
            "who made a subscriber reward (ADR 0050)",
        ),
        (
            "event_gift_goals",
            "created_by",
            "who made a gift goal (ADR 0053)",
        ),
        (
            "subscriber_reward_runs",
            "requested_by",
            "who started a subscriber reward run",
        ),
        (
            "badge_entitlements",
            "granted_by",
            "who gave another account a badge",
        ),
        (
            "paint_entitlements",
            "granted_by",
            "who gave another account a paint",
        ),
        ("shop_items", "created_by", "who made a shop item"),
        ("events", "created_by", "who made an event (ADR 0044)"),
        (
            "event_set_holders",
            "granted_by",
            "who gave another account an event set",
        ),
        (
            "shop_orders",
            "account_id",
            "orders are kept for the accounts (payments)",
        ),
        (
            "shop_orders",
            "recipient_id",
            "orders are kept for the accounts (payments)",
        ),
        (
            "polar_subscription_payments",
            "account_id",
            "subscription payments are kept for the accounts, like orders",
        ),
        (
            "subscription_gifts",
            "buyer_id",
            "gifts are payments, kept for the accounts like orders (ADR 0053)",
        ),
        (
            "subscription_gifts",
            "recipient_id",
            "gifts are payments, kept for the accounts like orders (ADR 0053)",
        ),
        (
            "shop_order_entitlements",
            "account_id",
            "what an order delivered, kept with the order",
        ),
        (
            "shop_order_lines",
            "recipient_id",
            "a cart line's recipient, kept with its order like a gift order's (ADR 0074)",
        ),
        ("code_batches", "created_by", "who made a code batch"),
        ("campaigns", "created_by", "who made a campaign"),
        (
            "staff_messages",
            "created_by",
            "who wrote a staff message (ADR 0123)",
        ),
        (
            "staff_messages",
            "withdrawn_by",
            "who took a staff message back",
        ),
        (
            "campaign_rules",
            "created_by",
            "who made a campaign trigger rule (ADR 0060)",
        ),
        (
            "announcements",
            "created_by",
            "who put up a site announcement",
        ),
        ("code_batches", "disabled_by", "who disabled a code batch"),
        ("redeem_codes", "disabled_by", "who revoked a single code"),
        (
            "account_restrictions",
            "created_by",
            "who placed a hold on another account",
        ),
        (
            "account_restrictions",
            "lifted_by",
            "who lifted a hold on another account",
        ),
        (
            "staff_notes",
            "author_id",
            "who wrote a note on another account",
        ),
        ("staff_notes", "deleted_by", "who deleted a note"),
        ("emote_notes", "author_id", "who wrote a review note"),
        ("emote_notes", "deleted_by", "who deleted a review note"),
        ("seasons", "created_by", "who added a season (ADR 0063)"),
        (
            "season_years",
            "set_by",
            "who set a season's dates for a year",
        ),
        (
            "emote_families",
            "created_by",
            "who grouped emotes into a family",
        ),
        (
            "emote_family_members",
            "added_by",
            "who added an emote to a family",
        ),
        (
            "seasonal_links",
            "first_reviewer_id",
            "who gave a seasonal link its first approval",
        ),
        (
            "seasonal_links",
            "second_reviewer_id",
            "who gave a seasonal link its second approval",
        ),
        (
            "seasonal_links",
            "decided_by",
            "who approved or rejected a seasonal link",
        ),
        (
            "seasonal_link_reports",
            "resolved_by",
            "who kept or rejected a reported seasonal link",
        ),
        (
            "review_reasons",
            "updated_by",
            "who last changed the ready reject reasons",
        ),
        (
            "standing_settings",
            "updated_by",
            "who last changed the upload standing settings",
        ),
        (
            "emote_slot_settings",
            "updated_by",
            "who last changed the emote slot settings",
        ),
        (
            "name_settings",
            "updated_by",
            "who last switched scripts for emote names on or off",
        ),
        (
            "shop_settings",
            "updated_by",
            "who last paused the shop or changed its banner",
        ),
        (
            "shop_layout",
            "updated_by",
            "who last saved the layout of the shop page",
        ),
        (
            "emote_transfer_requests",
            "resolved_by",
            "who answered a request",
        ),
    ];
    let known = |list: &[(&str, &str, &str)], table: &str, column: &str| {
        list.iter().any(|(t, c, _)| *t == table && *c == column)
    };
    let missing: Vec<String> = found
        .iter()
        .filter(|(t, c)| !known(handled, t, c) && !known(kept, t, c))
        .map(|(t, c)| format!("{t}.{c}"))
        .collect();
    assert!(
        missing.is_empty(),
        "references to accounts that erase neither handles nor keeps on purpose: {missing:?}"
    );
    // And no stale entries: every listed column exists.
    for (t, col, _) in handled.iter().chain(kept) {
        assert!(
            found.iter().any(|(ft, fc)| ft == t && fc == col),
            "{t}.{col} is listed but references no account"
        );
    }
    drop(c);
    db.close().await;
}

/// The columns erase now clears: emotes it uploaded for others lose `uploaded_by`, and open
/// transfer requests it is a party to are closed (audited), while others' stay open.
#[tokio::test]
async fn erasure_clears_uploader_and_closes_its_transfer_requests() {
    use sqlx::Connection;
    let db = db!();
    let mut c = db.conn().await;
    let gone = account(&mut c, "1").await;
    let owner = account(&mut c, "2").await;
    let other = account(&mut c, "3").await;
    let uploaded = emote(&mut c, owner, "byeditor", EmoteState::Approved).await;
    emotes::set_uploader(&mut c, uploaded, gone).await.unwrap();
    let asked = emote(&mut c, owner, "asked", EmoteState::Approved).await;
    let untouched = emote(&mut c, owner, "untouched", EmoteState::Approved).await;
    let later = Utc::now() + Duration::days(7);
    let mine = cyex_tv_db::transfers::create(&mut c, asked, owner, gone, gone, later)
        .await
        .unwrap()
        .unwrap();
    let theirs = cyex_tv_db::transfers::create(&mut c, untouched, owner, other, other, later)
        .await
        .unwrap()
        .unwrap();

    let mut tx = c.begin().await.unwrap();
    cyex_tv_db::privacy::erase_account(&mut tx, gone)
        .await
        .unwrap();
    tx.commit().await.unwrap();

    let uploader: Option<Uuid> = sqlx::query_scalar("SELECT uploaded_by FROM emotes WHERE id = $1")
        .bind(uploaded)
        .fetch_one(&mut *c)
        .await
        .unwrap();
    assert_eq!(uploader, None);
    let state = |id: Uuid| {
        sqlx::query_scalar::<_, String>("SELECT state FROM emote_transfer_requests WHERE id = $1")
            .bind(id)
    };
    assert_eq!(
        state(mine.id).fetch_one(&mut *c).await.unwrap(),
        "cancelled"
    );
    assert_eq!(
        state(theirs.id).fetch_one(&mut *c).await.unwrap(),
        "pending"
    );
    let audited: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_log WHERE action = 'emote.transfer_cancelled'
            AND after_json->>'reason' = 'account_deleted' AND target_id = $1",
    )
    .bind(ids::to_text(asked))
    .fetch_one(&mut *c)
    .await
    .unwrap();
    assert_eq!(audited, 1);
    drop(c);
    db.close().await;
}

#[tokio::test]
async fn interrupted_concurrent_index_is_rebuilt() {
    let db = db!();
    let mut conn = db.conn().await;
    let run = |sql: &'static str| sqlx::query(sql);
    // A unique build over duplicate rows fails and leaves an invalid index behind, as an
    // interrupted build does. One carries the name of an index our migrations create
    // (`emotes_file_id`, dropped first), the other is someone else's.
    run("DROP INDEX emotes_file_id")
        .execute(&mut *conn)
        .await
        .unwrap();
    run("CREATE TABLE ix_probe (a int)")
        .execute(&mut *conn)
        .await
        .unwrap();
    run("INSERT INTO ix_probe VALUES (1), (1)")
        .execute(&mut *conn)
        .await
        .unwrap();
    for create in [
        "CREATE UNIQUE INDEX CONCURRENTLY emotes_file_id ON ix_probe (a)",
        "CREATE UNIQUE INDEX CONCURRENTLY ix_probe_foreign ON ix_probe (a)",
    ] {
        assert!(
            sqlx::query(create).execute(&mut *conn).await.is_err(),
            "{create}"
        );
    }
    let valid = |name: &'static str| {
        sqlx::query_scalar::<_, bool>(
            "SELECT indisvalid FROM pg_index WHERE indexrelid = to_regclass($1)",
        )
        .bind(name)
    };
    assert!(!valid("emotes_file_id").fetch_one(&mut *conn).await.unwrap());
    assert!(
        !valid("ix_probe_foreign")
            .fetch_one(&mut *conn)
            .await
            .unwrap()
    );

    // Ours is still broken: the repair fails loudly instead of leaving it.
    assert!(cyex_tv_db::repair_invalid_indexes(&mut conn).await.is_err());

    // Once the rows allow it, the repair rebuilds ours and it is valid. The foreign one is
    // reported, never dropped or rebuilt: it is still there and still invalid.
    run("DELETE FROM ix_probe WHERE ctid = (SELECT max(ctid) FROM ix_probe)")
        .execute(&mut *conn)
        .await
        .unwrap();
    let repair = cyex_tv_db::repair_invalid_indexes(&mut conn).await.unwrap();
    assert_eq!(repair.rebuilt, ["emotes_file_id"]);
    assert_eq!(repair.left_alone, ["ix_probe_foreign"]);
    assert!(valid("emotes_file_id").fetch_one(&mut *conn).await.unwrap());
    assert!(
        !valid("ix_probe_foreign")
            .fetch_one(&mut *conn)
            .await
            .unwrap()
    );

    // Nothing of ours left to do; the foreign one stays as it is, run after run.
    let again = cyex_tv_db::repair_invalid_indexes(&mut conn).await.unwrap();
    assert!(again.rebuilt.is_empty());
    assert_eq!(again.left_alone, ["ix_probe_foreign"]);
    assert!(
        !valid("ix_probe_foreign")
            .fetch_one(&mut *conn)
            .await
            .unwrap()
    );
    drop(conn);
    db.close().await;
}

#[tokio::test]
async fn notification_prefs_changes_take_turns() {
    use cyex_tv_db::prefs;
    use sqlx::Connection;
    let db = db!();
    let mut conn = db.conn().await;
    let me = account(&mut conn, "9001").await;
    drop(conn);

    // First change: holds the row (created on the spot, there was none).
    let mut a = db.pool.acquire().await.unwrap();
    let mut tx_a = a.begin().await.unwrap();
    let seen = prefs::get_for_update(&mut tx_a, me).await.unwrap();
    assert_eq!(seen, prefs::Prefs::default());

    // Second change waits for the first instead of reading the old value.
    let pool = db.pool.clone();
    let second = tokio::spawn(async move {
        let mut b = pool.acquire().await.unwrap();
        let mut tx_b = b.begin().await.unwrap();
        let seen = prefs::get_for_update(&mut tx_b, me).await.unwrap();
        tx_b.commit().await.unwrap();
        seen
    });
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert!(!second.is_finished(), "the second change must wait");

    prefs::set_notifications(&mut tx_a, me, &["review".to_owned()], &[])
        .await
        .unwrap();
    tx_a.commit().await.unwrap();
    let seen = second.await.unwrap();
    assert_eq!(seen.notify_off, ["review"]);
    drop(a);
    db.close().await;
}

/// Signing out everywhere and making a sign-in take the account in turn: a sign-in under way is
/// there to be ended, and one that starts afterwards finds its session gone.
#[tokio::test]
async fn signing_out_everywhere_waits_for_a_sign_in_under_way() {
    use sqlx::Connection;
    let db = db!();
    let mut conn = db.conn().await;
    let me = account(&mut conn, "9101").await;
    let hash = [7u8; 32];
    sessions::create(&mut conn, &hash, me, SessionKind::Site, Duration::days(1))
        .await
        .unwrap();

    // Someone allows an app: their session is looked up again, the code isn't stored yet.
    let mut tx = conn.begin().await.unwrap();
    let approved_by = sessions::lock_live(&mut tx, me, &hash)
        .await
        .unwrap()
        .expect("signed in");
    let pool = db.pool.clone();
    let signed_out = tokio::spawn(async move {
        let mut other = pool.acquire().await.unwrap();
        sessions::delete_for_account(&mut other, me, None)
            .await
            .unwrap()
    });
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert!(!signed_out.is_finished(), "signing out must wait");
    app_auth::create_code(
        &mut tx,
        &[8; 32],
        &app_auth::NewAuthCode {
            client_id: "cyex-deck",
            account_id: me,
            approved_by,
            redirect_uri: "http://127.0.0.1:4000/callback",
            code_challenge: &"a".repeat(43),
            scopes: &["sets.emotes".to_owned()],
            ttl: Duration::minutes(2),
        },
    )
    .await
    .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(signed_out.await.unwrap(), 1);

    let codes: i64 = sqlx::query_scalar("SELECT count(*) FROM app_auth_codes")
        .fetch_one(&mut *conn)
        .await
        .unwrap();
    assert_eq!(codes, 0);
    let mut tx = conn.begin().await.unwrap();
    let after = sessions::lock_live(&mut tx, me, &hash).await.unwrap();
    assert_eq!(after, None);
    drop(tx);
    drop(conn);
    db.close().await;
}

#[tokio::test]
async fn editor_notices_are_switched_on_again() {
    let db = db!();
    let mut conn = db.conn().await;
    let me = account(&mut conn, "9102").await;
    sqlx::query(
        "INSERT INTO account_prefs (account_id, notify_off, toast_off)
         VALUES ($1, ARRAY['emote.failed', 'editor.added', 'emote.approved', 'editor.removed'],
                 ARRAY['editor.added'])",
    )
    .bind(me)
    .execute(&mut *conn)
    .await
    .unwrap();
    let migration = include_str!("../migrations/20270322000104_editor_notices_stay_on.sql");
    conn.execute(migration).await.unwrap();
    let prefs = cyex_tv_db::prefs::get(&mut conn, me).await.unwrap();
    assert_eq!(prefs.notify_off, ["emote.failed", "emote.approved"]);
    // Not popping up is still their choice.
    assert_eq!(prefs.toast_off, ["editor.added"]);
    drop(conn);
    db.close().await;
}

/// The flags staff set before emotes remembered it, as the audit log has them: the last change of a
/// flag counts.
#[tokio::test]
async fn flags_staff_set_before_are_noted_as_theirs() {
    let db = db!();
    let mut conn = db.conn().await;
    let owner = account(&mut conn, "9141").await;
    let staff = account(&mut conn, "9142").await;
    let theirs = emote(&mut conn, owner, "theirs", EmoteState::Approved).await;
    let own = emote(&mut conn, owner, "own", EmoteState::Approved).await;
    sqlx::query("UPDATE emotes SET private = true, zero_width = true")
        .execute(&mut *conn)
        .await
        .unwrap();
    let flags = |visibility: &str, zero_width: bool| json!({ "visibility": visibility, "nsfw": false, "zero_width": zero_width });
    let fields = |set: bool| json!({ "name": "own", "private": set, "zero_width": set });
    let (off, on) = (flags("public", false), flags("private", true));
    for (id, actor, action, before, after) in [
        (theirs, staff, "emote.flags_changed", &off, &on),
        // Staff took these back, then the owner set them.
        (own, staff, "emote.flags_changed", &off, &on),
        (own, staff, "emote.flags_changed", &on, &off),
        (own, owner, "emote.updated", &fields(false), &fields(true)),
    ] {
        audit::write(
            &mut conn,
            &audit::NewEntry {
                actor: Some(actor),
                action,
                target_kind: "emote",
                target_id: &ids::to_text(id),
                before: Some(before.clone()),
                after: Some(after.clone()),
            },
        )
        .await
        .unwrap();
    }
    let migration = include_str!("../migrations/20270322000110_emote_staff_flags_before.sql");
    for _ in 0..2 {
        conn.execute(migration).await.unwrap();
    }
    for (id, set) in [(theirs, true), (own, false)] {
        assert_eq!(
            emotes::staff_flags(&mut conn, id).await.unwrap(),
            emotes::StaffFlags {
                staff_private: set,
                staff_zero_width: set,
            }
        );
    }
    drop(conn);
    db.close().await;
}

// Imports (ADR 0043)

#[tokio::test]
async fn imports_remember_each_provider_emote_once() {
    let db = db!();
    let mut c = db.conn().await;
    let alice = account(&mut c, "9101").await;
    let first = emote(&mut c, alice, "stvOne", EmoteState::Pending).await;
    let second = emote(&mut c, alice, "stvTwo", EmoteState::Pending).await;
    let ext = "01HS7V0000000000000000000Q".to_owned();

    assert_eq!(
        cyex_tv_db::imports::remember(&mut c, "7tv", &ext, first, alice)
            .await
            .unwrap(),
        Remembered::New
    );
    // Brought in already: a second emote for it is refused.
    assert_eq!(
        cyex_tv_db::imports::remember(&mut c, "7tv", &ext, second, alice)
            .await
            .unwrap(),
        Remembered::Taken
    );
    // The same ID from another provider is another emote.
    assert_eq!(
        cyex_tv_db::imports::remember(&mut c, "ffz", &ext, second, alice)
            .await
            .unwrap(),
        Remembered::New
    );
    assert_eq!(
        cyex_tv_db::imports::already_imported(&mut c, "7tv", std::slice::from_ref(&ext))
            .await
            .unwrap(),
        vec![(ext.clone(), first)]
    );
    // Deleting the imported emote lets it come back, known as one that was here.
    emotes::delete(&mut c, first).await.unwrap();
    assert_eq!(
        cyex_tv_db::imports::came_before(&mut c, "7tv", std::slice::from_ref(&ext))
            .await
            .unwrap(),
        std::slice::from_ref(&ext)
    );
    assert!(
        cyex_tv_db::imports::already_imported(&mut c, "7tv", std::slice::from_ref(&ext))
            .await
            .unwrap()
            .is_empty()
    );
    let third = emote(&mut c, alice, "stvThree", EmoteState::Pending).await;
    assert_eq!(
        cyex_tv_db::imports::remember(&mut c, "7tv", &ext, third, alice)
            .await
            .unwrap(),
        Remembered::Again
    );

    // Carried statuses: an approved listing counts as done for karma, a pending one doesn't, and
    // imported emotes stay out of the pending-upload cap.
    cyex_tv_db::imports::set_carried_status(
        &mut c,
        third,
        "7tv",
        ApprovalState::Approved,
        ApprovalState::Denied,
        Some("Denied for personal use on 7TV."),
    )
    .await
    .unwrap();
    let (state, counted, from, reason): (String, bool, Option<String>, Option<String>) = sqlx::query_as(
        "SELECT state, karma_counted, imported_from, personal_review_reason FROM emotes WHERE id = $1",
    )
    .bind(third)
    .fetch_one(&mut *c)
    .await
    .unwrap();
    assert_eq!(
        (state.as_str(), counted, from.as_deref()),
        ("approved", true, Some("7tv"))
    );
    assert_eq!(reason.as_deref(), Some("Denied for personal use on 7TV."));
    cyex_tv_db::imports::set_carried_status(
        &mut c,
        second,
        "ffz",
        ApprovalState::Pending,
        ApprovalState::Pending,
        None,
    )
    .await
    .unwrap();
    assert_eq!(emotes::count_pending(&mut c, alice).await.unwrap(), 0);
    assert_eq!(
        cyex_tv_db::imports::count_imported(&mut c, alice, "7tv")
            .await
            .unwrap(),
        1
    );
}

/// A picture staff kept out of the listing doesn't come back listed through an import.
#[tokio::test]
async fn a_denied_listing_counts_as_refused_for_imports() {
    let db = db!();
    let mut c = db.conn().await;
    let alice = account(&mut c, "9103").await;
    let e = emote(&mut c, alice, "denied", EmoteState::Approved).await;
    let file = file_row(&mut c, 1).await;
    sqlx::query("UPDATE emotes SET file_id = $2 WHERE id = $1")
        .bind(e)
        .bind(file)
        .execute(&mut *c)
        .await
        .unwrap();
    let refused = cyex_tv_db::imports::refused_before;
    assert!(!refused(&mut c, alice, file).await.unwrap());
    sqlx::query("UPDATE emotes SET listing_review = 'denied' WHERE id = $1")
        .bind(e)
        .execute(&mut *c)
        .await
        .unwrap();
    assert!(refused(&mut c, alice, file).await.unwrap());
    drop(c);
    db.close().await;
}

#[tokio::test]
async fn one_import_runs_per_account_and_stale_ones_close() {
    let db = db!();
    let mut c = db.conn().await;
    let alice = account(&mut c, "9102").await;
    let job = cyex_tv_db::imports::create(&mut c, alice, "bttv", 2)
        .await
        .unwrap()
        .unwrap();
    assert!(
        cyex_tv_db::imports::create(&mut c, alice, "ffz", 1)
            .await
            .unwrap()
            .is_none()
    );
    cyex_tv_db::imports::record(
        &mut c,
        job.id,
        &cyex_tv_db::imports::Item {
            external_id: "abc".into(),
            name: "abc".into(),
            outcome: "skipped".into(),
            reason: Some("Already imported.".into()),
            emote_id: None,
        },
    )
    .await
    .unwrap();
    assert_eq!(
        cyex_tv_db::imports::items(&mut c, job.id)
            .await
            .unwrap()
            .len(),
        1
    );
    // Cut off: nothing moved for longer than STALE_SECS. It reads as failed, and a new one starts.
    sqlx::query("UPDATE emote_imports SET updated_at = now() - interval '1 hour' WHERE id = $1")
        .bind(job.id)
        .execute(&mut *c)
        .await
        .unwrap();
    assert_eq!(
        cyex_tv_db::imports::get(&mut c, job.id)
            .await
            .unwrap()
            .unwrap()
            .state,
        "failed"
    );
    assert!(
        cyex_tv_db::imports::running(&mut c, alice)
            .await
            .unwrap()
            .is_none()
    );
    cyex_tv_db::imports::close_stale(&mut c, alice)
        .await
        .unwrap();
    let next = cyex_tv_db::imports::create(&mut c, alice, "ffz", 1)
        .await
        .unwrap()
        .unwrap();
    cyex_tv_db::imports::finish(&mut c, next.id, None)
        .await
        .unwrap();
    assert_eq!(
        cyex_tv_db::imports::get(&mut c, next.id)
            .await
            .unwrap()
            .unwrap()
            .state,
        "done"
    );

    // The website's prompt.
    assert!(
        !cyex_tv_db::imports::prompt_seen(&mut c, alice)
            .await
            .unwrap()
    );
    cyex_tv_db::imports::set_prompt_seen(&mut c, alice)
        .await
        .unwrap();
    assert!(
        cyex_tv_db::imports::prompt_seen(&mut c, alice)
            .await
            .unwrap()
    );
}

#[tokio::test]
async fn delete_done_before_removes_old_done_jobs_in_batches() {
    let db = db!();
    let mut c = db.pool.acquire().await.unwrap();
    // 25 000 old done jobs (three batches), plus rows that must stay.
    sqlx::query(
        "INSERT INTO jobs (kind, state, updated_at)
         SELECT 'test.old', 'done', now() - interval '10 days' FROM generate_series(1, 25000)",
    )
    .execute(&mut *c)
    .await
    .unwrap();
    for (state, age) in [
        ("done", "1 hour"),
        ("failed", "10 days"),
        ("queued", "10 days"),
        ("running", "10 days"),
    ] {
        sqlx::query(&format!(
            "INSERT INTO jobs (kind, state, updated_at) VALUES ('test.keep', '{state}', now() - interval '{age}')"
        ))
        .execute(&mut *c)
        .await
        .unwrap();
    }
    let removed = cyex_tv_db::jobs::delete_done_before(&mut c, Utc::now() - Duration::days(7))
        .await
        .unwrap();
    assert_eq!(removed, 25_000);
    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM jobs")
        .fetch_one(&mut *c)
        .await
        .unwrap();
    assert_eq!(left, 4);
    assert_eq!(
        cyex_tv_db::jobs::delete_done_before(&mut c, Utc::now() - Duration::days(7))
            .await
            .unwrap(),
        0
    );
}

#[tokio::test]
async fn jobs_indexes_exist() {
    let db = db!();
    for name in ["jobs_done_updated", "jobs_open"] {
        let valid: Option<bool> = sqlx::query_scalar(
            "SELECT indisvalid FROM pg_index WHERE indexrelid = to_regclass($1)",
        )
        .bind(name)
        .fetch_one(&db.pool)
        .await
        .unwrap();
        assert_eq!(valid, Some(true), "{name}");
    }
}

/// The statement `search::refresh_popularity` replaced, kept here to compare against.
const OLD_REFRESH_POPULARITY: &str = "WITH used AS (
         SELECT m.emote_id, count(DISTINCT c.account_id)::integer AS n
         FROM channels c
         JOIN emote_set_members m ON m.set_id = c.active_set_id
         GROUP BY m.emote_id
     )
     UPDATE emotes e SET popularity = coalesce(u.n, 0)
     FROM emotes e2
     LEFT JOIN used u ON u.emote_id = e2.id
     WHERE e.id = e2.id AND e.popularity <> coalesce(u.n, 0)";

async fn set_popularity(c: &mut PgConnection, values: [(Uuid, i32); 5]) {
    for (id, n) in values {
        sqlx::query("UPDATE emotes SET popularity = $2 WHERE id = $1")
            .bind(id)
            .bind(n)
            .execute(&mut *c)
            .await
            .unwrap();
    }
}

async fn read_popularity(c: &mut PgConnection) -> Vec<(Uuid, i32)> {
    sqlx::query_as("SELECT id, popularity FROM emotes ORDER BY id")
        .fetch_all(c)
        .await
        .unwrap()
}

#[tokio::test]
async fn refresh_popularity_matches_the_statement_it_replaced() {
    let db = db!();
    let mut c = db.pool.acquire().await.unwrap();
    let owner = account(&mut c, "9001").await;
    let (e1, e2, e3, e4, e5) = (
        emote(&mut c, owner, "one", EmoteState::Approved).await,
        emote(&mut c, owner, "two", EmoteState::Approved).await,
        emote(&mut c, owner, "three", EmoteState::Approved).await,
        emote(&mut c, owner, "four", EmoteState::Approved).await,
        emote(&mut c, owner, "five", EmoteState::Approved).await,
    );
    // Two channels show set s1 (e1, e2), one shows s2 (e2, e3), one set is shown by none (e4).
    let s1 = sets::create(&mut c, owner, "s1", SetKind::Channel)
        .await
        .unwrap();
    let s2 = sets::create(&mut c, owner, "s2", SetKind::Channel)
        .await
        .unwrap();
    let s3 = sets::create(&mut c, owner, "s3", SetKind::Channel)
        .await
        .unwrap();
    for (set, emote_id) in [(&s1, e1), (&s1, e2), (&s2, e2), (&s2, e3), (&s3, e4)] {
        sets::add_member(&mut c, set.id, member(emote_id))
            .await
            .unwrap();
    }
    for (n, set) in [
        ("1", Some(s1.id)),
        ("2", Some(s1.id)),
        ("3", Some(s2.id)),
        ("4", None),
    ] {
        // One account per channel: an account counts once.
        let streamer = account(&mut c, &format!("900{n}0")).await;
        let ch = channels::upsert(&mut c, streamer, Platform::Twitch, n, &format!("chan{n}"))
            .await
            .unwrap();
        channels::set_active_set(&mut c, ch.id, set).await.unwrap();
    }
    // Stored values that are wrong in each direction, plus one already right.
    set_popularity(&mut c, [(e1, 0), (e2, 5), (e3, 1), (e4, 9), (e5, 0)]).await;
    let old_changed = sqlx::query(OLD_REFRESH_POPULARITY)
        .execute(&mut *c)
        .await
        .unwrap()
        .rows_affected();
    let old = read_popularity(&mut c).await;

    set_popularity(&mut c, [(e1, 0), (e2, 5), (e3, 1), (e4, 9), (e5, 0)]).await;
    let new_changed = search::refresh_popularity(&mut c).await.unwrap();
    let new = read_popularity(&mut c).await;

    assert_eq!(new, old);
    assert_eq!(new_changed, old_changed);
    let by_id = |id: Uuid| new.iter().find(|(i, _)| *i == id).unwrap().1;
    assert_eq!(
        [e1, e2, e3, e4, e5].map(by_id),
        [2, 3, 1, 0, 0],
        "channels showing each emote"
    );
    // A second run has nothing to change.
    assert_eq!(search::refresh_popularity(&mut c).await.unwrap(), 0);
}

#[tokio::test]
async fn prune_changes_removes_by_age_and_by_versions_and_raises_the_floors() {
    let db = db!();
    let mut c = db.pool.acquire().await.unwrap();
    let owner = account(&mut c, "9101").await;
    let a = sets::create(&mut c, owner, "a", SetKind::Channel)
        .await
        .unwrap();
    let b = sets::create(&mut c, owner, "b", SetKind::Channel)
        .await
        .unwrap();
    for (set, version) in [(a.id, 10_i64), (b.id, 3)] {
        sqlx::query("UPDATE emote_sets SET version = $2 WHERE id = $1")
            .bind(set)
            .bind(version)
            .execute(&mut *c)
            .await
            .unwrap();
    }
    sqlx::query("DELETE FROM emote_set_changes")
        .execute(&mut *c)
        .await
        .unwrap();
    // Set a (version 10): versions 1-3 are old, 4-10 recent. Keeping 5 versions drops
    // versions <= 5, so 1-3 go by age (and by version too), 4-5 by version only.
    // Set b (version 3): version 1 is old and goes by age; 2 and 3 stay.
    for (set, version, age_days) in [
        (a.id, 1, 10),
        (a.id, 2, 10),
        (a.id, 3, 10),
        (a.id, 4, 0),
        (a.id, 5, 0),
        (a.id, 6, 0),
        (a.id, 7, 0),
        (a.id, 8, 0),
        (a.id, 9, 0),
        (a.id, 10, 0),
        (b.id, 1, 10),
        (b.id, 2, 0),
        (b.id, 3, 0),
    ] {
        sqlx::query(
            "INSERT INTO emote_set_changes (set_id, version, kind, changed_at)
             VALUES ($1, $2, 'set', now() - $3 * interval '1 day')",
        )
        .bind(set)
        .bind(version as i64)
        .bind(age_days)
        .execute(&mut *c)
        .await
        .unwrap();
    }
    let removed = sets::prune_changes(&mut c, Utc::now() - Duration::days(7), 5)
        .await
        .unwrap();
    assert_eq!(removed, 6);
    let left: Vec<(Uuid, i64)> =
        sqlx::query_as("SELECT set_id, version FROM emote_set_changes ORDER BY set_id, version")
            .fetch_all(&mut *c)
            .await
            .unwrap();
    let mut expected: Vec<(Uuid, i64)> = (6..=10).map(|v| (a.id, v)).collect();
    expected.extend([(b.id, 2), (b.id, 3)]);
    expected.sort();
    assert_eq!(left, expected);
    for (set, floor) in [(a.id, 5_i64), (b.id, 1)] {
        let got: i64 = sqlx::query_scalar("SELECT change_floor FROM emote_sets WHERE id = $1")
            .bind(set)
            .fetch_one(&mut *c)
            .await
            .unwrap();
        assert_eq!(got, floor);
    }
    assert_eq!(
        sets::prune_changes(&mut c, Utc::now() - Duration::days(7), 5)
            .await
            .unwrap(),
        0
    );
}

#[tokio::test]
async fn a_late_save_from_a_connection_that_was_taken_over_is_skipped() {
    use cyex_tv_db::event_sessions::{self, Claim};

    let db = db!();
    let mut c = db.conn().await;
    let id = ids::new_id();
    let old_topics = vec!["set:a".to_owned()];
    // The first connection makes the session.
    let first = event_sessions::save(&mut c, id, &old_topics, Claim::New)
        .await
        .unwrap()
        .expect("a new session is written");
    // A resume reads it and takes it over, writing its own topics.
    let (read, seen) = event_sessions::topics(&mut c, id, Duration::hours(1))
        .await
        .unwrap()
        .unwrap();
    assert_eq!((read, seen), (old_topics.clone(), first));
    let new_topics = vec!["set:a".to_owned(), "set:b".to_owned()];
    let taken = event_sessions::save(&mut c, id, &new_topics, Claim::Takeover)
        .await
        .unwrap()
        .expect("a takeover writes");
    // The old connection's delayed save and touch find another stamp and write nothing.
    let late = vec!["set:z".to_owned()];
    assert_eq!(
        event_sessions::save(&mut c, id, &late, Claim::Stamp(first))
            .await
            .unwrap(),
        None
    );
    assert_eq!(
        event_sessions::touch(&mut c, id, first).await.unwrap(),
        None
    );
    let (kept, stamp) = event_sessions::topics(&mut c, id, Duration::hours(1))
        .await
        .unwrap()
        .unwrap();
    assert_eq!((kept, stamp), (new_topics.clone(), taken));
    // The owner keeps writing with the stamp it got.
    let again = event_sessions::save(&mut c, id, &late, Claim::Stamp(taken))
        .await
        .unwrap();
    assert!(again.is_some());
    let touched = event_sessions::touch(&mut c, id, again.unwrap())
        .await
        .unwrap();
    assert!(touched.is_some());
}

/// The refund permissions' backfill (migration 20270112000101): every role naming `shop.orders`
/// says the same about `shop.refund` and `subscriptions.refund`, other roles get nothing, and
/// running it again changes nothing.
#[tokio::test]
async fn refund_permissions_follow_shop_orders() {
    let db = db!();
    let mut c = db.conn().await;
    let role = |name: &'static str, position: i32, perms: &'static [&'static str]| roles::NewRole {
        name,
        description: None,
        position,
        permissions: perms,
        created_by: None,
    };
    let allows = roles::create(&mut c, &role("Orders", 20, &[permissions::SHOP_ORDERS]))
        .await
        .unwrap();
    let denies = roles::create(&mut c, &role("No orders", 21, &[]))
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO role_permissions (role_id, permission, effect) VALUES ($1, 'shop.orders', 'deny')",
    )
    .bind(denies.id)
    .execute(&mut *c)
    .await
    .unwrap();
    let other = roles::create(
        &mut c,
        &role("Reviewers", 22, &[permissions::EMOTES_REVIEW]),
    )
    .await
    .unwrap();
    // A role that already says something about one of them keeps what it says.
    let set = roles::create(
        &mut c,
        &role("Set already", 23, &[permissions::SHOP_ORDERS]),
    )
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO role_permissions (role_id, permission, effect)
         VALUES ($1, 'subscriptions.refund', 'deny')",
    )
    .bind(set.id)
    .execute(&mut *c)
    .await
    .unwrap();
    let backfill = include_str!("../migrations/20270112000101_refund_permissions.sql");
    for _ in 0..2 {
        c.execute(backfill).await.unwrap();
    }
    let rows: Vec<(Uuid, String, String)> = sqlx::query_as(
        "SELECT role_id, permission, effect FROM role_permissions
          WHERE permission IN ('shop.refund', 'subscriptions.refund') AND role_id = ANY($1)
          ORDER BY role_id, permission",
    )
    .bind(vec![allows.id, denies.id, other.id, set.id])
    .fetch_all(&mut *c)
    .await
    .unwrap();
    let mut expected = vec![
        (allows.id, "shop.refund".to_owned(), "allow".to_owned()),
        (
            allows.id,
            "subscriptions.refund".to_owned(),
            "allow".to_owned(),
        ),
        (denies.id, "shop.refund".to_owned(), "deny".to_owned()),
        (
            denies.id,
            "subscriptions.refund".to_owned(),
            "deny".to_owned(),
        ),
        (set.id, "shop.refund".to_owned(), "allow".to_owned()),
        (set.id, "subscriptions.refund".to_owned(), "deny".to_owned()),
    ];
    expected.sort();
    assert_eq!(rows, expected);
    assert!(permissions::is_known(permissions::SHOP_REFUND));
    assert!(permissions::is_known(permissions::SUBSCRIPTIONS_REFUND));
    assert!(permissions::is_known(permissions::SUBSCRIPTIONS_GRANT));
}

/// A running subscription period (a code, staff, a purchase) shows the Subscriber role on the
/// profile and colours the name, as if the role were held; a revoked one stops.
#[tokio::test]
async fn a_running_subscription_shows_the_subscriber_role() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let mut c = db.conn().await;
    let fan = account(&mut c, "7301").await;
    let sub_role: Uuid =
        sqlx::query_scalar("SELECT id FROM roles WHERE lower(name) = 'subscriber'")
            .fetch_one(&mut *c)
            .await
            .unwrap();
    sqlx::query(
        "UPDATE roles SET public = true, invisible = false, color = '#c084fc' WHERE id = $1",
    )
    .bind(sub_role)
    .execute(&mut *c)
    .await
    .unwrap();
    let shows = |roles: &[roles::Role]| roles.iter().any(|r| r.id == sub_role);

    assert!(!shows(&roles::public_roles_of(&mut c, fan).await.unwrap()));
    assert!(
        !roles::name_colors(&mut c, &[fan])
            .await
            .unwrap()
            .contains_key(&fan)
    );

    let period = cyex_tv_db::subscriptions::grant(
        &mut c,
        fan,
        7,
        cyex_tv_db::subscriptions::Source {
            kind: "code",
            code_id: None,
            batch_id: None,
        },
    )
    .await
    .unwrap();
    assert!(shows(&roles::public_roles_of(&mut c, fan).await.unwrap()));
    assert!(shows(&roles::shown_roles_of(&mut c, fan).await.unwrap()));
    // Held roles alone (permissions, exports) don't change.
    assert!(!shows(&roles::roles_of(&mut c, fan).await.unwrap()));
    assert_eq!(
        roles::name_colors(&mut c, &[fan])
            .await
            .unwrap()
            .get(&fan)
            .map(String::as_str),
        Some("#c084fc")
    );

    cyex_tv_db::subscriptions::revoke_period(&mut c, period.id)
        .await
        .unwrap();
    assert!(!shows(&roles::public_roles_of(&mut c, fan).await.unwrap()));
    assert!(
        !roles::name_colors(&mut c, &[fan])
            .await
            .unwrap()
            .contains_key(&fan)
    );

    drop(c);
    db.close().await;
}

/// Going back a build: the database already has the migrations of the later one.
#[tokio::test]
async fn migrations_of_a_later_build_do_not_stop_this_one() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    sqlx::query(
        "INSERT INTO _sqlx_migrations (version, description, success, checksum, execution_time)
         VALUES (99991231000000, 'later', true, '\\x00', 0)",
    )
    .execute(&db.pool)
    .await
    .unwrap();
    cyex_tv_db::migrate(&db.pool).await.unwrap();
    db.close().await;
}

/// Ordinary edits of a set's emotes leave the audit log after 400 days. What staff did to a set,
/// and everything else, stays.
#[tokio::test]
async fn old_set_edits_leave_the_audit_log() {
    let db = db!();
    let mut c = db.conn().await;
    let owner = account(&mut c, "1").await;
    let staff = account(&mut c, "2").await;
    for (action, by, subject, days) in [
        ("set.emote_added", owner, Some(owner), 401),
        ("set.emote_removed", owner, Some(owner), 399),
        ("set.emote_updated", staff, None, 500),
        ("set.renamed", owner, Some(owner), 500),
    ] {
        audit::write_for(
            &mut c,
            &audit::NewEntry {
                actor: Some(by),
                action,
                target_kind: "set",
                target_id: "s1",
                before: None,
                after: Some(json!({ "emote_id": "e1", "name": "wave" })),
            },
            subject,
        )
        .await
        .unwrap();
        sqlx::query(
            "UPDATE audit_log SET created_at = now() - make_interval(days => $2) WHERE action = $1",
        )
        .bind(action)
        .bind(days)
        .execute(&mut *c)
        .await
        .unwrap();
    }
    let prune = cyex_tv_db::privacy::prune_set_edits;
    assert_eq!(prune(&mut c, 100).await.unwrap(), 1);
    assert_eq!(prune(&mut c, 100).await.unwrap(), 0);
    let left: Vec<String> = sqlx::query_scalar("SELECT action FROM audit_log ORDER BY action")
        .fetch_all(&mut *c)
        .await
        .unwrap();
    assert_eq!(
        left,
        ["set.emote_removed", "set.emote_updated", "set.renamed"]
    );
    drop(c);
    db.close().await;
}

/// What staff wrote about an erased account's emotes and apps goes with it, and so does its name
/// in other people's notifications.
#[tokio::test]
async fn erasure_takes_staff_texts_about_its_things_and_its_name_elsewhere() {
    use sqlx::Connection;
    let db = db!();
    let mut c = db.conn().await;
    let gone = account(&mut c, "1").await;
    let other = account(&mut c, "2").await;
    let staff = account(&mut c, "3").await;
    let mut targets = Vec::new();
    for who in [gone, other] {
        let e = emote(&mut c, who, "thing", EmoteState::Approved).await;
        cyex_tv_db::staff::add_emote_note(&mut c, e, staff, "knows them privately")
            .await
            .unwrap();
        sqlx::query("UPDATE emotes SET review_reason = 'knows them privately' WHERE id = $1")
            .bind(e)
            .execute(&mut *c)
            .await
            .unwrap();
        let app = ids::new_id();
        sqlx::query(
            "INSERT INTO developer_apps (id, client_id, owner_id, name, scopes, device_sign_in)
             VALUES ($1, 'cyex_app_' || translate(left(md5($2::text), 20), '0189', 'wxyz'), $2,
                     'An app', '{sets.emotes}', true)",
        )
        .bind(app)
        .bind(who)
        .execute(&mut *c)
        .await
        .unwrap();
        let report = cyex_tv_db::reports::create(&mut c, e, other, "their words")
            .await
            .unwrap();
        cyex_tv_db::reports::resolve(
            &mut c,
            report.id,
            "dismissed",
            staff,
            Some("knows them privately"),
        )
        .await
        .unwrap();
        for (kind, action, id) in [
            ("emote", "emote.taken_down", e),
            ("emote", "emote.note_added", e),
            ("developer_app", "developer_app.revoked", app),
            ("report", "report.dismissed", report.id),
        ] {
            let id = ids::to_text(id);
            audit::write(
                &mut c,
                &audit::NewEntry {
                    actor: Some(staff),
                    action,
                    target_kind: kind,
                    target_id: &id,
                    before: None,
                    after: Some(json!({
                        "state": "kept",
                        "reason": "knows them privately",
                        "body": "knows them privately",
                        "note": "knows them privately",
                    })),
                },
            )
            .await
            .unwrap();
            targets.push((who, id));
        }
    }
    let names = |id: Uuid, name: &str| {
        json!({
            "role": "editor", "owner_id": ids::to_text(id), "owner_name": name,
            "editor_id": ids::to_text(other), "editor_name": "user2",
        })
    };
    let gift = json!({ "days": 30, "from": { "id": ids::to_text(gone), "display_name": "user1" } });
    for (kind, payload) in [
        ("editor.added", names(gone, "user1")),
        ("editor.added", names(staff, "user3")),
        ("subscription.gift_received", gift),
    ] {
        cyex_tv_db::notifications::create(&mut c, other, kind, &payload)
            .await
            .unwrap();
    }

    let mut tx = c.begin().await.unwrap();
    cyex_tv_db::privacy::erase_account(&mut tx, gone)
        .await
        .unwrap();
    tx.commit().await.unwrap();

    for (who, target) in targets {
        let rows: Vec<serde_json::Value> =
            sqlx::query_scalar("SELECT after_json FROM audit_log WHERE target_id = $1")
                .bind(&target)
                .fetch_all(&mut *c)
                .await
                .unwrap();
        for row in rows.iter().filter(|r| r["state"] == "kept") {
            assert_eq!(row.to_string().contains("privately"), who == other, "{row}");
        }
    }
    // One emote each: the notes on it, its review's reason and its report's resolution.
    for sql in [
        "SELECT count(*) FROM emote_notes",
        "SELECT count(*) FROM emotes WHERE review_reason IS NOT NULL",
        "SELECT count(*) FROM reports WHERE resolution IS NOT NULL",
    ] {
        let left: i64 = sqlx::query_scalar(sql).fetch_one(&mut *c).await.unwrap();
        assert_eq!(left, 1, "{sql}");
    }
    let told: String =
        sqlx::query_scalar("SELECT string_agg(payload::text, ' ') FROM notifications")
            .fetch_one(&mut *c)
            .await
            .unwrap();
    assert!(!told.contains("user1"), "{told}");
    assert!(told.contains("user2") && told.contains("user3"), "{told}");
    drop(c);
    db.close().await;
}

/// An erased account's campaign claims and used codes stay as bare facts, so neither can be had
/// twice; what else campaigns kept about it goes.
#[tokio::test]
async fn erasure_keeps_only_that_an_offer_was_used() {
    use sqlx::Connection;
    let db = db!();
    let mut c = db.conn().await;
    let gone = account(&mut c, "1").await;
    let campaigns: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM campaigns ORDER BY id LIMIT 1")
        .fetch_all(&mut *c)
        .await
        .unwrap();
    let campaign = campaigns[0];
    for (key, claimed) in [("twitch", true), ("kick", false)] {
        sqlx::query(
            "INSERT INTO campaign_claims (campaign_id, account_id, claim_key, dismissed_at,
                    checkout_id, checkout_started_at, claimed_at, claimed_via, polar_subscription_id)
             VALUES ($1, $2, $3, now(), 'co_' || $3, now(),
                     CASE WHEN $4 THEN now() END, CASE WHEN $4 THEN 'gift' END, 'sub_' || $3)",
        )
        .bind(campaign)
        .bind(gone)
        .bind(key)
        .bind(claimed)
        .execute(&mut *c)
        .await
        .unwrap();
    }
    sqlx::query(
        "INSERT INTO campaign_rule_fires (rule_id, account_id) VALUES ('emote-import', $1)",
    )
    .bind(gone)
    .execute(&mut *c)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO campaign_rule_fire_keys (rule_id, account_id, fire_key)
         VALUES ('platform-link', $1, 'kick')",
    )
    .bind(gone)
    .execute(&mut *c)
    .await
    .unwrap();
    let batch = ids::new_id();
    sqlx::query(
        "INSERT INTO code_batches (id, name, prefix, code_count, uses_per_code)
         VALUES ($1, 'Launch', 'LAUNCH', 2, 1)",
    )
    .bind(batch)
    .execute(&mut *c)
    .await
    .unwrap();
    for (n, status) in [(1u8, "done"), (2, "canceled")] {
        let code = ids::new_id();
        sqlx::query("INSERT INTO redeem_codes (id, batch_id, code_hash) VALUES ($1, $2, $3)")
            .bind(code)
            .bind(batch)
            .bind(&[n; 32][..])
            .execute(&mut *c)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO code_redemptions (code_id, account_id, status, provider_transaction_id)
             VALUES ($1, $2, $3, 'txn_' || $3)",
        )
        .bind(code)
        .bind(gone)
        .bind(status)
        .execute(&mut *c)
        .await
        .unwrap();
    }

    let mut tx = c.begin().await.unwrap();
    cyex_tv_db::privacy::erase_account(&mut tx, gone)
        .await
        .unwrap();
    tx.commit().await.unwrap();

    let claims: Vec<(String, bool, bool)> = sqlx::query_as(
        "SELECT claim_key, claimed_at IS NOT NULL,
                coalesce(checkout_id, polar_subscription_id) IS NOT NULL
           FROM campaign_claims",
    )
    .fetch_all(&mut *c)
    .await
    .unwrap();
    assert_eq!(claims, [("twitch".to_owned(), true, false)]);
    let uses: Vec<(String, Option<String>)> =
        sqlx::query_as("SELECT status, provider_transaction_id FROM code_redemptions")
            .fetch_all(&mut *c)
            .await
            .unwrap();
    assert_eq!(uses, [("done".to_owned(), None)]);
    for table in ["campaign_rule_fires", "campaign_rule_fire_keys"] {
        let left: i64 = sqlx::query_scalar(&format!("SELECT count(*) FROM {table}"))
            .fetch_one(&mut *c)
            .await
            .unwrap();
        assert_eq!(left, 0, "{table}");
    }
    drop(c);
    db.close().await;
}

/// They hold its ID without a foreign key, so `every_reference_to_an_account_is_handled_by_erase`
/// doesn't find them.
#[tokio::test]
async fn erasure_takes_the_yearly_numbers_of_the_account() {
    use sqlx::Connection;
    let db = db!();
    let mut c = db.conn().await;
    let gone = account(&mut c, "1").await;
    let other = account(&mut c, "2").await;
    for subject in [gone, other] {
        sqlx::query(
            "INSERT INTO yearly_stats (year, scope, subject_id, key, value)
             VALUES (2027, 'account', $1, 'live_set_size', 3)",
        )
        .bind(subject)
        .execute(&mut *c)
        .await
        .unwrap();
    }
    let mut tx = c.begin().await.unwrap();
    cyex_tv_db::privacy::erase_account(&mut tx, gone)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    let left: Vec<Uuid> = sqlx::query_scalar("SELECT subject_id FROM yearly_stats")
        .fetch_all(&mut *c)
        .await
        .unwrap();
    assert_eq!(left, [other]);
    drop(c);
    db.close().await;
}

/// What campaign rules count: one of the provider's emotes once, however often it was imported, and
/// as uploads only what the account uploaded itself.
#[tokio::test]
async fn rules_count_an_imported_emote_once_and_a_moved_one_never() {
    let db = db!();
    let mut c = db.conn().await;
    let fan = account(&mut c, "1").await;
    let other = account(&mut c, "2").await;
    let mut last = ids::new_id();
    for emotes in [&["a", "b"][..], &["a"], &["a", "c"]] {
        last = ids::new_id();
        sqlx::query(
            "INSERT INTO emote_imports (id, account_id, provider, state, total)
             VALUES ($1, $2, '7tv', 'done', 2)",
        )
        .bind(last)
        .bind(fan)
        .execute(&mut *c)
        .await
        .unwrap();
        for id in emotes {
            sqlx::query(
                "INSERT INTO emote_import_items (import_id, external_id, name, outcome)
                 VALUES ($1, $2, $2, 'imported')",
            )
            .bind(last)
            .bind(id)
            .execute(&mut *c)
            .await
            .unwrap();
        }
    }
    let counts = cyex_tv_db::campaign_rules::imported_counts(&mut c, fan, last)
        .await
        .unwrap();
    assert_eq!(counts, (3, 2));

    emote(&mut c, fan, "mine", EmoteState::Approved).await;
    let given = emote(&mut c, other, "theirs", EmoteState::Approved).await;
    assert!(emotes::transfer(&mut c, given, fan).await.unwrap());
    let mut uploads = Vec::new();
    for who in [fan, other] {
        uploads.push(
            cyex_tv_db::campaign_rules::uploads_total(&mut c, who)
                .await
                .unwrap(),
        );
    }
    assert_eq!(uploads, [1, 0]);
    drop(c);
    db.close().await;
}

/// Erasing an account that edits others' ends its places as removing the editor does: the per-set
/// grants it gave, the set it put on their channel and the webhook it made there go, and the owner
/// hears of it. What it had nothing to do with stays.
#[tokio::test]
async fn erasing_an_editor_ends_what_rested_on_their_place() {
    use cyex_tv_db::{editors, webhooks};
    use sqlx::Connection;
    let db = db!();
    let mut c = db.conn().await;
    let gone = account(&mut c, "1").await;
    let owner = account(&mut c, "2").await;
    let friend = account(&mut c, "3").await;
    let ch = channels::upsert(&mut c, owner, Platform::Twitch, "2", "user2")
        .await
        .unwrap();
    let other_ch = channels::upsert(&mut c, owner, Platform::Kick, "20", "user2")
        .await
        .unwrap();
    let kept_set = sets::create(&mut c, owner, "Main", SetKind::Channel)
        .await
        .unwrap();
    let lent = sets::create(&mut c, gone, "Lent", SetKind::Channel)
        .await
        .unwrap();
    let flags = ["emotes", "sets", "channels", "editors"].map(str::to_owned);
    editors::add(&mut c, owner, gone, &flags, Some(owner))
        .await
        .unwrap();
    sets::add_editor(&mut c, kept_set.id, friend, Some(gone))
        .await
        .unwrap();
    channels::set_active_set(&mut c, ch.id, Some(lent.id))
        .await
        .unwrap();
    channels::set_active_set(&mut c, other_ch.id, Some(kept_set.id))
        .await
        .unwrap();
    // A schedule is running on the other channel, which would go back to the lent set.
    sqlx::query("INSERT INTO set_schedule_state (channel_id, normal_set_id) VALUES ($1, $2)")
        .bind(other_ch.id)
        .bind(lent.id)
        .execute(&mut *c)
        .await
        .unwrap();
    let mut hooks = Vec::new();
    for by in [gone, owner] {
        let hook = webhooks::create(
            &mut c,
            ch.id,
            "channel:twitch:2",
            "https://example.com/hook",
            &["channel.active_set_changed".to_owned()],
            &"s".repeat(40),
            by,
            10,
        )
        .await
        .unwrap()
        .unwrap();
        hooks.push(hook.id);
    }

    let mut tx = c.begin().await.unwrap();
    cyex_tv_db::privacy::erase_account(&mut tx, gone)
        .await
        .unwrap();
    tx.commit().await.unwrap();

    assert_eq!(editors::get(&mut c, owner, gone).await.unwrap(), None);
    let grants: i64 = sqlx::query_scalar("SELECT count(*) FROM set_editors WHERE set_id = $1")
        .bind(kept_set.id)
        .fetch_one(&mut *c)
        .await
        .unwrap();
    assert_eq!(grants, 0, "the grant it gave");
    let shown = |id: Uuid| {
        sqlx::query_scalar::<_, Option<Uuid>>("SELECT active_set_id FROM channels WHERE id = $1")
            .bind(id)
    };
    assert_eq!(shown(ch.id).fetch_one(&mut *c).await.unwrap(), None);
    assert_eq!(
        shown(other_ch.id).fetch_one(&mut *c).await.unwrap(),
        Some(kept_set.id)
    );
    let back: Option<Uuid> =
        sqlx::query_scalar("SELECT normal_set_id FROM set_schedule_state WHERE channel_id = $1")
            .bind(other_ch.id)
            .fetch_one(&mut *c)
            .await
            .unwrap();
    assert_eq!(back, None);
    let theirs = webhooks::get(&mut c, hooks[0]).await.unwrap().unwrap();
    assert_eq!(
        (theirs.enabled, theirs.disabled_reason.as_deref()),
        (false, Some("editor_removed"))
    );
    assert!(
        webhooks::get(&mut c, hooks[1])
            .await
            .unwrap()
            .unwrap()
            .enabled
    );

    // On the owner's record, by nobody, and in the owner's inbox.
    let rows: Vec<(String, Option<Uuid>)> = sqlx::query_as(
        "SELECT action, actor_account_id FROM audit_log WHERE subject_account_id = $1
          ORDER BY action",
    )
    .bind(owner)
    .fetch_all(&mut *c)
    .await
    .unwrap();
    assert_eq!(
        rows,
        [
            ("account.editor_removed".to_owned(), None),
            ("channel.settings_changed".to_owned(), None),
            ("channel.webhook_updated".to_owned(), None),
            ("set.editor_removed".to_owned(), None),
        ]
    );
    let mut told: Vec<(String, Option<String>)> = sqlx::query_as(
        "SELECT kind, payload ->> 'reason' FROM notifications WHERE account_id = $1",
    )
    .bind(owner)
    .fetch_all(&mut *c)
    .await
    .unwrap();
    told.sort();
    let reason = Some("editor_removed".to_owned());
    assert_eq!(
        told,
        [
            ("channel.active_set_changed".to_owned(), reason.clone()),
            ("webhook.disabled".to_owned(), reason),
        ]
    );
    // Chat clients hear once that the channel shows no set.
    let events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events_outbox
          WHERE type = 'channel.active_set_changed' AND 'channel:twitch:2' = ANY(topics)",
    )
    .fetch_one(&mut *c)
    .await
    .unwrap();
    assert_eq!(events, 1);
    drop(c);
    db.close().await;
}

/// What limits an account stays with its login when the account is erased: a role that only takes
/// something away and staff's hold on an app. A role that also gives something doesn't come back.
#[tokio::test]
async fn erasing_keeps_roles_and_app_holds_that_limit_with_the_login() {
    use cyex_tv_db::developer_apps;
    use sqlx::Connection;
    let db = db!();
    let mut c = db.conn().await;
    let gone = account(&mut c, "1").await;
    accounts::link(&mut c, gone, kick("11", "user1k"))
        .await
        .unwrap();
    let mut made = Vec::new();
    for (name, allow) in [("Muted", vec![]), ("Odd staff", vec!["emotes.review"])] {
        let role = roles::create(
            &mut c,
            &roles::NewRole {
                name,
                description: None,
                position: 5,
                permissions: &[],
                created_by: None,
            },
        )
        .await
        .unwrap();
        roles::set_effects(&mut c, role.id, &allow, &["emotes.upload"])
            .await
            .unwrap();
        roles::assign(&mut c, gone, role.id, None).await.unwrap();
        made.push(role.id);
    }
    for (id, revoked) in [("a", true), ("b", false)] {
        sqlx::query(
            "INSERT INTO developer_apps (id, client_id, owner_id, name, scopes, device_sign_in,
                                         revoked_at, blocked_scopes)
             VALUES (gen_random_uuid(), 'cyex_app_' || repeat($1, 20), $2, 'Tool',
                     ARRAY['sets.emotes'], true, CASE WHEN $3 THEN now() END,
                     CASE WHEN $3 THEN '{}'::text[] ELSE ARRAY['editors.read'] END)",
        )
        .bind(id)
        .bind(gone)
        .bind(revoked)
        .execute(&mut *c)
        .await
        .unwrap();
    }

    let mut tx = c.begin().await.unwrap();
    cyex_tv_db::privacy::erase_account(&mut tx, gone)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    // One row per login, with IDs only.
    let kept: Vec<(String, Vec<Uuid>, bool, Vec<String>)> = sqlx::query_as(
        "SELECT platform, denied_role_ids, app_revoked_at IS NOT NULL, app_blocked_scopes
           FROM identity_holds ORDER BY platform",
    )
    .fetch_all(&mut *c)
    .await
    .unwrap();
    let limits = |platform: &str| {
        (
            platform.to_owned(),
            vec![made[0]],
            true,
            vec!["editors.read".to_owned()],
        )
    };
    assert_eq!(kept, [limits("kick"), limits("twitch")]);

    // The next account with the login has them again, and linking the other one adds nothing.
    let back = account(&mut c, "1").await;
    assert_ne!(back, gone);
    accounts::link(&mut c, back, kick("11", "user1k"))
        .await
        .unwrap();
    let held: Vec<Uuid> = roles::roles_of(&mut c, back)
        .await
        .unwrap()
        .iter()
        .map(|r| r.id)
        .collect();
    assert_eq!(held, [made[0]]);
    assert!(roles::has_denies(&mut c, back).await.unwrap());
    assert_eq!(
        developer_apps::owner_holds(&mut c, back).await.unwrap(),
        (true, vec!["editors.read".to_owned()])
    );
    let apps = developer_apps::list(&mut c, back).await.unwrap();
    assert_eq!(apps.len(), 1, "{apps:?}");
    assert!(apps[0].held());
    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM identity_holds")
        .fetch_one(&mut *c)
        .await
        .unwrap();
    assert_eq!(left, 0, "used up");
    let written: Vec<(String, Option<Uuid>, Option<String>)> = sqlx::query_as(
        "SELECT action, actor_account_id, after_json ->> 'via' FROM audit_log
          WHERE action IN ('role.assigned', 'developer_app.revoked') ORDER BY action",
    )
    .fetch_all(&mut *c)
    .await
    .unwrap();
    let via = Some("identity".to_owned());
    assert_eq!(
        written,
        [
            ("developer_app.revoked".to_owned(), None, via.clone()),
            ("role.assigned".to_owned(), None, via),
        ]
    );

    // Erased again, and the login is linked to an account without limits: it gets them.
    let plain = account(&mut c, "5").await;
    let mut tx = c.begin().await.unwrap();
    cyex_tv_db::privacy::erase_account(&mut tx, back)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert!(!roles::has_denies(&mut c, plain).await.unwrap());
    accounts::link(&mut c, plain, kick("11", "user1k"))
        .await
        .unwrap();
    assert!(roles::has_denies(&mut c, plain).await.unwrap());
    assert!(developer_apps::owner_holds(&mut c, plain).await.unwrap().0);

    // Somebody without a limit leaves nothing behind.
    let free = account(&mut c, "6").await;
    let mut tx = c.begin().await.unwrap();
    cyex_tv_db::privacy::erase_account(&mut tx, free)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    let left: i64 =
        sqlx::query_scalar("SELECT count(*) FROM identity_holds WHERE platform_user_id = '6'")
            .fetch_one(&mut *c)
            .await
            .unwrap();
    assert_eq!(left, 0);
    drop(c);
    db.close().await;
}

/// The editors an account added to other people's sets as staff, so without a place there, go with
/// it. Those others added stay.
#[tokio::test]
async fn erasure_takes_back_the_set_editors_it_added_elsewhere() {
    use sqlx::Connection;
    let db = db!();
    let mut c = db.conn().await;
    let gone = account(&mut c, "1").await;
    let owner = account(&mut c, "2").await;
    let added = account(&mut c, "3").await;
    let kept = account(&mut c, "4").await;
    let set = sets::create(&mut c, owner, "Main", SetKind::Channel)
        .await
        .unwrap();
    for (who, by) in [(added, gone), (kept, owner)] {
        sets::add_editor(&mut c, set.id, who, Some(by))
            .await
            .unwrap();
    }

    let mut tx = c.begin().await.unwrap();
    cyex_tv_db::privacy::erase_account(&mut tx, gone)
        .await
        .unwrap();
    tx.commit().await.unwrap();

    let left: Vec<Uuid> = sqlx::query_scalar("SELECT account_id FROM set_editors")
        .fetch_all(&mut *c)
        .await
        .unwrap();
    assert_eq!(left, [kept]);
    let told: Vec<Option<Uuid>> = sqlx::query_scalar(
        "SELECT subject_account_id FROM audit_log WHERE action = 'set.editor_removed'",
    )
    .fetch_all(&mut *c)
    .await
    .unwrap();
    assert_eq!(told, [Some(owner)]);
    drop(c);
    db.close().await;
}

/// What staff wrote when they closed a report on a profile picture or an offline screen goes with
/// the account it was about.
#[tokio::test]
async fn erasure_takes_the_answers_to_reports_on_its_pictures() {
    use sqlx::Connection;
    let db = db!();
    let mut c = db.conn().await;
    let gone = account(&mut c, "1").await;
    let other = account(&mut c, "2").await;
    for who in [gone, other] {
        let (picture, screen) = (ids::new_id(), ids::new_id());
        let sha = [7u8; 32];
        sqlx::query(
            "INSERT INTO account_avatars (id, account_id, sha256, mime, width, height)
             VALUES ($1, $2, $3, 'image/png', 64, 64)",
        )
        .bind(picture)
        .bind(who)
        .bind(&sha[..])
        .execute(&mut *c)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO offline_screens
                 (id, account_id, state, declared_bytes, declared_mime, sha256, expires_at)
             VALUES ($1, $2, 'checking', 100, 'image/png', $3, now())",
        )
        .bind(screen)
        .bind(who)
        .bind(&sha[..])
        .execute(&mut *c)
        .await
        .unwrap();
        for (kind, target) in [("avatar", picture), ("offline_screen", screen)] {
            sqlx::query(&format!(
                "INSERT INTO reports (id, kind, {kind}_id, {kind}_sha256, reason, state,
                                      resolution, resolved_at)
                 VALUES ($1, $2, $3, $4, 'bad', 'dismissed', 'knows them privately', now())"
            ))
            .bind(ids::new_id())
            .bind(kind)
            .bind(target)
            .bind(&sha[..])
            .execute(&mut *c)
            .await
            .unwrap();
        }
    }

    let mut tx = c.begin().await.unwrap();
    cyex_tv_db::privacy::erase_account(&mut tx, gone)
        .await
        .unwrap();
    tx.commit().await.unwrap();

    let left: Vec<String> = sqlx::query_scalar(
        "SELECT kind FROM reports WHERE resolution = 'knows them privately' ORDER BY kind",
    )
    .fetch_all(&mut *c)
    .await
    .unwrap();
    assert_eq!(
        left,
        ["avatar", "offline_screen"],
        "only the other account's"
    );
    let theirs: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM reports
          WHERE resolution IS NOT NULL
            AND (avatar_id IS NOT NULL OR offline_screen_id IS NOT NULL)",
    )
    .fetch_one(&mut *c)
    .await
    .unwrap();
    assert_eq!(theirs, 2);
    drop(c);
    db.close().await;
}

/// The migration that takes imports out of the standing (ADR 0041, amendment 5) counts each history
/// again without them; run here on histories written before it.
#[tokio::test]
async fn the_standing_is_counted_again_without_imports() {
    const SQL: &str = include_str!("../migrations/20270331000101_standing_without_imports.sql");
    /// Day, kind, delta, points after.
    type Change = (i32, &'static str, i32, i32);
    /// History, points and `from_imports` before; history and points after.
    type Case = (&'static [Change], i32, i32, &'static [Change], i32);
    let db = db!();
    let mut conn = db.conn().await;
    let cases: [Case; 4] = [
        // Only imports: nothing is left, the decay that only took from them included.
        (
            &[(0, "imported", 197, 197), (31, "decay", -10, 187)],
            187,
            187,
            &[],
            0,
        ),
        // Approvals between imports: the decay and a denial take from what was earned.
        (
            &[
                (0, "approved", 1, 1),
                (1, "imported", 50, 51),
                (2, "approved", 1, 52),
                (32, "decay", -10, 42),
                (33, "approved", 1, 43),
                (34, "denied", -3, 40),
                (35, "imported", 1, 41),
            ],
            41,
            41,
            &[
                (0, "approved", 1, 1),
                (2, "approved", 1, 2),
                (32, "decay", -2, 0),
                (33, "approved", 1, 1),
                (34, "denied", -3, -2),
            ],
            -2,
        ),
        // The stored points aren't what the history ends at: what was known of them stays.
        (
            &[(0, "imported", 5, 5), (1, "approved", 1, 6)],
            16,
            5,
            &[(1, "approved", 1, 1)],
            11,
        ),
        // No import: untouched.
        (
            &[(0, "approved", 1, 1), (1, "removed", -10, -9)],
            -9,
            0,
            &[(0, "approved", 1, 1), (1, "removed", -10, -9)],
            -9,
        ),
    ];
    let mut accounts = Vec::new();
    for (n, (before, points, from_imports, _, _)) in cases.iter().enumerate() {
        let id = account(&mut conn, &format!("97{n}")).await;
        sqlx::query(
            "INSERT INTO uploader_karma (account_id, points, from_imports) VALUES ($1, $2, $3)",
        )
        .bind(id)
        .bind(points)
        .bind(from_imports)
        .execute(&mut *conn)
        .await
        .unwrap();
        for (day, kind, delta, after) in *before {
            sqlx::query(
                "INSERT INTO uploader_karma_events
                    (account_id, at, kind, delta, points_after, streak_after)
                 VALUES ($1, timestamptz '2027-01-01' + make_interval(days => $2), $3, $4, $5, 0)",
            )
            .bind(id)
            .bind(day)
            .bind(kind)
            .bind(delta)
            .bind(after)
            .execute(&mut *conn)
            .await
            .unwrap();
        }
        accounts.push(id);
    }
    // A second run finds nothing left to do.
    for _ in 0..2 {
        sqlx::raw_sql(SQL).execute(&mut *conn).await.unwrap();
        for (id, (_, _, _, history, points)) in accounts.iter().zip(&cases) {
            let left: (i32, i32) = sqlx::query_as(
                "SELECT points, from_imports FROM uploader_karma WHERE account_id = $1",
            )
            .bind(id)
            .fetch_one(&mut *conn)
            .await
            .unwrap();
            assert_eq!(left, (*points, 0));
            let events: Vec<(i32, String, i32, i32)> = sqlx::query_as(
                "SELECT extract(day FROM at - timestamptz '2027-01-01')::int, kind, delta, points_after
                   FROM uploader_karma_events WHERE account_id = $1 ORDER BY at, id",
            )
            .bind(id)
            .fetch_all(&mut *conn)
            .await
            .unwrap();
            let events: Vec<_> = events
                .iter()
                .map(|(d, k, delta, after)| (*d, k.as_str(), *delta, *after))
                .collect();
            assert_eq!(events, *history);
        }
    }
    drop(conn);
    db.close().await;
}

/// Emotes rejected before ADR 0113 become unlisted ones; what was taken down, or shares a picture
/// that was, stays closed, and nothing is listed by it.
#[tokio::test]
async fn emotes_rejected_before_are_unlisted_now() {
    let db = db!();
    let mut conn = db.conn().await;
    let owner = account(&mut conn, "9161").await;
    let plain = emote(&mut conn, owner, "plain", EmoteState::Rejected).await;
    let private = emote(&mut conn, owner, "private", EmoteState::Rejected).await;
    let blocked = emote(&mut conn, owner, "blocked", EmoteState::Rejected).await;
    let down = emote(&mut conn, owner, "down", EmoteState::TakenDown).await;
    let waiting = emote(&mut conn, owner, "waiting", EmoteState::Pending).await;
    let listed = emote(&mut conn, owner, "listed", EmoteState::Approved).await;
    sqlx::query("UPDATE emotes SET private = true WHERE id = $1")
        .bind(private)
        .execute(&mut *conn)
        .await
        .unwrap();
    let sha = [7u8; 32];
    let (file, _) = files::insert_or_get(
        &mut conn,
        &NewFile {
            sha256: &sha,
            dhash: None,
            mime: "image/png",
            width: 32,
            height: 32,
            frame_count: 1,
            storage_key: "originals/07",
        },
    )
    .await
    .unwrap();
    sqlx::query("UPDATE emotes SET file_id = $2 WHERE id = $1")
        .bind(blocked)
        .bind(file.id)
        .execute(&mut *conn)
        .await
        .unwrap();
    cyex_tv_db::blocklist::block_file(&mut conn, file.id, "takedown: x", owner)
        .await
        .unwrap();
    let before = |id| {
        sqlx::query_as::<_, (String, String, bool, bool)>(
            "SELECT state, listing_review, unlisted, private FROM emotes WHERE id = $1",
        )
        .bind(id)
    };
    let mut same = Vec::new();
    for id in [blocked, down, waiting, listed] {
        same.push((id, before(id).fetch_one(&mut *conn).await.unwrap()));
    }
    let migration = include_str!("../migrations/20270401000101_rejected_stay_unlisted.sql");
    for _ in 0..2 {
        conn.execute(migration).await.unwrap();
    }
    for (id, unlisted) in [(plain, true), (private, false)] {
        assert_eq!(
            before(id).fetch_one(&mut *conn).await.unwrap(),
            (
                "approved".to_owned(),
                "denied".to_owned(),
                unlisted,
                !unlisted
            )
        );
    }
    for (id, was) in same {
        assert_eq!(before(id).fetch_one(&mut *conn).await.unwrap(), was);
    }
    drop(conn);
    db.close().await;
}
