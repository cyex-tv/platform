//! API tokens staff make for people (ADR 0091), through the real router against a real Postgres;
//! runs when `CYEX_TV_TEST_DATABASE_URL` is set (CI sets it), skips otherwise.

mod common;

use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use chrono::Duration;
use common::TestDb;
use cyex_tv_api::state::AppState;
use cyex_tv_auth::{Auth, AuthConfig, tokens};
use cyex_tv_db::accounts::{self, Profile};
use cyex_tv_db::sessions::{self, SessionKind};
use cyex_tv_db::{ids, issued_tokens, roles};
use cyex_tv_shared::model::Platform;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;

const CREATE: &str = "mutation($a: String!, $n: String!, $e: String) {
    createIssuedToken(accountId: $a, input: { name: $n, expiresAt: $e }) { id name expiresAt expired revealedAt createdById }
}";
const LIST: &str =
    "query($a: String!) { accountIssuedTokens(accountId: $a) { id name createdById } }";
const DELETE: &str = "mutation($id: String!) { deleteIssuedToken(id: $id) }";
const MINE: &str = "{ myIssuedTokens { id name expiresAt revealedAt lastUsedAt createdById } }";
const REVEAL: &str = "mutation($id: String!) { revealIssuedToken(id: $id) { token tokenType issuedToken { id revealedAt } } }";
const REVOKE: &str = "mutation($id: String!) { revokeIssuedToken(id: $id) }";
const ME: &str = "{ me { id permissions } }";

struct User {
    id: Uuid,
    token: String,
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
        let cfg = AuthConfig::from_source(|_| None).unwrap();
        let state = AppState::new(db.pool.clone(), Arc::new(Auth::new(cfg).unwrap()));
        Some(Self {
            app: cyex_tv_api::app(state),
            db,
        })
    }

    /// Holds `perms` through one role; those about tokens come with a more senior one, since staff
    /// reach accounts below them only.
    async fn user(&self, twitch_id: &str, perms: &[&str]) -> User {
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
                    position: if perms.iter().any(|p| p.starts_with("users.api_tokens")) {
                        20
                    } else {
                        10
                    },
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
        User { id, token }
    }

    async fn send(
        &self,
        auth: (&str, String),
        query: &str,
        variables: Value,
    ) -> (StatusCode, Value) {
        let request = Request::post("/v1/gql")
            .header("content-type", "application/json")
            .header("origin", "https://cyex.tv")
            .header(auth.0, auth.1)
            .body(Body::from(
                json!({ "query": query, "variables": variables }).to_string(),
            ))
            .unwrap();
        let response = self.app.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (status, serde_json::from_slice(&bytes).unwrap_or_default())
    }

    async fn site(&self, user: &User, query: &str, variables: Value) -> Value {
        let cookie = format!("{}={}", cyex_tv_auth::cookies::SESSION, user.token);
        self.send(("cookie", cookie), query, variables).await.1
    }

    async fn bearer(&self, token: &str, query: &str, variables: Value) -> Value {
        self.send(
            ("authorization", format!("Bearer {token}")),
            query,
            variables,
        )
        .await
        .1
    }

    /// Whether the token still signs in as someone.
    async fn works(&self, token: &str) -> bool {
        self.bearer(token, ME, json!({})).await["data"]["me"]["id"].is_string()
    }

    async fn make(&self, staff: &User, to: &User, name: &str) -> String {
        let r = self
            .site(
                staff,
                CREATE,
                json!({ "a": ids::to_text(to.id), "n": name }),
            )
            .await;
        r["data"]["createIssuedToken"]["id"]
            .as_str()
            .unwrap_or_else(|| panic!("{r}"))
            .to_owned()
    }

    async fn reveal(&self, user: &User, id: &str) -> String {
        let r = self.site(user, REVEAL, json!({ "id": id })).await;
        r["data"]["revealIssuedToken"]["token"]
            .as_str()
            .unwrap_or_else(|| panic!("{r}"))
            .to_owned()
    }
}

