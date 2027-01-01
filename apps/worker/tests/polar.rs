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

/// Where the one subscription of a fake provider stands.
struct Book {
    /// Unix seconds.
    due: i64,
    status: &'static str,
    canceling: bool,
    calls: Vec<String>,
    /// How many changes of its date it answers with this instead.
    refuse: Option<(u32, StatusCode)>,
    /// It makes the change, and its answer gets lost.
    lose_answer: bool,
    /// The switch of plan that waits for the renewal.
    switch: Option<String>,
    /// It won't plan a switch any more.
    refuse_switch: bool,
}

fn rfc3339(at: i64) -> String {
    chrono::DateTime::from_timestamp(at, 0)
        .unwrap()
        .to_rfc3339()
}

/// Stripe and Polar in one, with one subscription that is charged when it says (ADR 0117). The
/// calls that change its date are kept as `<provider> <date>`, those that plan a switch of plan or
/// drop it as `switch <product>` and `switch off`, others as method and path.
async fn charging(due: i64) -> (String, Arc<Mutex<Book>>) {
    let book = Arc::new(Mutex::new(Book {
        due,
        status: "active",
        canceling: false,
        calls: Vec::new(),
        refuse: None,
        lose_answer: false,
        switch: None,
        refuse_switch: false,
    }));
    let state = book.clone();
    let app = Router::new().fallback(move |request: axum::extract::Request| {
        let state = state.clone();
        async move {
            let (method, path) = (request.method().clone(), request.uri().path().to_owned());
            let body = axum::body::to_bytes(request.into_body(), 10_000)
                .await
                .unwrap();
            let body = String::from_utf8(body.to_vec()).unwrap();
            let mut book = state.lock().unwrap();
            let form = body.replace("%5B", "[").replace("%5D", "]");
            let sent = |key: &str| {
                let value = form.split('&').find_map(|p| p.strip_prefix(key));
                value.map(str::to_owned)
            };
            let sent_json = serde_json::from_str::<Value>(&body).ok();
            if path.contains("/subscription_schedules") {
                let planned = sent("phases[1][items][0][price]=");
                if path.ends_with("/release") {
                    book.switch = None;
                    book.calls.push("switch off".into());
                } else if let Some(product) = planned {
                    book.calls.push(format!("switch {product}"));
                    if book.refuse_switch {
                        return (
                            StatusCode::BAD_REQUEST,
                            axum::Json(json!({ "error": "no" })),
                        );
                    }
                    book.switch = Some(product);
                }
                let (start, end) = (book.due - 30 * DAY, book.due);
                let mut phases = vec![json!({ "start_date": start, "end_date": end,
                    "items": [{ "price": "price_m" }] })];
                if let Some(product) = &book.switch {
                    phases.push(json!({ "start_date": end, "items": [{ "price": product }] }));
                }
                let answer = json!({ "id": "sched_1", "phases": phases });
                return (StatusCode::OK, axum::Json(answer));
            }
            if let Some(product) = sent_json.as_ref().and_then(|v| v["product_id"].as_str()) {
                book.calls.push(format!("switch {product}"));
                if book.refuse_switch {
                    let no = StatusCode::UNPROCESSABLE_ENTITY;
                    return (no, axum::Json(json!({ "error": "no" })));
                }
                book.switch = Some(product.to_owned());
            } else if sent_json
                .as_ref()
                .is_some_and(|v| v.get("pending_update").is_some_and(Value::is_null))
            {
                book.calls.push("switch off".into());
                book.switch = None;
            }
            let stripe = sent("trial_end=").map(|at| ("stripe", at.parse().unwrap()));
            let polar = sent_json.as_ref().and_then(|v| {
                let at = chrono::DateTime::parse_from_rfc3339(v["trial_end"].as_str()?).ok()?;
                Some(("polar", at.timestamp()))
            });
            if let Some((provider, to)) = stripe.or(polar) {
                book.calls.push(format!("{provider} {to}"));
                if let Some((left, status)) = book.refuse.filter(|(left, _)| *left > 0) {
                    book.refuse = Some((left - 1, status));
                    return (status, axum::Json(json!({ "error": "no" })));
                }
                book.due = to;
                book.status = "trialing";
                if std::mem::take(&mut book.lose_answer) {
                    let lost = StatusCode::BAD_GATEWAY;
                    return (lost, axum::Json(json!({})));
                }
            } else if method != axum::http::Method::GET
                && !book.calls.last().is_some_and(|c| c.starts_with("switch"))
            {
                book.calls.push(format!("{method} {path}"));
            }
            let answer = json!({
                "id": "sub_c", "status": book.status,
                "schedule": book.switch.as_ref().map(|_| "sched_1"),
                "pending_update": book.switch.as_ref().map(|p| json!({ "product_id": p })),
                "cancel_at_period_end": book.canceling,
                "items": { "data": [{ "price": "price_m", "current_period_end": book.due }] },
                "current_period_end": rfc3339(book.due),
                "trial_end": rfc3339(book.due),
                "modified_at": chrono::Utc::now().to_rfc3339(),
            });
            (StatusCode::OK, axum::Json(answer))
        }
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (url, book)
}

/// A renewing subscription at `provider` paid until `due`, as the webhooks leave it.
async fn paying(conn: &mut sqlx::PgConnection, provider: &str, due: i64) -> uuid::Uuid {
    let account = ids::new_id();
    let until = chrono::DateTime::from_timestamp(due, 0).unwrap();
    sqlx::query("INSERT INTO accounts (id) VALUES ($1)")
        .bind(account)
        .execute(&mut *conn)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO polar_subscriptions
                (id, account_id, checkout_id, polar_subscription_id, status, current_period_end,
                 provider)
         VALUES ($1, $2, $3, 'sub_c', 'active', $4, $5)",
    )
    .bind(ids::new_id())
    .bind(account)
    .bind(ids::to_text(account))
    .bind(until)
    .bind(provider)
    .execute(&mut *conn)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO account_subscriptions
                (id, account_id, plan, source, starts_at, ends_at, billing_ends_at,
                 polar_order_id, polar_subscription_id)
         VALUES ($1, $2, 'subscriber', 'purchase', now() - interval '20 days',
                 $3 + interval '1 day', $3, $4, 'sub_c')",
    )
    .bind(ids::new_id())
    .bind(account)
    .bind(until)
    .bind(ids::to_text(account))
    .execute(&mut *conn)
    .await
    .unwrap();
    account
}

