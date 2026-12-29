//! The migration that removed Paddle (ADR 0108), run over rows made before it against a real
//! Postgres: batches that needed a Paddle checkout are over for good, their open holds end, its
//! orders are `retired` and keep their amounts, and the handled webhook events stay. Runs when
//! `CYEX_TV_TEST_DATABASE_URL` is set (CI sets it) and skips otherwise.

mod common;

use chrono::{DateTime, Utc};
use common::TestDb;
use cyex_tv_db::{codes, ids, shop};
use sqlx::PgConnection;
use uuid::Uuid;

const NO_PADDLE: i64 = 20270325000101;

async fn run(conn: &mut PgConnection, sql: &str, id: Uuid) {
    sqlx::query(sql)
        .bind(id)
        .execute(conn)
        .await
        .unwrap_or_else(|e| panic!("{sql}: {e}"));
}

/// An order of `provider` in `status`, as it was stored before the migration; a Paddle one has
/// its price.
async fn order(conn: &mut PgConnection, item: Uuid, provider: &str, status: &str) -> Uuid {
    let id = ids::new_id();
    sqlx::query(
        "INSERT INTO shop_orders (id, item_id, item_name, status, amount_cents, currency, provider,
             provider_transaction_id, paddle_price_id, provider_currency, paid_total_cents,
             paid_currency, checkout_url)
         VALUES ($1, $2, 'Item', $3, 499, 'EUR', $4, 'txn_' || $4 || '_' || $3,
             CASE WHEN $4 = 'paddle' THEN 'pri_01item' END, 'EUR',
             CASE WHEN $3 = 'paid' THEN 594 END, CASE WHEN $3 = 'paid' THEN 'EUR' END,
             'https://pay.example.test/' || $4 || '/' || $3)",
    )
    .bind(id)
    .bind(item)
    .bind(status)
    .bind(provider)
    .execute(conn)
    .await
    .unwrap();
    id
}

/// A batch with one code, `gated` behind a Paddle checkout; `window` is its start and end as
/// hours from now. The batch's and the code's IDs.
async fn batch(
    conn: &mut PgConnection,
    n: u8,
    gated: bool,
    window: (Option<i32>, Option<i32>),
) -> (Uuid, Uuid) {
    let (batch, code) = (ids::new_id(), ids::new_id());
    sqlx::query(
        "INSERT INTO code_batches (id, name, prefix, code_count, uses_per_code, requires_checkout,
             checkout_price_id, starts_at, expires_at)
         VALUES ($1, 'Batch', 'B', 1, 5, $2, CASE WHEN $2 THEN 'pri_01code' END,
             now() + make_interval(hours => $3), now() + make_interval(hours => $4))",
    )
    .bind(batch)
    .bind(gated)
    .bind(window.0)
    .bind(window.1)
    .execute(&mut *conn)
    .await
    .unwrap();
    sqlx::query("INSERT INTO redeem_codes (id, batch_id, code_hash) VALUES ($1, $2, $3)")
        .bind(code)
        .bind(batch)
        .bind([n; 32].as_slice())
        .execute(&mut *conn)
        .await
        .unwrap();
    (batch, code)
}

/// A new account's redemption of `code` in `status`; a pending one is held for another hour.
async fn redemption(conn: &mut PgConnection, code: Uuid, status: &str) -> Uuid {
    let account = ids::new_id();
    run(conn, "INSERT INTO accounts (id) VALUES ($1)", account).await;
    sqlx::query(
        "INSERT INTO code_redemptions (code_id, account_id, status, held_until)
         VALUES ($1, $2, $3, CASE WHEN $3 = 'pending' THEN now() + interval '1 hour' END)",
    )
    .bind(code)
    .bind(account)
    .bind(status)
    .execute(conn)
    .await
    .unwrap();
    account
}

async fn state(conn: &mut PgConnection, code: Uuid, account: Uuid) -> (String, bool) {
    sqlx::query_as(
        "SELECT status, held_until IS NOT NULL FROM code_redemptions
          WHERE code_id = $1 AND account_id = $2",
    )
    .bind(code)
    .bind(account)
    .fetch_one(conn)
    .await
    .unwrap()
}

