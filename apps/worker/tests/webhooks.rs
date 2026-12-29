//! `webhook.deliver` (ADR 0034) against a real Postgres and a local receiver: the outbox trigger
//! makes deliveries for the events a webhook asks for, the worker signs and sends them, retries
//! failures, and turns a webhook off after 5 deliveries in a row fail for good. Runs when
//! `CYEX_TV_TEST_DATABASE_URL` is set (CI sets it), skips otherwise.

use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::routing::post;
use cyex_tv_db::accounts::{self, Profile};
use cyex_tv_db::outbox::{self, NewEvent};
use cyex_tv_db::testing::TestDb;
use cyex_tv_db::{channels, editors, jobs, notifications, webhooks};
use cyex_tv_shared::model::{EventType, Platform};
use cyex_tv_shared::webhooks::verify;
use cyex_tv_worker::webhooks::{Policy, deliver_with};
use cyex_tv_worker::{Ctx, JobError};
use serde_json::{Value, json};
use uuid::Uuid;

const SECRET: &str = "cyexhook_test_not_a_real_secret_0001";

#[derive(Default)]
struct Seen {
    calls: Vec<(HeaderMap, Bytes)>,
    status: u16,
}

type Shared = Arc<Mutex<Seen>>;

async fn receiver(seen: Shared) -> u16 {
    let app = Router::new()
        .route(
            "/hook",
            post(
                |State(s): State<Shared>, headers: HeaderMap, body: Bytes| async move {
                    let mut s = s.lock().unwrap();
                    s.calls.push((headers, body));
                    StatusCode::from_u16(s.status).unwrap()
                },
            ),
        )
        .route(
            "/moved",
            post(|| async { (StatusCode::FOUND, [("location", "http://169.254.169.254/")]) }),
        )
        .with_state(seen);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    port
}

struct World {
    db: TestDb,
    ctx: Ctx,
    owner: Uuid,
    hook: Uuid,
    topic: String,
}

async fn world(port: u16, path: &str) -> Option<World> {
    let db = TestDb::new().await?;
    let _ = rustls::crypto::ring::default_provider().install_default();
    let mut conn = db.conn().await;
    let owner = accounts::sign_in(
        &mut conn,
        Profile {
            platform: Platform::Twitch,
            platform_user_id: "4242",
            login: "streamer",
            display_name: "Streamer",
            avatar: None,
        },
    )
    .await
    .unwrap()
    .account
    .id;
    let ch = channels::upsert(&mut conn, owner, Platform::Twitch, "4242", "streamer")
        .await
        .unwrap();
    let topic = outbox::channel_topic(Platform::Twitch, "4242");
    let hook = webhooks::create(
        &mut conn,
        ch.id,
        &topic,
        &format!("https://127.0.0.1:{port}{path}"),
        &["set.emote_added".to_owned()],
        SECRET,
        owner,
        5,
    )
    .await
    .unwrap()
    .unwrap();
    drop(conn);
    let ctx = Ctx {
        db: db.pool.clone(),
        store: None,
        purge: None,
        polar: None,
        stripe: None,
    };
    Some(World {
        db,
        ctx,
        owner,
        hook: hook.id,
        topic,
    })
}

impl World {
    async fn publish(&self, event_type: EventType, topic: &str) -> i64 {
        let mut conn = self.db.conn().await;
        outbox::publish(
            &mut conn,
            &NewEvent {
                event_type,
                topics: vec![topic.to_owned()],
                set_id: None,
                payload: json!({ "emote_id": "1", "name": "KEKW" }),
            },
        )
        .await
        .unwrap()
    }

    /// The queued `webhook.deliver` jobs, oldest first.
    async fn jobs(&self) -> Vec<jobs::Job> {
        let mut conn = self.db.conn().await;
        let ids: Vec<i64> = sqlx::query_scalar(
            "SELECT id FROM jobs WHERE kind = 'webhook.deliver' AND state = 'queued' ORDER BY id",
        )
        .fetch_all(&mut *conn)
        .await
        .unwrap();
        let mut out = Vec::new();
        for id in ids {
            out.push(jobs::get(&mut conn, id).await.unwrap().unwrap());
        }
        out
    }

