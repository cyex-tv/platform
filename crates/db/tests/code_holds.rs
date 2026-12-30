//! The uses open checkouts hold (ADR 0047, 0055) against a real Postgres: how long a hold counts,
//! what an account has used, which lapsed holds still have a checkout to close, and which keep a
//! batch from being deleted.

mod common;

use chrono::{DateTime, Duration, Utc};
use common::TestDb;
use cyex_tv_db::codes::{
    self, BatchRow, HOLD_GRACE_MINUTES, HOLD_WINDOW_MINUTES, LapsedHold, NewBatch, NewCode, Usage,
};
use cyex_tv_db::ids;
use cyex_tv_db::polar_subscriptions::{self as subs_db, NewCheckout};
use cyex_tv_db::subscriptions::Plan;
use sqlx::PgConnection;
use uuid::Uuid;

async fn account(conn: &mut PgConnection) -> Uuid {
    let id = ids::new_id();
    sqlx::query("INSERT INTO accounts (id) VALUES ($1)")
        .bind(id)
        .execute(conn)
        .await
        .unwrap();
    id
}

/// A batch of `n` codes with ten uses each.
async fn batch(conn: &mut PgConnection, n: u8) -> (BatchRow, Vec<Uuid>) {
    let made: Vec<NewCode> = (0..n)
        .map(|i| NewCode {
            id: ids::new_id(),
            hash: [i + 1; 32],
            hint: format!("CODE{i}"),
            sealed: None,
        })
        .collect();
    let new = NewBatch {
        name: "Trial",
        prefix: "GIFT",
        uses_per_code: 10,
        code_length: 8,
        subscription_days: Some(7),
        ..Default::default()
    };
    let row = codes::create_batch(conn, &new, &[], &made).await.unwrap();
    (row, made.iter().map(|c| c.id).collect())
}

fn ago(minutes: i64) -> DateTime<Utc> {
    Utc::now() - Duration::minutes(minutes)
}

/// The batch's `pending` as listed, the same on its first code, and the uses listed.
async fn listed(conn: &mut PgConnection, batch: Uuid) -> (i64, i64, i64) {
    let row = codes::get_batch(conn, batch).await.unwrap().unwrap();
    let (list, _) = codes::codes_of(conn, batch, 10, 0).await.unwrap();
    let (_, uses) = codes::batch_redemptions(conn, batch, 10, 0).await.unwrap();
    (row.pending, list[0].pending, uses)
}

#[tokio::test]
async fn a_hold_counts_for_others_until_its_grace_ends() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let mut c = db.conn().await;
    let (b, made) = batch(&mut c, 1).await;
    let code = made[0];
    let (holder, other) = (account(&mut c).await, account(&mut c).await);
    let held = Usage {
        code: 1,
        batch: 1,
        ..Default::default()
    };

    for until in [ago(-60), ago(HOLD_GRACE_MINUTES - 1)] {
        codes::hold(&mut c, code, holder, until).await.unwrap();
        assert_eq!(codes::usage(&mut c, code, b.id, other).await.unwrap(), held);
        assert_eq!(listed(&mut c, b.id).await, (1, 1, 1));
        // Your own hold never counts against you.
        assert_eq!(
            codes::usage(&mut c, code, b.id, holder).await.unwrap(),
            Usage::default()
        );
    }

    codes::hold(&mut c, code, holder, ago(HOLD_GRACE_MINUTES + 1))
        .await
        .unwrap();
    assert_eq!(
        codes::usage(&mut c, code, b.id, other).await.unwrap(),
        Usage::default()
    );
    assert_eq!(listed(&mut c, b.id).await, (0, 0, 0));

    codes::hold(&mut c, code, holder, ago(-60)).await.unwrap();
    codes::cancel_hold(&mut c, code, holder).await.unwrap();
    assert_eq!(
        codes::usage(&mut c, code, b.id, other).await.unwrap(),
        Usage::default()
    );
    assert_eq!(listed(&mut c, b.id).await, (0, 0, 0));
    drop(c);
    db.close().await;
}

