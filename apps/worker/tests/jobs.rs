//! The job queue and the worker loop against a real Postgres. Runs when
//! `CYEX_TV_TEST_DATABASE_URL` is set (CI sets it), skips otherwise.

use std::collections::HashSet;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use cyex_tv_db::testing::TestDb;
use cyex_tv_db::{ids, jobs};
use cyex_tv_worker::{Ctx, Handlers, JobError, Limits, Outcome, run_one};
use serde_json::json;
use sqlx::postgres::PgListener;

fn limits() -> Limits {
    Limits {
        lease: Duration::from_secs(60),
        timeout: Duration::from_millis(500),
        poll: Duration::from_millis(50),
    }
}

async fn enqueue(db: &TestDb, kind: &str, max_attempts: i32) -> i64 {
    let mut conn = db.conn().await;
    jobs::enqueue(&mut conn, kind, &json!({ "n": 1 }), max_attempts)
        .await
        .unwrap()
}

async fn job(db: &TestDb, id: i64) -> jobs::Job {
    let mut conn = db.conn().await;
    jobs::get(&mut conn, id).await.unwrap().unwrap()
}

/// Makes a retried job due now, instead of after its backoff.
async fn make_due(db: &TestDb, id: i64) {
    let mut conn = db.conn().await;
    sqlx::query("UPDATE jobs SET run_after = now() WHERE id = $1")
        .bind(id)
        .execute(&mut *conn)
        .await
        .unwrap();
}

#[tokio::test]
async fn jobs_run_retry_and_fail() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let ctx = Ctx {
        db: db.pool.clone(),
        store: None,
        purge: None,
        polar: None,
        stripe: None,
    };
    let calls = Arc::new(AtomicU32::new(0));
    let seen = calls.clone();
    let handlers = Handlers::default()
        .on("ok", |_, job| async move {
            assert_eq!(job.payload["n"], 1);
            Ok(())
        })
        .on("flaky", move |_, _| {
            let calls = seen.clone();
            async move {
                // Fails twice, then works.
                if calls.fetch_add(1, Ordering::SeqCst) < 2 {
                    Err(JobError::Retry("busy".into()))
                } else {
                    Ok(())
                }
            }
        })
        .on("broken", |_, _| async {
            Err(JobError::Permanent("corrupt file".into()))
        })
        .on("slow", |_, _| async {
            tokio::time::sleep(Duration::from_secs(5)).await;
            Ok(())
        });

    assert_eq!(run_one(&ctx, &handlers, limits()).await.unwrap(), None);

    let ok = enqueue(&db, "ok", 5).await;
    assert_eq!(
        run_one(&ctx, &handlers, limits()).await.unwrap(),
        Some((ok, Outcome::Done))
    );
    assert_eq!(job(&db, ok).await.state, "done");

    let flaky = enqueue(&db, "flaky", 5).await;
    assert_eq!(
        run_one(&ctx, &handlers, limits()).await.unwrap(),
        Some((flaky, Outcome::Retrying))
    );
    let j = job(&db, flaky).await;
    assert_eq!((j.state.as_str(), j.attempts), ("queued", 1));
    assert_eq!(j.last_error.as_deref(), Some("busy"));
    // Not due yet: the backoff holds it back.
    assert!(j.run_after > chrono::Utc::now());
    assert_eq!(run_one(&ctx, &handlers, limits()).await.unwrap(), None);
    make_due(&db, flaky).await;
    assert_eq!(
        run_one(&ctx, &handlers, limits()).await.unwrap(),
        Some((flaky, Outcome::Retrying))
    );
    make_due(&db, flaky).await;
    assert_eq!(
        run_one(&ctx, &handlers, limits()).await.unwrap(),
        Some((flaky, Outcome::Done))
    );
    assert_eq!(job(&db, flaky).await.attempts, 3);

    let broken = enqueue(&db, "broken", 5).await;
    assert_eq!(
        run_one(&ctx, &handlers, limits()).await.unwrap(),
        Some((broken, Outcome::Failed))
    );
    let j = job(&db, broken).await;
    assert_eq!((j.state.as_str(), j.attempts), ("failed", 1));

    // Too slow: the time limit ends the attempt, and the last attempt fails the job.
    let slow = enqueue(&db, "slow", 1).await;
    assert_eq!(
        run_one(&ctx, &handlers, limits()).await.unwrap(),
        Some((slow, Outcome::Failed))
    );
    assert!(
        job(&db, slow)
            .await
            .last_error
            .unwrap()
            .contains("timed out")
    );

    // Kinds nobody handles stay queued.
    let other = enqueue(&db, "someone.else", 5).await;
    assert_eq!(run_one(&ctx, &handlers, limits()).await.unwrap(), None);
    assert_eq!(job(&db, other).await.state, "queued");
    db.close().await;
}

