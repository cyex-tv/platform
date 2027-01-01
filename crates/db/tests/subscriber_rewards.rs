//! Subscriber rewards (ADR 0050) against a real Postgres: months from periods, the run (idempotent,
//! side by side, scheduled launches), the at-once path, kept forever, locked on lapse, erase.

mod common;

use chrono::{DateTime, Duration, Utc};
use common::TestDb;
use cyex_tv_db::accounts::{self, Profile};
use cyex_tv_db::cosmetics::{self, Losing, NewImage, PaintFields};
use cyex_tv_db::subscriber_rewards::{self as rewards, Period, RewardFields};
use cyex_tv_db::{privacy, subscriptions};
use cyex_tv_shared::model::{CosmeticKind, Platform};
use serde_json::json;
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

async fn account(conn: &mut PgConnection, id: &str) -> Uuid {
    accounts::sign_in(
        conn,
        Profile {
            platform: Platform::Twitch,
            platform_user_id: id,
            login: &format!("sub{id}"),
            display_name: &format!("sub{id}"),
            avatar: None,
        },
    )
    .await
    .unwrap()
    .account
    .id
}

/// A period from `from` days ago to `to` days from now (negative: in the past).
async fn period(conn: &mut PgConnection, account: Uuid, from: i64, to: i64, revoked: bool) {
    let now = Utc::now();
    sqlx::query(
        "INSERT INTO account_subscriptions (id, account_id, plan, source, starts_at, ends_at, revoked_at)
         VALUES ($1, $2, 'subscriber', 'staff', $3, $4, CASE WHEN $5 THEN now() END)",
    )
    .bind(cyex_tv_db::ids::new_id())
    .bind(account)
    .bind(now - Duration::days(from))
    .bind(now + Duration::days(to))
    .bind(revoked)
    .execute(conn)
    .await
    .unwrap();
}

async fn badge(conn: &mut PgConnection, name: &str) -> Uuid {
    // Any 32 bytes that differ per picture: two fresh IDs.
    let mut sha = [0u8; 32];
    sha[..16].copy_from_slice(cyex_tv_db::ids::new_id().as_bytes());
    sha[16..].copy_from_slice(cyex_tv_db::ids::new_id().as_bytes());
    let (image, _) = cosmetics::insert_image(
        conn,
        &NewImage {
            kind: CosmeticKind::Badge,
            sha256: &sha,
            mime: "image/png",
            width: 72,
            height: 72,
            frame_count: 1,
            animated: false,
            storage_key: &format!("originals/cosmetics/{name}"),
            created_by: None,
        },
    )
    .await
    .unwrap();
    cosmetics::create_badge(conn, name, name, image.id, None)
        .await
        .unwrap()
        .id
}

async fn paint(conn: &mut PgConnection, name: &str) -> Uuid {
    let stops = json!([{ "at": 0.0, "color": "#FF0000" }, { "at": 1.0, "color": "#0000FF" }]);
    cosmetics::create_paint(
        conn,
        &PaintFields {
            name,
            kind: "linear_gradient",
            angle: 90,
            repeat: false,
            shape: "circle",
            color: None,
            stops: &stops,
            shadows: &json!([]),
            image_id: None,
        },
        None,
    )
    .await
    .unwrap()
    .id
}

async fn reward(
    conn: &mut PgConnection,
    by: Uuid,
    months: i32,
    launch_now: bool,
    launch_at: Option<DateTime<Utc>>,
    items: &[(CosmeticKind, Uuid)],
) -> Uuid {
    let row = rewards::create(
        conn,
        &RewardFields {
            min_months: months,
            note: None,
            launch_at,
            launch_now,
            ends_at: None,
        },
        by,
    )
    .await
    .unwrap();
    rewards::set_items(conn, row.id, items).await.unwrap();
    row.id
}

async fn owns(conn: &mut PgConnection, kind: CosmeticKind, account: Uuid, id: Uuid) -> bool {
    cosmetics::owns(conn, kind, account, id).await.unwrap()
}

async fn run(db: &TestDb) -> rewards::Outcome {
    let mut conn = db.conn().await;
    let mut tx = sqlx::Connection::begin(&mut *conn).await.unwrap();
    let run = rewards::request_run(&mut tx, "manual", None, None, None)
        .await
        .unwrap()
        .expect("no run open");
    tx.commit().await.unwrap();
    drop(conn);
    rewards::execute(&db.pool, run.id, true)
        .await
        .unwrap()
        .expect("the run ran")
}

#[tokio::test]
async fn months_are_total_time_without_refunds_and_match_the_rust_rule() {
    let db = db!();
    let mut c = db.conn().await;
    let a = account(&mut c, "9001").await;
    // 100 days, a refunded 30, then 60 overlapping a running one: 100 + 100 = 200 days.
    period(&mut c, a, 250, -150, false).await;
    period(&mut c, a, 140, -110, true).await;
    period(&mut c, a, 100, -40, false).await;
    period(&mut c, a, 45, 10, false).await;
    // 6 finished months, running: the reward steps count month 7 (ADR 0061).
    assert_eq!(rewards::months_of_account(&mut c, a).await.unwrap(), 7);
    let rows = subscriptions::of_account(&mut c, a).await.unwrap();
    let periods: Vec<Period> = rows
        .iter()
        .map(|r| Period {
            starts_at: r.starts_at,
            ends_at: r.ends_at,
            revoked: r.revoked_at.is_some(),
        })
        .collect();
    let secs = rewards::subscribed_seconds(&periods, Utc::now());
    assert!((secs - 200 * 86_400).abs() < 60, "{secs}");
    assert_eq!(rewards::months_of(secs), 6);
    assert_eq!(rewards::reward_months(secs, true), 7);
    let none = account(&mut c, "9002").await;
    assert_eq!(rewards::months_of_account(&mut c, none).await.unwrap(), 0);
    drop(c);
    db.close().await;
}