#[tokio::test]
async fn staff_make_tokens_their_owner_shows_once_and_revokes() {
    let Some(w) = World::new().await else { return };
    let staff = w.user("3001", &["users.api_tokens"]).await;
    // The person is staff themselves: the token must not carry that.
    let user = w.user("3002", &["users.view"]).await;
    let other = w.user("3003", &["users.sessions"]).await;
    let account = ids::to_text(user.id);

    // The permission, and a real expiry.
    let r = w
        .site(&other, CREATE, json!({ "a": account, "n": "bot" }))
        .await;
    assert_eq!(code(&r), "forbidden", "{r}");
    let r = w.site(&other, LIST, json!({ "a": account })).await;
    assert_eq!(code(&r), "forbidden", "{r}");
    for end in ["2020-01-01T00:00:00Z", "soon"] {
        let r = w
            .site(
                &staff,
                CREATE,
                json!({ "a": account, "n": "bot", "e": end }),
            )
            .await;
        assert_eq!(code(&r), "bad_time", "{r}");
    }

    // Two at once: one for good, one with an end.
    let forever = w.make(&staff, &user, "Chat bot").await;
    let r = w
        .site(
            &staff,
            CREATE,
            json!({ "a": account, "n": "Overlay", "e": "2999-01-01T00:00:00Z" }),
        )
        .await;
    let made = &r["data"]["createIssuedToken"];
    assert_eq!(made["expired"], false, "{r}");
    assert!(made["revealedAt"].is_null());
    let timed = made["id"].as_str().unwrap().to_owned();

    // The owner sees both and is told; who made them stays with staff.
    let r = w.site(&user, MINE, json!({})).await;
    let mine = r["data"]["myIssuedTokens"].as_array().unwrap();
    assert_eq!(mine.len(), 2, "{r}");
    assert!(mine[0]["expiresAt"].is_null());
    assert!(mine[1]["expiresAt"].as_str().unwrap().starts_with("2999"));
    assert!(mine[0]["createdById"].is_null());
    let mut conn = w.db.conn().await;
    let told: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM notifications WHERE kind = 'account.api_token_added' AND account_id = $1",
    )
    .bind(user.id)
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    assert_eq!(told, 2);
    drop(conn);

    // Only the owner shows it, and only once.
    for who in [&staff, &other] {
        let r = w.site(who, REVEAL, json!({ "id": forever })).await;
        assert_eq!(code(&r), "not_found", "{r}");
    }
    let token = w.reveal(&user, &forever).await;
    let r = w.site(&user, REVEAL, json!({ "id": forever })).await;
    assert_eq!(code(&r), "not_found", "{r}");

    // It acts as the person, without staff permissions or website-only actions.
    let r = w.bearer(&token, ME, json!({})).await;
    assert!(r["data"]["me"]["id"].is_string(), "{r}");
    assert!(
        !r["data"]["me"]["permissions"]
            .to_string()
            .contains("users.view"),
        "{r}"
    );
    let r = w.bearer(&token, REVEAL, json!({ "id": timed })).await;
    assert_eq!(code(&r), "website_only", "{r}");
    let r = w.bearer(&token, REVOKE, json!({ "id": timed })).await;
    assert_eq!(code(&r), "website_only", "{r}");
    // As a cookie it is nothing.
    let r = w
        .site(
            &User {
                id: user.id,
                token: token.clone(),
            },
            MINE,
            json!({}),
        )
        .await;
    assert_eq!(code(&r), "signed_out", "{r}");

    // The person's own 3-day token and signing out leave it alone.
    let r = w
        .site(
            &user,
            "mutation { createConsoleToken { token } }",
            json!({}),
        )
        .await;
    let own = r["data"]["createConsoleToken"]["token"]
        .as_str()
        .unwrap()
        .to_owned();
    w.site(&user, "mutation { signOutEverywhere }", json!({}))
        .await;
    assert!(!w.works(&own).await);
    assert!(w.works(&token).await);

    // Someone else can't revoke it; staff can.
    let r = w.site(&other, REVOKE, json!({ "id": forever })).await;
    assert_eq!(r["data"]["revokeIssuedToken"], false, "{r}");
    let r = w.site(&other, DELETE, json!({ "id": forever })).await;
    assert_eq!(code(&r), "forbidden", "{r}");
    let r = w.site(&staff, DELETE, json!({ "id": forever })).await;
    assert_eq!(r["data"]["deleteIssuedToken"], true, "{r}");
    assert!(!w.works(&token).await);
    w.db.close().await;
}

#[tokio::test]
async fn tokens_end_on_revoke_expiry_and_block_and_are_limited() {
    let Some(w) = World::new().await else { return };
    let staff = w.user("3101", &["users.api_tokens"]).await;
    let user = w.user("3102", &[]).await;

    // The owner's own revoke, and signing out with the token itself, end that one only.
    let a = w.make(&staff, &user, "a").await;
    let b = w.make(&staff, &user, "b").await;
    let c = w.make(&staff, &user, "c").await;
    let (ta, tb, tc) = (
        w.reveal(&user, &a).await,
        w.reveal(&user, &b).await,
        w.reveal(&user, &c).await,
    );
    let r = w.site(&user, REVOKE, json!({ "id": a })).await;
    assert_eq!(r["data"]["revokeIssuedToken"], true, "{r}");
    assert!(!w.works(&ta).await);
    let r = w
        .bearer(&tb, "mutation { signOutEverywhere }", json!({}))
        .await;
    assert_eq!(r["data"]["signOutEverywhere"], 1, "{r}");
    assert!(!w.works(&tb).await);
    assert!(w.works(&tc).await);
    assert!(
        w.site(&user, MINE, json!({})).await["data"]["myIssuedTokens"].is_array(),
        "the website stays signed in"
    );

    // Expired: refused, still listed, cleaned up a month later.
    let mut conn = w.db.conn().await;
    let expire = |ago: &'static str| {
        format!(
            "UPDATE issued_tokens SET created_at = now() - interval '90 days', expires_at = now() - interval '{ago}'"
        )
    };
    sqlx::query(&expire("1 minute"))
        .execute(&mut *conn)
        .await
        .unwrap();
    assert!(!w.works(&tc).await);
    assert_eq!(issued_tokens::delete_expired(&mut conn).await.unwrap(), 0);
    sqlx::query(&expire("31 days"))
        .execute(&mut *conn)
        .await
        .unwrap();
    assert_eq!(issued_tokens::delete_expired(&mut conn).await.unwrap(), 1);

    // 20 per account.
    for i in 0..20 {
        w.make(&staff, &user, &format!("t{i}")).await;
    }
    let r = w
        .site(
            &staff,
            CREATE,
            json!({ "a": ids::to_text(user.id), "n": "one more" }),
        )
        .await;
    assert_eq!(code(&r), "too_many_api_tokens", "{r}");

    // A block stops them.
    let r = w.site(&user, MINE, json!({})).await;
    let first = r["data"]["myIssuedTokens"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let token = w.reveal(&user, &first).await;
    assert!(w.works(&token).await);
    accounts::set_blocked(&mut conn, user.id, true)
        .await
        .unwrap();
    assert!(!w.works(&token).await);
    drop(conn);
    w.db.close().await;
}

