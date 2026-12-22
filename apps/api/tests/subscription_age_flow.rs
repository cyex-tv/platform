//! An account's public sub age (`GET /v1/accounts/{id}/subscription`, GraphQL
//! `subscriptionAge`): never subscribed, a running streak, a gap that resets the streak but keeps
//! the total, gifted time with a named, an anonymous and a deleted gifter, a hidden (blocked)
//! account and who still sees it. Periods and gifts are written straight to the tables; no
//! payment provider is involved. Through the real router against a real Postgres; runs when
//! `CYEX_TV_TEST_DATABASE_URL` is set (CI sets it) and skips otherwise.

mod common;

use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use chrono::{DateTime, Duration, Utc};
use common::TestDb;
use cyex_tv_api::state::AppState;
use cyex_tv_auth::{Auth, AuthConfig, tokens};
use cyex_tv_db::accounts::{self, Profile};
use cyex_tv_db::sessions::{self, SessionKind};
use cyex_tv_db::{ids, roles};
use cyex_tv_shared::model::Platform;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;

struct User {
    id: Uuid,
    token: String,
}

impl User {
    fn tid(&self) -> String {
        ids::to_text(self.id)
    }
}

struct World {
    db: TestDb,
    app: Router,
    /// One clock for every period a test makes, so back-to-back periods really touch (a fresh
    /// `Utc::now()` per period would leave a gap of a few milliseconds and break the run).
    now: DateTime<Utc>,
}

const AGE: &str = "query($a: String!) {
    subscriptionAge(accountId: $a) {
        subscribed since streakDays totalDays
        gift { anonymous gifter { id displayName } }
    }
}";

impl World {
    async fn new() -> Option<Self> {
        let db = TestDb::new().await?;
        let auth = Arc::new(Auth::new(AuthConfig::from_source(|_| None).unwrap()).unwrap());
        let state = AppState::new(db.pool.clone(), auth);
        Some(Self {
            app: cyex_tv_api::app(state),
            db,
            now: Utc::now(),
        })
    }

    async fn user(&self, twitch_id: &str) -> User {
        let mut conn = self.db.conn().await;
        let login = format!("user{twitch_id}");
        let signed = accounts::sign_in(
            &mut conn,
            Profile {
                platform: Platform::Twitch,
                platform_user_id: twitch_id,
                login: &login,
                display_name: &login,
                avatar: None,
            },
        )
        .await
        .unwrap();
        let token = tokens::random_token();
        sessions::create(
            &mut conn,
            &tokens::hash(&token),
            signed.account.id,
            SessionKind::Site,
            Duration::days(1),
        )
        .await
        .unwrap();
        User {
            id: signed.account.id,
            token,
        }
    }

    async fn role(&self, perms: &[&str], holder: &User) {
        let mut conn = self.db.conn().await;
        let role = roles::create(
            &mut conn,
            &roles::NewRole {
                name: "Billing",
                description: None,
                position: 50,
                permissions: perms,
                created_by: None,
            },
        )
        .await
        .unwrap();
        roles::assign(&mut conn, holder.id, role.id, None)
            .await
            .unwrap();
    }

    /// A period from `start` to `end` days from now, optionally a gift's.
    async fn period(&self, account: &User, start: i64, end: i64, gift: Option<Uuid>) {
        let now = self.now;
        sqlx::query(
            "INSERT INTO account_subscriptions (id, account_id, source, starts_at, ends_at, gift_id)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(ids::new_id())
        .bind(account.id)
        .bind(if gift.is_some() { "gift" } else { "purchase" })
        .bind(now + Duration::days(start))
        .bind(now + Duration::days(end))
        .bind(gift)
        .execute(&self.db.pool)
        .await
        .unwrap();
    }

    /// A paid month gift from `buyer` to `recipient`.
    async fn gift(&self, buyer: &User, recipient: &User, anonymous: bool) -> Uuid {
        let id = ids::new_id();
        let n = ids::to_text(id);
        sqlx::query(
            "INSERT INTO subscription_gifts (id, buyer_id, recipient_id, kind, months, days,
                    anonymous, product_id, checkout_id, status, polar_order_id, paid_at)
             VALUES ($1, $2, $3, 'month', 1, 30, $4, 'prod_test', $5, 'paid', $6, now())",
        )
        .bind(id)
        .bind(buyer.id)
        .bind(recipient.id)
        .bind(anonymous)
        .bind(format!("checkout_{n}"))
        .bind(format!("order_{n}"))
        .execute(&self.db.pool)
        .await
        .unwrap();
        id
    }

