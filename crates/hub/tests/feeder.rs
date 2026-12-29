//! The feeder against a real Postgres, including a commit out of ID order and a rolled-back ID.
//! Runs when `CYEX_TV_TEST_DATABASE_URL` is set (CI sets it), skips otherwise.

use std::time::Duration;

use cyex_tv_db::outbox::{self, NewEvent};
use cyex_tv_db::testing::TestDb;
use cyex_tv_hub::feeder::{BATCH, Feeder, POLL};
use cyex_tv_hub::{Hub, Message, Subscription};
use cyex_tv_shared::model::EventType;
use serde_json::json;
use sqlx::{Acquire, PgConnection};

fn new_event(topic: &str) -> NewEvent {
    NewEvent {
        event_type: EventType::SetEmoteAdded,
        topics: vec![topic.to_owned()],
        set_id: None,
        payload: json!({ "name": "x" }),
    }
}

async fn publish(conn: &mut PgConnection, topic: &str) -> i64 {
    outbox::publish(conn, &new_event(topic)).await.unwrap()
}

async fn ids(sub: &mut Subscription) -> Vec<i64> {
    let mut out = Vec::new();
    while let Ok(Some(Message::Event(d))) =
        tokio::time::timeout(Duration::from_millis(30), sub.recv()).await
    {
        out.push(d.event.id);
    }
    out
}

#[tokio::test]
async fn the_feeder_delivers_late_commits_and_passes_rolled_back_ids() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let hub = Hub::new();
    let mut sub = hub.subscriber();
    sub.subscribe(["set:a"]);
    let mut feeder = Feeder::new(0).with_gap_wait(Duration::from_millis(200));

    let mut c = db.conn().await;
    let first = publish(&mut c, "set:a").await;
    publish(&mut c, "set:other").await;
    feeder.tick(&db.pool, &hub).await.unwrap();
    assert_eq!(ids(&mut sub).await, [first]);
    assert_eq!(feeder.watermark(), first + 1);

    // A takes the next ID but commits after B, which takes the one after.
    let mut a_conn = db.pool.acquire().await.unwrap();
    let mut a = a_conn.begin().await.unwrap();
    let late = publish(&mut a, "set:a").await;
    let early = publish(&mut c, "set:a").await;
    assert!(early > late);
    feeder.tick(&db.pool, &hub).await.unwrap();
    assert_eq!(ids(&mut sub).await, [early]);
    // The watermark waits below the uncommitted ID.
    assert_eq!(feeder.watermark(), late - 1);
    a.commit().await.unwrap();
    feeder.tick(&db.pool, &hub).await.unwrap();
    assert_eq!(ids(&mut sub).await, [late]);
    assert_eq!(feeder.watermark(), early);

    // A rolled-back ID leaves a hole that is passed after the wait.
    let mut r_conn = db.pool.acquire().await.unwrap();
    let mut r = r_conn.begin().await.unwrap();
    let rolled = publish(&mut r, "set:a").await;
    r.rollback().await.unwrap();
    let after = publish(&mut c, "set:a").await;
    feeder.tick(&db.pool, &hub).await.unwrap();
    assert_eq!(ids(&mut sub).await, [after]);
    assert_eq!(feeder.watermark(), rolled - 1);
    tokio::time::sleep(Duration::from_millis(250)).await;
    feeder.tick(&db.pool, &hub).await.unwrap();
    assert_eq!(feeder.watermark(), after);
    // Nothing is delivered twice.
    feeder.tick(&db.pool, &hub).await.unwrap();
    assert!(ids(&mut sub).await.is_empty());
    drop(c);
    drop(a_conn);
    drop(r_conn);
    db.close().await;
}

/// A transaction can stay open past the gap wait, for example behind a lock: its events still
/// arrive when it commits.
#[tokio::test]
async fn an_event_committed_after_the_gap_wait_is_still_delivered() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let hub = Hub::new();
    let mut sub = hub.subscriber();
    sub.subscribe(["set:a"]);
    let mut feeder = Feeder::new(0).with_gap_wait(Duration::from_millis(100));
    let mut c = db.conn().await;
    let mut slow_conn = db.pool.acquire().await.unwrap();
    let mut slow = slow_conn.begin().await.unwrap();
    let late = publish(&mut slow, "set:a").await;
    let newer = publish(&mut c, "set:a").await;
    feeder.tick(&db.pool, &hub).await.unwrap();
    assert_eq!(ids(&mut sub).await, [newer]);
    tokio::time::sleep(Duration::from_millis(150)).await;
    feeder.tick(&db.pool, &hub).await.unwrap();
    assert_eq!(feeder.watermark(), newer, "the gap was waited for");

    slow.commit().await.unwrap();
    // It is looked for once per poll now.
    tokio::time::sleep(POLL + Duration::from_millis(50)).await;
    assert_eq!(feeder.tick(&db.pool, &hub).await.unwrap(), (1, false));
    assert_eq!(ids(&mut sub).await, [late]);
    // Once.
    tokio::time::sleep(POLL + Duration::from_millis(50)).await;
    assert_eq!(feeder.tick(&db.pool, &hub).await.unwrap(), (0, false));
    assert!(ids(&mut sub).await.is_empty());
    drop(c);
    drop(slow_conn);
    db.close().await;
}

