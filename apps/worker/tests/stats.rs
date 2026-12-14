//! Site statistics (ADR 0072) against a real Postgres: the first run backfills history from the
//! timestamped tables, later runs recount only yesterday and today, signed-in accounts are
//! sampled from site sessions, and a visitor counts once a day while past days' salts and marks
//! go. Runs when `CYEX_TV_TEST_DATABASE_URL` is set (CI sets it), skips otherwise.

use chrono::{DateTime, Duration, NaiveDate, Utc};
use cyex_tv_db::stats as db;
use cyex_tv_db::testing::TestDb;
use cyex_tv_worker::stats::tick;
use uuid::Uuid;

async fn account(pool: &sqlx::PgPool, at: DateTime<Utc>) -> Uuid {
    // A fresh key: the backfill reads by `created_at`, and later runs only look at today.
    let id = cyex_tv_db::ids::new_id();
    sqlx::query("INSERT INTO accounts (id, created_at) VALUES ($1, $2)")
        .bind(id)
        .bind(at)
        .execute(pool)
        .await
        .unwrap();
    id
}

async fn value(pool: &sqlx::PgPool, day: NaiveDate, key: &str) -> Option<i64> {
    sqlx::query_scalar("SELECT value FROM daily_stats WHERE day = $1 AND key = $2")
        .bind(day)
        .bind(key)
        .fetch_optional(pool)
        .await
        .unwrap()
}

#[tokio::test]
async fn history_is_backfilled_once_and_today_is_recounted() {
    let Some(test) = TestDb::new().await else {
        return;
    };
    let pool = test.pool.clone();
    let now = Utc::now();
    let today = db::berlin_day(now);
    let three_ago = today - chrono::Days::new(3);
    let then = db::berlin_day_start(three_ago) + Duration::hours(12);
    account(&pool, then).await;
    account(&pool, then).await;
    account(&pool, now - Duration::minutes(1)).await;

    let first = tick(&pool, now).await.unwrap();
    assert!(first.ran && first.backfilled && first.stocks, "{first:?}");
    assert_eq!(value(&pool, three_ago, "accounts_new").await, Some(2));
    assert_eq!(value(&pool, three_ago, "accounts_total").await, Some(2));
    // A quiet day keeps the total and has no new accounts.
    let two_ago = today - chrono::Days::new(2);
    assert_eq!(value(&pool, two_ago, "accounts_total").await, Some(2));
    assert_eq!(value(&pool, two_ago, "accounts_new").await, None);
    assert_eq!(value(&pool, today, "accounts_new").await, Some(1));
    assert_eq!(value(&pool, today, "accounts_total").await, Some(3));

    // The next run: no backfill, totals still fresh, today's new account counted.
    account(&pool, now).await;
    let second = tick(&pool, now + Duration::minutes(10)).await.unwrap();
    assert!(
        second.ran && !second.backfilled && !second.stocks,
        "{second:?}"
    );
    assert_eq!(value(&pool, today, "accounts_new").await, Some(2));
    assert_eq!(value(&pool, three_ago, "accounts_new").await, Some(2));
    // An hour on, the totals are read again.
    let later = now + Duration::minutes(70);
    let third = tick(&pool, later).await.unwrap();
    assert!(third.stocks);
    assert_eq!(
        value(&pool, db::berlin_day(later), "accounts_total").await,
        Some(4)
    );
    test.close().await;
}

#[tokio::test]
async fn signed_in_accounts_are_counted_from_site_sessions() {
    let Some(test) = TestDb::new().await else {
        return;
    };
    let pool = test.pool.clone();
    let now = Utc::now();
    let id = account(&pool, now - Duration::days(30)).await;
    let mut hash = [0u8; 32];
    hash[0] = 7;
    sqlx::query(
        "INSERT INTO sessions (id_hash, account_id, kind, expires_at) VALUES ($1, $2, 'site', now() + interval '1 day')",
    )
    .bind(&hash[..])
    .bind(id)
    .execute(&pool)
    .await
    .unwrap();
    tick(&pool, now).await.unwrap();
    assert_eq!(
        value(&pool, db::berlin_day(now), db::ACTIVE_ACCOUNTS).await,
        Some(1)
    );
    // Signing out never lowers the day's count.
    sqlx::query("DELETE FROM sessions")
        .execute(&pool)
        .await
        .unwrap();
    tick(&pool, now + Duration::minutes(10)).await.unwrap();
    assert_eq!(
        value(&pool, db::berlin_day(now), db::ACTIVE_ACCOUNTS).await,
        Some(1)
    );
    test.close().await;
}

#[tokio::test]
async fn a_visitor_counts_once_a_day_and_past_salts_go() {
    let Some(test) = TestDb::new().await else {
        return;
    };
    let mut conn = test.conn().await;
    let today = db::berlin_day(Utc::now());
    let yesterday = today.pred_opt().unwrap();
    let salt = db::salt(&mut conn, yesterday, &[1; 32]).await.unwrap();
    assert_eq!(salt, vec![1; 32]);
    // A second instance gets the same salt, not its own.
    assert_eq!(
        db::salt(&mut conn, yesterday, &[2; 32]).await.unwrap(),
        vec![1; 32]
    );
    assert!(
        db::count_visit(&mut conn, yesterday, &[9; 16])
            .await
            .unwrap()
    );
    assert!(
        !db::count_visit(&mut conn, yesterday, &[9; 16])
            .await
            .unwrap()
    );
    assert!(
        db::count_visit(&mut conn, yesterday, &[8; 16])
            .await
            .unwrap()
    );
    assert_eq!(
        db::visitors(&mut conn, yesterday, today).await.unwrap(),
        vec![(yesterday, 2)]
    );
    // The day is over: its salt and marks go, its total stays.
    assert_eq!(
        db::forget_visitors_before(&mut conn, today).await.unwrap(),
        1
    );
    let marks: i64 = sqlx::query_scalar("SELECT count(*) FROM visitor_marks")
        .fetch_one(&mut *conn)
        .await
        .unwrap();
    assert_eq!(marks, 0);
    assert_eq!(
        db::visitors(&mut conn, yesterday, today).await.unwrap(),
        vec![(yesterday, 2)]
    );
    drop(conn);
    test.close().await;
}
