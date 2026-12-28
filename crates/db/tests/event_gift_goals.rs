//! Event gift goals (ADR 0053) against a real Postgres: the counting window, a year as 12, a
//! refund dropping below, other sources left alone, idempotent and concurrent recounts, and the
//! checks on goals.

mod common;

use chrono::{DateTime, Duration, Utc};
use common::TestDb;
use cyex_tv_db::accounts::{self, Profile};
use cyex_tv_db::cosmetics::{self, NewImage};
use cyex_tv_db::event_gift_goals::{self as goals, GoalFields};
use cyex_tv_db::events::{self, NewEvent};
use cyex_tv_db::ids::new_id;
use cyex_tv_db::subscription_gifts::{self as gifts, Kind, NewGift, Paid};
use cyex_tv_db::{DbError, privacy};
use cyex_tv_shared::model::{CosmeticKind, Platform};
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
            login: &format!("goal{id}"),
            display_name: &format!("goal{id}"),
            avatar: None,
        },
    )
    .await
    .unwrap()
    .account
    .id
}

async fn badge(conn: &mut PgConnection, name: &str) -> Uuid {
    let mut sha = [0u8; 32];
    sha[..16].copy_from_slice(new_id().as_bytes());
    sha[16..].copy_from_slice(new_id().as_bytes());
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

async fn event(conn: &mut PgConnection, slug: &str) -> Uuid {
    events::create(
        conn,
        &NewEvent {
            slug,
            title: slug,
            description: "",
            banner_image_id: None,
            claim_from: None,
            claim_until: None,
            claim_role_id: None,
            capacity: 10,
            created_by: None,
        },
        &[],
    )
    .await
    .unwrap()
    .id
}

fn window() -> (DateTime<Utc>, DateTime<Utc>) {
    let from = Utc::now() - Duration::days(10);
    (from, from + Duration::days(20))
}

async fn goal(conn: &mut PgConnection, event: Uuid, needed: i32, items: &[Uuid]) -> Uuid {
    let (from, until) = window();
    let by = account(
        conn,
        &format!("7{}", new_id().as_u128() % 1_000_000_000_000_000),
    )
    .await;
    let row = goals::create(
        conn,
        event,
        &GoalFields {
            gifts_needed: needed,
            counts_from: from,
            counts_until: until,
            note: None,
        },
        by,
    )
    .await
    .unwrap();
    let wanted: Vec<_> = items.iter().map(|b| (CosmeticKind::Badge, *b)).collect();
    goals::set_items(conn, row.id, &wanted).await.unwrap();
    row.id
}

/// A paid gift, paid `days_ago` days ago.
async fn paid_gift(
    conn: &mut PgConnection,
    buyer: Uuid,
    recipient: Uuid,
    kind: Kind,
    days_ago: i64,
) -> Uuid {
    let id = new_id();
    gifts::insert(
        conn,
        NewGift {
            provider: "polar",
            id,
            buyer,
            recipient,
            kind,
            anonymous: true,
            product_id: "prod_test_gift",
            checkout_id: &format!("checkout_goal_{id}"),
            checkout_url: None,
            checkout_expires_at: None,
            currency: Some("USD"),
        },
    )
    .await
    .unwrap();
    assert!(
        gifts::settle(
            conn,
            id,
            "paid",
            Paid {
                polar_order_id: &format!("order_goal_{id}"),
                amount_cents: Some(399),
                currency: Some("USD"),
            },
        )
        .await
        .unwrap()
    );
    sqlx::query("UPDATE subscription_gifts SET paid_at = now() - make_interval(days => $2::int) WHERE id = $1")
        .bind(id)
        .bind(i32::try_from(days_ago).unwrap())
        .execute(conn)
        .await
        .unwrap();
    id
}

async fn source_of(conn: &mut PgConnection, account: Uuid, badge: Uuid) -> Option<String> {
    sqlx::query_scalar(
        "SELECT source FROM badge_entitlements WHERE account_id = $1 AND badge_id = $2",
    )
    .bind(account)
    .bind(badge)
    .fetch_optional(conn)
    .await
    .unwrap()
}

async fn recount(conn: &mut PgConnection, buyer: Uuid) -> goals::Changes {
    goals::recount_buyers(conn, &[buyer], None, false)
        .await
        .unwrap()
}

#[tokio::test]
async fn counts_only_paid_gifts_inside_the_window() {
    let db = db!();
    let mut c = db.conn().await;
    let (buyer, to) = (account(&mut c, "1").await, account(&mut c, "2").await);
    let ev = event(&mut c, "count").await;
    let b = badge(&mut c, "g1").await;
    let g = goal(&mut c, ev, 3, &[b]).await;
    paid_gift(&mut c, buyer, to, Kind::Month, 5).await; // inside
    paid_gift(&mut c, buyer, to, Kind::Month, 30).await; // before the window
    paid_gift(&mut c, buyer, to, Kind::Month, -30).await; // after the window
    // A pending gift counts for nothing.
    gifts::insert(
        &mut c,
        NewGift {
            provider: "polar",
            id: new_id(),
            buyer,
            recipient: to,
            kind: Kind::Month,
            anonymous: false,
            product_id: "prod_test_gift",
            checkout_id: "checkout_goal_pending",
            checkout_url: None,
            checkout_expires_at: None,
            currency: Some("USD"),
        },
    )
    .await
    .unwrap();
    let months = goals::months_for(&mut c, buyer, &[g]).await.unwrap();
    assert_eq!(months[&g], 1);
    assert!(recount(&mut c, buyer).await.given.is_empty());
    assert_eq!(source_of(&mut c, buyer, b).await, None);
    db.close().await;
}

#[tokio::test]
async fn a_year_counts_twelve_and_unlocks_at_the_threshold() {
    let db = db!();
    let mut c = db.conn().await;
    let (buyer, to) = (account(&mut c, "1").await, account(&mut c, "2").await);
    let ev = event(&mut c, "year").await;
    let (b3, b12) = (badge(&mut c, "g3").await, badge(&mut c, "g12").await);
    let g3 = goal(&mut c, ev, 3, &[b3]).await;
    let g12 = goal(&mut c, ev, 12, &[b12]).await;
    paid_gift(&mut c, buyer, to, Kind::Month, 2).await;
    paid_gift(&mut c, buyer, to, Kind::Month, 2).await;
    assert!(recount(&mut c, buyer).await.given.is_empty());
    paid_gift(&mut c, buyer, to, Kind::Year, 1).await;
    let months = goals::months_for(&mut c, buyer, &[g3, g12]).await.unwrap();
    assert_eq!(months[&g12], 14);
    let changes = recount(&mut c, buyer).await;
    assert_eq!(changes.given.len(), 2);
    assert_eq!(
        source_of(&mut c, buyer, b3).await.as_deref(),
        Some("gift_goal")
    );
    assert_eq!(
        source_of(&mut c, buyer, b12).await.as_deref(),
        Some("gift_goal")
    );
    let event_id: Option<Uuid> = sqlx::query_scalar(
        "SELECT event_id FROM badge_entitlements WHERE account_id = $1 AND badge_id = $2",
    )
    .bind(buyer)
    .bind(b12)
    .fetch_one(&mut *c)
    .await
    .unwrap();
    assert_eq!(event_id, Some(ev));
    assert!(goals::holds(&mut c, buyer, g12).await.unwrap());
    // Idempotent: again changes nothing and tells nobody twice.
    let again = recount(&mut c, buyer).await;
    assert!(again.given.is_empty() && again.reached.is_empty() && again.dropped.is_empty());
    let told: i64 = sqlx::query_scalar("SELECT count(*) FROM notifications WHERE account_id = $1")
        .bind(buyer)
        .fetch_one(&mut *c)
        .await
        .unwrap();
    assert_eq!(told, 2);
    db.close().await;
}

#[tokio::test]
async fn a_refund_that_drops_below_takes_back_only_gift_goal_rows() {
    let db = db!();
    let mut c = db.conn().await;
    let (buyer, to) = (account(&mut c, "1").await, account(&mut c, "2").await);
    let ev = event(&mut c, "refund").await;
    let (mine, held, rewarded) = (
        badge(&mut c, "mine").await,
        badge(&mut c, "held").await,
        badge(&mut c, "rewarded").await,
    );
    let g = goal(&mut c, ev, 12, &[mine, held, rewarded]).await;
    // Held through a staff grant already; and through a subscriber reward (with its record).
    cosmetics::grant(
        &mut c,
        CosmeticKind::Badge,
        buyer,
        held,
        "grant",
        None,
        None,
    )
    .await
    .unwrap();
    cosmetics::grant(
        &mut c,
        CosmeticKind::Badge,
        buyer,
        rewarded,
        "subscriber",
        None,
        None,
    )
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO subscriber_reward_grants (account_id, badge_id, months) VALUES ($1, $2, 1)",
    )
    .bind(buyer)
    .bind(rewarded)
    .execute(&mut *c)
    .await
    .unwrap();
    let year = paid_gift(&mut c, buyer, to, Kind::Year, 1).await;
    let changes = recount(&mut c, buyer).await;
    // Created for `mine`, taken over for `rewarded`, nothing for `held`.
    assert_eq!(changes.given.len(), 2);
    assert_eq!(
        source_of(&mut c, buyer, mine).await.as_deref(),
        Some("gift_goal")
    );
    assert_eq!(
        source_of(&mut c, buyer, held).await.as_deref(),
        Some("grant")
    );
    assert_eq!(
        source_of(&mut c, buyer, rewarded).await.as_deref(),
        Some("gift_goal")
    );
    // The gift is refunded: the count drops below.
    gifts::mark_refunded(&mut c, year).await.unwrap();
    let changes = recount(&mut c, buyer).await;
    assert_eq!(changes.dropped, vec![(buyer, g)]);
    assert_eq!(source_of(&mut c, buyer, mine).await, None);
    assert_eq!(
        source_of(&mut c, buyer, held).await.as_deref(),
        Some("grant")
    );
    // Back under the subscriber reward that gave it too: kept.
    assert_eq!(
        source_of(&mut c, buyer, rewarded).await.as_deref(),
        Some("subscriber")
    );
    assert!(!goals::holds(&mut c, buyer, g).await.unwrap());
    let revoked: Option<DateTime<Utc>> = sqlx::query_scalar(
        "SELECT revoked_at FROM event_gift_goal_grants WHERE goal_id = $1 AND account_id = $2",
    )
    .bind(g)
    .bind(buyer)
    .fetch_one(&mut *c)
    .await
    .unwrap();
    assert!(revoked.is_some());
    // Reaching it again later gives it again.
    paid_gift(&mut c, buyer, to, Kind::Year, 1).await;
    assert_eq!(recount(&mut c, buyer).await.reached, vec![(buyer, g)]);
    assert_eq!(
        source_of(&mut c, buyer, mine).await.as_deref(),
        Some("gift_goal")
    );
    db.close().await;
}