/// A code counts once per person: a login that was on an account that used it can't use it again,
/// after unlinking it or erasing the account either. A use that wasn't finished doesn't count.
#[tokio::test]
async fn a_code_is_used_once_per_login() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let mut c = db.conn().await;
    let (_, made) = batch(&mut c, 2).await;
    let (first, second, stranger) = (
        account(&mut c).await,
        account(&mut c).await,
        account(&mut c).await,
    );
    for (who, login) in [(first, "1"), (second, "1"), (stranger, "2")] {
        sqlx::query(
            "INSERT INTO account_login_history (account_id, key)
             VALUES ($1, identity_ledger_key('twitch', $2))",
        )
        .bind(who)
        .bind(login)
        .execute(&mut *c)
        .await
        .unwrap();
    }
    codes::hold(&mut c, made[0], first, ago(-60)).await.unwrap();
    assert!(!codes::used_by_login(&mut c, made[0], second).await.unwrap());
    codes::record_redemption(&mut c, made[0], first)
        .await
        .unwrap();
    assert!(codes::used_by_login(&mut c, made[0], second).await.unwrap());
    // Its own use is known without this, another code and another person aren't touched.
    assert!(!codes::used_by_login(&mut c, made[0], first).await.unwrap());
    assert!(!codes::used_by_login(&mut c, made[1], second).await.unwrap());
    assert!(
        !codes::used_by_login(&mut c, made[0], stranger)
            .await
            .unwrap()
    );
    drop(c);
    db.close().await;
}

/// Many checkouts are closed with one statement, a job each.
#[tokio::test]
async fn many_checkouts_are_queued_to_close_at_once() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let mut c = db.conn().await;
    let ids = ["cs_1".to_owned(), "cs_2".to_owned()];
    let queued = subs_db::queue_close_checkouts(&mut c, &ids).await.unwrap();
    assert_eq!(queued, 2);
    assert_eq!(
        subs_db::queue_close_checkouts(&mut c, &[]).await.unwrap(),
        0
    );
    let jobs: Vec<String> = sqlx::query_scalar(
        "SELECT payload ->> 'checkout_id' FROM jobs WHERE kind = $1 AND run_after <= now()
          ORDER BY 1",
    )
    .bind(subs_db::CLOSE_CHECKOUT_JOB)
    .fetch_all(&mut *c)
    .await
    .unwrap();
    assert_eq!(jobs, ids);
    drop(c);
    db.close().await;
}

#[tokio::test]
async fn an_account_has_used_only_what_it_finished() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let mut c = db.conn().await;
    let (b, made) = batch(&mut c, 3).await;
    let (first, second, third) = (made[0], made[1], made[2]);
    let (me, other) = (account(&mut c).await, account(&mut c).await);
    codes::hold(&mut c, first, me, ago(-60)).await.unwrap();
    codes::record_redemption(&mut c, second, other)
        .await
        .unwrap();
    codes::hold(&mut c, third, other, ago(-60)).await.unwrap();

    assert_eq!(
        codes::usage(&mut c, third, b.id, me).await.unwrap(),
        Usage {
            code: 1,
            batch: 3,
            account: 0,
            code_done: 0,
            batch_done: 1,
        }
    );
    codes::record_redemption(&mut c, first, me).await.unwrap();
    assert_eq!(
        codes::usage(&mut c, third, b.id, me).await.unwrap(),
        Usage {
            code: 1,
            batch: 3,
            account: 1,
            code_done: 0,
            batch_done: 2,
        }
    );
    drop(c);
    db.close().await;
}

/// A held code with its checkout stored, as redeeming leaves it.
async fn checkout(
    conn: &mut PgConnection,
    code: Uuid,
    provider: &str,
    checkout_id: &str,
    until: DateTime<Utc>,
) -> Uuid {
    let account = account(conn).await;
    codes::hold(conn, code, account, until).await.unwrap();
    codes::set_hold_transaction(conn, code, account, checkout_id)
        .await
        .unwrap();
    subs_db::insert_pending(
        conn,
        account,
        NewCheckout {
            provider,
            checkout_id,
            currency: None,
            url: None,
            expires_at: Some(until),
            plan: Plan::Monthly,
            product_id: "product",
            trial_code_id: Some(code),
            campaign_id: None,
            auto_renew: Some(true),
            trial_head_days: None,
            moves_from: None,
        },
    )
    .await
    .unwrap();
    account
}

/// Moves when an account's hold started `minutes` back.
async fn redeemed(conn: &mut PgConnection, account: Uuid, minutes: i64) {
    sqlx::query(
        "UPDATE code_redemptions SET redeemed_at = now() - make_interval(mins => $2)
          WHERE account_id = $1",
    )
    .bind(account)
    .bind(i32::try_from(minutes).unwrap())
    .execute(conn)
    .await
    .unwrap();
}