    async fn deliveries(&self) -> Vec<webhooks::Delivery> {
        let mut conn = self.db.conn().await;
        webhooks::deliveries(&mut conn, self.hook, 100)
            .await
            .unwrap()
    }

    async fn webhook(&self) -> webhooks::Webhook {
        let mut conn = self.db.conn().await;
        webhooks::get(&mut conn, self.hook).await.unwrap().unwrap()
    }
}

/// A job as the queue hands it over on its `attempt`th try.
fn attempt(mut job: jobs::Job, attempt: i32) -> jobs::Job {
    job.attempts = attempt;
    job
}

#[tokio::test]
async fn events_are_delivered_signed() {
    let seen = Shared::default();
    seen.lock().unwrap().status = 204;
    let port = receiver(seen.clone()).await;
    let Some(w) = world(port, "/hook").await else {
        return;
    };
    let event = w.publish(EventType::SetEmoteAdded, &w.topic).await;
    // Not asked for, or another channel's: no delivery.
    w.publish(EventType::SetEmoteRemoved, &w.topic).await;
    w.publish(EventType::SetEmoteAdded, "channel:twitch:9999")
        .await;
    let queued = w.jobs().await;
    assert_eq!(queued.len(), 1, "one delivery for one matching event");
    assert_eq!(queued[0].max_attempts, webhooks::DELIVER_ATTEMPTS);

    deliver_with(
        w.ctx.clone(),
        attempt(queued[0].clone(), 1),
        Policy::loopback_for_tests(),
    )
    .await
    .unwrap();
    let calls = std::mem::take(&mut seen.lock().unwrap().calls);
    assert_eq!(calls.len(), 1);
    let (headers, body) = &calls[0];
    let sig = headers["x-cyex-signature"].to_str().unwrap();
    let now = chrono::Utc::now().timestamp();
    assert!(
        verify(SECRET, sig, body, now, 300),
        "the signature checks out"
    );
    assert!(!verify(
        "cyexhook_test_wrong_not_a_real_secret",
        sig,
        body,
        now,
        300
    ));
    assert_eq!(headers["x-cyex-event"], "set.emote_added");
    assert_eq!(headers["content-type"], "application/json");
    let body: Value = serde_json::from_slice(body).unwrap();
    assert_eq!(body["event"]["type"], "set.emote_added");
    assert_eq!(body["event"]["id"], event.to_string());
    assert_eq!(body["event"]["data"]["name"], "KEKW");
    assert_eq!(
        body["channel"],
        json!({ "platform": "twitch", "id": "4242", "login": "streamer" })
    );
    assert_eq!(
        headers["x-cyex-delivery"].to_str().unwrap(),
        body["delivery_id"].as_str().unwrap()
    );

    let d = &w.deliveries().await[0];
    assert_eq!(d.state, "delivered");
    assert_eq!(d.response_status, Some(204));
    assert_eq!(d.attempts, 1);
    assert!(d.finished_at.is_some());

    // A delivery already done isn't sent again (a job run twice).
    deliver_with(
        w.ctx.clone(),
        attempt(queued[0].clone(), 2),
        Policy::loopback_for_tests(),
    )
    .await
    .unwrap();
    assert!(seen.lock().unwrap().calls.is_empty());

    // Turned off: nothing new is queued.
    let mut conn = w.db.conn().await;
    sqlx::query("UPDATE jobs SET state = 'done' WHERE kind = 'webhook.deliver'")
        .execute(&mut *conn)
        .await
        .unwrap();
    webhooks::update(&mut conn, w.hook, None, None, None, Some(false))
        .await
        .unwrap();
    drop(conn);
    w.publish(EventType::SetEmoteAdded, &w.topic).await;
    assert!(w.jobs().await.is_empty());
    w.db.close().await;
}