#[tokio::test]
async fn two_recounts_of_one_buyer_side_by_side_give_once() {
    let db = db!();
    let mut c = db.conn().await;
    let (buyer, to) = (account(&mut c, "1").await, account(&mut c, "2").await);
    let ev = event(&mut c, "race").await;
    let b = badge(&mut c, "race").await;
    let g = goal(&mut c, ev, 1, &[b]).await;
    paid_gift(&mut c, buyer, to, Kind::Month, 1).await;
    let mut tasks = Vec::new();
    for _ in 0..6 {
        let pool = db.pool.clone();
        tasks.push(tokio::spawn(async move {
            let mut tx = pool.begin().await.unwrap();
            let changes = goals::recount_buyers(&mut tx, &[buyer], None, false)
                .await
                .unwrap();
            tx.commit().await.unwrap();
            changes.given.len()
        }));
    }
    let mut given = 0;
    for t in tasks {
        given += t.await.unwrap();
    }
    assert_eq!(given, 1, "exactly one recount gave it");
    let grants: i64 =
        sqlx::query_scalar("SELECT count(*) FROM event_gift_goal_grants WHERE goal_id = $1")
            .bind(g)
            .fetch_one(&mut *c)
            .await
            .unwrap();
    assert_eq!(grants, 1);
    db.close().await;
}