#[tokio::test]
async fn a_run_gives_by_months_once_and_only_launched_rewards() {
    let db = db!();
    let mut c = db.conn().await;
    let staff = account(&mut c, "9100").await;
    let six = account(&mut c, "9101").await; // 6 months, running
    let fresh = account(&mut c, "9102").await; // running, 0 months
    let lapsed = account(&mut c, "9103").await; // 12 months, ended
    let never = account(&mut c, "9104").await;
    period(&mut c, six, 190, 30, false).await;
    period(&mut c, fresh, 0, 30, false).await;
    period(&mut c, lapsed, 400, -10, false).await;
    let b0 = badge(&mut c, "every").await;
    let b6 = badge(&mut c, "six").await;
    let p6 = paint(&mut c, "sixpaint").await;
    let b12 = badge(&mut c, "twelve").await;
    let r0 = reward(&mut c, staff, 0, true, None, &[(CosmeticKind::Badge, b0)]).await;
    reward(
        &mut c,
        staff,
        6,
        true,
        None,
        &[(CosmeticKind::Badge, b6), (CosmeticKind::Paint, p6)],
    )
    .await;
    reward(
        &mut c,
        staff,
        12,
        false,
        None,
        &[(CosmeticKind::Badge, b12)],
    )
    .await;
    // One reward per step; one reward per cosmetic.
    assert!(matches!(
        rewards::create(
            &mut c,
            &RewardFields {
                min_months: 6,
                note: None,
                launch_at: None,
                launch_now: false,
                ends_at: None,
            },
            staff
        )
        .await,
        Err(cyex_tv_db::DbError::MonthsTaken)
    ));
    let other = reward(&mut c, staff, 24, false, None, &[]).await;
    assert!(matches!(
        rewards::set_items(&mut c, other, &[(CosmeticKind::Badge, b0)]).await,
        Err(cyex_tv_db::DbError::CosmeticInReward)
    ));
    let waiting = rewards::waiting(&mut c).await.unwrap();
    assert_eq!(waiting.get(&r0), Some(&2));
    let (accounts, cosmetics_n) = rewards::preview(&mut c, 6, &[(CosmeticKind::Badge, b6)])
        .await
        .unwrap();
    assert_eq!((accounts, cosmetics_n), (1, 1));
    drop(c);

    let first = run(&db).await;
    assert_eq!((first.given, first.accounts), (4, 2));
    let mut c = db.conn().await;
    for (id, kind, who, want) in [
        (b0, CosmeticKind::Badge, six, true),
        (b6, CosmeticKind::Badge, six, true),
        (p6, CosmeticKind::Paint, six, true),
        (b12, CosmeticKind::Badge, six, false),
        (b0, CosmeticKind::Badge, fresh, true),
        (b6, CosmeticKind::Badge, fresh, false),
        (b0, CosmeticKind::Badge, lapsed, false),
        (b0, CosmeticKind::Badge, never, false),
    ] {
        assert_eq!(owns(&mut c, kind, who, id).await, want, "{who} {id}");
    }
    let notes: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM notifications WHERE account_id = $1 AND kind = 'cosmetic.granted'",
    )
    .bind(six)
    .fetch_one(&mut *c)
    .await
    .unwrap();
    // One for the every-subscriber badge, one for both cosmetics of the 6 months step.
    assert_eq!(notes, 2);
    let both: serde_json::Value = sqlx::query_scalar(
        "SELECT payload FROM notifications
          WHERE account_id = $1 AND kind = 'cosmetic.granted' AND payload ? 'items'",
    )
    .bind(six)
    .fetch_one(&mut *c)
    .await
    .unwrap();
    assert_eq!(
        both["items"],
        json!([
            { "kind": "badge", "cosmetic_id": cyex_tv_db::ids::to_text(b6), "name": "six" },
            { "kind": "paint", "cosmetic_id": cyex_tv_db::ids::to_text(p6), "name": "sixpaint" },
        ])
    );
    assert_eq!((&both["name"], &both["months"]), (&json!("six"), &json!(6)));
    let fresh_note: serde_json::Value = sqlx::query_scalar(
        "SELECT payload FROM notifications WHERE account_id = $1 AND kind = 'cosmetic.granted'",
    )
    .bind(fresh)
    .fetch_one(&mut *c)
    .await
    .unwrap();
    assert_eq!(fresh_note["name"], "every");
    assert!(fresh_note.get("items").is_none());
    let audited: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_log WHERE action = 'subscriber_rewards.run'",
    )
    .fetch_one(&mut *c)
    .await
    .unwrap();
    assert_eq!(audited, 1);
    drop(c);

    // Again: nothing new, nobody told twice.
    let second = run(&db).await;
    assert_eq!((second.given, second.accounts), (0, 0));
    let mut c = db.conn().await;
    let notes: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM notifications WHERE account_id = $1 AND kind = 'cosmetic.granted'",
    )
    .bind(six)
    .fetch_one(&mut *c)
    .await
    .unwrap();
    assert_eq!(notes, 2);
    assert_eq!(rewards::holders(&mut c).await.unwrap().get(&r0), Some(&2));
    drop(c);
    db.close().await;
}