#[tokio::test]
async fn private_addresses_and_redirects_are_not_followed() {
    let seen = Shared::default();
    seen.lock().unwrap().status = 204;
    let port = receiver(seen.clone()).await;
    let Some(w) = world(port, "/moved").await else {
        return;
    };
    w.publish(EventType::SetEmoteAdded, &w.topic).await;
    let job = w.jobs().await.remove(0);
    // A redirect is a failure, never followed.
    let err = deliver_with(
        w.ctx.clone(),
        attempt(job.clone(), 1),
        Policy::loopback_for_tests(),
    )
    .await
    .unwrap_err();
    assert!(
        matches!(&err, JobError::Retry(e) if e.contains("redirects are not followed")),
        "{err}"
    );
    // The real address check refuses loopback before connecting (the port is the test server's,
    // so the port rule is lifted to reach the address check).
    let err = deliver_with(
        w.ctx.clone(),
        attempt(job, 2),
        Policy::default().any_port_for_tests(),
    )
    .await
    .unwrap_err();
    assert!(
        matches!(&err, JobError::Retry(e) if e.contains("isn't allowed")),
        "{err}"
    );
    let d = &w.deliveries().await[0];
    assert_eq!(d.state, "pending");
    assert_eq!(d.attempts, 2);
    assert!(d.error.as_deref().unwrap().contains("isn't allowed"));
    w.db.close().await;
}

#[tokio::test]
async fn failures_retry_then_turn_the_webhook_off() {
    let seen = Shared::default();
    seen.lock().unwrap().status = 500;
    let port = receiver(seen.clone()).await;
    let Some(w) = world(port, "/hook").await else {
        return;
    };
    let policy = Policy::loopback_for_tests();
    for n in 1..=webhooks::DISABLE_AFTER {
        w.publish(EventType::SetEmoteAdded, &w.topic).await;
        let job = w.jobs().await.pop().unwrap();
        // Not the last attempt: tried again later.
        let err = deliver_with(w.ctx.clone(), attempt(job.clone(), 1), policy)
            .await
            .unwrap_err();
        assert!(
            matches!(err, JobError::Retry(ref e) if e == "answered 500"),
            "{err}"
        );
        assert_eq!(w.deliveries().await[0].state, "pending");
        // The last one: failed for good, counted.
        deliver_with(
            w.ctx.clone(),
            attempt(job, webhooks::DELIVER_ATTEMPTS),
            policy,
        )
        .await
        .unwrap();
        let mut conn = w.db.conn().await;
        sqlx::query("UPDATE jobs SET state = 'done' WHERE kind = 'webhook.deliver'")
            .execute(&mut *conn)
            .await
            .unwrap();
        drop(conn);
        let d = &w.deliveries().await[0];
        assert_eq!((d.state.as_str(), d.response_status), ("failed", Some(500)));
        let hook = w.webhook().await;
        assert_eq!(hook.failed_deliveries, n);
        assert_eq!(hook.enabled, n < webhooks::DISABLE_AFTER, "after {n}");
    }
    let hook = w.webhook().await;
    assert_eq!(hook.disabled_reason.as_deref(), Some("failures"));
    let mut conn = w.db.conn().await;
    let told = notifications::all_for(&mut conn, w.owner).await.unwrap();
    assert_eq!(
        told.iter().filter(|n| n.kind == "webhook.disabled").count(),
        1,
        "the owner is told once"
    );

    // A test delivery is sent once even while it is off, and never counts.
    seen.lock().unwrap().status = 200;
    webhooks::queue_test(&mut conn, w.hook, &json!({ "type": "webhook.test" }))
        .await
        .unwrap();
    drop(conn);
    let job = w.jobs().await.pop().unwrap();
    assert_eq!(job.max_attempts, 1);
    deliver_with(w.ctx.clone(), attempt(job, 1), policy)
        .await
        .unwrap();
    let d = &w.deliveries().await[0];
    assert_eq!(
        (d.event_type.as_str(), d.state.as_str()),
        ("webhook.test", "delivered")
    );
    assert_eq!(w.webhook().await.failed_deliveries, webhooks::DISABLE_AFTER);

    // Turned on again: the count starts over.
    let mut conn = w.db.conn().await;
    let on = webhooks::update(&mut conn, w.hook, None, None, None, Some(true))
        .await
        .unwrap()
        .unwrap();
    assert!(on.enabled && on.failed_deliveries == 0 && on.disabled_reason.is_none());
    drop(conn);
    w.db.close().await;
}

