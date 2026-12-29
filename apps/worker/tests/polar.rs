//! The `polar.subscription_revoke` job against a fake Polar API and a real Postgres. Runs when
//! `CYEX_TV_TEST_DATABASE_URL` is set (CI sets it), skips otherwise.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::http::StatusCode;
use cyex_tv_db::testing::TestDb;
use cyex_tv_db::{ids, jobs, polar_subscriptions};
use cyex_tv_polar::{Polar, PolarConfig, PolarEnv};
use cyex_tv_worker::{Ctx, Limits, Outcome, main_handlers, run_one};
use serde_json::{Value, json};

#[derive(Default)]
struct Fake {
    calls: Mutex<Vec<String>>,
    fails: AtomicBool,
    /// Polar has the subscription as cancelled already.
    canceled: AtomicBool,
    /// Its last payment failed.
    past_due: AtomicBool,
}

async fn fake_polar() -> (String, Arc<Fake>) {
    let fake = Arc::new(Fake::default());
    let app = Router::new()
        .fallback(
            |axum::extract::State(f): axum::extract::State<Arc<Fake>>,
             request: axum::extract::Request| async move {
                f.calls.lock().unwrap().push(format!(
                    "{} {}",
                    request.method(),
                    request.uri().path()
                ));
                if f.fails.load(Ordering::SeqCst) {
                    return (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        axum::Json(json!({ "error": "Internal" })),
                    );
                }
                if f.canceled.load(Ordering::SeqCst) {
                    return (
                        StatusCode::FORBIDDEN,
                        axum::Json(json!({ "error": "AlreadyCanceledSubscription" })),
                    );
                }
                let past_due = f.past_due.load(Ordering::SeqCst);
                let status = if past_due { "past_due" } else { "active" };
                (
                    StatusCode::OK,
                    axum::Json(json!({ "id": "sub_1", "status": status })),
                )
            },
        )
        .with_state(fake.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (format!("http://{addr}"), fake)
}

/// A Stripe that answers every call with one subscription, in the state `status` says, and its calls.
async fn fake_stripe(status: Arc<Mutex<&'static str>>) -> (String, Arc<Mutex<Vec<String>>>) {
    let calls = Arc::new(Mutex::new(Vec::<String>::new()));
    let seen = calls.clone();
    let app = Router::new().fallback(move |request: axum::extract::Request| {
        let (seen, status) = (seen.clone(), *status.lock().unwrap());
        async move {
            seen.lock()
                .unwrap()
                .push(format!("{} {}", request.method(), request.uri().path()));
            axum::Json(json!({ "id": "sub_s", "status": status, "items": { "data": [] } }))
        }
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (url, calls)
}

fn polar(url: String) -> Option<Arc<Polar>> {
    let polar = Polar::new(PolarConfig {
        env: PolarEnv::Production,
        access_token: Some("polar-test-access-token".into()),
        webhook_secret: None,
        subscription_product_id: None,
        subscription_yearly_product_id: None,
        gift_month_product_id: None,
        gift_year_product_id: None,
        api_url: url,
    });
    Some(Arc::new(polar.unwrap()))
}

fn ctx(db: &TestDb, polar: Option<Arc<Polar>>) -> Ctx {
    Ctx {
        db: db.pool.clone(),
        store: None,
        purge: None,
        polar,
        stripe: None,
    }
}

fn limits() -> Limits {
    Limits {
        lease: Duration::from_secs(60),
        timeout: Duration::from_secs(5),
        poll: Duration::from_millis(50),
    }
}

async fn audits(db: &TestDb) -> Vec<Value> {
    let mut conn = db.conn().await;
    sqlx::query_scalar(
        "SELECT after_json FROM audit_log WHERE action = 'shop.subscription_revoke' ORDER BY id",
    )
    .fetch_all(&mut *conn)
    .await
    .unwrap()
}

#[tokio::test]
async fn subscriptions_are_revoked_at_polar_retried_and_audited() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let (url, fake) = fake_polar().await;
    let ctx = ctx(&db, polar(url));
    let handlers = main_handlers();
    let account = ids::new_id();
    let queue = |sub: &'static str, action: &'static str| {
        let pool = db.pool.clone();
        async move {
            let mut conn = pool.acquire().await.unwrap();
            polar_subscriptions::queue_revoke(
                &mut conn,
                account,
                sub,
                "account_erased",
                action,
                None,
            )
            .await
            .unwrap()
        }
    };

    // Revoked at Polar, audited.
    let id = queue("sub_1", "revoke").await;
    assert_eq!(
        run_one(&ctx, &handlers, limits()).await.unwrap(),
        Some((id, Outcome::Done))
    );
    assert_eq!(
        *fake.calls.lock().unwrap(),
        vec!["DELETE /v1/subscriptions/sub_1".to_owned()]
    );
    let rows = audits(&db).await;
    assert_eq!(rows[0]["outcome"], "revoked", "{rows:?}");
    assert_eq!(rows[0]["reason"], "account_erased");

    // Polar failing: retried, nothing audited until it works.
    fake.fails.store(true, Ordering::SeqCst);
    let id = queue("sub_2", "revoke").await;
    assert_eq!(
        run_one(&ctx, &handlers, limits()).await.unwrap(),
        Some((id, Outcome::Retrying))
    );
    assert_eq!(audits(&db).await.len(), 1);
    fake.fails.store(false, Ordering::SeqCst);
    {
        let mut conn = db.conn().await;
        sqlx::query("UPDATE jobs SET run_after = now() WHERE id = $1")
            .bind(id)
            .execute(&mut *conn)
            .await
            .unwrap();
    }
    assert_eq!(
        run_one(&ctx, &handlers, limits()).await.unwrap(),
        Some((id, Outcome::Done))
    );
    assert_eq!(audits(&db).await[1]["outcome"], "revoked");

    // The deletion-time stop: renewal off at the period's end, not a revoke.
    let id = queue("sub_3", "cancel").await;
    assert_eq!(
        run_one(&ctx, &handlers, limits()).await.unwrap(),
        Some((id, Outcome::Done))
    );
    assert_eq!(
        fake.calls.lock().unwrap().last().map(String::as_str),
        Some("PATCH /v1/subscriptions/sub_3")
    );
    assert_eq!(audits(&db).await[2]["outcome"], "canceled");

    // The last attempt failing is audited for staff.
    fake.fails.store(true, Ordering::SeqCst);
    let id = queue("sub_4", "revoke").await;
    {
        let mut conn = db.conn().await;
        sqlx::query("UPDATE jobs SET max_attempts = 1 WHERE id = $1")
            .bind(id)
            .execute(&mut *conn)
            .await
            .unwrap();
        assert_eq!(
            jobs::get(&mut conn, id)
                .await
                .unwrap()
                .unwrap()
                .max_attempts,
            1
        );
    }
    assert_eq!(
        run_one(&ctx, &handlers, limits()).await.unwrap(),
        Some((id, Outcome::Failed))
    );
    let rows = audits(&db).await;
    assert_eq!(rows[3]["outcome"], "failed", "{rows:?}");
}

/// A subscription Polar has as cancelled needs nothing more, and one whose owner is back (the
/// deletion undone, the block lifted) is theirs to decide about.
#[tokio::test]
async fn a_cancel_ends_when_it_is_done_or_not_wanted_any_more() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let (url, fake) = fake_polar().await;
    let ctx = ctx(&db, polar(url));
    let handlers = main_handlers();
    let account = ids::new_id();
    let mut conn = db.conn().await;
    sqlx::query("INSERT INTO accounts (id, deleted_at, erase_after) VALUES ($1, now(), now())")
        .bind(account)
        .execute(&mut *conn)
        .await
        .unwrap();
    fake.canceled.store(true, Ordering::SeqCst);
    for (state, reason, outcome, calls) in [
        (
            "deleted_at = now()",
            "account_deletion",
            "already_canceled",
            1,
        ),
        (
            "deleted_at = NULL, erase_after = NULL",
            "account_deletion",
            "not_needed",
            1,
        ),
        (
            "blocked_at = now()",
            "account_blocked",
            "already_canceled",
            2,
        ),
        (
            "blocked_until = now() + interval '1 day'",
            "account_blocked",
            "not_needed",
            2,
        ),
        ("blocked_at = NULL", "trial_no_renew", "already_canceled", 3),
    ] {
        sqlx::query(&format!("UPDATE accounts SET {state} WHERE id = $1"))
            .bind(account)
            .execute(&mut *conn)
            .await
            .unwrap();
        let id =
            polar_subscriptions::queue_revoke(&mut conn, account, "sub_1", reason, "cancel", None)
                .await
                .unwrap();
        assert_eq!(
            run_one(&ctx, &handlers, limits()).await.unwrap(),
            Some((id, Outcome::Done)),
            "{state}"
        );
        assert_eq!(audits(&db).await.last().unwrap()["outcome"], outcome);
        assert_eq!(fake.calls.lock().unwrap().len(), calls, "{state}");
    }
    drop(conn);
    db.close().await;
}

/// A failed payment is tried again until the subscription ends, whether or not it is set to end: a
/// closed account's ends at once. Anybody else's trial only stops renewing.
#[tokio::test]
async fn a_closed_accounts_subscription_with_a_failed_payment_ends_at_once() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let handlers = main_handlers();
    let (url, fake) = fake_polar().await;
    fake.past_due.store(true, Ordering::SeqCst);
    let answers = Arc::new(Mutex::new("past_due"));
    let (stripe_url, calls) = fake_stripe(answers.clone()).await;
    let mut cfg = cyex_tv_stripe::StripeConfig::from_source(|_| None).unwrap();
    cfg.api_url = stripe_url;
    cfg.secret_key = Some("stripe_test_key".into());
    let mut ctx = ctx(&db, polar(url));
    ctx.stripe = Some(Arc::new(cyex_tv_stripe::Stripe::new(cfg).unwrap()));
    let mut conn = db.conn().await;
    let account = ids::new_id();
    sqlx::query("INSERT INTO accounts (id, blocked_at) VALUES ($1, now())")
        .bind(account)
        .execute(&mut *conn)
        .await
        .unwrap();

    let (get, set, end) = ("GET", "POST", "DELETE");
    for (provider, reason, status, asked, outcome) in [
        (
            "stripe",
            "account_blocked",
            "past_due",
            vec![get, end],
            "revoked",
        ),
        (
            "stripe",
            "account_blocked",
            "unpaid",
            vec![get, end],
            "revoked",
        ),
        (
            "stripe",
            "account_blocked",
            "active",
            vec![get, set],
            "canceled",
        ),
        (
            "stripe",
            "trial_no_renew",
            "past_due",
            vec![get, set],
            "canceled",
        ),
        // Polar says it in its answer to the change.
        (
            "polar",
            "account_blocked",
            "past_due",
            vec!["PATCH", end],
            "revoked",
        ),
        (
            "polar",
            "trial_no_renew",
            "past_due",
            vec!["PATCH"],
            "canceled",
        ),
    ] {
        *answers.lock().unwrap() = status;
        polar_subscriptions::queue_revoke_at(
            &mut conn,
            provider,
            account,
            "sub_s",
            reason,
            "cancel",
            None,
            chrono::Duration::zero(),
        )
        .await
        .unwrap();
        let ran = run_one(&ctx, &handlers, limits()).await.unwrap();
        assert_eq!(ran.unwrap().1, Outcome::Done);
        let list = if provider == "stripe" {
            &*calls
        } else {
            &fake.calls
        };
        let made: Vec<String> = std::mem::take(&mut *list.lock().unwrap());
        let made: Vec<&str> = made.iter().filter_map(|c| c.split(' ').next()).collect();
        assert_eq!(made, asked, "{provider} {reason} {status}");
        assert_eq!(audits(&db).await.last().unwrap()["outcome"], outcome);
    }

    // Set to end already, which Polar refuses to do again: what we know of the payment decides.
    sqlx::query(
        "INSERT INTO polar_subscriptions (id, account_id, checkout_id, polar_subscription_id, status)
         VALUES ($1, $2, 'polar_c', 'sub_1', 'past_due')",
    )
    .bind(ids::new_id())
    .bind(account)
    .execute(&mut *conn)
    .await
    .unwrap();
    polar_subscriptions::stop_renewing(&mut conn, account, "account_blocked")
        .await
        .unwrap();
    let ran = run_one(&ctx, &handlers, limits()).await.unwrap();
    assert_eq!(ran.unwrap().1, Outcome::Done);
    assert_eq!(
        *fake.calls.lock().unwrap(),
        ["DELETE /v1/subscriptions/sub_1"]
    );
    drop(conn);
    db.close().await;
}