#[tokio::test]
async fn runs_side_by_side_give_once_and_only_one_run_is_open() {
    let db = db!();
    let mut c = db.conn().await;
    let staff = account(&mut c, "9200").await;
    let mut subs = Vec::new();
    for n in 0..30 {
        let a = account(&mut c, &format!("92{n:02}7")).await;
        period(&mut c, a, 40, 20, false).await;
        subs.push(a);
    }
    let b = badge(&mut c, "together").await;
    reward(&mut c, staff, 1, true, None, &[(CosmeticKind::Badge, b)]).await;
    let mut tx = sqlx::Connection::begin(&mut *c).await.unwrap();
    let open = rewards::request_run(&mut tx, "manual", None, None, None)
        .await
        .unwrap()
        .unwrap();
    // A second request while one is open: refused.
    assert!(
        rewards::request_run(&mut tx, "manual", None, None, None)
            .await
            .unwrap()
            .is_none()
    );
    tx.commit().await.unwrap();
    drop(c);
    let (one, two) = tokio::join!(
        rewards::execute(&db.pool, open.id, false),
        rewards::execute(&db.pool, open.id, false)
    );
    let given: i32 = [one.unwrap(), two.unwrap()]
        .iter()
        .flatten()
        .map(|o| o.given)
        .sum();
    assert_eq!(given, 30);
    // And the at-once path for every account at the same time as nothing: still once each.
    let mut c = db.conn().await;
    for a in &subs {
        assert!(rewards::give_account(&mut c, *a).await.unwrap().is_empty());
    }
    let records: i64 = sqlx::query_scalar("SELECT count(*) FROM subscriber_reward_grants")
        .fetch_one(&mut *c)
        .await
        .unwrap();
    assert_eq!(records, 30);
    drop(c);
    db.close().await;
}

#[tokio::test]
async fn a_scheduled_reward_launches_at_the_first_run_after_its_time() {
    let db = db!();
    let mut c = db.conn().await;
    let staff = account(&mut c, "9300").await;
    let a = account(&mut c, "9301").await;
    period(&mut c, a, 10, 10, false).await;
    let due = badge(&mut c, "due").await;
    let later = badge(&mut c, "later").await;
    let soon = Utc::now() + Duration::hours(1);
    let r_due = reward(
        &mut c,
        staff,
        0,
        false,
        Some(soon),
        &[(CosmeticKind::Badge, due)],
    )
    .await;
    reward(
        &mut c,
        staff,
        1,
        false,
        Some(Utc::now() + Duration::days(3)),
        &[(CosmeticKind::Badge, later)],
    )
    .await;
    // Unlaunched: gives nothing, even at once.
    assert!(rewards::give_account(&mut c, a).await.unwrap().is_empty());
    sqlx::query(
        "UPDATE subscriber_rewards SET launch_at = now() - interval '1 minute' WHERE id = $1",
    )
    .bind(r_due)
    .execute(&mut *c)
    .await
    .unwrap();
    drop(c);
    let outcome = run(&db).await;
    assert_eq!((outcome.launched, outcome.given), (1, 1));
    let mut c = db.conn().await;
    assert!(owns(&mut c, CosmeticKind::Badge, a, due).await);
    assert!(!owns(&mut c, CosmeticKind::Badge, a, later).await);
    let row = rewards::get(&mut c, r_due).await.unwrap().unwrap();
    assert_eq!(rewards::state_of(row.launch_at, row.launched_at), "live");
    drop(c);
    db.close().await;
}

/// Runs what [`rewards::queue_launched`] queues, as the worker does.
async fn launch_run(db: &TestDb) -> Option<rewards::Outcome> {
    let mut c = db.conn().await;
    let run = rewards::queue_launched(&mut c).await.unwrap()?;
    assert_eq!((run.trigger.as_str(), run.slot), ("launch", None));
    drop(c);
    rewards::execute(&db.pool, run.id, true).await.unwrap()
}