#[tokio::test]
async fn transcodes_go_last_and_stop_after_a_second_timeout() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let ctx = Ctx {
        db: db.pool.clone(),
        store: None,
        purge: None,
        polar: None,
        stripe: None,
    };
    // Emotes, and the pictures of accounts and cosmetics.
    for kind in ["emote.transcode", "avatar.transcode", "cosmetic.transcode"] {
        let handlers = Handlers::default()
            .on(kind, |_, _| async {
                tokio::time::sleep(Duration::from_secs(60)).await;
                Ok(())
            })
            .on("files.delete", |_, _| async { Ok(()) });
        // Queued first, still behind a takedown.
        let picture = enqueue(&db, kind, 5).await;
        let takedown = enqueue(&db, "files.delete", 5).await;
        assert_eq!(
            run_one(&ctx, &handlers, limits()).await.unwrap(),
            Some((takedown, Outcome::Done)),
            "{kind}"
        );
        assert_eq!(
            run_one(&ctx, &handlers, limits()).await.unwrap(),
            Some((picture, Outcome::Retrying)),
            "{kind}"
        );
        make_due(&db, picture).await;
        assert_eq!(
            run_one(&ctx, &handlers, limits()).await.unwrap(),
            Some((picture, Outcome::Failed)),
            "{kind}"
        );
    }
    db.close().await;
}

/// The jobs of `kinds` in the order they are claimed, by what their payload's `n` says.
async fn claimed(db: &TestDb, kinds: &[&str]) -> Vec<String> {
    let kinds: Vec<String> = kinds.iter().map(|&k| k.to_owned()).collect();
    let mut conn = db.conn().await;
    let mut order = Vec::new();
    while let Some(job) = jobs::claim(&mut conn, &kinds, chrono::Duration::seconds(60))
        .await
        .unwrap()
    {
        order.push(job.payload["n"].as_str().unwrap().to_owned());
    }
    order
}

#[tokio::test]
async fn a_persons_picture_goes_before_emotes_and_what_nobody_waits_for_last() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let kinds = [
        "files.delete",
        "avatar.transcode",
        "cosmetic.transcode",
        "emote.transcode",
        "emotes.avif_backfill",
    ];
    let mut conn = db.conn().await;
    // Queued the other way round, the emotes being made again first of all.
    for kind in ["emote.transcode"].iter().chain(kinds.iter().rev()) {
        jobs::enqueue(&mut conn, kind, &json!({ "n": kind }), 5)
            .await
            .unwrap();
    }
    let mine = json!({ "n": "an upload" });
    jobs::enqueue_turn(&mut conn, "emote.transcode", &mine, 5, ids::new_id())
        .await
        .unwrap();
    drop(conn);
    assert_eq!(
        claimed(&db, &kinds).await,
        [
            "files.delete",
            "avatar.transcode",
            "cosmetic.transcode",
            "an upload",
            "emote.transcode",
            "emotes.avif_backfill",
            "emote.transcode",
        ]
    );
    db.close().await;
}

/// An import of many holds up nobody else's upload.
#[tokio::test]
async fn accounts_take_turns_with_their_emotes() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let kind = "emote.transcode";
    let accounts: Vec<_> = (0..3).map(|_| ids::new_id()).collect();
    let queue = async |account: usize, names: &[&str]| {
        let mut conn = db.conn().await;
        for name in names {
            let payload = json!({ "n": name });
            jobs::enqueue_turn(&mut conn, kind, &payload, 5, accounts[account])
                .await
                .unwrap();
        }
    };
    queue(0, &["a1", "a2", "a3", "a4"]).await;
    // The first is being made when the others come.
    let mut conn = db.conn().await;
    let first = jobs::claim(&mut conn, &[kind.to_owned()], chrono::Duration::seconds(60))
        .await
        .unwrap()
        .unwrap();
    drop(conn);
    assert_eq!(first.payload["n"], "a1");
    queue(1, &["b1"]).await;
    queue(2, &["c1", "c2"]).await;
    // One more of the first account goes to the end of its line.
    queue(0, &["a5"]).await;
    assert_eq!(
        claimed(&db, &[kind]).await,
        ["b1", "c1", "a2", "c2", "a3", "a4", "a5"]
    );
    db.close().await;
}