/// The worker with both providers at `url`.
fn both(db: &TestDb, url: String) -> Ctx {
    let mut cfg = cyex_tv_stripe::StripeConfig::from_source(|_| None).unwrap();
    cfg.api_url = url.clone();
    cfg.secret_key = Some("stripe_test_key".into());
    let mut ctx = ctx(db, polar(url));
    ctx.stripe = Some(Arc::new(cyex_tv_stripe::Stripe::new(cfg).unwrap()));
    ctx
}

/// Runs the next job, whatever its backoff; `None` when there is none.
async fn next_job(ctx: &Ctx, conn: &mut sqlx::PgConnection) -> Option<Outcome> {
    sqlx::query("UPDATE jobs SET run_after = now() WHERE run_after < now() + interval '1 day'")
        .execute(conn)
        .await
        .unwrap();
    let ran = run_one(ctx, &main_handlers(), limits()).await.unwrap();
    ran.map(|(_, outcome)| outcome)
}

async fn charge_of(
    conn: &mut sqlx::PgConnection,
    account: uuid::Uuid,
) -> polar_subscriptions::PolarSubscriptionRow {
    polar_subscriptions::live_of_account(conn, account)
        .await
        .unwrap()
        .unwrap()
}

const DAY: i64 = 86_400;

/// Days put the next charge off by their number, at both providers; taking back one of two sources
/// takes back only its days; and a job that runs again changes nothing (ADR 0117).
#[tokio::test]
async fn free_days_move_the_next_charge_and_a_refund_moves_it_back() {
    use cyex_tv_db::{charge_dates, subscriptions};
    let Some(db) = TestDb::new().await else {
        return;
    };
    let mut conn = db.conn().await;
    for provider in ["stripe", "polar"] {
        let due = chrono::Utc::now().timestamp() + 12 * DAY;
        let (url, book) = charging(due).await;
        let ctx = both(&db, url);
        let account = paying(&mut conn, provider, due).await;
        assert_eq!(next_job(&ctx, &mut conn).await, None, "nothing to move");

        let (first, second) = (ids::new_id(), ids::new_id());
        for (sale, days) in [(first, 30), (second, 7)] {
            let given = subscriptions::grant_sale(&mut conn, account, sale, days).await;
            assert!(given.unwrap().is_some());
            // The same sale paid twice, or its webhook again: nothing more.
            let again = subscriptions::grant_sale(&mut conn, account, sale, days).await;
            assert!(again.unwrap().is_none());
        }
        // Shown as on its way until the provider has it.
        let row = charge_of(&mut conn, account).await;
        let on_its_way = charge_dates::on_its_way(&mut conn, &row).await.unwrap();
        assert_eq!(on_its_way.unwrap().timestamp(), due + 37 * DAY);
        while let Some(outcome) = next_job(&ctx, &mut conn).await {
            assert_eq!(outcome, Outcome::Done);
        }
        let row = charge_of(&mut conn, account).await;
        assert_eq!(row.current_period_end.unwrap().timestamp(), due + 37 * DAY);
        assert_eq!(row.put_off_from().unwrap().timestamp(), due);
        assert_eq!(row.status, "trialing");
        assert_eq!(
            charge_dates::on_its_way(&mut conn, &row).await.unwrap(),
            None
        );

        // The first sale is refunded: its 30 days go, the 7 stay.
        for _ in 0..2 {
            subscriptions::end_sale(&mut conn, first).await.unwrap();
        }
        while next_job(&ctx, &mut conn).await.is_some() {}
        let row = charge_of(&mut conn, account).await;
        assert_eq!(row.current_period_end.unwrap().timestamp(), due + 7 * DAY);
        assert_eq!(row.put_off_from().unwrap().timestamp(), due);
        // And the second: back at the first date, never before it.
        subscriptions::end_sale(&mut conn, second).await.unwrap();
        while next_job(&ctx, &mut conn).await.is_some() {}
        let row = charge_of(&mut conn, account).await;
        assert_eq!(row.current_period_end.unwrap().timestamp(), due);
        assert_eq!(row.put_off_from(), None);

        // A job that runs again asks, and changes nothing.
        charge_dates::queue(&mut conn, account, chrono::Duration::zero())
            .await
            .unwrap();
        assert_eq!(next_job(&ctx, &mut conn).await, Some(Outcome::Done));
        assert_eq!(
            book.lock().unwrap().calls,
            [due + 37 * DAY, due + 7 * DAY, due].map(|at| format!("{provider} {at}"))
        );
        sqlx::query("DELETE FROM polar_subscriptions")
            .execute(&mut *conn)
            .await
            .unwrap();
    }
    let moves: i64 =
        sqlx::query_scalar("SELECT count(*) FROM audit_log WHERE action = 'shop.charge_moved'")
            .fetch_one(&mut *conn)
            .await
            .unwrap();
    assert_eq!(moves, 6);
}