#[tokio::test]
async fn without_polar_a_cancel_waits_and_runs_once_it_is_set_up() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let handlers = main_handlers();
    let mut conn = db.conn().await;
    let id = polar_subscriptions::queue_revoke(
        &mut conn,
        ids::new_id(),
        "sub_x",
        "campaign_trial",
        "cancel",
        None,
    )
    .await
    .unwrap();
    // More tries than any job may have.
    let without = ctx(&db, None);
    for _ in 0..110 {
        sqlx::query("UPDATE jobs SET run_after = now()")
            .execute(&mut *conn)
            .await
            .unwrap();
        assert_eq!(
            run_one(&without, &handlers, limits()).await.unwrap(),
            Some((id, Outcome::Retrying))
        );
    }
    // The wait between tries has grown to an hour and stays there.
    let job = jobs::get(&mut conn, id).await.unwrap().unwrap();
    assert_eq!((job.state.as_str(), job.attempts), ("queued", 10));
    assert!(job.run_after > chrono::Utc::now() + chrono::Duration::minutes(55));
    let rows = audits(&db).await;
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["outcome"], "polar_not_set_up");

    let (url, fake) = fake_polar().await;
    sqlx::query("UPDATE jobs SET run_after = now()")
        .execute(&mut *conn)
        .await
        .unwrap();
    assert_eq!(
        run_one(&ctx(&db, polar(url)), &handlers, limits())
            .await
            .unwrap(),
        Some((id, Outcome::Done))
    );
    assert_eq!(
        *fake.calls.lock().unwrap(),
        ["PATCH /v1/subscriptions/sub_x"]
    );
    drop(conn);
    db.close().await;
}