#[tokio::test]
async fn the_log_keeps_the_latest_fifty() {
    let seen = Shared::default();
    seen.lock().unwrap().status = 200;
    let port = receiver(seen.clone()).await;
    let Some(w) = world(port, "/hook").await else {
        return;
    };
    for _ in 0..55 {
        w.publish(EventType::SetEmoteAdded, &w.topic).await;
    }
    for job in w.jobs().await {
        deliver_with(w.ctx.clone(), attempt(job, 1), Policy::loopback_for_tests())
            .await
            .unwrap();
    }
    let kept = w.deliveries().await;
    assert_eq!(kept.len(), 50);
    assert!(kept.iter().all(|d| d.state == "delivered"));
    w.db.close().await;
}

#[tokio::test]
async fn a_slow_receiver_cannot_fill_the_queue() {
    let seen = Shared::default();
    seen.lock().unwrap().status = 204;
    let port = receiver(seen.clone()).await;
    let Some(w) = world(port, "/hook").await else {
        return;
    };
    // Other event types never reach the trigger's matching.
    w.publish(EventType::PersonalUpdated, &w.topic).await;
    assert!(w.deliveries().await.is_empty());
    for _ in 0..101 {
        w.publish(EventType::SetEmoteAdded, &w.topic).await;
    }
    assert_eq!(w.jobs().await.len(), 100, "at most 100 waiting per webhook");
    let log = w.deliveries().await;
    let newest = &log[0];
    assert_eq!(newest.state, "failed");
    assert!(
        newest.error.as_deref().unwrap().starts_with("dropped"),
        "{newest:?}"
    );
    w.db.close().await;
}

#[tokio::test]
async fn mostly_failing_receivers_are_turned_off_even_with_some_successes() {
    let Some(w) = world(1, "/hook").await else {
        return;
    };
    let mut conn = w.db.conn().await;
    // 4 failures, then a success and 4 failures four times: never 5 in a row. The last failure
    // makes 20 of 24 (83%): off then, not before.
    let mut seq = vec![false; 4];
    for _ in 0..4 {
        seq.push(true);
        seq.extend([false; 4]);
    }
    let mut last = webhooks::Outcome::default();
    for (i, ok) in seq.iter().enumerate() {
        last = webhooks::record_outcome(&mut conn, w.hook, *ok)
            .await
            .unwrap();
        if i + 1 < seq.len() {
            assert!(!last.turned_off, "off too early, at {i}");
        }
    }
    assert!(last.turned_off && last.notify, "{last:?}");
    let hook = w.webhook().await;
    assert!(!hook.enabled);
    assert_eq!(hook.disabled_reason.as_deref(), Some("failures"));
    assert_eq!((hook.window_failed, hook.window_finished), (20, 24));
    assert!(hook.failed_deliveries < webhooks::DISABLE_AFTER);

    // Turned on and off again the same day: the owner isn't told twice.
    webhooks::update(&mut conn, w.hook, None, None, None, Some(true))
        .await
        .unwrap();
    let mut again = webhooks::Outcome::default();
    for _ in 0..webhooks::DISABLE_AFTER {
        again = webhooks::record_outcome(&mut conn, w.hook, false)
            .await
            .unwrap();
    }
    assert!(again.turned_off && !again.notify, "{again:?}");
    drop(conn);
    w.db.close().await;
}

#[tokio::test]
async fn a_blocked_channel_sends_nothing() {
    let seen = Shared::default();
    seen.lock().unwrap().status = 204;
    let port = receiver(seen.clone()).await;
    let Some(w) = world(port, "/hook").await else {
        return;
    };
    w.publish(EventType::SetEmoteAdded, &w.topic).await;
    let job = w.jobs().await.remove(0);
    let mut conn = w.db.conn().await;
    sqlx::query("UPDATE accounts SET blocked_at = now() WHERE id = $1")
        .bind(w.owner)
        .execute(&mut *conn)
        .await
        .unwrap();
    drop(conn);
    deliver_with(w.ctx.clone(), attempt(job, 1), Policy::loopback_for_tests())
        .await
        .unwrap();
    assert!(seen.lock().unwrap().calls.is_empty(), "nothing is sent");
    let d = &w.deliveries().await[0];
    assert_eq!(d.state, "failed");
    assert!(d.error.as_deref().unwrap().contains("blocked"));
    w.db.close().await;
}