/// A provider that is down, one whose answer gets lost and one that says no: days are never lost,
/// and the date shown is the one that holds.
#[tokio::test]
async fn a_charge_that_cannot_be_moved_is_tried_again_or_stays() {
    use cyex_tv_db::{charge_dates, subscriptions};
    let Some(db) = TestDb::new().await else {
        return;
    };
    let mut conn = db.conn().await;
    for provider in ["stripe", "polar"] {
        let due = chrono::Utc::now().timestamp() + 12 * DAY;
        let to = due + 30 * DAY;
        let (url, book) = charging(due).await;
        let ctx = both(&db, url);
        let account = paying(&mut conn, provider, due).await;
        book.lock().unwrap().refuse = Some((2, StatusCode::SERVICE_UNAVAILABLE));
        subscriptions::grant_sale(&mut conn, account, ids::new_id(), 30)
            .await
            .unwrap();
        for _ in 0..2 {
            assert_eq!(next_job(&ctx, &mut conn).await, Some(Outcome::Retrying));
            let row = charge_of(&mut conn, account).await;
            assert_eq!(row.current_period_end.unwrap().timestamp(), due);
            let on_its_way = charge_dates::on_its_way(&mut conn, &row).await.unwrap();
            assert_eq!(on_its_way.unwrap().timestamp(), to);
        }
        // The change is made, its answer never comes: the next try finds it and keeps it.
        book.lock().unwrap().lose_answer = true;
        assert_eq!(next_job(&ctx, &mut conn).await, Some(Outcome::Retrying));
        assert_eq!(next_job(&ctx, &mut conn).await, Some(Outcome::Done));
        let row = charge_of(&mut conn, account).await;
        assert_eq!(row.current_period_end.unwrap().timestamp(), to);
        assert_eq!(row.put_off_from().unwrap().timestamp(), due);
        assert_eq!(book.lock().unwrap().calls.len(), 3, "not asked again");

        // It says no for good: given up after a few tries, audited, and the charge stays.
        book.lock().unwrap().refuse = Some((u32::MAX, StatusCode::BAD_REQUEST));
        subscriptions::grant_sale(&mut conn, account, ids::new_id(), 5)
            .await
            .unwrap();
        for _ in 0..4 {
            assert_eq!(next_job(&ctx, &mut conn).await, Some(Outcome::Retrying));
        }
        assert_eq!(next_job(&ctx, &mut conn).await, Some(Outcome::Done));
        let row = charge_of(&mut conn, account).await;
        assert_eq!(row.current_period_end.unwrap().timestamp(), to);
        assert_eq!(
            charge_dates::on_its_way(&mut conn, &row).await.unwrap(),
            None
        );
        let free_until = subscriptions::next_start(&mut conn, account).await.unwrap();
        assert!(free_until.timestamp() >= to + 5 * DAY, "the days stay");
        sqlx::query("DELETE FROM polar_subscriptions")
            .execute(&mut *conn)
            .await
            .unwrap();
    }
    let refused: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_log WHERE action = 'shop.charge_move_refused'",
    )
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    assert_eq!(refused, 2);
}