    async fn post(&self, user: Option<&User>, account: &User) -> Value {
        let mut request = Request::post("/v1/gql").header("content-type", "application/json");
        if let Some(user) = user {
            request = request
                .header(
                    "cookie",
                    format!("{}={}", cyex_tv_auth::cookies::SESSION, user.token),
                )
                .header("origin", "https://cyex.tv");
        }
        let body = json!({ "query": AGE, "variables": { "a": account.tid() } }).to_string();
        let response = self
            .app
            .clone()
            .oneshot(request.body(Body::from(body)).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let value: Value = serde_json::from_slice(&bytes).unwrap();
        value["data"]["subscriptionAge"].clone()
    }

    async fn rest(&self, user: Option<&User>, id: &str) -> (StatusCode, Value, String) {
        let mut request = Request::get(format!("/v1/accounts/{id}/subscription"));
        if let Some(user) = user {
            request = request.header(
                "cookie",
                format!("{}={}", cyex_tv_auth::cookies::SESSION, user.token),
            );
        }
        let response = self
            .app
            .clone()
            .oneshot(request.body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let control = response
            .headers()
            .get("cache-control")
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
            .to_owned();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
            control,
        )
    }
}

fn since(v: &Value) -> DateTime<Utc> {
    v["since"].as_str().unwrap().parse().unwrap()
}

#[tokio::test]
async fn never_subscribed_and_unknown() {
    let Some(w) = World::new().await else { return };
    let alice = w.user("7101").await;
    let a = w.post(None, &alice).await;
    assert_eq!(
        a,
        json!({ "subscribed": false, "since": null, "streakDays": 0, "totalDays": 0, "gift": null })
    );
    let (status, body, control) = w.rest(None, &w.db.public(alice.id).await).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["subscribed"], false);
    assert_eq!(body["total_days"], 0);
    assert!(control.starts_with("public"), "{control}");

    // An ID that names nothing, and one that isn't an ID: the usual 404.
    let (status, body, _) = w.rest(None, "123456789012345678").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["error"], "not_found", "{body}");
    let (status, _, _) = w.rest(None, "nope").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    w.db.close().await;
}

#[tokio::test]
async fn a_running_streak_and_a_gap_that_resets_it() {
    let Some(w) = World::new().await else { return };
    let alice = w.user("7201").await;
    // Two back-to-back months, the second running, and one queued after it (not counted yet).
    w.period(&alice, -40, -10, None).await;
    w.period(&alice, -10, 20, None).await;
    w.period(&alice, 20, 50, None).await;
    let a = w.post(None, &alice).await;
    assert_eq!(a["subscribed"], true, "{a}");
    assert_eq!(a["streakDays"], 40);
    assert_eq!(a["totalDays"], 40);
    assert_eq!(a["gift"], Value::Null);
    let start = since(&a);
    assert!(
        (Utc::now() - Duration::days(40) - start)
            .num_seconds()
            .abs()
            < 60
    );

    // Bob: 30 days long ago, a 5-day gap, then 7 days running. The streak is the last run, the
    // total both.
    let bob = w.user("7202").await;
    w.period(&bob, -42, -12, None).await;
    w.period(&bob, -7, 23, None).await;
    let b = w.post(None, &bob).await;
    assert_eq!(b["streakDays"], 7, "{b}");
    assert_eq!(b["totalDays"], 37);

    // A refunded (revoked) period never counts.
    sqlx::query("UPDATE account_subscriptions SET revoked_at = now() WHERE account_id = $1 AND starts_at < now() - interval '20 days'")
        .bind(bob.id)
        .execute(&w.db.pool)
        .await
        .unwrap();
    let b = w.post(None, &bob).await;
    assert_eq!(b["totalDays"], 7, "{b}");

    // Lapsed: no streak, the total stays.
    let carol = w.user("7203").await;
    w.period(&carol, -50, -20, None).await;
    let c = w.post(None, &carol).await;
    assert_eq!(
        c,
        json!({ "subscribed": false, "since": null, "streakDays": 0, "totalDays": 30, "gift": null })
    );
    w.db.close().await;
}