#[tokio::test]
async fn a_new_secret_signs_beside_the_old_one_for_a_day() {
    let seen = Shared::default();
    seen.lock().unwrap().status = 204;
    let port = receiver(seen.clone()).await;
    let Some(w) = world(port, "/hook").await else {
        return;
    };
    let new = "cyexhook_test_rotated_not_a_real_secret";
    let mut conn = w.db.conn().await;
    webhooks::set_secret(&mut conn, w.hook, new).await.unwrap();
    drop(conn);
    w.publish(EventType::SetEmoteAdded, &w.topic).await;
    let job = w.jobs().await.remove(0);
    deliver_with(w.ctx.clone(), attempt(job, 1), Policy::loopback_for_tests())
        .await
        .unwrap();
    let (headers, body) = seen.lock().unwrap().calls.remove(0);
    let sig = headers["x-cyex-signature"].to_str().unwrap().to_owned();
    let now = chrono::Utc::now().timestamp();
    assert_eq!(sig.matches("v1=").count(), 2, "{sig}");
    assert!(verify(new, &sig, &body, now, 300));
    assert!(
        verify(SECRET, &sig, &body, now, 300),
        "the old secret still checks out"
    );
    // Past its day the old one is dropped.
    let mut conn = w.db.conn().await;
    sqlx::query(
        "UPDATE webhooks SET previous_secret_until = now() - interval '1 minute' WHERE id = $1",
    )
    .bind(w.hook)
    .execute(&mut *conn)
    .await
    .unwrap();
    let hook = webhooks::get(&mut conn, w.hook).await.unwrap().unwrap();
    assert_eq!(hook.signing_secrets(chrono::Utc::now()), [new]);
    drop(conn);
    w.db.close().await;
}

#[tokio::test]
async fn the_disabled_notice_names_the_host_only() {
    let seen = Shared::default();
    seen.lock().unwrap().status = 500;
    let port = receiver(seen.clone()).await;
    let Some(w) = world(port, "/hook?token=s3cr3t").await else {
        return;
    };
    let policy = Policy::loopback_for_tests();
    for _ in 0..webhooks::DISABLE_AFTER {
        w.publish(EventType::SetEmoteAdded, &w.topic).await;
        let job = w.jobs().await.pop().unwrap();
        deliver_with(
            w.ctx.clone(),
            attempt(job, webhooks::DELIVER_ATTEMPTS),
            policy,
        )
        .await
        .unwrap();
        let mut conn = w.db.conn().await;
        sqlx::query("UPDATE jobs SET state = 'done' WHERE kind = 'webhook.deliver'")
            .execute(&mut *conn)
            .await
            .unwrap();
    }
    let mut conn = w.db.conn().await;
    let told = notifications::all_for(&mut conn, w.owner).await.unwrap();
    let note = told.iter().find(|n| n.kind == "webhook.disabled").unwrap();
    assert!(
        !note.payload.to_string().contains("s3cr3t"),
        "{}",
        note.payload
    );
    assert_eq!(note.payload["url"], "https://127.0.0.1/…");
    drop(conn);
    w.db.close().await;
}

/// Another streamer, with a channel.
async fn someone(conn: &mut sqlx::PgConnection, id: &str) -> (Uuid, channels::Channel) {
    let account = accounts::sign_in(
        conn,
        Profile {
            platform: Platform::Twitch,
            platform_user_id: id,
            login: "someone",
            display_name: "Someone",
            avatar: None,
        },
    )
    .await
    .unwrap()
    .account
    .id;
    let ch = channels::upsert(conn, account, Platform::Twitch, id, "someone")
        .await
        .unwrap();
    (account, ch)
}