/// A step reaches its subscribers when it launches, not at the next daily run (ADR 0114).
#[tokio::test]
async fn a_step_is_given_when_it_launches_and_only_once() {
    let db = db!();
    let mut c = db.conn().await;
    let staff = account(&mut c, "9360").await;
    let fan = account(&mut c, "9361").await;
    period(&mut c, fan, 10, 10, false).await;
    let other = account(&mut c, "9362").await;
    let paints = [
        paint(&mut c, "New year").await,
        paint(&mut c, "Second").await,
    ];
    let soon = Some(Utc::now() + Duration::hours(1));
    let mut steps = Vec::new();
    for (months, p) in [(0, paints[0]), (1, paints[1])] {
        steps.push(
            reward(
                &mut c,
                staff,
                months,
                false,
                soon,
                &[(CosmeticKind::Paint, p)],
            )
            .await,
        );
    }
    // A draft and a step that ended before anyone looked never start a run.
    let draft = paint(&mut c, "Draft").await;
    reward(
        &mut c,
        staff,
        2,
        false,
        None,
        &[(CosmeticKind::Paint, draft)],
    )
    .await;
    // Nothing is queued early, nothing shows early.
    assert!(rewards::queue_launched(&mut c).await.unwrap().is_none());
    assert!(rewards::launched_steps(&mut c).await.unwrap().is_empty());

    // Both are due at the same time.
    sqlx::query(
        "UPDATE subscriber_rewards SET launch_at = now() - interval '1 second' WHERE id = ANY($1)",
    )
    .bind(&steps)
    .execute(&mut *c)
    .await
    .unwrap();
    // The steps count from that moment, before any run.
    assert_eq!(rewards::launched_steps(&mut c).await.unwrap(), [0, 1]);
    assert_eq!(rewards::waiting_total(&mut c).await.unwrap(), 1);
    drop(c);

    // One run each: the first doesn't launch the second without giving it.
    for _ in 0..2 {
        let done = launch_run(&db).await.expect("a run");
        assert_eq!((done.launched, done.given, done.accounts), (1, 1, 1));
    }
    assert!(launch_run(&db).await.is_none(), "given once, never again");
    let mut c = db.conn().await;
    for p in paints {
        assert!(owns(&mut c, CosmeticKind::Paint, fan, p).await);
        assert!(!owns(&mut c, CosmeticKind::Paint, other, p).await);
    }
    assert!(!owns(&mut c, CosmeticKind::Paint, fan, draft).await);

    // "Launch now" has a run of its own too, unless staff pushed it.
    let now = badge(&mut c, "Now").await;
    reward(&mut c, staff, 3, true, None, &[(CosmeticKind::Badge, now)]).await;
    let pushed = badge(&mut c, "Pushed").await;
    let r = reward(
        &mut c,
        staff,
        4,
        true,
        None,
        &[(CosmeticKind::Badge, pushed)],
    )
    .await;
    let push = rewards::request_run(&mut c, "push", None, Some(r), Some(staff))
        .await
        .unwrap()
        .expect("no run open");
    assert!(
        rewards::queue_launched(&mut c).await.unwrap().is_none(),
        "waits while another run is open"
    );
    drop(c);
    rewards::execute(&db.pool, push.id, true).await.unwrap();
    assert!(launch_run(&db).await.is_some());
    assert!(launch_run(&db).await.is_none());
    db.close().await;
}

#[tokio::test]
async fn a_launch_run_that_fails_is_not_queued_over_and_over() {
    let db = db!();
    let mut c = db.conn().await;
    let staff = account(&mut c, "9370").await;
    let fan = account(&mut c, "9371").await;
    period(&mut c, fan, 10, 10, false).await;
    let b = badge(&mut c, "Late").await;
    let item = [(CosmeticKind::Badge, b)];
    let r = reward(
        &mut c,
        staff,
        0,
        false,
        Some(Utc::now() + Duration::hours(1)),
        &item,
    )
    .await;
    sqlx::query("UPDATE subscriber_rewards SET launch_at = now() - interval '1 second'")
        .execute(&mut *c)
        .await
        .unwrap();
    rewards::queue_launched(&mut c)
        .await
        .unwrap()
        .expect("a run");
    assert!(rewards::queue_launched(&mut c).await.unwrap().is_none());
    sqlx::query("UPDATE subscriber_reward_runs SET state = 'failed'")
        .execute(&mut *c)
        .await
        .unwrap();
    assert!(rewards::queue_launched(&mut c).await.unwrap().is_none());
    // Someone who subscribes meanwhile gets it with the payment, launched or not.
    let late = account(&mut c, "9372").await;
    period(&mut c, late, 0, 30, false).await;
    assert_eq!(rewards::give_account(&mut c, late).await.unwrap().len(), 1);
    // Tried again later.
    sqlx::query("UPDATE subscriber_reward_runs SET created_at = now() - interval '11 minutes'")
        .execute(&mut *c)
        .await
        .unwrap();
    let again = rewards::queue_launched(&mut c)
        .await
        .unwrap()
        .expect("a run");
    // Its step is deleted before it starts: it gives nothing at all.
    rewards::delete(&mut c, r).await.unwrap();
    drop(c);
    assert!(
        rewards::execute(&db.pool, again.id, true)
            .await
            .unwrap()
            .is_none()
    );
    let mut c = db.conn().await;
    assert!(!owns(&mut c, CosmeticKind::Badge, fan, b).await);
    drop(c);
    db.close().await;
}

#[tokio::test]
async fn the_run_after_midnight_closes_the_window_that_just_ended() {
    let db = db!();
    let mut c = db.conn().await;
    let staff = account(&mut c, "9350").await;
    let during = account(&mut c, "9351").await;
    period(&mut c, during, 10, 10, false).await;
    // Subscribed only after the window ended.
    let after = account(&mut c, "9352").await;
    period(&mut c, after, 10, 10, false).await;
    sqlx::query("UPDATE account_subscriptions SET starts_at = now() - interval '5 minutes' WHERE account_id = $1")
        .bind(after)
        .execute(&mut *c)
        .await
        .unwrap();
    // How long ago each step ended and was last changed, in minutes.
    let mut badges = Vec::new();
    for (name, ended, changed) in [("planned", 30, 600), ("by hand", 30, 30), ("old", 90, 600)] {
        let b = badge(&mut c, name).await;
        let r = reward(&mut c, staff, 0, true, None, &[(CosmeticKind::Badge, b)]).await;
        sqlx::query(
            "UPDATE subscriber_rewards
                SET ends_at = now() - make_interval(mins => $2),
                    updated_at = now() - make_interval(mins => $3)
              WHERE id = $1",
        )
        .bind(r)
        .bind(ended)
        .bind(changed)
        .execute(&mut *c)
        .await
        .unwrap();
        badges.push(b);
    }
    let run = rewards::request_run(&mut c, "schedule", Some(Utc::now()), None, None)
        .await
        .unwrap()
        .expect("no run open");
    drop(c);
    let outcome = rewards::execute(&db.pool, run.id, true)
        .await
        .unwrap()
        .expect("the run ran");
    assert_eq!((outcome.given, outcome.accounts), (1, 1));
    let mut c = db.conn().await;
    assert!(owns(&mut c, CosmeticKind::Badge, during, badges[0]).await);
    assert!(!owns(&mut c, CosmeticKind::Badge, after, badges[0]).await);
    assert!(!owns(&mut c, CosmeticKind::Badge, during, badges[1]).await);
    assert!(!owns(&mut c, CosmeticKind::Badge, during, badges[2]).await);
    drop(c);
    db.close().await;
}