/// What must go is tried again even after a job gave up on it, and wrong redeem codes are
/// forgotten with their window.
#[tokio::test]
async fn clean_up_queues_failed_removals_again_and_forgets_wrong_codes() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let mut conn = db.conn().await;
    // An account with a picture and an offline screen: erasing it queues both deletions.
    let account = cyex_tv_db::accounts::sign_in(
        &mut conn,
        cyex_tv_db::accounts::Profile {
            platform: cyex_tv_shared::model::Platform::Twitch,
            platform_user_id: "31",
            login: "gone",
            display_name: "gone",
            avatar: None,
        },
    )
    .await
    .unwrap()
    .account
    .id;
    cyex_tv_db::avatars::insert(
        &mut conn,
        account,
        &cyex_tv_db::avatars::NewAvatar {
            sha256: &[1u8; 32],
            mime: "image/png",
            width: 128,
            height: 128,
            frame_count: 1,
            animated: false,
        },
    )
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO offline_screens (id, account_id, state, declared_bytes, declared_mime,
                                      sha256, width, height, expires_at)
         VALUES ($1, $2, 'ready', 3, 'video/mp4', $3, 1280, 720, now())",
    )
    .bind(ids::new_id())
    .bind(account)
    .bind(&[2u8; 32][..])
    .execute(&mut *conn)
    .await
    .unwrap();
    let mut tx = db.pool.begin().await.unwrap();
    cyex_tv_db::privacy::erase_account(&mut tx, account)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    // A conversion that failed queues its own.
    cyex_tv_db::offline_screen_jobs::queue_delete(&mut conn, &[3u8; 32])
        .await
        .unwrap();
    let erasure: Vec<(String, i32)> = sqlx::query_as(
        "SELECT kind, max_attempts FROM jobs
          WHERE kind IN ('avatar.delete', 'offline_screen.delete') ORDER BY id",
    )
    .fetch_all(&mut *conn)
    .await
    .unwrap();
    assert_eq!(
        erasure,
        [
            ("avatar.delete".to_owned(), jobs::REMOVAL_ATTEMPTS),
            ("offline_screen.delete".to_owned(), jobs::REMOVAL_ATTEMPTS),
            ("offline_screen.delete".to_owned(), jobs::REMOVAL_ATTEMPTS),
        ]
    );
    drop(conn);
    let files = enqueue(&db, "files.delete", 1).await;
    let upload = enqueue(&db, "offline_screen.forget_upload", 1).await;
    let other = enqueue(&db, "ok", 1).await;
    let mut conn = db.conn().await;
    let mut removals: Vec<i64> = sqlx::query_scalar(
        "SELECT id FROM jobs WHERE kind IN ('avatar.delete', 'offline_screen.delete')",
    )
    .fetch_all(&mut *conn)
    .await
    .unwrap();
    removals.extend([files, upload]);
    sqlx::query("UPDATE jobs SET state = 'failed', attempts = max_attempts, last_error = 'gone'")
        .execute(&mut *conn)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO redeem_failures (key, failures, window_start) VALUES
            ('ip:203.0.113.1', 3, now() - interval '2 hours'),
            ('ip:203.0.113.2', 3, now())",
    )
    .execute(&mut *conn)
    .await
    .unwrap();
    drop(conn);

    cyex_tv_worker::clean_up(&db.pool).await.unwrap();
    assert_eq!(removals.len(), 5);
    for id in &removals {
        let job = job(&db, *id).await;
        assert_eq!((job.state.as_str(), job.attempts), ("queued", 0), "{job:?}");
    }
    assert_eq!(job(&db, other).await.state, "failed");
    let mut conn = db.conn().await;
    let kept: Vec<String> = sqlx::query_scalar("SELECT key FROM redeem_failures")
        .fetch_all(&mut *conn)
        .await
        .unwrap();
    assert_eq!(kept, ["ip:203.0.113.2"]);
    drop(conn);
    db.close().await;
}