/// Nothing is moved for a subscription that is set to end, here or at the provider, nor while
/// another worker is at it.
#[tokio::test]
async fn a_charge_that_will_not_come_is_left_alone() {
    use cyex_tv_db::{charge_dates, subscriptions};
    let Some(db) = TestDb::new().await else {
        return;
    };
    let mut conn = db.conn().await;
    let due = chrono::Utc::now().timestamp() + 12 * DAY;
    let (url, book) = charging(due).await;
    let ctx = both(&db, url);
    let account = paying(&mut conn, "stripe", due).await;
    let ends = "UPDATE polar_subscriptions SET cancel_at_period_end = true";
    sqlx::query(ends).execute(&mut *conn).await.unwrap();
    subscriptions::grant_sale(&mut conn, account, ids::new_id(), 30)
        .await
        .unwrap();
    assert_eq!(next_job(&ctx, &mut conn).await, None, "the days just queue");

    // It renews again, and is canceled at the provider before the job gets there.
    let renews = "UPDATE polar_subscriptions SET cancel_at_period_end = false";
    sqlx::query(renews).execute(&mut *conn).await.unwrap();
    assert!(charge_dates::ask(&mut conn, account).await.unwrap());
    book.lock().unwrap().canceling = true;
    assert_eq!(next_job(&ctx, &mut conn).await, Some(Outcome::Done));
    assert!(book.lock().unwrap().calls.is_empty());
    book.lock().unwrap().canceling = false;

    // Two jobs at once: the second waits for the first one's lease.
    let held = charge_dates::begin(&mut conn, account).await.unwrap();
    let charge_dates::Work::Ready { row, lease, .. } = held else {
        panic!("{held:?}");
    };
    assert!(charge_dates::ask(&mut conn, account).await.unwrap());
    assert_eq!(next_job(&ctx, &mut conn).await, Some(Outcome::Done));
    assert!(book.lock().unwrap().calls.is_empty());
    charge_dates::let_go(&mut conn, row.id, lease)
        .await
        .unwrap();
    assert_eq!(next_job(&ctx, &mut conn).await, Some(Outcome::Done));
    let to = due + 30 * DAY;
    assert_eq!(book.lock().unwrap().calls, [format!("stripe {to}")]);
}