#[tokio::test]
async fn changing_a_goal_recounts_everyone_it_concerns() {
    let db = db!();
    let mut c = db.conn().await;
    let to = account(&mut c, "9").await;
    let ev = event(&mut c, "change").await;
    let (b1, b2) = (badge(&mut c, "c1").await, badge(&mut c, "c2").await);
    let g = goal(&mut c, ev, 2, &[b1]).await;
    let mut buyers = Vec::new();
    for n in 0..3 {
        let buyer = account(&mut c, &format!("50{n}")).await;
        paid_gift(&mut c, buyer, to, Kind::Month, 1).await;
        paid_gift(&mut c, buyer, to, Kind::Month, 2).await;
        buyers.push(buyer);
    }
    // Nobody was counted yet: a bulk pass over the goal's buyers gives it to all three.
    let found = goals::buyers_of(&mut c, g, None, 1000).await.unwrap();
    assert_eq!(found.len(), 3);
    let changes = goals::recount_buyers(&mut c, &found, Some(g), true)
        .await
        .unwrap();
    assert_eq!(changes.reached.len(), 3);
    // Paging: after the first buyer there are two more.
    let mut sorted = found.clone();
    sorted.sort();
    assert_eq!(
        goals::buyers_of(&mut c, g, Some(sorted[0]), 1000)
            .await
            .unwrap(),
        sorted[1..]
    );
    // A cosmetic added to the goal reaches those who hold it (refill).
    goals::set_items(
        &mut c,
        g,
        &[(CosmeticKind::Badge, b1), (CosmeticKind::Badge, b2)],
    )
    .await
    .unwrap();
    let changes = goals::recount_buyers(&mut c, &found, Some(g), true)
        .await
        .unwrap();
    assert_eq!(changes.given.len(), 3);
    assert_eq!(
        source_of(&mut c, buyers[0], b2).await.as_deref(),
        Some("gift_goal")
    );
    // Made harder than anyone reached: everything it gave goes back.
    sqlx::query("UPDATE event_gift_goals SET gifts_needed = 5 WHERE id = $1")
        .bind(g)
        .execute(&mut *c)
        .await
        .unwrap();
    let changes = goals::recount_buyers(&mut c, &found, Some(g), true)
        .await
        .unwrap();
    assert_eq!(changes.dropped.len(), 3);
    assert_eq!(source_of(&mut c, buyers[1], b1).await, None);
    assert_eq!(source_of(&mut c, buyers[1], b2).await, None);
    db.close().await;
}

