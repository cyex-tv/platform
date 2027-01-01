//! Releasing lapsed code holds against a fake Stripe and a real Postgres. Runs when
//! `CYEX_TV_TEST_DATABASE_URL` is set (CI sets it), skips otherwise.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::http::{Method, StatusCode};
use chrono::Utc;
use cyex_tv_db::accounts::{self, Profile};
use cyex_tv_db::codes::{self, NewBatch, NewCode};
use cyex_tv_db::ids;
use cyex_tv_db::polar_subscriptions::{self, NewCheckout};
use cyex_tv_db::subscriptions::Plan;
use cyex_tv_db::testing::TestDb;
use cyex_tv_shared::model::Platform;
use cyex_tv_stripe::{Stripe, StripeConfig};
use cyex_tv_worker::checkouts::{close, release_lapsed_holds};
use serde_json::json;
use uuid::Uuid;

/// What Stripe says a checkout is: `open` expires, `complete` doesn't, `odd` is a state it doesn't
/// know and `down` (or an unlisted one) doesn't answer.
type Sessions = Arc<Mutex<HashMap<String, &'static str>>>;

async fn fake_stripe(sessions: Sessions) -> Stripe {
    let app = Router::new().fallback(move |request: axum::extract::Request| {
        let sessions = sessions.clone();
        async move {
            let path = request.uri().path().to_owned();
            let id = path
                .trim_start_matches("/v1/checkout/sessions/")
                .trim_end_matches("/expire")
                .to_owned();
            let mut sessions = sessions.lock().unwrap();
            let state = sessions.get(&id).copied().unwrap_or("down");
            if let Some(sub) = path.strip_prefix("/v1/subscriptions/") {
                if request.method() == Method::POST {
                    sessions.insert(sub.to_owned(), "canceling");
                }
                let sub = json!({ "id": sub, "status": "trialing" });
                return (StatusCode::OK, axum::Json(sub));
            }
            if state == "down" {
                return (StatusCode::INTERNAL_SERVER_ERROR, axum::Json(json!({})));
            }
            if request.method() == Method::GET {
                let session = json!({ "status": state, "subscription": format!("sub_{id}") });
                return (StatusCode::OK, axum::Json(session));
            }
            if state != "open" {
                let refused = json!({ "error": { "code": "x" } });
                return (StatusCode::BAD_REQUEST, axum::Json(refused));
            }
            sessions.insert(id, "expired");
            (StatusCode::OK, axum::Json(json!({ "status": "expired" })))
        }
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut cfg = StripeConfig::from_source(|_| None).unwrap();
    cfg.api_url = format!("http://{}", listener.local_addr().unwrap());
    cfg.secret_key = Some("stripe_test_key".into());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    Stripe::new(cfg).unwrap()
}

/// An account holding a use of `code` for the checkout `checkout`, `minutes` from now. Its trial
/// renews, unless the checkout's name says `ends`.
async fn held(db: &TestDb, code: Uuid, checkout: &str, minutes: i64) -> Uuid {
    static NEXT: AtomicU32 = AtomicU32::new(9001);
    let user = NEXT.fetch_add(1, Ordering::Relaxed).to_string();
    let mut conn = db.conn().await;
    let account = accounts::sign_in(
        &mut conn,
        Profile {
            platform: Platform::Twitch,
            platform_user_id: &user,
            login: checkout,
            display_name: checkout,
            avatar: None,
        },
    )
    .await
    .unwrap()
    .account
    .id;
    let until = Utc::now() + chrono::Duration::minutes(minutes);
    codes::hold(&mut conn, code, account, until).await.unwrap();
    codes::set_hold_transaction(&mut conn, code, account, checkout)
        .await
        .unwrap();
    polar_subscriptions::insert_pending(
        &mut conn,
        account,
        NewCheckout {
            provider: "stripe",
            checkout_id: checkout,
            currency: None,
            url: Some("https://checkout.example/s"),
            expires_at: Some(Utc::now() + chrono::Duration::hours(1)),
            plan: Plan::Monthly,
            product_id: "prod_1",
            trial_code_id: Some(code),
            campaign_id: None,
            auto_renew: Some(!checkout.contains("ends")),
            trial_head_days: None,
            moves_from: None,
        },
    )
    .await
    .unwrap();
    account
}

/// The minutes the hold has left; negative once it ran out.
async fn minutes_left(db: &TestDb, account: Uuid) -> f64 {
    let mut conn = db.conn().await;
    sqlx::query_scalar(
        "SELECT (extract(epoch FROM held_until - now()) / 60)::float8
           FROM code_redemptions WHERE account_id = $1",
    )
    .bind(account)
    .fetch_one(&mut *conn)
    .await
    .unwrap()
}

/// The hold's status, and whether its checkout can still be paid.
async fn state(db: &TestDb, account: Uuid, checkout: &str) -> (String, bool) {
    let mut conn = db.conn().await;
    sqlx::query_as(
        "SELECT r.status, s.checkout_expires_at > now()
           FROM code_redemptions r, polar_subscriptions s
          WHERE r.account_id = $1 AND s.checkout_id = $2",
    )
    .bind(account)
    .bind(checkout)
    .fetch_one(&mut *conn)
    .await
    .unwrap()
}

/// A code of a new batch with 30 free days: the batch and the code.
async fn trial_code(db: &TestDb) -> (Uuid, Uuid) {
    let code = ids::new_id();
    let mut conn = db.conn().await;
    let batch = codes::create_batch(
        &mut conn,
        &NewBatch {
            name: "Trial",
            prefix: "GIFT",
            item_id: None,
            uses_per_code: 10,
            expires_at: None,
            created_by: None,
            custom: false,
            code_length: 12,
            max_uses: None,
            per_account_limit: None,
            starts_at: None,
            note: "",
            subscription_days: Some(30),
            item_subscription_days: None,
            skip_checkout: false,
            no_auto_renew: false,
        },
        &[],
        &[NewCode {
            id: code,
            hash: [7; 32],
            hint: "GIFT-7".into(),
            sealed: None,
        }],
    )
    .await
    .unwrap();
    (batch.id, code)
}

#[tokio::test]
async fn a_finished_trial_of_a_deleted_code_stops_renewing() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let (batch, code) = trial_code(&db).await;
    held(&db, code, "cs_ends", 60).await;
    held(&db, code, "cs_paid", 60).await;
    held(&db, code, "cs_open_ends", 60).await;
    let mut conn = db.conn().await;
    codes::disable_batch(&mut conn, batch, None).await.unwrap();
    assert!(codes::delete_batch(&mut conn, batch).await.unwrap());
    drop(conn);
    let sessions: Sessions = Arc::new(Mutex::new(HashMap::from([
        ("cs_ends".to_owned(), "complete"),
        ("cs_paid".to_owned(), "complete"),
        ("cs_open_ends".to_owned(), "open"),
    ])));
    let stripe = fake_stripe(sessions.clone()).await;
    for checkout in ["cs_ends", "cs_paid", "cs_open_ends"] {
        close(&db.pool, &stripe, checkout).await.unwrap();
    }
    assert!(close(&db.pool, &stripe, "cs_down").await.is_err());
    let now = sessions.lock().unwrap().clone();
    assert_eq!(now["cs_open_ends"], "expired");
    assert_eq!(now.get("sub_cs_ends"), Some(&"canceling"));
    assert_eq!(now.get("sub_cs_paid"), None);
    assert_eq!(now.get("sub_cs_open_ends"), None);
    db.close().await;
}

#[tokio::test]
async fn lapsed_holds_are_released_once_their_checkout_is_closed() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let (_, code) = trial_code(&db).await;

    let open = held(&db, code, "cs_open", -1).await;
    let paid = held(&db, code, "cs_paid", -1).await;
    let ends = held(&db, code, "cs_ends", -1).await;
    let down = held(&db, code, "cs_down", -1).await;
    let odd = held(&db, code, "cs_odd", -1).await;
    let running = held(&db, code, "cs_running", 60).await;
    let sessions: Sessions = Arc::new(Mutex::new(HashMap::from([
        ("cs_open".to_owned(), "open"),
        ("cs_paid".to_owned(), "complete"),
        ("cs_ends".to_owned(), "complete"),
        ("cs_odd".to_owned(), "odd"),
        ("cs_running".to_owned(), "open"),
    ])));
    let stripe = fake_stripe(sessions.clone()).await;

    assert_eq!(release_lapsed_holds(&db.pool, &stripe).await.unwrap(), 1);
    let canceled = ("canceled".to_owned(), false);
    let pending = ("pending".to_owned(), true);
    assert_eq!(state(&db, open, "cs_open").await, canceled);
    assert_eq!(state(&db, paid, "cs_paid").await, pending);
    assert_eq!(state(&db, ends, "cs_ends").await, pending);
    assert_eq!(state(&db, down, "cs_down").await, pending);
    assert_eq!(state(&db, odd, "cs_odd").await, pending);
    // Without their webhooks, only the trial promised not to renew is stopped from renewing.
    let stopped = |sub: &str| sessions.lock().unwrap().get(sub) == Some(&"canceling");
    assert!(stopped("sub_cs_ends"));
    assert!(!stopped("sub_cs_paid"));
    // The finished one keeps its code an hour longer; no answer and an unknown one change nothing.
    let left = minutes_left(&db, paid).await;
    assert!((55.0..=60.0).contains(&left), "{left}");
    assert!(minutes_left(&db, down).await < 0.0);
    assert!(minutes_left(&db, odd).await < 0.0);
    assert_eq!(state(&db, running, "cs_running").await, pending);
    assert_eq!(sessions.lock().unwrap()["cs_running"], "open");

    // Stripe answers again: the one that failed goes through, the finished one still waits.
    sessions
        .lock()
        .unwrap()
        .insert("cs_down".to_owned(), "open");
    let (a, b) = tokio::join!(
        release_lapsed_holds(&db.pool, &stripe),
        release_lapsed_holds(&db.pool, &stripe),
    );
    assert!(a.unwrap() + b.unwrap() >= 1);
    assert_eq!(state(&db, down, "cs_down").await, canceled);
    assert_eq!(state(&db, paid, "cs_paid").await, pending);
    assert_eq!(release_lapsed_holds(&db.pool, &stripe).await.unwrap(), 0);
    db.close().await;
}