#[tokio::test]
async fn a_dead_workers_job_runs_again_after_its_lease() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let id = enqueue(&db, "ok", 5).await;
    let mut conn = db.conn().await;
    // A worker claims it and dies.
    let claimed = jobs::claim(&mut conn, &["ok".to_owned()], chrono::Duration::seconds(60))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(claimed.id, id);
    assert!(
        jobs::claim(&mut conn, &["ok".to_owned()], chrono::Duration::seconds(60))
            .await
            .unwrap()
            .is_none()
    );
    sqlx::query("UPDATE jobs SET locked_until = now() - interval '1 second' WHERE id = $1")
        .bind(id)
        .execute(&mut *conn)
        .await
        .unwrap();
    let again = jobs::claim(&mut conn, &["ok".to_owned()], chrono::Duration::seconds(60))
        .await
        .unwrap()
        .unwrap();
    assert_eq!((again.id, again.attempts), (id, 2));
    drop(conn);
    db.close().await;
}

#[tokio::test]
async fn an_expired_job_at_max_attempts_is_swept_not_claimed() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let id = enqueue(&db, "ok", 1).await;
    let mut conn = db.conn().await;
    let kinds = ["ok".to_owned()];
    jobs::claim(&mut conn, &kinds, chrono::Duration::seconds(60))
        .await
        .unwrap()
        .unwrap();
    sqlx::query("UPDATE jobs SET locked_until = now() - interval '1 second' WHERE id = $1")
        .bind(id)
        .execute(&mut *conn)
        .await
        .unwrap();
    // The worker died on its last attempt: the job is never claimed again.
    assert!(
        jobs::claim(&mut conn, &kinds, chrono::Duration::seconds(60))
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(job(&db, id).await.attempts, 1);
    // A job still leased is left alone.
    let live = enqueue(&db, "ok", 1).await;
    jobs::claim(&mut conn, &kinds, chrono::Duration::seconds(60))
        .await
        .unwrap()
        .unwrap();
    drop(conn);
    assert_eq!(cyex_tv_worker::sweep_exhausted(&db.pool).await.unwrap(), 1);
    let j = job(&db, id).await;
    assert_eq!(j.state, "failed");
    assert_eq!(
        j.last_error.as_deref(),
        Some("lease expired after last attempt")
    );
    assert_eq!(job(&db, live).await.state, "running");
    assert_eq!(cyex_tv_worker::sweep_exhausted(&db.pool).await.unwrap(), 0);
    db.close().await;
}

#[tokio::test]
async fn parallel_workers_never_share_a_job() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    for _ in 0..40 {
        enqueue(&db, "count", 5).await;
    }
    let ran = Arc::new(Mutex::new(Vec::new()));
    let seen = ran.clone();
    let handlers = Handlers::default().on("count", move |_, job| {
        let ran = seen.clone();
        async move {
            ran.lock().unwrap().push(job.id);
            Ok(())
        }
    });
    let ctx = Ctx {
        db: db.pool.clone(),
        store: None,
        purge: None,
        polar: None,
        stripe: None,
    };
    let mut workers = Vec::new();
    for _ in 0..6 {
        let ctx = ctx.clone();
        let handlers = handlers.clone();
        workers.push(tokio::spawn(async move {
            while run_one(&ctx, &handlers, limits()).await.unwrap().is_some() {}
        }));
    }
    for w in workers {
        w.await.unwrap();
    }
    let ran = ran.lock().unwrap().clone();
    assert_eq!(ran.len(), 40);
    assert_eq!(ran.iter().collect::<HashSet<_>>().len(), 40);
    db.close().await;
}