/// Someone paying at `provider` with a switch to the yearly plan waiting, here and there.
async fn switching(
    conn: &mut sqlx::PgConnection,
    provider: &str,
    due: i64,
    book: &Mutex<Book>,
) -> uuid::Uuid {
    book.lock().unwrap().switch = Some("price_y".into());
    let account = paying(conn, provider, due).await;
    sqlx::query("UPDATE polar_subscriptions SET pending_plan = 'yearly' WHERE account_id = $1")
        .bind(account)
        .execute(conn)
        .await
        .unwrap();
    account
}

/// What the row knows of a switch of plan: the one to plan again, and the one that is planned.
async fn switch_of(
    conn: &mut sqlx::PgConnection,
    account: uuid::Uuid,
) -> (Option<String>, Option<String>) {
    let row = charge_of(conn, account).await;
    (row.charge_switch_to, row.pending_plan)
}

async fn audited(conn: &mut sqlx::PgConnection, action: &str) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM audit_log WHERE action = $1")
        .bind(action)
        .fetch_one(conn)
        .await
        .unwrap()
}

async fn run_sql(conn: &mut sqlx::PgConnection, sql: &'static str) {
    sqlx::query(sql).execute(conn).await.unwrap();
}

const FORGET_JOBS: &str = "DELETE FROM jobs";
const FORGET: &str = "DELETE FROM polar_subscriptions";

/// A move takes a waiting switch of plan away at the provider. It is planned again even when the
/// job that did it is gone, and when by then no other date is wanted (ADR 0117).
#[tokio::test]
async fn a_switch_of_plan_survives_a_move() {
    use cyex_tv_db::{charge_dates, subscriptions};
    let Some(db) = TestDb::new().await else {
        return;
    };
    let mut conn = db.conn().await;
    let yearly = || Some("yearly".to_owned());
    for provider in ["stripe", "polar"] {
        for refunded in [false, true] {
            let due = chrono::Utc::now().timestamp() + 12 * DAY;
            let (url, book) = charging(due).await;
            let ctx = both(&db, url);
            let account = switching(&mut conn, provider, due, &book).await;
            book.lock().unwrap().refuse = Some((1, StatusCode::SERVICE_UNAVAILABLE));
            let sale = ids::new_id();
            subscriptions::grant_sale(&mut conn, account, sale, 30)
                .await
                .unwrap();
            assert_eq!(next_job(&ctx, &mut conn).await, Some(Outcome::Retrying));
            assert_eq!(book.lock().unwrap().switch, None, "taken away");
            let (waits, _) = switch_of(&mut conn, account).await;
            assert_eq!(waits.as_deref(), Some("price_y"));

            // Another job, which knows the account only.
            run_sql(&mut conn, FORGET_JOBS).await;
            if refunded {
                subscriptions::end_sale(&mut conn, sale).await.unwrap();
                run_sql(&mut conn, FORGET_JOBS).await;
            }
            assert!(charge_dates::ask(&mut conn, account).await.unwrap());
            while let Some(outcome) = next_job(&ctx, &mut conn).await {
                assert_eq!(outcome, Outcome::Done);
            }
            assert_eq!(book.lock().unwrap().switch.as_deref(), Some("price_y"));
            assert_eq!(switch_of(&mut conn, account).await, (None, yearly()));
            let row = charge_of(&mut conn, account).await;
            let to = if refunded { due } else { due + 30 * DAY };
            assert_eq!(row.current_period_end.unwrap().timestamp(), to);
            assert_eq!(row.charge_move_to, None, "a move that wasn't made is over");
            assert!(!charge_dates::ask(&mut conn, account).await.unwrap());
            run_sql(&mut conn, FORGET).await;
        }
    }
    drop(conn);
    db.close().await;
}