#[tokio::test]
async fn a_new_period_from_a_code_or_polar_gives_at_once() {
    let db = db!();
    let mut c = db.conn().await;
    let staff = account(&mut c, "9400").await;
    let coded = account(&mut c, "9401").await;
    let paid = account(&mut c, "9402").await;
    let back = account(&mut c, "9403").await;
    let b0 = badge(&mut c, "welcome").await;
    let b3 = badge(&mut c, "three").await;
    reward(&mut c, staff, 0, true, None, &[(CosmeticKind::Badge, b0)]).await;
    reward(&mut c, staff, 3, true, None, &[(CosmeticKind::Badge, b3)]).await;

    // A code's days, in the same transaction as the period (what `codes::redeem` does).
    let mut tx = sqlx::Connection::begin(&mut *c).await.unwrap();
    subscriptions::grant(
        &mut tx,
        coded,
        30,
        subscriptions::Source {
            kind: "code",
            code_id: None,
            batch_id: None,
        },
    )
    .await
    .unwrap();
    let given = rewards::give_account(&mut tx, coded).await.unwrap();
    tx.commit().await.unwrap();
    assert_eq!(given.len(), 1);
    assert!(owns(&mut c, CosmeticKind::Badge, coded, b0).await);

    // A Polar payment (what `polar_sub` does).
    let mut tx = sqlx::Connection::begin(&mut *c).await.unwrap();
    subscriptions::grant_polar_order(
        &mut tx,
        paid,
        "ord_test_1",
        "sub_test_1",
        None,
        None,
        subscriptions::Plan::Monthly,
    )
    .await
    .unwrap()
    .unwrap();
    rewards::give_account(&mut tx, paid).await.unwrap();
    tx.commit().await.unwrap();
    assert!(owns(&mut c, CosmeticKind::Badge, paid, b0).await);
    assert!(!owns(&mut c, CosmeticKind::Badge, paid, b3).await);

    // Someone coming back with 4 months from before gets the 3-month step at once too.
    period(&mut c, back, 200, -80, false).await;
    let mut tx = sqlx::Connection::begin(&mut *c).await.unwrap();
    subscriptions::grant_polar_order(
        &mut tx,
        back,
        "ord_test_2",
        "sub_test_2",
        None,
        None,
        subscriptions::Plan::Monthly,
    )
    .await
    .unwrap()
    .unwrap();
    rewards::give_account(&mut tx, back).await.unwrap();
    tx.commit().await.unwrap();
    assert!(owns(&mut c, CosmeticKind::Badge, back, b3).await);
    drop(c);
    db.close().await;
}

#[tokio::test]
async fn given_rewards_stay_lock_on_lapse_and_come_back() {
    let db = db!();
    let mut c = db.conn().await;
    let staff = account(&mut c, "9500").await;
    let a = account(&mut c, "9501").await;
    period(&mut c, a, 100, 5, false).await;
    let b = badge(&mut c, "loyal").await;
    let p = paint(&mut c, "loyalpaint").await;
    let r = reward(
        &mut c,
        staff,
        3,
        true,
        None,
        &[(CosmeticKind::Badge, b), (CosmeticKind::Paint, p)],
    )
    .await;
    rewards::give_account(&mut c, a).await.unwrap();
    cosmetics::select(&mut c, a, Some(b), Some(p))
        .await
        .unwrap();
    let shown = cosmetics::selections_for_accounts(&mut c, &[a])
        .await
        .unwrap();
    assert_eq!(shown, vec![(a, Some(b), Some(p), None)]);
    assert!(
        !cosmetics::locked(&mut c, CosmeticKind::Badge, a, b)
            .await
            .unwrap()
    );

    // A refund takes the running period away: months fall below the step, the cosmetics stay.
    sqlx::query("UPDATE account_subscriptions SET revoked_at = now() WHERE account_id = $1")
        .bind(a)
        .execute(&mut *c)
        .await
        .unwrap();
    assert!(owns(&mut c, CosmeticKind::Badge, a, b).await);
    // Locked: not shown, not pickable, listed as locked; the stored pick stays.
    assert!(
        cosmetics::locked(&mut c, CosmeticKind::Badge, a, b)
            .await
            .unwrap()
    );
    assert!(
        cosmetics::selections_for_accounts(&mut c, &[a])
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        cosmetics::locked_ids(&mut c, CosmeticKind::Paint, a)
            .await
            .unwrap(),
        vec![p]
    );
    assert_eq!(
        cosmetics::selection(&mut c, a).await.unwrap(),
        (Some(b), Some(p))
    );
    // Editing the step or removing it takes nothing away either.
    rewards::set_items(&mut c, r, &[]).await.unwrap();
    rewards::delete(&mut c, r).await.unwrap();
    assert!(owns(&mut c, CosmeticKind::Paint, a, p).await);

    // Subscribing again: shown at once.
    period(&mut c, a, 0, 30, false).await;
    assert_eq!(
        cosmetics::selections_for_accounts(&mut c, &[a])
            .await
            .unwrap(),
        vec![(a, Some(b), Some(p), None)]
    );

    // Another source wins: a staff grant of the badge makes it never locked.
    sqlx::query("UPDATE account_subscriptions SET revoked_at = now() WHERE account_id = $1")
        .bind(a)
        .execute(&mut *c)
        .await
        .unwrap();
    assert!(
        cosmetics::grant(
            &mut c,
            CosmeticKind::Badge,
            a,
            b,
            "grant",
            None,
            Some(staff)
        )
        .await
        .unwrap()
    );
    assert!(
        !cosmetics::locked(&mut c, CosmeticKind::Badge, a, b)
            .await
            .unwrap()
    );
    assert!(
        cosmetics::locked(&mut c, CosmeticKind::Paint, a, p)
            .await
            .unwrap()
    );
    // And "all cosmetics" unlocks too.
    cosmetics::set_all_cosmetics(&mut c, a, true, staff)
        .await
        .unwrap();
    assert!(
        !cosmetics::locked(&mut c, CosmeticKind::Paint, a, p)
            .await
            .unwrap()
    );
    drop(c);
    db.close().await;
}