#[tokio::test]
async fn new_jobs_notify_and_the_loop_runs_them() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let mut listener = PgListener::connect_with(&db.pool).await.unwrap();
    listener.listen(jobs::NOTIFY_CHANNEL).await.unwrap();
    enqueue(&db, "ok", 5).await;
    let note = tokio::time::timeout(Duration::from_secs(5), listener.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(note.payload(), "ok");
    drop(listener);

    // The whole loop: it picks the job up and stops on shutdown.
    let (tx, rx) = tokio::sync::oneshot::channel::<()>();
    let done = Arc::new(AtomicU32::new(0));
    let seen = done.clone();
    let handlers = Handlers::default().on("ok", move |_, _| {
        let done = seen.clone();
        async move {
            done.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
    });
    let ctx = Ctx {
        db: db.pool.clone(),
        store: None,
        purge: None,
        polar: None,
        stripe: None,
    };
    let worker = tokio::spawn(cyex_tv_worker::run(
        ctx,
        handlers,
        limits(),
        Duration::from_secs(3600),
        async {
            rx.await.ok();
        },
    ));
    for _ in 0..100 {
        if done.load(Ordering::SeqCst) == 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(done.load(Ordering::SeqCst), 1);
    enqueue(&db, "ok", 5).await;
    for _ in 0..100 {
        if done.load(Ordering::SeqCst) == 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(done.load(Ordering::SeqCst), 2);
    tx.send(()).unwrap();
    worker.await.unwrap().unwrap();
    db.close().await;
}

/// A job that takes long doesn't hold the clean-up up.
#[tokio::test]
async fn the_clean_up_runs_beside_a_slow_job() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let begun = Arc::new(AtomicU32::new(0));
    let seen = begun.clone();
    let handlers = Handlers::default().on("slow", move |_, _| {
        let begun = seen.clone();
        async move {
            begun.fetch_add(1, Ordering::SeqCst);
            tokio::time::sleep(Duration::from_secs(60)).await;
            Ok(())
        }
    });
    enqueue(&db, "slow", 5).await;
    let ctx = Ctx {
        db: db.pool.clone(),
        store: None,
        purge: None,
        polar: None,
        stripe: None,
    };
    let patient = Limits {
        timeout: Duration::from_secs(60),
        ..limits()
    };
    let every = Duration::from_millis(100);
    let worker = tokio::spawn(cyex_tv_worker::run(
        ctx,
        handlers,
        patient,
        every,
        std::future::pending(),
    ));
    for _ in 0..200 {
        if begun.load(Ordering::SeqCst) == 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(begun.load(Ordering::SeqCst), 1);

    let mut conn = db.conn().await;
    sqlx::query(
        "INSERT INTO redeem_failures (key, failures, window_start)
         VALUES ('ip:203.0.113.1', 3, now() - interval '2 hours')",
    )
    .execute(&mut *conn)
    .await
    .unwrap();
    let mut left = 1;
    for _ in 0..200 {
        left = sqlx::query_scalar::<_, i64>("SELECT count(*) FROM redeem_failures")
            .fetch_one(&mut *conn)
            .await
            .unwrap();
        if left == 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(left, 0);
    drop(conn);
    worker.abort();
    let _ = worker.await;
    db.close().await;
}

#[tokio::test]
async fn clean_up_removes_what_expired() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let mut conn = db.conn().await;
    let account = cyex_tv_db::accounts::sign_in(
        &mut conn,
        cyex_tv_db::accounts::Profile {
            platform: cyex_tv_shared::model::Platform::Twitch,
            platform_user_id: "1",
            login: "a",
            display_name: "a",
            avatar: None,
        },
    )
    .await
    .unwrap()
    .account;
    for (hash, ttl) in [
        ([1u8; 32], chrono::Duration::days(1)),
        ([2u8; 32], chrono::Duration::days(1)),
    ] {
        cyex_tv_db::sessions::create(
            &mut conn,
            &hash,
            account.id,
            cyex_tv_db::sessions::SessionKind::Site,
            ttl,
        )
        .await
        .unwrap();
    }
    sqlx::query("UPDATE sessions SET created_at = now() - interval '2 days', last_seen_at = now() - interval '2 days', expires_at = now() - interval '1 second' WHERE id_hash = $1")
        .bind(&[1u8; 32][..])
        .execute(&mut *conn)
        .await
        .unwrap();
    let done = jobs::enqueue(&mut conn, "ok", &json!({}), 1).await.unwrap();
    jobs::complete(&mut conn, done).await.unwrap();
    sqlx::query("UPDATE jobs SET updated_at = now() - interval '8 days' WHERE id = $1")
        .bind(done)
        .execute(&mut *conn)
        .await
        .unwrap();
    let recent = jobs::enqueue(&mut conn, "ok", &json!({}), 1).await.unwrap();
    jobs::complete(&mut conn, recent).await.unwrap();
    // Addresses not seen for 90 days, and IP restrictions over for as long (ADR 0097).
    sqlx::query(
        "INSERT INTO account_seen (account_id, kind, value, last_seen_at) VALUES
            ($1, 'ip', '203.0.113.1', now() - interval '91 days'),
            ($1, 'ip', '203.0.113.2', now() - interval '89 days')",
    )
    .bind(account.id)
    .execute(&mut *conn)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO ip_restrictions (id, network, kind, reason, created_at, ends_at, lifted_at) VALUES
            (gen_random_uuid(), 'ended', 'uploads', 'x', now() - interval '200 days', now() - interval '91 days', NULL),
            (gen_random_uuid(), 'lifted', 'uploads', 'x', now() - interval '200 days', NULL, now() - interval '91 days'),
            (gen_random_uuid(), 'recent', 'uploads', 'x', now() - interval '200 days', NULL, now() - interval '1 day'),
            (gen_random_uuid(), 'for good', 'uploads', 'x', now() - interval '200 days', NULL, NULL)",
    )
    .execute(&mut *conn)
    .await
    .unwrap();
    // Counts of a developer app older than 90 days (ADR 0100).
    sqlx::query(
        "WITH app AS (INSERT INTO developer_apps (id, client_id, owner_id, name, scopes, device_sign_in)
                      VALUES (gen_random_uuid(), 'cyex_app_aaaaaaaaaaaaaaaaaaaa', $1, 'An app', '{sets.emotes}', true) RETURNING id)
         INSERT INTO developer_app_usage (app_id, day, metric, count)
         SELECT app.id, (now() AT TIME ZONE 'utc')::date - ago, 'requests', ago
           FROM app, unnest(ARRAY[92, 5]) AS ago",
    )
    .bind(account.id)
    .execute(&mut *conn)
    .await
    .unwrap();
    drop(conn);

    cyex_tv_worker::clean_up(&db.pool).await.unwrap();
    let mut conn = db.conn().await;
    let counts: Vec<i64> = sqlx::query_scalar("SELECT count FROM developer_app_usage")
        .fetch_all(&mut *conn)
        .await
        .unwrap();
    assert_eq!(counts, [5]);
    let sessions: i64 = sqlx::query_scalar("SELECT count(*) FROM sessions")
        .fetch_one(&mut *conn)
        .await
        .unwrap();
    assert_eq!(sessions, 1);
    assert!(jobs::get(&mut conn, done).await.unwrap().is_none());
    assert!(jobs::get(&mut conn, recent).await.unwrap().is_some());
    let kept: Vec<String> = sqlx::query_scalar(
        "SELECT value FROM account_seen UNION ALL SELECT network FROM ip_restrictions ORDER BY 1",
    )
    .fetch_all(&mut *conn)
    .await
    .unwrap();
    assert_eq!(kept, ["203.0.113.2", "for good", "recent"]);
    drop(conn);
    db.close().await;
}

#[tokio::test]
async fn outcomes_and_the_queue_are_measured() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let ctx = Ctx {
        db: db.pool.clone(),
        store: None,
        purge: None,
        polar: None,
        stripe: None,
    };
    let registry = cyex_tv_shared::metrics::Registry::new();
    let handlers = Handlers::default()
        .on("ok", |_, _| async { Ok(()) })
        .on("broken", |_, _| async {
            Err(JobError::Permanent("corrupt file".into()))
        })
        .with_metrics(registry.clone());

    enqueue(&db, "ok", 5).await;
    enqueue(&db, "broken", 5).await;
    enqueue(&db, "ok", 5).await;
    // Due, but no handler here: it stays queued and shows as due.
    enqueue(&db, "elsewhere", 5).await;
    let before = cyex_tv_worker::queue_metrics(&db.pool).await;
    assert!(before.contains("cyex_tv_metrics_db_up 1\n"), "{before}");
    assert!(
        before.contains(r#"cyex_tv_jobs{kind="ok",state="due"} 2"#),
        "{before}"
    );

    while run_one(&ctx, &handlers, limits()).await.unwrap().is_some() {}

    let text = registry.render();
    assert!(
        text.contains(r#"cyex_tv_jobs_finished_total{kind="ok",outcome="done"} 2"#),
        "{text}"
    );
    assert!(
        text.contains(r#"cyex_tv_jobs_finished_total{kind="broken",outcome="failed"} 1"#),
        "{text}"
    );
    assert!(
        text.contains(r#"cyex_tv_job_duration_seconds_count{kind="ok",outcome="done"} 2"#),
        "{text}"
    );

    let after = cyex_tv_worker::queue_metrics(&db.pool).await;
    assert!(
        !after.contains(r#"kind="ok""#),
        "done jobs aren't counted: {after}"
    );
    assert!(
        after.contains(r#"cyex_tv_jobs{kind="broken",state="failed"} 1"#),
        "{after}"
    );
    assert!(
        after.contains(r#"cyex_tv_jobs{kind="elsewhere",state="due"} 1"#),
        "{after}"
    );
    db.close().await;
}

#[tokio::test]
async fn clean_up_expires_old_pending_orders_and_old_payment_events() {
    use cyex_tv_db::shop;
    let Some(db) = TestDb::new().await else {
        return;
    };
    let mut conn = db.conn().await;
    let buyer = cyex_tv_db::accounts::sign_in(
        &mut conn,
        cyex_tv_db::accounts::Profile {
            platform: cyex_tv_shared::model::Platform::Twitch,
            platform_user_id: "7",
            login: "buyer",
            display_name: "buyer",
            avatar: None,
        },
    )
    .await
    .unwrap()
    .account;
    let fields = shop::ItemFields {
        name: "Pack",
        description: "",
        price_cents: 100,
        currency: "EUR",
        polar_product_id: None,
        active_from: None,
        active_to: None,
        stock_limit: None,
        visible: true,
        sort_order: Some(0),
        subscription_days: None,
    };
    let item = shop::create_item(&mut conn, &fields, &[], None)
        .await
        .unwrap();
    let mut other = fields.clone();
    other.name = "Other";
    let item2 = shop::create_item(&mut conn, &other, &[], None)
        .await
        .unwrap();
    let old = shop::create_order(&mut conn, buyer.id, buyer.id, &item, &[])
        .await
        .unwrap();
    let fresh = shop::create_order_with(&mut conn, buyer.id, buyer.id, &item2, &[], "stripe")
        .await
        .unwrap();
    sqlx::query("UPDATE shop_orders SET created_at = now() - interval '25 hours' WHERE id = $1")
        .bind(old.id)
        .execute(&mut *conn)
        .await
        .unwrap();
    for (id, age) in [
        ("polar:evt_old", "91 days"),
        ("stripe:evt_old", "91 days"),
        ("polar:evt_new", "1 day"),
        ("stripe:evt_new", "1 day"),
    ] {
        assert!(
            shop::record_event(&mut conn, id, "order.paid")
                .await
                .unwrap()
        );
        sqlx::query(&format!(
            "UPDATE payment_events SET received_at = now() - interval '{age}' WHERE event_id = $1"
        ))
        .bind(id)
        .execute(&mut *conn)
        .await
        .unwrap();
    }
    drop(conn);

    cyex_tv_worker::clean_up(&db.pool).await.unwrap();
    let mut conn = db.conn().await;
    let old = shop::get_order(&mut conn, old.id).await.unwrap().unwrap();
    assert_eq!(
        (old.status.as_str(), old.failed_reason.as_deref()),
        ("failed", Some("expired"))
    );
    // An expired order still takes a late payment.
    assert!(old.takes_payment());
    let fresh = shop::get_order(&mut conn, fresh.id).await.unwrap().unwrap();
    assert_eq!(fresh.status, "pending");
    let audited: i64 =
        sqlx::query_scalar("SELECT count(*) FROM audit_log WHERE action = 'shop.order_expired'")
            .fetch_one(&mut *conn)
            .await
            .unwrap();
    assert_eq!(audited, 1);
    let events: Vec<String> =
        sqlx::query_scalar("SELECT event_id FROM payment_events ORDER BY event_id")
            .fetch_all(&mut *conn)
            .await
            .unwrap();
    assert_eq!(events, ["polar:evt_new", "stripe:evt_new"]);
    drop(conn);
    db.close().await;
}

/// A buyer and a priced item, for the shop tests below.
async fn shop_buyer_and_item(
    conn: &mut sqlx::PgConnection,
    twitch_id: &str,
) -> (uuid::Uuid, cyex_tv_db::shop::ItemRow) {
    use cyex_tv_db::shop;
    let login = format!("buyer{twitch_id}");
    let buyer = cyex_tv_db::accounts::sign_in(
        conn,
        cyex_tv_db::accounts::Profile {
            platform: cyex_tv_shared::model::Platform::Twitch,
            platform_user_id: twitch_id,
            login: &login,
            display_name: &login,
            avatar: None,
        },
    )
    .await
    .unwrap()
    .account;
    let fields = shop::ItemFields {
        name: "Pack",
        description: "",
        price_cents: 100,
        currency: "EUR",
        polar_product_id: None,
        active_from: None,
        active_to: None,
        stock_limit: None,
        visible: true,
        sort_order: Some(0),
        subscription_days: None,
    };
    let item = shop::create_item(conn, &fields, &[], None).await.unwrap();
    (buyer.id, item)
}

#[tokio::test]
async fn clean_up_puts_stuck_refund_requests_back_to_paid() {
    use cyex_tv_db::shop;
    let Some(db) = TestDb::new().await else {
        return;
    };
    let mut conn = db.conn().await;
    let (buyer, item) = shop_buyer_and_item(&mut conn, "21").await;
    let stuck = shop::create_order(&mut conn, buyer, buyer, &item, &[])
        .await
        .unwrap();
    sqlx::query("UPDATE shop_orders SET status = 'failed' WHERE id = $1")
        .bind(stuck.id)
        .execute(&mut *conn)
        .await
        .unwrap();
    let recent = shop::create_order(&mut conn, buyer, buyer, &item, &[])
        .await
        .unwrap();
    for (id, age) in [(stuck.id, "61 minutes"), (recent.id, "5 minutes")] {
        sqlx::query(&format!(
            "UPDATE shop_orders SET status = 'refund_requested', paid_at = now(),
                    refund_reason = 'asked', refund_requested_at = now() - interval '{age}'
              WHERE id = $1"
        ))
        .bind(id)
        .execute(&mut *conn)
        .await
        .unwrap();
    }
    drop(conn);

    cyex_tv_worker::clean_up(&db.pool).await.unwrap();
    let mut conn = db.conn().await;
    let stuck = shop::get_order(&mut conn, stuck.id).await.unwrap().unwrap();
    assert_eq!(stuck.status, "paid");
    assert_eq!(stuck.refund_requested_at, None);
    let recent = shop::get_order(&mut conn, recent.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(recent.status, "refund_requested");
    let audited: Vec<String> = sqlx::query_scalar(
        "SELECT target_id FROM audit_log WHERE action = 'shop.refund_request_reverted'",
    )
    .fetch_all(&mut *conn)
    .await
    .unwrap();
    assert_eq!(audited, [cyex_tv_db::ids::to_text(stuck.id)]);
    drop(conn);
    db.close().await;
}

/// How an old checkout ended at the provider is marked once, and only one that ended takes no
/// late payment.
#[tokio::test]
async fn an_old_checkout_is_marked_ended_or_not_once() {
    use cyex_tv_db::shop;
    let Some(db) = TestDb::new().await else {
        return;
    };
    let mut conn = db.conn().await;
    let (buyer, item) = shop_buyer_and_item(&mut conn, "22").await;
    let mut orders = Vec::new();
    for reason in ["expired", "replaced"] {
        let o = shop::create_order_with(&mut conn, buyer, buyer, &item, &[], "stripe")
            .await
            .unwrap();
        // A pending order's checkout is not marked as ended.
        assert!(!shop::mark_canceled(&mut conn, o.id).await.unwrap());
        sqlx::query("UPDATE shop_orders SET status = 'failed', failed_reason = $2 WHERE id = $1")
            .bind(o.id)
            .bind(reason)
            .execute(&mut *conn)
            .await
            .unwrap();
        orders.push(o.id);
    }

    assert!(shop::mark_canceled(&mut conn, orders[0]).await.unwrap());
    assert!(!shop::mark_canceled(&mut conn, orders[0]).await.unwrap());
    assert!(
        !shop::mark_cancel_failed(&mut conn, orders[0])
            .await
            .unwrap()
    );
    let ended = shop::get_order(&mut conn, orders[0])
        .await
        .unwrap()
        .unwrap();
    assert!(ended.provider_canceled_at.is_some());
    assert_eq!(ended.cancel_failed_at, None);
    assert!(
        !ended.takes_payment(),
        "a cancelled checkout takes no payment"
    );

    assert!(
        shop::mark_cancel_failed(&mut conn, orders[1])
            .await
            .unwrap()
    );
    assert!(
        !shop::mark_cancel_failed(&mut conn, orders[1])
            .await
            .unwrap()
    );
    let open = shop::get_order(&mut conn, orders[1])
        .await
        .unwrap()
        .unwrap();
    assert!(open.cancel_failed_at.is_some());
    assert_eq!(open.provider_canceled_at, None);
    assert!(
        open.takes_payment(),
        "a cancel that failed still takes the payment"
    );
    drop(conn);
    db.close().await;
}
