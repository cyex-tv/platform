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
                (StatusCode::OK, axum::Json(json!({ "id": "sub_1" })))
            },
        )
        .with_state(fake.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (format!("http://{addr}"), fake)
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
    let polar = Polar::new(PolarConfig {
        env: PolarEnv::Production,
        access_token: Some("polar-test-access-token".into()),
        webhook_secret: None,
        subscription_product_id: None,
        subscription_yearly_product_id: None,
        gift_month_product_id: None,
        gift_year_product_id: None,
        api_url: url,
    })
    .unwrap();
    let ctx = Ctx {
        db: db.pool.clone(),
        store: None,
        purge: None,
        paddle: None,
        polar: Some(Arc::new(polar)),
        stripe: None,
    };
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

#[tokio::test]
async fn stripe_subscriptions_are_ended_at_stripe() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    // The answer of every call: a subscription without a schedule.
    let calls = Arc::new(Mutex::new(Vec::<String>::new()));
    let seen = calls.clone();
    let app = Router::new().fallback(move |request: axum::extract::Request| {
        let seen = seen.clone();
        async move {
            seen.lock()
                .unwrap()
                .push(format!("{} {}", request.method(), request.uri().path()));
            axum::Json(json!({ "id": "sub_s", "status": "active", "items": { "data": [] } }))
        }
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let mut cfg = cyex_tv_stripe::StripeConfig::from_source(|_| None).unwrap();
    cfg.api_url = url;
    // Without a key the job waits.
    let mut ctx = Ctx {
        db: db.pool.clone(),
        store: None,
        purge: None,
        paddle: None,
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