#[tokio::test]
async fn gifts_name_the_gifter_unless_anonymous_or_gone() {
    let Some(w) = World::new().await else { return };
    let gifter = w.user("7301").await;
    let named = w.user("7302").await;
    let hidden = w.user("7303").await;
    let orphan = w.user("7304").await;
    let paid_now = w.user("7305").await;

    let g = w.gift(&gifter, &named, false).await;
    w.period(&named, -3, 27, Some(g)).await;
    let a = w.post(None, &named).await;
    assert_eq!(a["gift"]["anonymous"], false, "{a}");
    assert_eq!(
        a["gift"]["gifter"]["id"],
        w.db.public(gifter.id).await.as_str()
    );
    assert_eq!(a["gift"]["gifter"]["displayName"], "user7301");
    let (_, body, _) = w.rest(None, &w.db.public(named.id).await).await;
    assert_eq!(
        body["gift"]["gifter"]["id"],
        w.db.public(gifter.id).await.as_str(),
        "{body}"
    );

    // Anonymous: no gifter, and nothing of theirs anywhere in the answer, even for the
    // recipient and billing staff.
    let g = w.gift(&gifter, &hidden, true).await;
    w.period(&hidden, -3, 27, Some(g)).await;
    let staff = w.user("7306").await;
    w.role(&["billing.view"], &staff).await;
    let gifter_public = w.db.public(gifter.id).await;
    for viewer in [None, Some(&hidden), Some(&staff)] {
        let a = w.post(viewer, &hidden).await;
        assert_eq!(
            a["gift"],
            json!({ "anonymous": true, "gifter": null }),
            "{a}"
        );
        let text = a.to_string();
        assert!(!text.contains(&gifter_public) && !text.contains(&gifter.tid()));
    }
    let (_, body, _) = w.rest(None, &w.db.public(hidden.id).await).await;
    assert!(!body.to_string().contains(&gifter_public), "{body}");

    // A named gift from an account deleted since counts as anonymous.
    let gone = w.user("7307").await;
    let g = w.gift(&gone, &orphan, false).await;
    w.period(&orphan, -3, 27, Some(g)).await;
    sqlx::query("UPDATE accounts SET deleted_at = now() WHERE id = $1")
        .bind(gone.id)
        .execute(&w.db.pool)
        .await
        .unwrap();
    let a = w.post(None, &orphan).await;
    assert_eq!(
        a["gift"],
        json!({ "anonymous": true, "gifter": null }),
        "{a}"
    );
    assert_eq!(a["subscribed"], true);

    // A gift queued behind paid time: the time running now is paid, so no gift yet.
    let g = w.gift(&gifter, &paid_now, false).await;
    w.period(&paid_now, -3, 27, None).await;
    w.period(&paid_now, 27, 57, Some(g)).await;
    let a = w.post(None, &paid_now).await;
    assert_eq!(a["gift"], Value::Null, "{a}");
    w.db.close().await;
}

#[tokio::test]
async fn a_hidden_account_shows_only_to_itself_and_billing_staff() {
    let Some(w) = World::new().await else { return };
    let alice = w.user("7401").await;
    let stranger = w.user("7402").await;
    let staff = w.user("7403").await;
    w.role(&["billing.view"], &staff).await;
    w.period(&alice, -10, 20, None).await;
    // A block that is still on: the profile hides the account. (One that has run out counts as
    // no block anywhere, `accounts::ACCOUNT`, so it shows again.)
    sqlx::query(
        "UPDATE accounts SET blocked_at = now() - interval '1 day',
                blocked_until = now() + interval '1 day' WHERE id = $1",
    )
    .bind(alice.id)
    .execute(&w.db.pool)
    .await
    .unwrap();
    let alice_public = w.db.public(alice.id).await;

    assert_eq!(w.post(None, &alice).await, Value::Null);
    assert_eq!(w.post(Some(&stranger), &alice).await, Value::Null);
    let (status, _, _) = w.rest(None, &alice_public).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _, _) = w.rest(Some(&stranger), &alice_public).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Billing staff see the real data; their answers stay private. (The blocked account has no
    // live session of its own to ask with.)
    let a = w.post(Some(&staff), &alice).await;
    assert_eq!(a["subscribed"], true, "{a}");
    assert_eq!(a["streakDays"], 10);
    let (status, body, control) = w.rest(Some(&staff), &alice_public).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["streak_days"], 10);
    assert!(control.starts_with("private"), "{control}");
    w.db.close().await;
}