#[tokio::test]
async fn goal_checks_and_erase() {
    let db = db!();
    let mut c = db.conn().await;
    let (buyer, to) = (account(&mut c, "1").await, account(&mut c, "2").await);
    let ev = event(&mut c, "checks").await;
    let b = badge(&mut c, "k1").await;
    let g = goal(&mut c, ev, 1, &[b]).await;
    // Another goal for the same number, and the same cosmetic in a second goal.
    let (from, until) = window();
    let fields = |n| GoalFields {
        gifts_needed: n,
        counts_from: from,
        counts_until: until,
        note: None,
    };
    let by = account(&mut c, "771").await;
    assert!(matches!(
        goals::create(&mut c, ev, &fields(1), by).await,
        Err(DbError::GoalTaken)
    ));
    let other = goals::create(&mut c, ev, &fields(2), by).await.unwrap();
    assert!(matches!(
        goals::set_items(&mut c, other.id, &[(CosmeticKind::Badge, b)]).await,
        Err(DbError::CosmeticInGoal)
    ));
    assert!(matches!(
        goals::create(&mut c, Uuid::from_u128(1), &fields(3), by).await,
        Err(DbError::NotFound)
    ));
    paid_gift(&mut c, buyer, to, Kind::Month, 1).await;
    recount(&mut c, buyer).await;
    assert_eq!(goals::reached(&mut c, &[g]).await.unwrap()[&g], 1);
    privacy::erase_account(&mut c, buyer).await.unwrap();
    let left: i64 =
        sqlx::query_scalar("SELECT count(*) FROM event_gift_goal_grants WHERE account_id = $1")
            .bind(buyer)
            .fetch_one(&mut *c)
            .await
            .unwrap();
    assert_eq!(left, 0);
    // Deleting a goal keeps what it gave.
    assert!(goals::delete(&mut c, g).await.unwrap());
    db.close().await;
}