#[tokio::test]
async fn viewing_making_and_revoking_tokens_are_separate_permissions() {
    let Some(w) = World::new().await else { return };
    let all = w.user("3901", &["users.api_tokens"]).await;
    let viewer = w.user("3902", &["users.api_tokens_view"]).await;
    let maker = w.user("3903", &["users.api_tokens_create"]).await;
    let revoker = w.user("3904", &["users.api_tokens_revoke"]).await;
    let user = w.user("3905", &[]).await;
    let account = ids::to_text(user.id);
    let token = w.make(&all, &user, "bot").await;

    // Each of them sees the list.
    for who in [&viewer, &maker, &revoker] {
        let r = w.site(who, LIST, json!({ "a": account })).await;
        assert_eq!(
            r["data"]["accountIssuedTokens"].as_array().unwrap().len(),
            1,
            "{r}"
        );
    }
    for who in [&viewer, &revoker] {
        let r = w
            .site(who, CREATE, json!({ "a": account, "n": "no" }))
            .await;
        assert_eq!(code(&r), "forbidden", "{r}");
    }
    for who in [&viewer, &maker] {
        let r = w.site(who, DELETE, json!({ "id": token })).await;
        assert_eq!(code(&r), "forbidden", "{r}");
    }
    w.make(&maker, &user, "second").await;
    let r = w.site(&revoker, DELETE, json!({ "id": token })).await;
    assert_eq!(r["data"]["deleteIssuedToken"], true, "{r}");
    w.db.close().await;
}

#[tokio::test]
async fn a_token_staff_take_back_is_told_to_its_owner() {
    let Some(w) = World::new().await else { return };
    let staff = w.user("3901", &["users.api_tokens"]).await;
    let user = w.user("3902", &[]).await;
    let bot = w.make(&staff, &user, "Chat bot").await;
    let overlay = w.make(&staff, &user, "Overlay").await;
    let r = w.site(&staff, DELETE, json!({ "id": bot })).await;
    assert_eq!(r["data"]["deleteIssuedToken"], true, "{r}");
    // Their own doing needs no notice.
    let r = w.site(&user, REVOKE, json!({ "id": overlay })).await;
    assert_eq!(r["data"]["revokeIssuedToken"], true, "{r}");

    let mut conn = w.db.conn().await;
    let told: Vec<String> = sqlx::query_scalar(
        "SELECT payload ->> 'name' FROM notifications
          WHERE account_id = $1 AND kind = 'account.api_token_revoked'",
    )
    .bind(user.id)
    .fetch_all(&mut *conn)
    .await
    .unwrap();
    assert_eq!(told, ["Chat bot"]);
    drop(conn);
    w.db.close().await;
}

#[tokio::test]
async fn staff_reach_the_tokens_of_accounts_below_them_only() {
    let Some(w) = World::new().await else { return };
    let staff = w.user("3911", &["users.api_tokens"]).await;
    let peer = w.user("3912", &["users.api_tokens"]).await;
    let junior = w.user("3913", &["users.view"]).await;
    // Their own, and someone below them.
    let own = w.make(&peer, &peer, "own").await;
    let token = w.reveal(&peer, &own).await;
    w.make(&staff, &junior, "bot").await;

    let p = ids::to_text(peer.id);
    let r = w.site(&staff, LIST, json!({ "a": p })).await;
    assert_eq!(code(&r), "not_below_you", "{r}");
    let r = w
        .site(&staff, CREATE, json!({ "a": p, "n": "extra" }))
        .await;
    assert_eq!(code(&r), "not_below_you", "{r}");
    let r = w.site(&staff, DELETE, json!({ "id": own })).await;
    assert_eq!(code(&r), "not_below_you", "{r}");
    assert!(w.works(&token).await);
    let r = w.site(&peer, DELETE, json!({ "id": own })).await;
    assert_eq!(r["data"]["deleteIssuedToken"], true, "{r}");
    w.db.close().await;
}