/// A start while a transaction is open: its event has an ID below the newest one, and arrives
/// when it commits. The events that were there at the start don't.
#[tokio::test]
async fn an_event_whose_transaction_was_open_at_the_start_is_delivered() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let hub = Hub::new();
    let mut sub = hub.subscriber();
    sub.subscribe(["set:a"]);
    let mut c = db.conn().await;
    let mut slow_conn = db.pool.acquire().await.unwrap();
    publish(&mut c, "set:a").await;
    let mut slow = slow_conn.begin().await.unwrap();
    let late = publish(&mut slow, "set:a").await;
    let newest = publish(&mut c, "set:a").await;
    assert!(late < newest);

    let mut feeder = Feeder::after_newest(&db.pool).await.unwrap();
    assert_eq!(feeder.tick(&db.pool, &hub).await.unwrap(), (0, false));
    assert!(ids(&mut sub).await.is_empty());
    slow.commit().await.unwrap();
    assert_eq!(feeder.tick(&db.pool, &hub).await.unwrap(), (1, false));
    assert_eq!(ids(&mut sub).await, [late]);
    // Once.
    assert_eq!(feeder.tick(&db.pool, &hub).await.unwrap(), (0, false));
    assert!(ids(&mut sub).await.is_empty());
    drop(c);
    drop(slow_conn);
    db.close().await;
}

/// A missing ID with more than a batch of newer events behind it: each is delivered once, and a
/// read says "there is more" only while there is, so the loop comes to rest.
#[tokio::test]
async fn a_gap_before_many_events_neither_stops_nor_repeats_them() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let hub = Hub::new();
    let mut feeder = Feeder::new(0).with_gap_wait(Duration::from_secs(60));
    let mut c = db.conn().await;
    let mut slow_conn = db.pool.acquire().await.unwrap();
    let mut slow = slow_conn.begin().await.unwrap();
    let late = publish(&mut slow, "set:a").await;
    let many = BATCH as usize + 100;
    sqlx::query(
        "INSERT INTO events_outbox (type, topics)
         SELECT 'set.emote_added', ARRAY['set:a'] FROM generate_series(1, $1)",
    )
    .bind(many as i64)
    .execute(&mut *c)
    .await
    .unwrap();
    assert_eq!(
        feeder.tick(&db.pool, &hub).await.unwrap(),
        (BATCH as usize, true)
    );
    assert_eq!(feeder.tick(&db.pool, &hub).await.unwrap(), (100, false));
    assert_eq!(feeder.tick(&db.pool, &hub).await.unwrap(), (0, false));
    assert_eq!(feeder.watermark(), late - 1);
    slow.commit().await.unwrap();
    assert_eq!(feeder.tick(&db.pool, &hub).await.unwrap(), (1, false));
    assert_eq!(feeder.tick(&db.pool, &hub).await.unwrap(), (0, false));
    drop(c);
    drop(slow_conn);
    db.close().await;
}

#[tokio::test]
async fn the_feeder_keeps_retrying_when_the_database_is_down_at_start() {
    // Nothing listens on port 1, so every connection attempt fails at once.
    let pool = sqlx::postgres::PgPoolOptions::new()
        .acquire_timeout(Duration::from_millis(100))
        .connect_lazy("postgres://nobody@127.0.0.1:1/none")
        .unwrap();
    let (stop_tx, mut stop_rx) = tokio::sync::watch::channel(false);
    let run = tokio::spawn(cyex_tv_hub::feeder::run(pool, Hub::new(), async move {
        let _ = stop_rx.wait_for(|stopping| *stopping).await;
    }));
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(!run.is_finished(), "the feeder gave up instead of retrying");
    stop_tx.send(true).unwrap();
    let ended = tokio::time::timeout(Duration::from_secs(2), run).await;
    assert!(
        matches!(ended, Ok(Ok(Ok(())))),
        "the feeder didn't stop cleanly"
    );
}
