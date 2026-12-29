//! Possible alt accounts and IP restrictions (ADR 0097), through the real router against a real
//! Postgres; runs when `CYEX_TV_TEST_DATABASE_URL` is set (CI sets it), skips otherwise.

mod common;

use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::Request;
use chrono::Duration;
use common::TestDb;
use cyex_tv_api::limits::{Limits, Rates};
use cyex_tv_api::state::AppState;
use cyex_tv_auth::{Auth, AuthConfig, tokens};
use cyex_tv_db::accounts::{self, Profile};
use cyex_tv_db::sessions::{self, SessionKind};
use cyex_tv_db::{ip_restrictions, roles, seen};
use cyex_tv_shared::model::Platform;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;

const ALTS: &str = "query($a: String!) { linkedAccounts(accountId: $a) {
    account { id } confidence blocked reasons { kind address sameDevice accounts } } }";
const ADDRESSES: &str = "query($a: String!) { accountAddresses(accountId: $a) {
    address accounts restrictions { id kind } } }";
const RUNNING: &str = "{ ipRestrictions { id address kind reason endsAt createdBy } }";
const PLACE: &str =
    "mutation($i: IpRestrictionInput!) { placeIpRestriction(input: $i) { id address endsAt } }";
const LIFT: &str = "mutation($id: String!) { liftIpRestriction(id: $id) }";
const ME: &str = "{ me { id } }";

const OFFICE: &str = "198.51.100.1";
const HOME: &str = "203.0.113.7";

struct User {
    id: Uuid,
    /// The ID the API shows (a Snowflake, ADR 0027).
    public: String,
    token: String,
}

impl User {
    fn tid(&self) -> String {
        self.public.clone()
    }
}

struct World {
    db: TestDb,
    app: Router,
}

fn code(r: &Value) -> &str {
    r["errors"][0]["extensions"]["code"]
        .as_str()
        .unwrap_or_default()
}

impl World {
    async fn new() -> Option<Self> {
        let db = TestDb::new().await?;
        let cfg = AuthConfig::from_source(|k| {
            (k == "CYEX_TV_OWNER_IDS").then(|| "twitch:9000".to_owned())
        })
        .unwrap();
        let state = AppState::new(db.pool.clone(), Arc::new(Auth::new(cfg).unwrap()))
            .with_limits(Limits::new(Rates::default(), true));
        Some(Self {
            app: cyex_tv_api::app(state),
            db,
        })
    }