#[tokio::test]
async fn failed_revokes_are_queued_again_an_hour_later() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let mut conn = db.conn().await;
    let account = ids::new_id();
    let failed = polar_subscriptions::queue_revoke(
        &mut conn,
        account,
        "sub_y",
        "trial_no_renew",
        "cancel",
        None,
    )
    .await
    .unwrap();
    // One that never named its subscription can't be helped.
    let broken = jobs::enqueue(&mut conn, polar_subscriptions::REVOKE_JOB, &json!({}), 5)
        .await
        .unwrap();
    sqlx::query("UPDATE jobs SET state = 'failed', attempts = 12, max_attempts = 12")
        .execute(&mut *conn)
        .await
        .unwrap();
    let requeue = polar_subscriptions::requeue_failed_revokes;
    assert_eq!(requeue(&mut conn).await.unwrap(), 0, "failed just now");
    sqlx::query("UPDATE jobs SET updated_at = now() - interval '61 minutes'")
        .execute(&mut *conn)
        .await
        .unwrap();
    assert_eq!(requeue(&mut conn).await.unwrap(), 1);
    let job = jobs::get(&mut conn, failed).await.unwrap().unwrap();
    assert_eq!(
        (job.state.as_str(), job.attempts, job.max_attempts),
        ("queued", 0, 100)
    );
    let job = jobs::get(&mut conn, broken).await.unwrap().unwrap();
    assert_eq!(job.state, "failed");
    assert_eq!(requeue(&mut conn).await.unwrap(), 0);
    drop(conn);
    db.close().await;
}