#[tokio::test]
async fn only_lapsed_holds_with_an_open_stripe_checkout_are_listed() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let mut c = db.conn().await;
    let (_, made) = batch(&mut c, 1).await;
    let code = made[0];

    // Kept longer (its hold ran out last) but started first: it comes after the newer one.
    let older = checkout(&mut c, code, "stripe", "cs_older", ago(1)).await;
    redeemed(&mut c, older, 3 * 24 * 60).await;
    let newer = checkout(&mut c, code, "stripe", "cs_newer", ago(30)).await;
    checkout(&mut c, code, "stripe", "cs_running", ago(-30)).await;
    let long_ago = checkout(&mut c, code, "stripe", "cs_long_ago", ago(5)).await;
    redeemed(&mut c, long_ago, 5 * 24 * 60).await;
    checkout(&mut c, code, "polar", "polar_one", ago(5)).await;
    checkout(&mut c, code, "stripe", "cs_canceled", ago(5)).await;
    assert!(codes::cancel_hold_of(&mut c, "cs_canceled").await.unwrap());
    let finished = checkout(&mut c, code, "stripe", "cs_finished", ago(5)).await;
    codes::record_redemption(&mut c, code, finished)
        .await
        .unwrap();
    checkout(&mut c, code, "stripe", "cs_subscribed", ago(5)).await;
    sqlx::query(
        "UPDATE polar_subscriptions SET polar_subscription_id = 'sub_1', status = 'trialing'
          WHERE checkout_id = 'cs_subscribed'",
    )
    .execute(&mut *c)
    .await
    .unwrap();

    let lapsed = |account_id, checkout_id: &str| LapsedHold {
        code_id: code,
        account_id,
        provider: "stripe".into(),
        checkout_id: checkout_id.into(),
        auto_renew: Some(true),
    };
    assert_eq!(
        codes::lapsed_holds(&mut c, 10).await.unwrap(),
        vec![lapsed(newer, "cs_newer"), lapsed(older, "cs_older")]
    );
    assert_eq!(
        codes::lapsed_holds(&mut c, 1).await.unwrap(),
        vec![lapsed(newer, "cs_newer")]
    );
    drop(c);
    db.close().await;
}

#[tokio::test]
async fn a_hold_is_ended_or_kept_by_its_own_checkout_only() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let mut c = db.conn().await;
    let (b, made) = batch(&mut c, 1).await;
    let code = made[0];
    let holder = checkout(&mut c, code, "stripe", "cs_one", ago(1)).await;
    let other = account(&mut c).await;

    // Extending never shortens, and a hold extended is listed again once the new time passes.
    assert!(
        codes::extend_hold_of(&mut c, "cs_one", ago(-30))
            .await
            .unwrap()
    );
    assert!(
        codes::extend_hold_of(&mut c, "cs_one", ago(60))
            .await
            .unwrap()
    );
    assert!(codes::lapsed_holds(&mut c, 10).await.unwrap().is_empty());
    let row = codes::lock_redemption(&mut c, code, holder)
        .await
        .unwrap()
        .unwrap();
    assert!(row.holds(ago(-29)));
    sqlx::query("UPDATE code_redemptions SET held_until = now() - interval '1 minute'")
        .execute(&mut *c)
        .await
        .unwrap();
    assert_eq!(codes::lapsed_holds(&mut c, 10).await.unwrap().len(), 1);

    // A newer hold of the same person is another checkout's: the old one can't end it.
    codes::hold(&mut c, code, holder, ago(-60)).await.unwrap();
    codes::set_hold_transaction(&mut c, code, holder, "cs_two")
        .await
        .unwrap();
    assert!(!codes::cancel_hold_of(&mut c, "cs_one").await.unwrap());
    assert!(
        !codes::extend_hold_of(&mut c, "cs_one", ago(-120))
            .await
            .unwrap()
    );
    assert_eq!(
        codes::usage(&mut c, code, b.id, other).await.unwrap().code,
        1
    );

    assert!(codes::cancel_hold_of(&mut c, "cs_two").await.unwrap());
    assert!(!codes::cancel_hold_of(&mut c, "cs_two").await.unwrap());
    assert!(
        !codes::extend_hold_of(&mut c, "cs_two", ago(-120))
            .await
            .unwrap()
    );
    assert_eq!(
        codes::usage(&mut c, code, b.id, other).await.unwrap().code,
        0
    );
    drop(c);
    db.close().await;
}

#[tokio::test]
async fn an_extended_hold_ends_four_days_after_its_start() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let mut c = db.conn().await;
    let (_, made) = batch(&mut c, 1).await;
    let code = made[0];
    let holder = checkout(&mut c, code, "stripe", "cs_one", ago(1)).await;
    let day = 24 * 60;
    redeemed(&mut c, holder, 3 * day).await;

    codes::extend_hold_of(&mut c, "cs_one", ago(-10 * day))
        .await
        .unwrap();
    let row = codes::lock_redemption(&mut c, code, holder)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(row.held_until, Some(row.redeemed_at + Duration::days(4)));
    drop(c);
    db.close().await;
}