#[tokio::test]
async fn the_schedule_queues_the_due_slot_once_and_frees_stuck_runs() {
    let db = db!();
    let mut c = db.conn().await;
    let now = Utc::now();
    let queued = rewards::tick(&mut c, now).await.unwrap().expect("a run");
    assert_eq!(queued.slot, Some(rewards::due_slot(now)));
    assert!(rewards::tick(&mut c, now).await.unwrap().is_none());
    let jobs: i64 =
        sqlx::query_scalar("SELECT count(*) FROM jobs WHERE kind = 'subscriber_rewards.run'")
            .fetch_one(&mut *c)
            .await
            .unwrap();
    assert_eq!(jobs, 1);
    // Old but alive (a batch just beat): a long run is not stuck.
    sqlx::query(
        "UPDATE subscriber_reward_runs SET state = 'running', created_at = now() - interval '3 hours',
                heartbeat_at = now() - interval '1 minute'",
    )
    .execute(&mut *c)
    .await
    .unwrap();
    rewards::tick(&mut c, now).await.unwrap();
    assert!(rewards::open_run(&mut c).await.unwrap().is_some());
    // No sign of life for hours: failed by the next tick, so staff can start another.
    sqlx::query("UPDATE subscriber_reward_runs SET heartbeat_at = now() - interval '3 hours'")
        .execute(&mut *c)
        .await
        .unwrap();
    rewards::tick(&mut c, now).await.unwrap();
    assert!(rewards::open_run(&mut c).await.unwrap().is_none());
    drop(c);
    db.close().await;
}

#[tokio::test]
async fn erase_removes_what_rewards_gave() {
    let db = db!();
    let mut c = db.conn().await;
    let staff = account(&mut c, "9600").await;
    let a = account(&mut c, "9601").await;
    period(&mut c, a, 10, 10, false).await;
    let b = badge(&mut c, "gone").await;
    reward(&mut c, staff, 0, true, None, &[(CosmeticKind::Badge, b)]).await;
    rewards::give_account(&mut c, a).await.unwrap();
    let mut tx = sqlx::Connection::begin(&mut *c).await.unwrap();
    privacy::erase_account(&mut tx, a).await.unwrap();
    tx.commit().await.unwrap();
    let left: i64 =
        sqlx::query_scalar("SELECT count(*) FROM subscriber_reward_grants WHERE account_id = $1")
            .bind(a)
            .fetch_one(&mut *c)
            .await
            .unwrap();
    assert_eq!(left, 0);
    assert!(!owns(&mut c, CosmeticKind::Badge, a, b).await);
    drop(c);
    db.close().await;
}

#[tokio::test]
async fn a_revoke_of_a_takeover_falls_back_to_the_reward() {
    let db = db!();
    let mut c = db.conn().await;
    let staff = account(&mut c, "9700").await;
    let a = account(&mut c, "9701").await;
    period(&mut c, a, 10, 10, false).await;
    let b = badge(&mut c, "kept").await;
    reward(&mut c, staff, 0, true, None, &[(CosmeticKind::Badge, b)]).await;
    rewards::give_account(&mut c, a).await.unwrap();
    // A grant (or an event, a code, a purchase) takes the row over.
    assert!(
        cosmetics::grant(
            &mut c,
            CosmeticKind::Badge,
            a,
            b,
            "grant",
            None,
            Some(staff)
        )
        .await
        .unwrap()
    );
    cosmetics::select(&mut c, a, Some(b), None).await.unwrap();
    // Taking that source away leaves the reward: held as `subscriber`, still picked.
    let gone = cosmetics::take_back(&mut c, CosmeticKind::Badge, a, b, Losing::Staff)
        .await
        .unwrap()
        .expect("it was held");
    assert_eq!(gone.row.source, "grant");
    assert_eq!(gone.now.as_deref(), Some("subscriber"));
    assert!(owns(&mut c, CosmeticKind::Badge, a, b).await);
    assert_eq!(
        cosmetics::reward_ids(&mut c, CosmeticKind::Badge, a)
            .await
            .unwrap(),
        vec![b]
    );
    assert_eq!(cosmetics::selection(&mut c, a).await.unwrap().0, Some(b));
    // Revoking the reward row itself takes it away.
    let gone = cosmetics::take_back(&mut c, CosmeticKind::Badge, a, b, Losing::Staff)
        .await
        .unwrap()
        .expect("still held");
    assert_eq!(gone.row.source, "subscriber");
    assert_eq!(gone.now, None);
    assert!(!owns(&mut c, CosmeticKind::Badge, a, b).await);
    assert_eq!(cosmetics::selection(&mut c, a).await.unwrap().0, None);
    drop(c);
    db.close().await;
}

