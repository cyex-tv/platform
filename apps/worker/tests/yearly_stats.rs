//! The yearly stats snapshot (ADR 0066) against a real Postgres: written once per year, catching
//! up after a late start, never for years before 2027. Runs when `CYEX_TV_TEST_DATABASE_URL` is
//! set (CI sets it), skips otherwise.

use chrono::{TimeZone, Utc};
use cyex_tv_db::testing::TestDb;
use cyex_tv_worker::yearly_stats::tick;

#[tokio::test]
async fn the_snapshot_is_written_once_and_never_for_2026() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let count = |year: i16| {
        let pool = db.pool.clone();
        async move {
            sqlx::query_scalar::<_, i64>("SELECT count(*) FROM yearly_stats WHERE year = $1")
                .bind(year)
                .fetch_one(&pool)
                .await
                .unwrap()
        }
    };
    // Before 2027 is over: nothing, and 2026 is never written.
    let before = Utc.with_ymd_and_hms(2027, 6, 1, 0, 0, 0).unwrap();
    assert_eq!(tick(&db.pool, before).await.unwrap(), None);
    let new_year_2026 = Utc.with_ymd_and_hms(2026, 12, 31, 23, 30, 0).unwrap();
    assert_eq!(tick(&db.pool, new_year_2026).await.unwrap(), None);
    // The worker was down over New Year and starts on 20 January: it catches up, once.
    let late = Utc.with_ymd_and_hms(2028, 1, 20, 9, 0, 0).unwrap();
    assert_eq!(tick(&db.pool, late).await.unwrap(), Some(2027));
    assert_eq!(count(2027).await, 1, "the meta row at least");
    assert_eq!(tick(&db.pool, late).await.unwrap(), None);
    assert_eq!(
        tick(&db.pool, late + chrono::Duration::days(1))
            .await
            .unwrap(),
        None
    );
    assert_eq!(count(2027).await, 1);
    assert_eq!(count(2026).await, 0);
    // The next year gets its own.
    let next = Utc.with_ymd_and_hms(2029, 1, 1, 0, 0, 0).unwrap();
    assert_eq!(tick(&db.pool, next).await.unwrap(), Some(2028));
    db.close().await;
}
