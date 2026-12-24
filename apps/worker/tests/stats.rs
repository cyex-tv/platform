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
    // Yesterday at noon, so the runs an hour apart never cross midnight.
    let yesterday = db::berlin_day(Utc::now()) - chrono::Days::new(1);
    let now = db::berlin_day_start(yesterday) + Duration::hours(12);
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

// More statistics (ADR 0072, amended 2026/12/22).

#[tokio::test]
async fn the_new_user_funnel_counts_links_and_returns_by_signup_day() {
    let Some(test) = TestDb::new().await else {
        return;
    };
    let pool = test.pool.clone();
    let now = Utc::now();
    let today = db::berlin_day(now);
    let signup = today - chrono::Days::new(10);
    let then = db::berlin_day_start(signup) + Duration::hours(12);
    let stays = account(&pool, then).await;
    let linked = account(&pool, then).await;
    let back = account(&pool, then).await;
    let late = account(&pool, then).await;
    sqlx::query(
        "INSERT INTO channels (id, account_id, platform, platform_channel_id, login)
         VALUES ($1, $2, 'twitch', '1', 'linked')",
    )
    .bind(cyex_tv_db::ids::new_id())
    .bind(linked)
    .execute(&pool)
    .await
    .unwrap();
    // One came back after 3 days, one after 20.
    for (id, days) in [(back, 3), (late, 20)] {
        sqlx::query("UPDATE accounts SET first_return_at = $2 WHERE id = $1")
            .bind(id)
            .bind(then + Duration::days(days))
            .execute(&pool)
            .await
            .unwrap();
    }
    let _ = stays;
    tick(&pool, now).await.unwrap();
    assert_eq!(value(&pool, signup, "cohort_size").await, Some(4));
    assert_eq!(value(&pool, signup, "cohort_linked").await, Some(1));
    assert_eq!(value(&pool, signup, "cohort_back7").await, Some(1));
    assert_eq!(value(&pool, signup, "cohort_back30").await, Some(2));
    // The cohort rows survive the next flow recount.
    tick(&pool, now + Duration::minutes(10)).await.unwrap();
    assert_eq!(value(&pool, signup, "cohort_size").await, Some(4));
    test.close().await;
}

#[tokio::test]
async fn a_session_touch_notes_the_first_return_once() {
    let Some(test) = TestDb::new().await else {
        return;
    };
    let mut conn = test.conn().await;
    let now = Utc::now();
    let id = cyex_tv_db::ids::new_id();
    // Made yesterday: today's first sight is a return.
    sqlx::query("INSERT INTO accounts (id, created_at) VALUES ($1, $2)")
        .bind(id)
        .bind(now - Duration::days(1))
        .execute(&mut *conn)
        .await
        .unwrap();
    // Made today: never a return.
    let fresh = cyex_tv_db::ids::new_id();
    sqlx::query("INSERT INTO accounts (id, created_at) VALUES ($1, now())")
        .bind(fresh)
        .execute(&mut *conn)
        .await
        .unwrap();
    cyex_tv_db::sessions::mark_return(&mut conn, id)
        .await
        .unwrap();
    cyex_tv_db::sessions::mark_return(&mut conn, fresh)
        .await
        .unwrap();
    let noted: Vec<(Uuid, bool)> = sqlx::query_as(
        "SELECT id, first_return_at IS NOT NULL FROM accounts WHERE id = ANY($1) ORDER BY id",
    )
    .bind(vec![id, fresh])
    .fetch_all(&mut *conn)
    .await
    .unwrap();
    assert!(noted.contains(&(id, true)) && noted.contains(&(fresh, false)));
    // A second touch keeps the first time.
    let first: DateTime<Utc> =
        sqlx::query_scalar("SELECT first_return_at FROM accounts WHERE id = $1")
            .bind(id)
            .fetch_one(&mut *conn)
            .await
            .unwrap();
    cyex_tv_db::sessions::mark_return(&mut conn, id)
        .await
        .unwrap();
    let again: DateTime<Utc> =
        sqlx::query_scalar("SELECT first_return_at FROM accounts WHERE id = $1")
            .bind(id)
            .fetch_one(&mut *conn)
            .await
            .unwrap();
    assert_eq!(first, again);
    drop(conn);
    test.close().await;
}