#[tokio::test]
async fn the_source_checks_end_up_validated() {
    let db = db!();
    let mut c = db.conn().await;
    let open: Vec<String> = sqlx::query_scalar(
        "SELECT conname::text FROM pg_constraint
          WHERE conname IN ('badge_entitlements_source_check', 'paint_entitlements_source_check')
            AND NOT convalidated",
    )
    .fetch_all(&mut *c)
    .await
    .unwrap();
    assert!(open.is_empty(), "{open:?}");
    let err = sqlx::query(
        "INSERT INTO badge_entitlements (account_id, badge_id, source) VALUES ($1, $1, 'nope')",
    )
    .bind(cyex_tv_db::ids::new_id())
    .execute(&mut *c)
    .await
    .unwrap_err();
    assert!(err.to_string().contains("check"), "{err}");
    drop(c);
    db.close().await;
}

#[tokio::test]
async fn a_push_of_a_deleted_reward_fails_instead_of_giving_everything() {
    let db = db!();
    let mut c = db.conn().await;
    let staff = account(&mut c, "9800").await;
    let a = account(&mut c, "9801").await;
    period(&mut c, a, 10, 10, false).await;
    let other = badge(&mut c, "other").await;
    let pushed = badge(&mut c, "pushed").await;
    // A live reward a full run would give, and the one pushed.
    reward(
        &mut c,
        staff,
        0,
        true,
        None,
        &[(CosmeticKind::Badge, other)],
    )
    .await;
    let r = reward(
        &mut c,
        staff,
        1,
        true,
        None,
        &[(CosmeticKind::Badge, pushed)],
    )
    .await;
    let mut tx = sqlx::Connection::begin(&mut *c).await.unwrap();
    let run = rewards::request_run(&mut tx, "push", None, Some(r), Some(staff))
        .await
        .unwrap()
        .unwrap();
    tx.commit().await.unwrap();
    rewards::delete(&mut c, r).await.unwrap();
    drop(c);
    assert!(
        rewards::execute(&db.pool, run.id, false)
            .await
            .unwrap()
            .is_none()
    );
    let mut c = db.conn().await;
    let done = rewards::get_run(&mut c, run.id).await.unwrap().unwrap();
    assert_eq!(done.state, "failed");
    assert!(!owns(&mut c, CosmeticKind::Badge, a, other).await);
    drop(c);
    db.close().await;
}

#[tokio::test]
async fn a_run_waiting_for_the_lock_stays_queued_and_keeps_its_attempts() {
    let db = db!();
    let mut c = db.conn().await;
    let mut tx = sqlx::Connection::begin(&mut *c).await.unwrap();
    let run = rewards::request_run(&mut tx, "manual", None, None, None)
        .await
        .unwrap()
        .unwrap();
    tx.commit().await.unwrap();
    // Another run holds the lock.
    let mut holder = db.conn().await;
    let got: bool = sqlx::query_scalar("SELECT pg_try_advisory_lock($1)")
        .bind(rewards::LOCK_KEY)
        .fetch_one(&mut *holder)
        .await
        .unwrap();
    assert!(got);
    assert!(
        rewards::execute(&db.pool, run.id, true)
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(
        rewards::get_run(&mut c, run.id)
            .await
            .unwrap()
            .unwrap()
            .state,
        "queued"
    );
    // The worker gives the attempt back while it waits.
    let (job, attempts): (i64, i32) = sqlx::query_as(
        "UPDATE jobs SET attempts = attempts + 1 WHERE kind = 'subscriber_rewards.run'
         RETURNING id, attempts",
    )
    .fetch_one(&mut *c)
    .await
    .unwrap();
    cyex_tv_db::jobs::give_back_attempt(&mut c, job)
        .await
        .unwrap();
    let now: i32 = sqlx::query_scalar("SELECT attempts FROM jobs WHERE id = $1")
        .bind(job)
        .fetch_one(&mut *c)
        .await
        .unwrap();
    assert_eq!(now, attempts - 1);
    sqlx::query("SELECT pg_advisory_unlock($1)")
        .bind(rewards::LOCK_KEY)
        .execute(&mut *holder)
        .await
        .unwrap();
    drop(holder);
    drop(c);
    db.close().await;
}

/// The live period of an account running now.
async fn running_period(conn: &mut PgConnection, account: Uuid) -> Uuid {
    sqlx::query_scalar(
        "SELECT id FROM account_subscriptions
          WHERE account_id = $1 AND revoked_at IS NULL AND starts_at <= now() AND ends_at > now()",
    )
    .bind(account)
    .fetch_one(conn)
    .await
    .unwrap()
}

async fn records(conn: &mut PgConnection, account: Uuid) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM subscriber_reward_grants WHERE account_id = $1")
        .bind(account)
        .fetch_one(conn)
        .await
        .unwrap()
}