#[tokio::test]
async fn paddle_codes_end_its_orders_are_retired_and_the_events_stay() {
    let Some(db) = TestDb::before(NO_PADDLE).await else {
        return;
    };
    let mut c = db.conn().await;
    let item = ids::new_id();
    run(
        &mut c,
        "INSERT INTO shop_items (id, name, price_cents, paddle_price_id)
         VALUES ($1, 'Item', 499, 'pri_01item')",
        item,
    )
    .await;
    let paid = order(&mut c, item, "paddle", "paid").await;
    let pending = order(&mut c, item, "paddle", "pending").await;
    let polar = order(&mut c, item, "polar", "paid").await;
    let stripe = order(&mut c, item, "stripe", "paid").await;

    // Gated: open ended, running with an end, not started yet, already over. And one that is not.
    let open = batch(&mut c, 1, true, (None, None)).await;
    let running = batch(&mut c, 2, true, (Some(-2), Some(48))).await;
    let later = batch(&mut c, 3, true, (Some(24), Some(48))).await;
    let over = batch(&mut c, 4, true, (Some(-48), Some(-24))).await;
    let free = batch(&mut c, 5, false, (Some(-2), Some(48))).await;
    let held = redemption(&mut c, open.1, "pending").await;
    let done = redemption(&mut c, open.1, "done").await;
    let kept = redemption(&mut c, free.1, "pending").await;
    let ended_before: DateTime<Utc> =
        sqlx::query_scalar("SELECT expires_at FROM code_batches WHERE id = $1")
            .bind(over.0)
            .fetch_one(&mut *c)
            .await
            .unwrap();

    let events = ["evt_1", "polar:msg_1", "stripe:evt_2"];
    for event in events {
        sqlx::query("INSERT INTO paddle_events (event_id, event_type) VALUES ($1, 'order.paid')")
            .bind(event)
            .execute(&mut *c)
            .await
            .unwrap();
    }
    drop(c);
    db.migrate().await;
    let mut c = db.conn().await;

    for (id, _) in [open, running, later, over] {
        let b = codes::get_batch(&mut c, id).await.unwrap().unwrap();
        let now = Utc::now();
        assert!(b.disabled_at.is_some(), "{b:?}");
        assert!(b.expires_at.is_some_and(|at| at <= now), "{b:?}");
        assert!(b.starts_at.is_none_or(|at| at < now), "{b:?}");
    }
    let b = codes::get_batch(&mut c, later.0).await.unwrap().unwrap();
    assert!(b.starts_at.is_none(), "{b:?}");
    let b = codes::get_batch(&mut c, over.0).await.unwrap().unwrap();
    assert_eq!(b.expires_at, Some(ended_before), "not moved later");
    let b = codes::get_batch(&mut c, free.0).await.unwrap().unwrap();
    assert!(b.disabled_at.is_none() && b.starts_at.is_some(), "{b:?}");
    assert!(b.expires_at.is_some_and(|at| at > Utc::now()), "{b:?}");

    assert_eq!(
        state(&mut c, open.1, held).await,
        ("canceled".into(), false)
    );
    assert_eq!(state(&mut c, open.1, done).await, ("done".into(), false));
    assert_eq!(state(&mut c, free.1, kept).await, ("pending".into(), true));

    for (id, provider, status, total, link) in [
        (paid, "retired", "paid", Some(594), false),
        (pending, "retired", "pending", None, false),
        (polar, "polar", "paid", Some(594), true),
        (stripe, "stripe", "paid", Some(594), true),
    ] {
        let o = shop::get_order(&mut c, id).await.unwrap().unwrap();
        assert_eq!((o.provider.as_str(), o.status.as_str()), (provider, status));
        assert_eq!((o.amount_cents, o.currency.as_str()), (499, "EUR"));
        assert_eq!(o.paid_total_cents, total);
        assert_eq!(o.paid_currency.as_deref(), total.map(|_| "EUR"));
        assert!(o.provider_transaction_id.is_some(), "{o:?}");
        assert_eq!(o.checkout_url.is_some(), link, "{o:?}");
    }

    let stored: Vec<String> =
        sqlx::query_scalar("SELECT event_id FROM payment_events ORDER BY event_id COLLATE \"C\"")
            .fetch_all(&mut *c)
            .await
            .unwrap();
    assert_eq!(stored, events);
    drop(c);
    db.close().await;
}