#[tokio::test]
async fn counters_add_peaks_rise_and_misses_are_bounded_and_forgotten() {
    let Some(test) = TestDb::new().await else {
        return;
    };
    let mut conn = test.conn().await;
    let today = db::berlin_day(Utc::now());
    db::add_counts(&mut conn, today, &[("live_requests".into(), 5)])
        .await
        .unwrap();
    db::add_counts(&mut conn, today, &[("live_requests".into(), 7)])
        .await
        .unwrap();
    db::raise_to(&mut conn, today, "live_ws_peak", 9)
        .await
        .unwrap();
    db::raise_to(&mut conn, today, "live_ws_peak", 4)
        .await
        .unwrap();
    let values = db::values(&mut conn, today, today).await.unwrap();
    assert!(values.contains(&(today, "live_requests".into(), 12)));
    assert!(values.contains(&(today, "live_ws_peak".into(), 9)));

    db::add_misses(&mut conn, today, &[("nope".into(), 2), ("zip".into(), 1)])
        .await
        .unwrap();
    db::add_misses(&mut conn, today, &[("nope".into(), 3)])
        .await
        .unwrap();
    assert_eq!(
        db::top_misses(&mut conn, today, today, 20).await.unwrap(),
        vec![("nope".to_owned(), 5), ("zip".to_owned(), 1)]
    );
    // A full day only counts the texts it has.
    sqlx::query(
        "INSERT INTO search_misses (day, query, searches)
         SELECT $1, 'filler ' || n, 1 FROM generate_series(1, $2) n",
    )
    .bind(today)
    .bind(db::MISSES_PER_DAY)
    .execute(&mut *conn)
    .await
    .unwrap();
    db::add_misses(
        &mut conn,
        today,
        &[("brand new".into(), 9), ("zip".into(), 1)],
    )
    .await
    .unwrap();
    let rows: i64 =
        sqlx::query_scalar("SELECT count(*) FROM search_misses WHERE query = 'brand new'")
            .fetch_one(&mut *conn)
            .await
            .unwrap();
    assert_eq!(rows, 0);
    let zip: i64 = sqlx::query_scalar("SELECT searches FROM search_misses WHERE query = 'zip'")
        .fetch_one(&mut *conn)
        .await
        .unwrap();
    assert_eq!(zip, 2);
    // Past 90 days they go.
    sqlx::query("UPDATE search_misses SET day = $1 WHERE query = 'nope'")
        .bind(today - chrono::Days::new(91))
        .execute(&mut *conn)
        .await
        .unwrap();
    let gone = db::forget_misses_before(&mut conn, today - chrono::Days::new(90))
        .await
        .unwrap();
    assert_eq!(gone, 1);
    drop(conn);
    test.close().await;
}