#[tokio::test]
async fn stripe_subscriptions_are_ended_at_stripe() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    // The answer of every call: a subscription without a schedule.
    let (url, calls) = fake_stripe(Arc::new(Mutex::new("active"))).await;
    let mut cfg = cyex_tv_stripe::StripeConfig::from_source(|_| None).unwrap();
    cfg.api_url = url;
    // Without a key the job waits.
    let mut ctx = Ctx {
        db: db.pool.clone(),
        store: None,
        purge: None,
        polar: None,
        stripe: Some(Arc::new(cyex_tv_stripe::Stripe::new(cfg.clone()).unwrap())),
    };
    let handlers = main_handlers();
    let mut conn = db.conn().await;
    for action in ["revoke", "cancel"] {
        polar_subscriptions::queue_revoke_at(
            &mut conn,
            "stripe",
            ids::new_id(),
            "sub_s",
            "account_erased",
            action,
            None,
            chrono::Duration::zero(),
        )
        .await
        .unwrap();
        let ran = run_one(&ctx, &handlers, limits()).await.unwrap();
        if action == "revoke" {
            assert_eq!(ran.unwrap().1, Outcome::Retrying);
            assert!(calls.lock().unwrap().is_empty());
            cfg.secret_key = Some("stripe_test_key".into());
            ctx.stripe = Some(Arc::new(cyex_tv_stripe::Stripe::new(cfg.clone()).unwrap()));
            sqlx::query("UPDATE jobs SET run_after = now()")
                .execute(&mut *conn)
                .await
                .unwrap();
            let ran = run_one(&ctx, &handlers, limits()).await.unwrap();
            assert_eq!(ran.unwrap().1, Outcome::Done);
        } else {
            assert_eq!(ran.unwrap().1, Outcome::Done);
        }
    }
    assert_eq!(
        *calls.lock().unwrap(),
        [
            "DELETE /v1/subscriptions/sub_s",
            "GET /v1/subscriptions/sub_s",
            "POST /v1/subscriptions/sub_s",
        ]
    );
    let rows = audits(&db).await;
    assert_eq!(rows[0]["outcome"], "revoked", "{rows:?}");
    assert_eq!(rows[1]["outcome"], "canceled", "{rows:?}");
}

