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