#[tokio::test]
async fn a_refunded_gift_takes_back_what_it_earned_until_earned_again() {
    let db = db!();
    let mut c = db.conn().await;
    let staff = account(&mut c, "9900").await;
    let alt = account(&mut c, "9901").await; // only gifted time
    let loyal = account(&mut c, "9902").await; // honest time, one reward revoked by staff
    let mixed = account(&mut c, "9903").await; // 10 honest days, then gifted time
    let b0 = badge(&mut c, "every").await;
    // The 2 months step (month 2 starts 30 days in, ADR 0061).
    let b1 = badge(&mut c, "month").await;
    let p1 = paint(&mut c, "monthpaint").await;
    let shared = badge(&mut c, "shared").await; // in a reward, but held through a grant
    let other = badge(&mut c, "other").await; // in no reward
    reward(&mut c, staff, 0, true, None, &[(CosmeticKind::Badge, b0)]).await;
    reward(
        &mut c,
        staff,
        2,
        true,
        None,
        &[
            (CosmeticKind::Badge, b1),
            (CosmeticKind::Paint, p1),
            (CosmeticKind::Badge, shared),
        ],
    )
    .await;
    for (id, who) in [(shared, alt), (other, alt)] {
        assert!(
            cosmetics::grant(
                &mut c,
                CosmeticKind::Badge,
                who,
                id,
                "grant",
                None,
                Some(staff)
            )
            .await
            .unwrap()
        );
    }
    // The alt: a gifted period running for 31 days, so it is in month 2 and gets that step too.
    period(&mut c, alt, 31, 10, false).await;
    period(&mut c, loyal, 100, 10, false).await;
    period(&mut c, mixed, 50, -40, false).await;
    period(&mut c, mixed, 22, 10, false).await;
    for a in [alt, loyal, mixed] {
        rewards::give_account(&mut c, a).await.unwrap();
    }
    assert_eq!(records(&mut c, alt).await, 4);
    assert!(owns(&mut c, CosmeticKind::Badge, mixed, b1).await);
    cosmetics::select(&mut c, alt, Some(b1), Some(p1))
        .await
        .unwrap();
    // Staff take the loyal account's month badge away: kept on record, never given again.
    let gone = cosmetics::take_back(&mut c, CosmeticKind::Badge, loyal, b1, Losing::Staff)
        .await
        .unwrap()
        .expect("it was held");
    assert_eq!(gone.row.source, "subscriber");

    // The alt's gift is charged back: its period is revoked, then the rewards are worked out.
    let mut tx = sqlx::Connection::begin(&mut *c).await.unwrap();
    let id = running_period(&mut tx, alt).await;
    subscriptions::revoke_period(&mut tx, id)
        .await
        .unwrap()
        .unwrap();
    let mut taken = rewards::take_back_unearned(&mut tx, alt).await.unwrap();
    tx.commit().await.unwrap();
    taken.sort_by_key(|t| t.cosmetic_id);
    let mut want = vec![(b0, true), (b1, true), (p1, true), (shared, false)];
    want.sort();
    assert_eq!(
        taken
            .iter()
            .map(|t| (t.cosmetic_id, t.removed))
            .collect::<Vec<_>>(),
        want
    );
    assert!(!owns(&mut c, CosmeticKind::Badge, alt, b0).await);
    assert!(!owns(&mut c, CosmeticKind::Badge, alt, b1).await);
    assert!(!owns(&mut c, CosmeticKind::Paint, alt, p1).await);
    // Other sources stay: the granted reward badge and the badge in no reward.
    assert!(owns(&mut c, CosmeticKind::Badge, alt, shared).await);
    assert!(owns(&mut c, CosmeticKind::Badge, alt, other).await);
    assert_eq!(
        cosmetics::selection(&mut c, alt).await.unwrap(),
        (None, None)
    );
    assert_eq!(records(&mut c, alt).await, 0);
    // A webhook delivered again: nothing more.
    assert!(
        rewards::take_back_unearned(&mut c, alt)
            .await
            .unwrap()
            .is_empty()
    );

    // Ten honest days left (month 1): the "every subscriber" badge stays, the 2 months step goes.
    let id = running_period(&mut c, mixed).await;
    subscriptions::revoke_period(&mut c, id)
        .await
        .unwrap()
        .unwrap();
    let taken = rewards::take_back_unearned(&mut c, mixed).await.unwrap();
    assert_eq!(taken.len(), 3, "{taken:?}");
    assert!(taken.iter().all(|t| t.min_months == 2));
    assert!(owns(&mut c, CosmeticKind::Badge, mixed, b0).await);
    assert!(!owns(&mut c, CosmeticKind::Badge, mixed, b1).await);
    // Someone who still earns everything loses nothing.
    assert!(
        rewards::take_back_unearned(&mut c, loyal)
            .await
            .unwrap()
            .is_empty()
    );

    // The alt subscribes honestly into its second month: the run gives the rewards again; the staff revoke
    // stays.
    period(&mut c, alt, 35, 5, false).await;
    drop(c);
    run(&db).await;
    let mut c = db.conn().await;
    assert!(owns(&mut c, CosmeticKind::Badge, alt, b0).await);
    assert!(owns(&mut c, CosmeticKind::Badge, alt, b1).await);
    assert!(owns(&mut c, CosmeticKind::Paint, alt, p1).await);
    assert_eq!(records(&mut c, alt).await, 4);
    assert!(!owns(&mut c, CosmeticKind::Badge, loyal, b1).await);
    assert!(owns(&mut c, CosmeticKind::Badge, loyal, b0).await);
    drop(c);
    db.close().await;
}
