//! Redeem lockout counts against a real Postgres: the threshold, a key of its own, the window
//! running out, and expired rows going.

mod common;

use common::TestDb;
use cyex_tv_db::codes::{forget_failure, lockout_left, record_failure};

#[tokio::test]
async fn failures_lock_a_key_until_the_window_ends() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let mut c = db.conn().await;
    for _ in 0..2 {
        record_failure(&mut c, "a:one", 900).await.unwrap();
    }
    assert_eq!(lockout_left(&mut c, "a:one", 3, 900).await.unwrap(), None);
    record_failure(&mut c, "a:one", 900).await.unwrap();
    let left = lockout_left(&mut c, "a:one", 3, 900)
        .await
        .unwrap()
        .unwrap();
    assert!((1..=900).contains(&left));
    assert_eq!(lockout_left(&mut c, "a:two", 3, 900).await.unwrap(), None);
    assert_eq!(lockout_left(&mut c, "a:one", 4, 900).await.unwrap(), None);

    // The count lives in the table, not in a connection: a second connection sees it.
    let mut other = db.conn().await;
    assert!(
        lockout_left(&mut other, "a:one", 3, 900)
            .await
            .unwrap()
            .is_some()
    );
    drop(other);

    // A window that ran out is over, and the next failure starts a new one at one.
    sqlx::query("UPDATE redeem_failures SET window_start = now() - interval '16 minutes'")
        .execute(&mut *c)
        .await
        .unwrap();
    assert_eq!(lockout_left(&mut c, "a:one", 3, 900).await.unwrap(), None);
    record_failure(&mut c, "a:one", 900).await.unwrap();
    let count: i32 = sqlx::query_scalar("SELECT failures FROM redeem_failures WHERE key = 'a:one'")
        .fetch_one(&mut *c)
        .await
        .unwrap();
    assert_eq!(count, 1);
    drop(c);
    db.close().await;
}

#[tokio::test]
async fn a_count_is_given_back_and_the_last_one_ends_its_window() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let mut c = db.conn().await;
    assert_eq!(record_failure(&mut c, "a:one", 900).await.unwrap(), 1);
    assert_eq!(record_failure(&mut c, "a:one", 900).await.unwrap(), 2);
    forget_failure(&mut c, "a:one").await.unwrap();
    assert_eq!(record_failure(&mut c, "a:one", 900).await.unwrap(), 2);
    forget_failure(&mut c, "a:one").await.unwrap();
    forget_failure(&mut c, "a:one").await.unwrap();
    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM redeem_failures")
        .fetch_one(&mut *c)
        .await
        .unwrap();
    assert_eq!(left, 0);
    // Nothing to give back is fine.
    forget_failure(&mut c, "a:one").await.unwrap();
    drop(c);
    db.close().await;
}

#[tokio::test]
async fn expired_rows_are_deleted_on_the_next_failure() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let mut c = db.conn().await;
    record_failure(&mut c, "ip:old", 900).await.unwrap();
    sqlx::query("UPDATE redeem_failures SET window_start = now() - interval '1 hour'")
        .execute(&mut *c)
        .await
        .unwrap();
    record_failure(&mut c, "ip:new", 900).await.unwrap();
    let keys: Vec<String> = sqlx::query_scalar("SELECT key FROM redeem_failures")
        .fetch_all(&mut *c)
        .await
        .unwrap();
    assert_eq!(keys, ["ip:new"]);
    drop(c);
    db.close().await;
}