/// An editor set this webhook's URL. Once they can't manage the channel any more, what happens on it
/// is none of their business: nothing is sent, the webhook goes off and the owner is told.
#[tokio::test]
async fn a_webhook_stops_when_its_maker_loses_the_channel() {
    let seen = Shared::default();
    seen.lock().unwrap().status = 204;
    let port = receiver(seen.clone()).await;
    let Some(w) = world(port, "/hook").await else {
        return;
    };
    let policy = Policy::loopback_for_tests();
    let mut conn = w.db.conn().await;
    let (editor, _) = someone(&mut conn, "4343").await;
    editors::add(&mut conn, w.owner, editor, &["channels".to_owned()], None)
        .await
        .unwrap();
    webhooks::take_over(&mut conn, w.hook, editor)
        .await
        .unwrap();
    drop(conn);
    w.publish(EventType::SetEmoteAdded, &w.topic).await;
    let job = w.jobs().await.remove(0);
    deliver_with(w.ctx.clone(), attempt(job, 1), policy)
        .await
        .unwrap();
    assert_eq!(seen.lock().unwrap().calls.len(), 1);

    let mut conn = w.db.conn().await;
    sqlx::query("UPDATE jobs SET state = 'done'")
        .execute(&mut *conn)
        .await
        .unwrap();
    editors::update(&mut conn, w.owner, editor, &["emotes".to_owned()])
        .await
        .unwrap();
    drop(conn);
    for _ in 0..2 {
        w.publish(EventType::SetEmoteAdded, &w.topic).await;
    }
    for job in w.jobs().await {
        deliver_with(w.ctx.clone(), attempt(job, 1), policy)
            .await
            .unwrap();
    }
    assert_eq!(seen.lock().unwrap().calls.len(), 1, "nothing more is sent");
    let log = w.deliveries().await;
    assert_eq!(log[1].state, "failed");
    assert!(
        log[1].error.as_deref().unwrap().contains("can't manage"),
        "{log:?}"
    );
    let hook = w.webhook().await;
    assert!(!hook.enabled);
    assert_eq!(hook.disabled_reason.as_deref(), Some("editor_removed"));
    let mut conn = w.db.conn().await;
    let told: Vec<Value> = notifications::all_for(&mut conn, w.owner)
        .await
        .unwrap()
        .into_iter()
        .filter(|n| n.kind == "webhook.disabled")
        .map(|n| n.payload)
        .collect();
    assert_eq!(told.len(), 1, "{told:?}");
    assert_eq!(told[0]["reason"], "editor_removed");
    drop(conn);
    w.db.close().await;
}

/// The job a webhook lane gets next.
async fn claimed(conn: &mut sqlx::PgConnection) -> Option<i64> {
    webhooks::claim(conn, chrono::Duration::seconds(60))
        .await
        .unwrap()
        .map(|job| job.id)
}

/// The lanes are shared. A channel has one delivery running at a time and gives way to the others,
/// so a receiver that takes its time keeps only its own channel waiting.
#[tokio::test]
async fn each_channel_has_one_delivery_running_at_a_time() {
    let Some(w) = world(1, "/hook").await else {
        return;
    };
    let mut conn = w.db.conn().await;
    let (account, ch) = someone(&mut conn, "4343").await;
    let topic = outbox::channel_topic(Platform::Twitch, "4343");
    webhooks::create(
        &mut conn,
        ch.id,
        &topic,
        "https://hooks.example.com/b",
        &["set.emote_added".to_owned()],
        SECRET,
        account,
        5,
    )
    .await
    .unwrap()
    .unwrap();
    // One channel is busy, the other has one event after all of its.
    for _ in 0..3 {
        w.publish(EventType::SetEmoteAdded, &w.topic).await;
    }
    w.publish(EventType::SetEmoteAdded, &topic).await;
    let queue: Vec<i64> = w.jobs().await.iter().map(|j| j.id).collect();
    assert_eq!(claimed(&mut conn).await, Some(queue[0]));
    assert_eq!(claimed(&mut conn).await, Some(queue[3]), "the other's");
    assert_eq!(claimed(&mut conn).await, None, "both have one running");
    for id in [queue[0], queue[3]] {
        jobs::complete(&mut conn, id).await.unwrap();
    }
    // The busy one was served longer ago, so it is its turn; then the other's again.
    w.publish(EventType::SetEmoteAdded, &topic).await;
    assert_eq!(claimed(&mut conn).await, Some(queue[1]));
    jobs::complete(&mut conn, queue[1]).await.unwrap();
    let newest = claimed(&mut conn).await.unwrap();
    assert!(!queue.contains(&newest), "ahead of {queue:?}");
    drop(conn);
    w.db.close().await;
}