#[tokio::test]
async fn open_stripe_checkouts_are_found_by_batch_and_code() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let mut c = db.conn().await;
    let (b, made) = batch(&mut c, 2).await;
    let (first, second) = (made[0], made[1]);
    let one = checkout(&mut c, first, "stripe", "cs_one", ago(-60)).await;
    let two = checkout(&mut c, second, "stripe", "cs_two", ago(5)).await;
    checkout(&mut c, first, "polar", "polar_one", ago(-60)).await;
    checkout(&mut c, first, "stripe", "cs_closed", ago(-60)).await;
    codes::cancel_hold_of(&mut c, "cs_closed").await.unwrap();

    assert_eq!(
        codes::open_checkouts_of(&mut c, b.id, None).await.unwrap(),
        vec![(one, "cs_one".into()), (two, "cs_two".into())]
    );
    assert_eq!(
        codes::open_checkouts_of(&mut c, b.id, Some(second))
            .await
            .unwrap(),
        vec![(two, "cs_two".into())]
    );
    assert!(
        codes::open_checkouts_of(&mut c, ids::new_id(), None)
            .await
            .unwrap()
            .is_empty()
    );
    drop(c);
    db.close().await;
}

#[tokio::test]
async fn a_hold_taken_again_keeps_its_start_and_its_live_checkout() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let mut c = db.conn().await;
    let (_, made) = batch(&mut c, 1).await;
    let code = made[0];
    let holder = checkout(&mut c, code, "stripe", "cs_one", ago(-60)).await;

    redeemed(&mut c, holder, HOLD_WINDOW_MINUTES - 60).await;
    let before = codes::lock_redemption(&mut c, code, holder)
        .await
        .unwrap()
        .unwrap();
    codes::hold(&mut c, code, holder, ago(-30)).await.unwrap();
    // A request that fails now can't end the checkout's hold.
    codes::cancel_hold(&mut c, code, holder).await.unwrap();
    let row = codes::lock_redemption(&mut c, code, holder)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(row.status, "pending");
    assert_eq!(row.redeemed_at, before.redeemed_at);
    assert_eq!(row.provider_transaction_id.as_deref(), Some("cs_one"));

    // Past the window and the hold: a new start, without the old checkout.
    redeemed(&mut c, holder, HOLD_WINDOW_MINUTES + 1).await;
    sqlx::query("UPDATE code_redemptions SET held_until = now() - interval '11 minutes'")
        .execute(&mut *c)
        .await
        .unwrap();
    codes::hold(&mut c, code, holder, ago(-60)).await.unwrap();
    let row = codes::lock_redemption(&mut c, code, holder)
        .await
        .unwrap()
        .unwrap();
    assert!(row.redeemed_at > ago(1));
    assert_eq!(row.provider_transaction_id, None);
    codes::cancel_hold(&mut c, code, holder).await.unwrap();
    let row = codes::lock_redemption(&mut c, code, holder)
        .await
        .unwrap()
        .unwrap();
    assert_eq!((row.status.as_str(), row.held_until), ("canceled", None));
    drop(c);
    db.close().await;
}

#[tokio::test]
async fn a_lapsed_hold_keeps_its_batch_only_while_its_checkout_may_report() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let mut c = db.conn().await;
    let (b, made) = batch(&mut c, 1).await;
    let code = made[0];
    let holder = account(&mut c).await;

    // No checkout stored: only the grace.
    for (minutes, kept) in [
        (HOLD_GRACE_MINUTES - 1, true),
        (HOLD_GRACE_MINUTES + 1, false),
    ] {
        codes::hold(&mut c, code, holder, ago(minutes))
            .await
            .unwrap();
        assert_eq!(codes::batch_in_checkout(&mut c, b.id).await.unwrap(), kept);
    }
    // With one: four days.
    for (days, kept) in [(3, true), (5, false)] {
        codes::hold(&mut c, code, holder, ago(days * 24 * 60))
            .await
            .unwrap();
        codes::set_hold_transaction(&mut c, code, holder, "cs_one")
            .await
            .unwrap();
        assert_eq!(codes::batch_in_checkout(&mut c, b.id).await.unwrap(), kept);
    }
    codes::hold(&mut c, code, holder, ago(-60)).await.unwrap();
    codes::cancel_hold(&mut c, code, holder).await.unwrap();
    assert!(!codes::batch_in_checkout(&mut c, b.id).await.unwrap());
    drop(c);
    db.close().await;
}