#[tokio::test]
async fn the_review_queue_subscriptions_and_platforms_are_counted() {
    let Some(test) = TestDb::new().await else {
        return;
    };
    let pool = test.pool.clone();
    let now = Utc::now();
    let today = db::berlin_day(now);
    let reviewer = account(&pool, now - Duration::days(40)).await;
    let owner = account(&pool, now - Duration::days(40)).await;
    // Three emotes reviewed today, 10, 20 and 90 minutes after their upload; one waiting.
    for (minutes, state) in [(10, "approved"), (20, "approved"), (90, "rejected")] {
        sqlx::query(
            "INSERT INTO emotes (id, owner_account_id, name, state, created_at, reviewed_at, reviewed_by)
             VALUES ($1, $2, 'e', $3, now() - ($4 || ' minutes')::interval - interval '1 minute',
                     now() - interval '1 minute', $5)",
        )
        .bind(cyex_tv_db::ids::new_id())
        .bind(owner)
        .bind(state)
        .bind(minutes.to_string())
        .bind(reviewer)
        .execute(&pool)
        .await
        .unwrap();
    }
    sqlx::query("INSERT INTO emotes (id, owner_account_id, name) VALUES ($1, $2, 'waiting')")
        .bind(cyex_tv_db::ids::new_id())
        .bind(owner)
        .execute(&pool)
        .await
        .unwrap();
    // A subscriber now, and one whose only period ended earlier today.
    let sub = account(&pool, now - Duration::days(40)).await;
    let gone = account(&pool, now - Duration::days(40)).await;
    for (id, starts, ends) in [(sub, -10, 20), (gone, -40, 0)] {
        sqlx::query(
            "INSERT INTO account_subscriptions (id, account_id, source, starts_at, ends_at)
             VALUES ($1, $2, 'staff', now() + ($3 || ' days')::interval,
                     now() + ($4 || ' days')::interval - interval '1 minute')",
        )
        .bind(cyex_tv_db::ids::new_id())
        .bind(id)
        .bind(starts.to_string())
        .bind(ends.to_string())
        .execute(&pool)
        .await
        .unwrap();
    }
    sqlx::query(
        "INSERT INTO channels (id, account_id, platform, platform_channel_id, login)
         VALUES ($1, $2, 'kick', '5', 'k')",
    )
    .bind(cyex_tv_db::ids::new_id())
    .bind(owner)
    .execute(&pool)
    .await
    .unwrap();
    tick(&pool, now).await.unwrap();
    assert_eq!(value(&pool, today, "review_median_min").await, Some(20));
    // The 90th percentile interpolates between 20 and 90 minutes: at least the median.
    assert!(value(&pool, today, "review_p90_min").await.unwrap() > 20);
    assert_eq!(value(&pool, today, "stock_queue_pending").await, Some(1));
    assert_eq!(value(&pool, today, "stock_subscribers").await, Some(1));
    assert_eq!(value(&pool, today, "subs_ended").await, Some(1));
    assert_eq!(value(&pool, today, "channels_new_kick").await, Some(1));
    assert_eq!(value(&pool, today, "stock_channels_kick").await, Some(1));
    assert_eq!(
        value(&pool, today, "stock_active_channels_kick").await,
        Some(1)
    );
    test.close().await;
}

#[tokio::test]
async fn the_cosmetics_most_accounts_show_are_ranked() {
    let Some(test) = TestDb::new().await else {
        return;
    };
    let pool = test.pool.clone();
    let now = Utc::now();
    let a = account(&pool, now - Duration::days(2)).await;
    let b = account(&pool, now - Duration::days(2)).await;
    let image = cyex_tv_db::ids::new_id();
    sqlx::query(
        "INSERT INTO cosmetic_images
                (id, kind, sha256, mime, width, height, frame_count, animated, storage_key)
         VALUES ($1, 'badge', $2, 'image/png', 18, 18, 1, false, 'k')",
    )
    .bind(image)
    .bind(vec![3u8; 32])
    .execute(&pool)
    .await
    .unwrap();
    let badge = cyex_tv_db::ids::new_id();
    sqlx::query(
        "INSERT INTO badges (id, name, tooltip, image_id) VALUES ($1, 'Early', 'Early', $2)",
    )
    .bind(badge)
    .bind(image)
    .execute(&pool)
    .await
    .unwrap();
    for id in [a, b] {
        sqlx::query("INSERT INTO badge_entitlements (account_id, badge_id) VALUES ($1, $2)")
            .bind(id)
            .bind(badge)
            .execute(&pool)
            .await
            .unwrap();
    }
    sqlx::query("INSERT INTO cosmetic_selections (account_id, badge_id) VALUES ($1, $2)")
        .bind(a)
        .bind(badge)
        .execute(&pool)
        .await
        .unwrap();
    tick(&pool, now).await.unwrap();
    let mut conn = test.conn().await;
    let badges = db::cosmetic_ranks(&mut conn, "badge").await.unwrap();
    assert_eq!(badges, vec![(badge, "Early".to_owned(), 1, 2)]);
    assert!(
        db::cosmetic_ranks(&mut conn, "paint")
            .await
            .unwrap()
            .is_empty()
    );
    drop(conn);
    test.close().await;
}