/// The move was made, its answer got lost, and the days of another sale bring another job: the
/// charge still knows the date it had first (ADR 0117).
#[tokio::test]
async fn a_lost_answer_doesnt_lose_the_first_date() {
    use cyex_tv_db::subscriptions;
    let Some(db) = TestDb::new().await else {
        return;
    };
    let mut conn = db.conn().await;
    for provider in ["stripe", "polar"] {
        let due = chrono::Utc::now().timestamp() + 12 * DAY;
        let (url, book) = charging(due).await;
        let ctx = both(&db, url);
        let account = paying(&mut conn, provider, due).await;
        let (first, second) = (ids::new_id(), ids::new_id());
        book.lock().unwrap().lose_answer = true;
        subscriptions::grant_sale(&mut conn, account, first, 30)
            .await
            .unwrap();
        assert_eq!(next_job(&ctx, &mut conn).await, Some(Outcome::Retrying));
        run_sql(&mut conn, FORGET_JOBS).await;
        // The provider's event may be here before the next job: nothing changes.
        if provider == "polar" {
            sqlx::query(
                "UPDATE polar_subscriptions
                    SET current_period_end = current_period_end + interval '30 days'",
            )
            .execute(&mut *conn)
            .await
            .unwrap();
            let row = charge_of(&mut conn, account).await;
            assert_eq!(row.put_off_from().unwrap().timestamp(), due);
        }

        subscriptions::grant_sale(&mut conn, account, second, 7)
            .await
            .unwrap();
        while next_job(&ctx, &mut conn).await.is_some() {}
        let row = charge_of(&mut conn, account).await;
        assert_eq!(row.current_period_end.unwrap().timestamp(), due + 37 * DAY);
        assert_eq!(row.put_off_from().unwrap().timestamp(), due);
        assert_eq!(row.charge_move_to, None);

        for sale in [first, second] {
            subscriptions::end_sale(&mut conn, sale).await.unwrap();
        }
        while next_job(&ctx, &mut conn).await.is_some() {}
        let row = charge_of(&mut conn, account).await;
        assert_eq!(row.current_period_end.unwrap().timestamp(), due);
        assert_eq!(book.lock().unwrap().due, due);
        run_sql(&mut conn, FORGET).await;
    }
    // Once per move: to 30 and 37 days, and back.
    assert_eq!(audited(&mut conn, "shop.charge_moved").await, 6);
    drop(conn);
    db.close().await;
}