/// Stripe keeps what has ended, so a subscription it doesn't know means the wrong key: tried again.
/// A checkout is closed at Stripe; one that was finished is left alone, and one it can't close now
/// is tried again.
#[tokio::test]
async fn stripe_answers_that_settle_nothing_are_tried_again() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    // What `GET` answers, and with which status. Every change is refused.
    let object = Arc::new(Mutex::new((StatusCode::NOT_FOUND, json!({}))));
    let now = object.clone();
    let app = Router::new().fallback(move |request: axum::extract::Request| {
        let (status, body) = now.lock().unwrap().clone();
        async move {
            if request.method() == axum::http::Method::GET {
                return (status, axum::Json(body));
            }
            let status = if status.is_success() {
                StatusCode::BAD_REQUEST
            } else {
                status
            };
            (status, axum::Json(json!({ "error": { "code": "x" } })))
        }
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut cfg = cyex_tv_stripe::StripeConfig::from_source(|_| None).unwrap();
    cfg.api_url = format!("http://{}", listener.local_addr().unwrap());
    cfg.secret_key = Some("stripe_test_key".into());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let mut ctx = ctx(&db, None);
    ctx.stripe = Some(Arc::new(cyex_tv_stripe::Stripe::new(cfg).unwrap()));
    let handlers = main_handlers();
    let mut conn = db.conn().await;
    for action in ["revoke", "cancel"] {
        polar_subscriptions::queue_revoke_at(
            &mut conn,
            "stripe",
            ids::new_id(),
            "sub_s",
            "account_erased",
            action,
            None,
            chrono::Duration::zero(),
        )
        .await
        .unwrap();
        let ran = run_one(&ctx, &handlers, limits()).await.unwrap();
        assert_eq!(ran.unwrap().1, Outcome::Retrying, "{action}");
    }
    assert!(audits(&db).await.is_empty());

    for (status, body, outcome) in [
        (StatusCode::NOT_FOUND, json!({}), Outcome::Retrying),
        (
            StatusCode::OK,
            json!({ "status": "open" }),
            Outcome::Retrying,
        ),
        (
            StatusCode::OK,
            json!({ "status": "complete" }),
            Outcome::Done,
        ),
        (
            StatusCode::OK,
            json!({ "status": "expired" }),
            Outcome::Done,
        ),
    ] {
        *object.lock().unwrap() = (status, body.clone());
        polar_subscriptions::queue_close_checkout(&mut conn, "cs_1", chrono::Duration::zero())
            .await
            .unwrap();
        let ran = run_one(&ctx, &handlers, limits()).await.unwrap();
        assert_eq!(ran.unwrap().1, outcome, "{status} {body}");
    }
    drop(conn);
    db.close().await;
}