    async fn user(&self, twitch_id: &str, position: i32, perms: &[&str]) -> User {
        let mut conn = self.db.conn().await;
        let login = format!("user{twitch_id}");
        let id = accounts::sign_in(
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
        .unwrap()
        .account
        .id;
        if !perms.is_empty() {
            let role = roles::create(
                &mut conn,
                &roles::NewRole {
                    name: &format!("staff {twitch_id}"),
                    description: None,
                    position,
                    permissions: perms,
                    created_by: None,
                },
            )
            .await
            .unwrap();
            roles::assign(&mut conn, id, role.id, None).await.unwrap();
        }
        let token = tokens::random_token();
        sessions::create(
            &mut conn,
            &tokens::hash(&token),
            id,
            SessionKind::Site,
            Duration::days(1),
        )
        .await
        .unwrap();
        User {
            id,
            public: self.db.public(id).await,
            token,
        }
    }

    async fn ask(&self, user: &User, ip: &str, query: &str, variables: Value) -> Value {
        let request = Request::post("/v1/gql")
            .header("content-type", "application/json")
            .header("origin", "https://cyex.tv")
            .header("user-agent", "Firefox 150")
            .header("cf-connecting-ip", ip)
            .header(
                "cookie",
                format!("{}={}", cyex_tv_auth::cookies::SESSION, user.token),
            )
            .body(Body::from(
                json!({ "query": query, "variables": variables }).to_string(),
            ))
            .unwrap();
        let response = self.app.clone().oneshot(request).await.unwrap();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        serde_json::from_slice(&bytes).unwrap_or_default()
    }

    async fn signed_in(&self, user: &User, ip: &str) -> bool {
        self.ask(user, ip, ME, json!({})).await["data"]["me"]["id"].is_string()
    }

    async fn place(&self, staff: &User, address: &str, kind: &str, until: Option<&str>) -> Value {
        let input = json!({ "address": address, "kind": kind, "until": until, "reason": "abuse" });
        self.ask(staff, OFFICE, PLACE, json!({ "i": input })).await
    }
}

#[tokio::test]
async fn alts_are_found_by_browser_login_and_address() {
    let Some(w) = World::new().await else { return };
    let staff = w.user("1", 50, &["users.linked_accounts"]).await;
    let none = w.user("2", 40, &["users.view", "users.restrict"]).await;
    let a = w.user("10", 0, &[]).await;
    let same_browser = w.user("11", 0, &[]).await;
    let same_home = w.user("12", 0, &[]).await;
    let moved = w.user("13", 0, &[]).await;
    let stranger = w.user("14", 0, &[]).await;
    let senior = w.user("15", 60, &["users.view"]).await;
    let owner = w.user("9000", 0, &[]).await;
    for (user, ip) in [
        (&a, HOME),
        (&same_home, HOME),
        (&senior, HOME),
        (&owner, HOME),
        (&stranger, "203.0.113.99"),
        // An IPv6 address counts as its /64; private ones aren't kept.
        (&a, "2001:db8:1:2::5"),
        (&a, "10.0.0.4"),
    ] {
        assert!(w.signed_in(user, ip).await);
    }
    {
        let mut conn = w.db.conn().await;
        for user in [&a, &same_browser] {
            seen::note(&mut conn, user.id, seen::Kind::Browser, "abc", None)
                .await
                .unwrap();
        }
        // A login that was first on `moved` is on `a` now.
        for user in [&moved, &a] {
            sqlx::query(
                "INSERT INTO identities (account_id, platform, platform_user_id, login, display_name)
                 VALUES ($1, 'kick', '77', 'k', 'k')",
            )
            .bind(user.id)
            .execute(&mut *conn)
            .await
            .unwrap();
            if user.id == moved.id {
                sqlx::query("DELETE FROM identities WHERE platform = 'kick'")
                    .execute(&mut *conn)
                    .await
                    .unwrap();
            }
        }
    }
    let of = json!({ "a": a.tid() });

    // Its own permission: neither users.view nor users.restrict includes it.
    for q in [ALTS, ADDRESSES] {
        let r = w.ask(&none, OFFICE, q, of.clone()).await;
        assert_eq!(code(&r), "forbidden", "{r}");
    }

    let r = w.ask(&staff, OFFICE, ALTS, of.clone()).await;
    let found = r["data"]["linkedAccounts"]
        .as_array()
        .expect("a list")
        .clone();
    let by = |u: &User| found.iter().find(|l| l["account"]["id"] == json!(u.tid()));
    assert_eq!(found.len(), 3, "{r}");
    assert_eq!(by(&same_browser).unwrap()["confidence"], "STRONG");
    assert_eq!(by(&moved).unwrap()["reasons"][0]["kind"], "LOGIN");
    let home = by(&same_home).unwrap();
    assert_eq!(home["confidence"], "LIKELY", "{home}");
    assert_eq!(home["reasons"][0]["address"], HOME);
    // Someone above the caller, and an owner, are left out; the owner sees them.
    assert!(by(&senior).is_none() && by(&owner).is_none());
    let r = w.ask(&owner, OFFICE, ALTS, of.clone()).await;
    assert!(r.to_string().contains(&senior.tid()), "{r}");

    // And both ways round.
    let r = w
        .ask(&staff, OFFICE, ALTS, json!({ "a": moved.tid() }))
        .await;
    assert_eq!(r["data"]["linkedAccounts"][0]["account"]["id"], a.tid());

    let r = w.ask(&staff, OFFICE, ADDRESSES, of).await;
    let mut listed: Vec<&str> = r["data"]["accountAddresses"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["address"].as_str().unwrap())
        .collect();
    listed.sort_unstable();
    assert_eq!(listed, ["2001:db8:1:2::/64", HOME]);

    for (who, want) in [(&senior, "not_below_you"), (&owner, "owner_protected")] {
        let r = w
            .ask(&staff, OFFICE, ADDRESSES, json!({ "a": who.tid() }))
            .await;
        assert_eq!(code(&r), want, "{r}");
    }
    w.db.close().await;
}

#[tokio::test]
async fn an_address_is_restricted_for_a_time_or_for_good() {
    let Some(w) = World::new().await else { return };
    let staff = w.user("1", 50, &["users.restrict_ips"]).await;
    let alts_only = w
        .user("2", 40, &["users.linked_accounts", "users.restrict"])
        .await;
    let user = w.user("10", 0, &[]).await;
    let senior = w.user("15", 60, &["users.view"]).await;
    let owner = w.user("9000", 0, &[]).await;
    assert!(w.signed_in(&user, HOME).await);
    assert!(w.signed_in(&senior, "203.0.113.60").await);

    let r = w.place(&alts_only, HOME, "SIGN_IN", None).await;
    assert_eq!(code(&r), "forbidden", "{r}");
    for (address, until, want) in [
        ("10.0.0.1", None, "bad_address"),
        ("203.0.113.0/24", None, "bad_address"),
        (OFFICE, None, "own_address"),
        ("203.0.113.60", None, "staff_address"),
        (HOME, Some("2020-01-01T00:00:00Z"), "bad_time"),
    ] {
        let r = w.place(&staff, address, "SIGN_IN", until).await;
        assert_eq!(code(&r), want, "{address}: {r}");
    }

    // For good: the session counts as signed out there, works elsewhere, and again after the lift.
    let r = w.place(&staff, HOME, "SIGN_IN", None).await;
    let first = r["data"]["placeIpRestriction"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(r["data"]["placeIpRestriction"]["endsAt"].is_null());
    assert!(!w.signed_in(&user, HOME).await);
    assert!(w.signed_in(&user, "203.0.113.8").await);
    // The public API still answers there.
    let r = w
        .ask(&user, HOME, "{ meta { __typename } }", json!({}))
        .await;
    assert!(r["errors"].is_null(), "{r}");

    // Placing the same kind again replaces it.
    let soon = (chrono::Utc::now() + Duration::hours(1)).to_rfc3339();
    let r = w.place(&staff, HOME, "SIGN_IN", Some(&soon)).await;
    let second = r["data"]["placeIpRestriction"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let r = w.ask(&staff, OFFICE, RUNNING, json!({})).await;
    let running = r["data"]["ipRestrictions"].as_array().unwrap();
    assert_eq!(running.len(), 1, "{r}");
    assert_eq!(running[0]["id"], json!(second));
    assert_eq!(running[0]["createdBy"], json!(staff.tid()));
    let lift = |id: &str| {
        let v = json!({ "id": id });
        w.ask(&staff, OFFICE, LIFT, v)
    };
    assert_eq!(lift(&first).await["data"]["liftIpRestriction"], false);
    assert_eq!(lift(&second).await["data"]["liftIpRestriction"], true);
    assert!(w.signed_in(&user, HOME).await);

    // A timed one ends on its own.
    w.place(&staff, HOME, "SIGN_IN", Some(&soon)).await;
    assert!(!w.signed_in(&user, HOME).await);
    let mut conn = w.db.conn().await;
    sqlx::query(
        "UPDATE ip_restrictions SET created_at = now() - interval '2 hours',
                ends_at = now() - interval '1 second' WHERE lifted_at IS NULL",
    )
    .execute(&mut *conn)
    .await
    .unwrap();
    assert!(w.signed_in(&user, HOME).await);

    // Uploads: signed in, but no uploading.
    w.place(&staff, HOME, "UPLOADS", None).await;
    assert!(w.signed_in(&user, HOME).await);
    let holds = ip_restrictions::holds(&mut conn, HOME).await.unwrap();
    assert!(holds.uploads && !holds.sign_in && !holds.new_accounts);
    let upload = Request::post("/v1/emotes")
        .header("origin", "https://cyex.tv")
        .header("cf-connecting-ip", HOME)
        .header(
            "cookie",
            format!("{}={}", cyex_tv_auth::cookies::SESSION, user.token),
        )
        .header("content-type", "multipart/form-data; boundary=x")
        .body(Body::from("--x--\r\n"))
        .unwrap();
    let response = w.app.clone().oneshot(upload).await.unwrap();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let r: Value = serde_json::from_slice(&bytes).unwrap_or_default();
    assert_eq!(r["error"], "ip_restricted", "{r}");

    // An owner is never stopped, and an address they use can't be restricted by others.
    w.place(&staff, HOME, "SIGN_IN", None).await;
    assert!(!w.signed_in(&user, HOME).await);
    assert!(w.signed_in(&owner, HOME).await);
    let r = w.place(&staff, HOME, "NEW_ACCOUNTS", None).await;
    assert_eq!(code(&r), "staff_address", "{r}");

    // The log says who and what, never the address.
    let log: Vec<String> =
        sqlx::query_scalar("SELECT row_to_json(l)::text FROM audit_log l WHERE action LIKE 'ip.%'")
            .fetch_all(&mut *conn)
            .await
            .unwrap();
    assert_eq!(log.len(), 6, "{log:?}");
    assert!(log.iter().all(|l| !l.contains(HOME)), "{log:?}");
    drop(conn);
    w.db.close().await;
}

/// An account waiting for its deletion can come back, so staff still see where it was used from.
#[tokio::test]
async fn an_account_waiting_for_its_deletion_is_still_looked_up() {
    let Some(w) = World::new().await else { return };
    let staff = w.user("21", 50, &["users.linked_accounts"]).await;
    let target = w.user("22", 0, &[]).await;
    assert!(w.signed_in(&target, HOME).await);
    let of = json!({ "a": target.tid() });
    for (erase_after, want) in [("now() + interval '30 days'", ""), ("NULL", "not_found")] {
        let mut conn = w.db.conn().await;
        sqlx::query(&format!(
            "UPDATE accounts SET deleted_at = now(), erase_after = {erase_after} WHERE id = $1"
        ))
        .bind(target.id)
        .execute(&mut *conn)
        .await
        .unwrap();
        drop(conn);
        let r = w.ask(&staff, OFFICE, ADDRESSES, of.clone()).await;
        assert_eq!(code(&r), want, "{r}");
    }
    w.db.close().await;
}