/// Between two tries its person takes the switch back, or cancels: it isn't planned again.
#[tokio::test]
async fn a_switch_taken_back_between_two_tries_stays_away() {
    use cyex_tv_db::subscriptions;
    let Some(db) = TestDb::new().await else {
        return;
    };
    let mut conn = db.conn().await;
    for provider in ["stripe", "polar"] {
        for cancels in [false, true] {
            let due = chrono::Utc::now().timestamp() + 12 * DAY;
            let (url, book) = charging(due).await;
            let ctx = both(&db, url);
            let account = switching(&mut conn, provider, due, &book).await;
            book.lock().unwrap().refuse = Some((1, StatusCode::SERVICE_UNAVAILABLE));
            subscriptions::grant_sale(&mut conn, account, ids::new_id(), 30)
                .await
                .unwrap();
            assert_eq!(next_job(&ctx, &mut conn).await, Some(Outcome::Retrying));
            let id = charge_of(&mut conn, account).await.id;
            if cancels {
                // And resumes it: the switch was part of what was cancelled.
                for cancel in [true, false] {
                    polar_subscriptions::set_cancel_flag(&mut conn, id, cancel)
                        .await
                        .unwrap();
                }
            } else {
                polar_subscriptions::set_pending(&mut conn, id, None)
                    .await
                    .unwrap();
            }
            while let Some(outcome) = next_job(&ctx, &mut conn).await {
                assert_eq!(outcome, Outcome::Done);
            }
            let row = charge_of(&mut conn, account).await;
            let to = row.current_period_end.unwrap().timestamp();
            assert_eq!(to, due + 30 * DAY, "the days still count");
            assert_eq!(switch_of(&mut conn, account).await, (None, None));
            assert_eq!(book.lock().unwrap().switch, None);
            run_sql(&mut conn, FORGET).await;
        }
    }
    drop(conn);
    db.close().await;
}

/// A switch the provider won't plan again, say to a price that isn't sold any more, is given up
/// after a few tries: audited once, as the move is, and not shown any more.
#[tokio::test]
async fn a_switch_refused_for_good_is_given_up() {
    use cyex_tv_db::subscriptions;
    let Some(db) = TestDb::new().await else {
        return;
    };
    let mut conn = db.conn().await;
    let mut refused_moves = 0;
    for provider in ["stripe", "polar"] {
        for move_too in [false, true] {
            let due = chrono::Utc::now().timestamp() + 12 * DAY;
            let (url, book) = charging(due).await;
            let ctx = both(&db, url);
            let account = switching(&mut conn, provider, due, &book).await;
            {
                let mut book = book.lock().unwrap();
                book.refuse_switch = true;
                book.refuse = move_too.then_some((u32::MAX, StatusCode::BAD_REQUEST));
            }
            subscriptions::grant_sale(&mut conn, account, ids::new_id(), 30)
                .await
                .unwrap();
            // The fifth no to the date is followed by the first one to the switch.
            let tries = if move_too { 8 } else { 4 };
            for _ in 0..tries {
                assert_eq!(next_job(&ctx, &mut conn).await, Some(Outcome::Retrying));
            }
            assert_eq!(next_job(&ctx, &mut conn).await, Some(Outcome::Done));
            assert_eq!(next_job(&ctx, &mut conn).await, None);
            assert_eq!(switch_of(&mut conn, account).await, (None, None));
            let row = charge_of(&mut conn, account).await;
            let to = if move_too { due } else { due + 30 * DAY };
            assert_eq!(row.current_period_end.unwrap().timestamp(), to);
            refused_moves += i64::from(move_too);
            let asked = book.lock().unwrap().calls.clone();
            let moves = asked.iter().filter(|c| c.starts_with(provider)).count();
            assert_eq!(moves, if move_too { 5 } else { 1 });
            run_sql(&mut conn, FORGET).await;
        }
    }
    assert_eq!(audited(&mut conn, "shop.plan_switch_refused").await, 4);
    assert_eq!(audited(&mut conn, "shop.charge_moved").await, 2);
    assert_eq!(
        audited(&mut conn, "shop.charge_move_refused").await,
        refused_moves
    );
    drop(conn);
    db.close().await;
}
