//! Favorite emotes: a private, ordered list of keys per account, changed in one step, and the
//! browser extension's device sign-in, which may do that and nothing else. Through the real router
//! against a real Postgres; runs when `CYEX_TV_TEST_DATABASE_URL` is set (CI sets it) and skips
//! otherwise.

mod common;

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration as Wait;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use chrono::Duration;
use common::TestDb;
use cyex_tv_api::limits::{Limits, Rates};
use cyex_tv_api::state::AppState;
use cyex_tv_auth::{Auth, AuthConfig, cookies, tokens};
use cyex_tv_db::accounts::{self, Profile};
use cyex_tv_db::emotes::{self, NewEmote};
use cyex_tv_db::sessions::{self, SessionKind};
use cyex_tv_db::{issued_tokens, roles};
use cyex_tv_shared::model::{EmoteState, Platform};
use cyex_tv_shared::ratelimit::Rate;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;

const SITE: &str = "https://cyex.tv";
const DEVICE_GRANT: &str = "urn:ietf:params:oauth:grant-type:device_code";
const EXTENSION: &str = "cyextv-extension";
const SCOPE: &str = "emotes.favorites";

const LIST: &str = "{ myFavoriteEmotes { accountId keys version limit accountName } }";
const CHANGE: &str = "mutation($a: [String!], $r: [String!]) {
    changeFavoriteEmotes(add: $a, remove: $r) { accountId keys version limit accountName }
}";

struct User {
    id: Uuid,
    login: String,
    site: String,
}

struct World {
    db: TestDb,
    app: Router,
}

struct Answer {
    status: StatusCode,
    body: Value,
}

struct Tokens {
    access: String,
    refresh: String,
}

#[derive(Debug, PartialEq)]
struct Favorites {
    keys: Vec<String>,
    version: i64,
}

fn code(r: &Value) -> &str {
    r["errors"][0]["extensions"]["code"]
        .as_str()
        .unwrap_or_default()
}

fn ok(r: &Value) {
    assert!(r["errors"].is_null(), "{r}");
}

/// A refused field gives no value. Only the favorites asked for beside it may be there.
fn nothing_else(query: &str, r: &Value) {
    for (field, value) in r["data"].as_object().into_iter().flatten() {
        assert!(
            value.is_null() || field == "myFavoriteEmotes",
            "{query}: {r}"
        );
    }
}

fn form(pairs: &[(&str, &str)]) -> String {
    url::form_urlencoded::Serializer::new(String::new())
        .extend_pairs(pairs)
        .finish()
}

/// `n` distinct keys starting at `from`.
fn keys(from: usize, n: usize) -> Vec<String> {
    (from..from + n).map(|i| format!("7tv:e{i}")).collect()
}

fn favorites(r: &Value, field: &str) -> Favorites {
    ok(r);
    let f = &r["data"][field];
    assert_eq!(f["limit"], 1000, "{r}");
    Favorites {
        keys: f["keys"]
            .as_array()
            .unwrap_or_else(|| panic!("{r}"))
            .iter()
            .map(|k| k.as_str().unwrap().to_owned())
            .collect(),
        version: f["version"].as_i64().unwrap(),
    }
}

impl World {
    async fn new() -> Option<Self> {
        Self::with_rates(Rates::default()).await
    }

    async fn with_rates(rates: Rates) -> Option<Self> {
        let db = TestDb::new().await?;
        let cfg = AuthConfig::from_source(|_| None).unwrap();
        let state = AppState::new(db.pool.clone(), Arc::new(Auth::new(cfg).unwrap()))
            .with_limits(Limits::new(rates, false));
        Some(Self {
            app: cyex_tv_api::app(state),
            db,
        })
    }

    /// A Twitch user `user<id>` with a website session.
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
        let site = tokens::random_token();
        sessions::create(
            &mut conn,
            &tokens::hash(&site),
            signed.account.id,
            SessionKind::Site,
            Duration::days(30),
        )
        .await
        .unwrap();
        User {
            id: signed.account.id,
            login,
            site,
        }
    }

    async fn send(&self, request: Request<Body>) -> Answer {
        let response = self.app.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        Answer { status, body }
    }

    async fn post(&self, headers: &[(&str, String)], query: &str, variables: Value) -> Value {
        let mut request = Request::post("/v1/gql").header("content-type", "application/json");
        for (name, value) in headers {
            request = request.header(*name, value);
        }
        let a = self
            .send(
                request
                    .body(Body::from(
                        json!({ "query": query, "variables": variables }).to_string(),
                    ))
                    .unwrap(),
            )
            .await;
        assert_eq!(a.status, StatusCode::OK, "{}", a.body);
        a.body
    }

    async fn gql(&self, bearer: &str, query: &str, variables: Value) -> Value {
        let auth = [("authorization", format!("Bearer {bearer}"))];
        self.post(&auth, query, variables).await
    }

    /// A query over `GET`, as anyone may send it with a token.
    async fn gql_get(&self, bearer: &str, query: &str) -> Answer {
        self.send(
            Request::get(format!("/v1/gql?{}", form(&[("query", query)])))
                .header("authorization", format!("Bearer {bearer}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
    }

    async fn site(&self, user: &User, query: &str, variables: Value) -> Value {
        let headers = [
            ("origin", SITE.to_owned()),
            ("cookie", format!("{}={}", cookies::SESSION, user.site)),
        ];
        self.post(&headers, query, variables).await
    }

    async fn change(&self, user: &User, add: &[String], remove: &[String]) -> Value {
        self.site(user, CHANGE, json!({ "a": add, "r": remove }))
            .await
    }

    async fn changed(&self, user: &User, add: &[String], remove: &[String]) -> Favorites {
        favorites(
            &self.change(user, add, remove).await,
            "changeFavoriteEmotes",
        )
    }

    async fn list(&self, user: &User) -> Favorites {
        favorites(&self.site(user, LIST, json!({})).await, "myFavoriteEmotes")
    }

    async fn stored(&self, user: &User) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM emote_favorites WHERE account_id = $1")
            .bind(user.id)
            .fetch_one(&self.db.pool)
            .await
            .unwrap()
    }

    async fn form_post(&self, path: &str, pairs: &[(&str, &str)]) -> Answer {
        self.send(
            Request::post(path)
                .header("content-type", "application/x-www-form-urlencoded")
                .header("user-agent", "extension/1.0")
                .body(Body::from(form(pairs)))
                .unwrap(),
        )
        .await
    }

    async fn approve(&self, user: &User, user_code: &str, shown: &[&str]) -> Answer {
        self.send(
            Request::post("/v1/auth/app/device/approve")
                .header("content-type", "application/json")
                .header("origin", SITE)
                .header("cookie", format!("{}={}", cookies::SESSION, user.site))
                .body(Body::from(
                    json!({ "userCode": user_code, "scopes": shown, "allow": true }).to_string(),
                ))
                .unwrap(),
        )
        .await
    }

    /// The extension's device sign-in, allowed by `user`.
    async fn extension(&self, user: &User) -> Tokens {
        let d = self
            .form_post("/v1/auth/app/device", &[("client_id", EXTENSION)])
            .await;
        assert_eq!(d.status, StatusCode::OK, "{}", d.body);
        let user_code = d.body["user_code"].as_str().unwrap();
        let a = self.approve(user, user_code, &[SCOPE]).await;
        assert_eq!(a.status, StatusCode::OK, "{}", a.body);
        let t = self
            .form_post(
                "/v1/auth/app/token",
                &[
                    ("grant_type", DEVICE_GRANT),
                    ("client_id", EXTENSION),
                    ("device_code", d.body["device_code"].as_str().unwrap()),
                ],
            )
            .await;
        assert_eq!(t.status, StatusCode::OK, "{}", t.body);
        assert_eq!(t.body["scope"], SCOPE, "{}", t.body);
        Tokens {
            access: t.body["access_token"].as_str().unwrap().to_owned(),
            refresh: t.body["refresh_token"].as_str().unwrap().to_owned(),
        }
    }
}

#[tokio::test]
async fn signed_out_reads_and_changes_nothing() {
    let Some(w) = World::new().await else { return };
    for (query, variables) in [
        (LIST, json!({})),
        (CHANGE, json!({ "a": ["7tv:abc"], "r": [] })),
    ] {
        let r = w.post(&[], query, variables).await;
        assert_eq!(code(&r), "signed_out", "{query}: {r}");
    }
    let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM emote_favorites")
        .fetch_one(&w.db.pool)
        .await
        .unwrap();
    assert_eq!(rows, 0);
    w.db.close().await;
}

#[tokio::test]
async fn keys_keep_the_order_added_and_the_version_grows_only_on_a_change() {
    let Some(w) = World::new().await else { return };
    let user = w.user("5101").await;
    let none: &[String] = &[];
    let s = |list: &[&str]| list.iter().map(|k| (*k).to_owned()).collect::<Vec<_>>();

    let r = w.site(&user, LIST, json!({})).await;
    assert_eq!(
        r["data"]["myFavoriteEmotes"]["accountName"],
        user.login.as_str(),
        "{r}"
    );
    assert_eq!(
        r["data"]["myFavoriteEmotes"]["accountId"],
        w.db.public(user.id).await.as_str(),
        "{r}"
    );
    let empty = w.list(&user).await;
    assert!(empty.keys.is_empty());

    let first = w
        .changed(&user, &s(&["twitch:25", "cyextv:1", "bttv:a-b_c"]), none)
        .await;
    assert_eq!(first.keys, s(&["twitch:25", "cyextv:1", "bttv:a-b_c"]));
    assert!(first.version > empty.version);

    let second = w.changed(&user, &s(&["ffz:9", "kick:7"]), none).await;
    assert_eq!(
        second.keys,
        s(&["twitch:25", "cyextv:1", "bttv:a-b_c", "ffz:9", "kick:7"])
    );
    assert!(second.version > first.version);
    assert_eq!(w.list(&user).await, second);
    let r = w
        .site(&user, "{ myFavoriteEmotes { version } }", json!({}))
        .await;
    assert_eq!(r["data"]["myFavoriteEmotes"]["version"], second.version);

    // Nothing to do: present already, missing, or nothing asked.
    assert_eq!(w.changed(&user, &s(&["cyextv:1"]), none).await, second);
    assert_eq!(w.changed(&user, none, &s(&["7tv:nope"])).await, second);
    assert_eq!(w.changed(&user, none, none).await, second);
    let r = w.site(&user, CHANGE, json!({})).await;
    assert_eq!(favorites(&r, "changeFavoriteEmotes"), second);

    let removed = w.changed(&user, none, &s(&["cyextv:1", "7tv:nope"])).await;
    assert_eq!(
        removed.keys,
        s(&["twitch:25", "bttv:a-b_c", "ffz:9", "kick:7"])
    );
    assert!(removed.version > second.version);
    assert_eq!(
        w.changed(&user, none, &s(&["cyextv:1"])).await,
        removed,
        "removing twice"
    );

    // Added again, it goes to the end; a repeat within one call counts once.
    let again = w
        .changed(&user, &s(&["cyextv:1", "cyextv:1"]), &s(&["ffz:9"]))
        .await;
    assert_eq!(
        again.keys,
        s(&["twitch:25", "bttv:a-b_c", "kick:7", "cyextv:1"])
    );
    assert!(again.version > removed.version);
    assert_eq!(w.stored(&user).await, 4);

    // The same key to add and to remove is refused, and the rest of the call with it.
    let r = w
        .change(&user, &s(&["7tv:new", "kick:7"]), &s(&["kick:7"]))
        .await;
    assert_eq!(code(&r), "bad_favorites", "{r}");
    assert_eq!(w.list(&user).await, again);
    w.db.close().await;
}

#[tokio::test]
async fn bad_keys_are_refused_and_change_nothing() {
    let Some(w) = World::new().await else { return };
    let user = w.user("5201").await;
    let longest = format!("7tv:{}", "a".repeat(64));
    let kept = w
        .changed(&user, &["cyextv:1".to_owned(), longest.clone()], &[])
        .await;
    assert_eq!(kept.keys, ["cyextv:1", longest.as_str()]);

    let bad = [
        format!("7tv:{}", "a".repeat(65)),
        format!("7tv:{}", "a".repeat(10_000)),
        String::new(),
        "7tv".to_owned(),
        "7tv:".to_owned(),
        ":abc".to_owned(),
        "youtube:abc".to_owned(),
        "7TV:abc".to_owned(),
        " 7tv:abc".to_owned(),
        "7tv:abc ".to_owned(),
        "7tv:a b".to_owned(),
        "7tv:a:b".to_owned(),
        "7tv:a.b".to_owned(),
        "7tv:a/b".to_owned(),
        "7tv:abc\n".to_owned(),
        "7tv:abc\nyoutube:x".to_owned(),
        "7tv:a\tb".to_owned(),
        "7tv:a\u{0}b".to_owned(),
        "7tv:a\u{1b}".to_owned(),
        "7tv:é".to_owned(),
        "7tv:\u{ff11}".to_owned(),
        "\u{202e}7tv:abc".to_owned(),
        "cyextv:\u{1f600}".to_owned(),
        // A cyex.tv ID is a Snowflake.
        "cyextv:01JD8XIMG00000000000000101".to_owned(),
        "cyextv:abc".to_owned(),
        "cyextv:007".to_owned(),
        "cyextv:9223372036854775808".to_owned(),
    ];
    for key in &bad {
        let r = w
            .change(&user, &["7tv:fine".to_owned(), key.clone()], &[])
            .await;
        assert_eq!(code(&r), "bad_favorites", "add {key:?}: {r}");
        let r = w
            .change(&user, &[], &["cyextv:1".to_owned(), key.clone()])
            .await;
        assert_eq!(code(&r), "bad_favorites", "remove {key:?}: {r}");
    }
    assert_eq!(w.list(&user).await, kept);
    w.db.close().await;
}

#[tokio::test]
async fn one_call_takes_200_keys_in_each_list_and_no_more() {
    let Some(w) = World::new().await else { return };
    let user = w.user("5301").await;

    let full = w.changed(&user, &keys(0, 200), &[]).await;
    assert_eq!(full.keys, keys(0, 200));

    let r = w.change(&user, &keys(200, 201), &[]).await;
    assert_eq!(code(&r), "too_many_keys", "{r}");
    let r = w.change(&user, &[], &keys(0, 201)).await;
    assert_eq!(code(&r), "too_many_keys", "{r}");
    // A short list of one kind doesn't let the other run long.
    let r = w.change(&user, &keys(200, 1), &keys(0, 201)).await;
    assert_eq!(code(&r), "too_many_keys", "{r}");
    assert_eq!(w.list(&user).await, full);

    let swapped = w.changed(&user, &keys(200, 200), &keys(0, 200)).await;
    assert_eq!(swapped.keys, keys(200, 200));
    w.db.close().await;
}

#[tokio::test]
async fn an_account_holds_1000_and_a_change_past_that_does_nothing() {
    let Some(w) = World::new().await else { return };
    let user = w.user("5401").await;
    for from in [0, 200, 400, 600] {
        w.changed(&user, &keys(from, 200), &[]).await;
    }
    let near = w.changed(&user, &keys(800, 199), &[]).await;
    assert_eq!(near.keys.len(), 999);

    // One of the two would fit: neither is added.
    let r = w.change(&user, &keys(999, 2), &[]).await;
    assert_eq!(code(&r), "favorites_full", "{r}");
    assert_eq!(w.list(&user).await, near);

    let full = w.changed(&user, &keys(999, 1), &[]).await;
    assert_eq!(full.keys, keys(0, 1000));
    let r = w.change(&user, &keys(1000, 1), &[]).await;
    assert_eq!(code(&r), "favorites_full", "{r}");
    // Nor is the removal of a call that doesn't fit.
    let r = w.change(&user, &keys(1000, 2), &keys(0, 1)).await;
    assert_eq!(code(&r), "favorites_full", "{r}");
    assert_eq!(w.list(&user).await, full);
    assert_eq!(w.stored(&user).await, 1000);

    assert_eq!(w.changed(&user, &keys(0, 1), &[]).await, full);
    let swapped = w.changed(&user, &keys(1000, 1), &keys(0, 1)).await;
    assert_eq!(swapped.keys, keys(1, 1000));
    w.db.close().await;
}

#[tokio::test]
async fn changes_at_once_are_all_kept_and_never_pass_the_limit() {
    let Some(w) = World::new().await else { return };
    let user = w.user("5501").await;
    let before = w.list(&user).await.version;

    let each = keys(0, 8);
    let answers = futures_util::future::join_all(
        each.iter()
            .map(|key| w.change(&user, std::slice::from_ref(key), &[])),
    )
    .await;
    for r in &answers {
        ok(r);
    }
    let after = w.list(&user).await;
    assert_eq!(
        after.keys.iter().collect::<HashSet<_>>(),
        each.iter().collect::<HashSet<_>>()
    );
    assert_eq!(after.keys.len(), 8);
    let versions: HashSet<i64> = answers
        .iter()
        .map(|r| {
            r["data"]["changeFavoriteEmotes"]["version"]
                .as_i64()
                .unwrap()
        })
        .collect();
    assert_eq!(versions.len(), 8, "each change has its own version");
    assert_eq!(after.version, *versions.iter().max().unwrap());
    assert!(after.version > before);

    for from in [100, 300, 500, 700] {
        w.changed(&user, &keys(from, 200), &[]).await;
    }
    w.changed(&user, &keys(900, 191), &[]).await;
    assert_eq!(w.stored(&user).await, 999);
    for _ in 0..5 {
        let (a, b) = (keys(2000, 1), keys(3000, 1));
        let (first, second) = tokio::join!(w.change(&user, &a, &[]), w.change(&user, &b, &[]));
        let mut codes = [code(&first), code(&second)];
        codes.sort_unstable();
        assert_eq!(codes, ["", "favorites_full"], "{first} {second}");
        assert_eq!(w.stored(&user).await, 1000);
        w.changed(&user, &[], &[a[0].clone(), b[0].clone()]).await;
    }
    w.db.close().await;
}

#[tokio::test]
async fn a_change_waits_for_the_account_row() {
    let Some(w) = World::new().await else { return };
    let user = w.user("5511").await;
    w.changed(&user, &keys(0, 1), &[]).await;

    let mut held = w.db.pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM accounts WHERE id = $1 FOR NO KEY UPDATE")
        .bind(user.id)
        .execute(&mut *held)
        .await
        .unwrap();
    assert_eq!(w.list(&user).await.keys, keys(0, 1), "reads don't wait");
    let add = keys(1, 1);
    let mut change = Box::pin(w.change(&user, &add, &[]));
    assert!(
        tokio::time::timeout(Wait::from_millis(500), &mut change)
            .await
            .is_err(),
        "changed without the account's lock"
    );
    held.rollback().await.unwrap();
    let r = change.await;
    assert_eq!(favorites(&r, "changeFavoriteEmotes").keys, keys(0, 2));
    w.db.close().await;
}

#[tokio::test]
async fn a_change_that_waited_does_nothing_once_signed_out() {
    let Some(w) = World::new().await else { return };
    let user = w.user("5512").await;
    let mut held = w.db.pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM accounts WHERE id = $1 FOR NO KEY UPDATE")
        .bind(user.id)
        .execute(&mut *held)
        .await
        .unwrap();
    let add = keys(0, 1);
    let mut change = Box::pin(w.change(&user, &add, &[]));
    assert!(
        tokio::time::timeout(Wait::from_millis(500), &mut change)
            .await
            .is_err()
    );
    sessions::delete(&mut held, &tokens::hash(&user.site))
        .await
        .unwrap();
    held.commit().await.unwrap();
    let r = change.await;
    assert_eq!(code(&r), "signed_out", "{r}");
    assert_eq!(w.stored(&user).await, 0);
    w.db.close().await;
}

#[tokio::test]
async fn changes_are_rate_limited_per_account() {
    let Some(w) = World::with_rates(Rates {
        favorites: Rate::per_hour(3),
        ..Rates::default()
    })
    .await
    else {
        return;
    };
    let alice = w.user("5521").await;
    let bob = w.user("5522").await;
    for i in 0..3 {
        w.changed(&alice, &keys(i, 1), &[]).await;
    }
    let r = w.change(&alice, &keys(3, 1), &[]).await;
    assert_eq!(code(&r), "rate_limited", "{r}");
    assert_eq!(w.stored(&alice).await, 3);
    // 100 keys count for two calls more.
    w.changed(&bob, &keys(0, 100), &[]).await;
    let r = w.change(&bob, &keys(100, 1), &[]).await;
    assert_eq!(code(&r), "rate_limited", "{r}");
    // Reading isn't counted.
    assert_eq!(w.list(&alice).await.keys.len(), 3);
    w.db.close().await;
}

#[tokio::test]
async fn one_account_never_sees_or_changes_anothers() {
    let Some(w) = World::new().await else { return };
    let alice = w.user("5601").await;
    let bob = w.user("5602").await;
    let mine = w.changed(&alice, &keys(0, 3), &[]).await;

    assert!(w.list(&bob).await.keys.is_empty());
    let r = w.site(&bob, LIST, json!({})).await;
    assert_eq!(
        r["data"]["myFavoriteEmotes"]["accountName"],
        bob.login.as_str()
    );
    let theirs = w.changed(&bob, &keys(1, 1), &keys(0, 1)).await;
    assert_eq!(theirs.keys, keys(1, 1));
    w.changed(&bob, &[], &keys(0, 3)).await;
    assert_eq!(w.list(&alice).await, mine);
    w.db.close().await;
}

#[tokio::test]
async fn favorites_are_in_your_export_and_go_with_your_account() {
    let Some(w) = World::new().await else { return };
    let alice = w.user("5701").await;
    let bob = w.user("5702").await;
    w.changed(
        &alice,
        &["7tv:alicefirst".to_owned(), "kick:alicesecond".to_owned()],
        &[],
    )
    .await;
    w.changed(&bob, &["7tv:bobonly".to_owned()], &[]).await;

    let r = w.site(&alice, "mutation { exportMyData }", json!({})).await;
    let text = r["data"]["exportMyData"]
        .as_str()
        .unwrap_or_else(|| panic!("{r}"));
    let doc: Value = serde_json::from_str(text).unwrap();
    let listed = doc["favorite_emotes"].as_array().unwrap();
    assert_eq!(listed.len(), 2, "{doc}");
    assert_eq!(listed[0]["key"], "7tv:alicefirst");
    assert_eq!(listed[1]["key"], "kick:alicesecond");
    assert!(listed.iter().all(|f| f["added_at"].is_string()), "{doc}");
    assert!(!text.contains("7tv:bobonly"), "{text}");

    let mut conn = w.db.conn().await;
    let mut tx = sqlx::Connection::begin(&mut *conn).await.unwrap();
    cyex_tv_db::privacy::erase_account(&mut tx, alice.id)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    drop(conn);
    assert_eq!(w.stored(&alice).await, 0);
    assert_eq!(w.stored(&bob).await, 1);
    let versions: Vec<Uuid> = sqlx::query_scalar("SELECT account_id FROM emote_favorite_versions")
        .fetch_all(&w.db.pool)
        .await
        .unwrap();
    assert_eq!(versions, [bob.id]);
    w.db.close().await;
}

/// A key and the row behind it.
async fn emote(w: &World, owner: &User, name: &str) -> (Uuid, String) {
    let mut conn = w.db.conn().await;
    let e = emotes::create(
        &mut conn,
        &NewEmote {
            owner_account_id: owner.id,
            name,
            ..NewEmote::default()
        },
    )
    .await
    .unwrap();
    emotes::set_state(&mut conn, e.id, EmoteState::Approved)
        .await
        .unwrap();
    drop(conn);
    (e.id, format!("cyextv:{}", w.db.public(e.id).await))
}

async fn merge(w: &World, source: Uuid, target: Uuid) {
    let mut conn = w.db.conn().await;
    let mut tx = sqlx::Connection::begin(&mut *conn).await.unwrap();
    let (_, favorites) = emotes::merge(&mut tx, source, target, None).await.unwrap();
    tx.commit().await.unwrap();
    favorites.raise(&mut conn).await.unwrap();
}

#[tokio::test]
async fn favorites_change_while_a_merge_runs_and_get_a_new_version_after_it() {
    let Some(w) = World::new().await else { return };
    let owner = w.user("5755").await;
    let (a, a_key) = emote(&w, &owner, "one").await;
    let (b, b_key) = emote(&w, &owner, "two").await;
    let alice = w.user("5756").await;
    let bob = w.user("5757").await;
    w.changed(&bob, std::slice::from_ref(&a_key), &[]).await;

    let mut conn = w.db.conn().await;
    let mut tx = sqlx::Connection::begin(&mut *conn).await.unwrap();
    let (_, favorites) = emotes::merge(&mut tx, a, b, None).await.unwrap();
    // Neither someone who has the emote nor someone adding it now waits for the merge.
    let other = ["7tv:other".to_owned()];
    let (bobs, alices) = tokio::time::timeout(Wait::from_secs(5), async {
        (
            w.changed(&bob, &other, &[]).await,
            w.changed(&alice, std::slice::from_ref(&a_key), &[]).await,
        )
    })
    .await
    .expect("a change waited for the merge");
    assert_eq!(alices.keys, std::slice::from_ref(&a_key));
    tx.commit().await.unwrap();
    favorites.raise(&mut conn).await.unwrap();
    drop(conn);

    let after = w.list(&alice).await;
    assert_eq!(after.keys, std::slice::from_ref(&b_key));
    assert!(after.version > alices.version);
    let after = w.list(&bob).await;
    assert_eq!(after.keys, [b_key, other[0].clone()]);
    assert!(after.version > bobs.version);
    w.db.close().await;
}

#[tokio::test]
async fn a_merge_raises_versions_after_it_and_stands_when_that_fails() {
    let Some(w) = World::new().await else { return };
    let owner = w.user("5758").await;
    let (a, a_key) = emote(&w, &owner, "one").await;
    let (b, b_key) = emote(&w, &owner, "two").await;
    let (c, c_key) = emote(&w, &owner, "three").await;
    let alice = w.user("5759").await;
    let staff = w.user("5760").await;
    let mut conn = w.db.conn().await;
    let role = roles::create(
        &mut conn,
        &roles::NewRole {
            name: "mergers",
            description: None,
            position: 1,
            permissions: &["emotes.merge"],
            created_by: None,
        },
    )
    .await
    .unwrap();
    roles::assign(&mut conn, staff.id, role.id, None)
        .await
        .unwrap();
    drop(conn);
    let first = w.changed(&alice, &[a_key], &[]).await;

    // Raising fails on the first try of the first merge, and on both of the second. A sequence
    // keeps counting when its transaction is rolled back.
    for statement in [
        "CREATE SEQUENCE raise_tries",
        "CREATE FUNCTION fail_raise() RETURNS trigger LANGUAGE plpgsql AS $$
         BEGIN
             IF nextval('raise_tries') IN (1, 3, 4) THEN RAISE EXCEPTION 'no'; END IF;
             RETURN NULL;
         END $$",
        "CREATE TRIGGER fail_raise BEFORE UPDATE ON emote_favorite_versions
         FOR EACH STATEMENT EXECUTE FUNCTION fail_raise()",
    ] {
        sqlx::query(statement).execute(&w.db.pool).await.unwrap();
    }
    let merge = async |source: Uuid, target: Uuid| {
        let ids = json!({
            "id": w.db.public(source).await,
            "into": w.db.public(target).await,
        });
        let r = w
            .site(
                &staff,
                "mutation($id: String!, $into: String!) { mergeEmote(id: $id, intoId: $into) { moved } }",
                ids,
            )
            .await;
        ok(&r);
    };
    merge(a, b).await;
    let once = w.list(&alice).await;
    assert_eq!(once.keys, [b_key]);
    assert_eq!(once.version, first.version + 1, "tried again");
    merge(b, c).await;
    let twice = w.list(&alice).await;
    assert_eq!(twice.keys, [c_key], "the merge stands");
    assert_eq!(twice.version, once.version);
    let tries: i64 = sqlx::query_scalar("SELECT last_value FROM raise_tries")
        .fetch_one(&w.db.pool)
        .await
        .unwrap();
    assert_eq!(tries, 4, "once more, then no further");
    w.db.close().await;
}

#[tokio::test]
async fn a_token_made_by_staff_has_no_favorites() {
    let Some(w) = World::with_rates(Rates {
        favorites: Rate::per_hour(1),
        ..Rates::default()
    })
    .await
    else {
        return;
    };
    let user = w.user("5765").await;
    let staff = w.user("5766").await;
    let token = tokens::random_token();
    let mut conn = w.db.conn().await;
    let made = issued_tokens::create(&mut conn, user.id, "bot", None, staff.id, 5)
        .await
        .unwrap()
        .unwrap();
    issued_tokens::reveal(&mut conn, user.id, made.id, &tokens::hash(&token))
        .await
        .unwrap()
        .unwrap();
    drop(conn);

    ok(&w.gql(&token, "{ me { id } }", json!({})).await);
    for (query, variables) in [
        (LIST, json!({})),
        ("{ myFavoriteEmotes { version } }", json!({})),
        (CHANGE, json!({ "a": keys(0, 1) })),
        // Not counted: the limit is one an hour.
        (CHANGE, json!({ "a": keys(0, 1) })),
        // Refused before the keys are looked at.
        (CHANGE, json!({ "a": ["nope"] })),
    ] {
        let r = w.gql(&token, query, variables).await;
        assert_eq!(code(&r), "insufficient_scope", "{query}: {r}");
    }
    assert_eq!(w.stored(&user).await, 0);
    w.changed(&user, &keys(0, 1), &[]).await;
    w.db.close().await;
}

#[tokio::test]
async fn a_merged_emote_stays_a_favorite_as_the_one_it_became() {
    let Some(w) = World::new().await else { return };
    let owner = w.user("5751").await;
    let (a, a_key) = emote(&w, &owner, "one").await;
    let (b, b_key) = emote(&w, &owner, "two").await;
    let (c, c_key) = emote(&w, &owner, "three").await;
    let other = "7tv:other".to_owned();
    let alice = w.user("5752").await;
    let bob = w.user("5753").await;
    let carol = w.user("5754").await;
    let first = w
        .changed(&alice, &[a_key.clone(), other.clone(), c_key.clone()], &[])
        .await;
    w.changed(&bob, &[a_key.clone(), other.clone()], &[]).await;
    let untouched = w.changed(&carol, std::slice::from_ref(&other), &[]).await;

    merge(&w, a, b).await;
    let once = w.list(&alice).await;
    assert_eq!(once.keys, [b_key.clone(), other.clone(), c_key.clone()]);
    assert!(once.version > first.version);
    // The chain: what A became is merged as well, and is listed already.
    merge(&w, b, c).await;
    let twice = w.list(&alice).await;
    assert_eq!(twice.keys, [c_key.clone(), other.clone()]);
    assert!(twice.version > once.version);
    assert_eq!(w.list(&carol).await, untouched);

    // Adding any of the three finds it there.
    let add = [a_key.clone(), b_key.clone(), c_key.clone()];
    let same = w.changed(&alice, &add, &[]).await;
    assert_eq!(same, twice);
    // Removing the kept one, or an old one, removes it for good.
    let gone = w.changed(&alice, &[], std::slice::from_ref(&c_key)).await;
    assert_eq!(gone.keys, std::slice::from_ref(&other));
    assert!(gone.version > twice.version);
    assert_eq!(w.stored(&alice).await, 1);
    let gone = w.changed(&bob, &[], std::slice::from_ref(&b_key)).await;
    assert_eq!(gone.keys, std::slice::from_ref(&other));

    // An old key is stored as the kept emote.
    let back = w.changed(&alice, std::slice::from_ref(&a_key), &[]).await;
    assert_eq!(back.keys, [other, c_key.clone()]);
    let stored: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM emote_favorites WHERE account_id = $1 AND key = $2)",
    )
    .bind(alice.id)
    .bind(&c_key)
    .fetch_one(&w.db.pool)
    .await
    .unwrap();
    assert!(stored);
    w.db.close().await;
}

#[tokio::test]
async fn the_database_takes_keys_only() {
    let Some(w) = World::new().await else { return };
    let user = w.user("5761").await;
    let insert = |key: String| {
        sqlx::query("INSERT INTO emote_favorites (account_id, key) VALUES ($1, $2)")
            .bind(user.id)
            .bind(key)
            .execute(&w.db.pool)
    };
    for bad in [
        "7tv:",
        "youtube:a",
        "7tv:a b",
        "7tv:a\n",
        "cyextv:abc",
        "cyextv:007",
        "cyextv:9223372036854775808",
    ] {
        assert!(insert(bad.to_owned()).await.is_err(), "{bad:?}");
    }
    assert!(insert(format!("7tv:{}", "a".repeat(65))).await.is_err());
    for good in ["7tv:a-b_C", "cyextv:0", "cyextv:9223372036854775807"] {
        assert!(insert(good.to_owned()).await.is_ok(), "{good}");
    }
    w.db.close().await;
}

#[tokio::test]
async fn the_extension_keeps_what_it_was_allowed_and_ends_alone() {
    let Some(w) = World::new().await else { return };
    let user = w.user("5771").await;
    // The page has to say what it showed.
    let d = w
        .form_post("/v1/auth/app/device", &[("client_id", EXTENSION)])
        .await;
    let a = w
        .send(
            Request::post("/v1/auth/app/device/approve")
                .header("content-type", "application/json")
                .header("origin", SITE)
                .header("cookie", format!("{}={}", cookies::SESSION, user.site))
                .body(Body::from(
                    json!({ "userCode": d.body["user_code"], "allow": true }).to_string(),
                ))
                .unwrap(),
        )
        .await;
    assert_eq!(a.status, StatusCode::BAD_REQUEST, "{}", a.body);

    let first = w.extension(&user).await;
    let second = w.extension(&user).await;
    let kept: Vec<Option<Vec<String>>> =
        sqlx::query_scalar("SELECT app_scopes FROM sessions WHERE app_client_id = $1")
            .bind(EXTENSION)
            .fetch_all(&w.db.pool)
            .await
            .unwrap();
    assert_eq!(kept, vec![Some(vec![SCOPE.to_owned()]); 2]);

    // Signing it out, either way, leaves the account's console token alone.
    let console = tokens::random_token();
    sessions::replace_console(
        &mut *w.db.conn().await,
        &tokens::hash(&console),
        user.id,
        Duration::days(3),
        None,
    )
    .await
    .unwrap();
    let a = w
        .send(
            Request::post("/v1/auth/logout")
                .header("authorization", format!("Bearer {}", first.access))
                .body(Body::empty())
                .unwrap(),
        )
        .await;
    assert!(a.status.is_success(), "{}", a.status);
    let a = w
        .form_post("/v1/auth/app/revoke", &[("token", &second.refresh)])
        .await;
    assert!(a.status.is_success(), "{}", a.status);
    for token in [&first.access, &second.access] {
        let r = w.gql(token, LIST, json!({})).await;
        assert_eq!(code(&r), "signed_out", "{r}");
    }
    ok(&w.gql(&console, "{ me { id } }", json!({})).await);
    w.db.close().await;
}

#[tokio::test]
async fn the_extension_signs_in_by_device_code_and_syncs_favorites() {
    let Some(w) = World::new().await else { return };
    let user = w.user("5801").await;
    let a = w
        .send(
            Request::get(format!("/v1/auth/app/clients/{EXTENSION}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await;
    assert_eq!(a.status, StatusCode::OK, "{}", a.body);
    assert_eq!(a.body["name"], "cyex.tv extension");
    assert_eq!(a.body["builtIn"], true);
    assert_eq!(a.body["onlyScopes"], true);

    let t = w.extension(&user).await;
    w.changed(&user, &keys(0, 1), &[]).await;
    let r = w.gql(&t.access, LIST, json!({})).await;
    assert_eq!(favorites(&r, "myFavoriteEmotes").keys, keys(0, 1));
    let r = w
        .gql(
            &t.access,
            CHANGE,
            json!({ "a": keys(1, 1), "r": keys(0, 1) }),
        )
        .await;
    assert_eq!(favorites(&r, "changeFavoriteEmotes").keys, keys(1, 1));
    assert_eq!(w.list(&user).await.keys, keys(1, 1));

    // No other scope, and no redirect sign-in.
    let d = w
        .form_post(
            "/v1/auth/app/device",
            &[("client_id", EXTENSION), ("scope", "sets.emotes")],
        )
        .await;
    assert_eq!(d.body["error"], "invalid_scope", "{}", d.body);
    let challenge = tokens::pkce_challenge(&tokens::random_token());
    let a = w
        .send(
            Request::get(format!(
                "/v1/auth/app/authorize?{}",
                form(&[
                    ("response_type", "code"),
                    ("client_id", EXTENSION),
                    ("redirect_uri", "http://127.0.0.1:53682/callback"),
                    ("code_challenge", &challenge),
                    ("code_challenge_method", "S256"),
                    ("state", "s"),
                ])
            ))
            .body(Body::empty())
            .unwrap(),
        )
        .await;
    assert_eq!(a.status, StatusCode::BAD_REQUEST, "{}", a.body);
    w.db.close().await;
}

#[tokio::test]
async fn an_extension_token_is_worth_only_the_favorites() {
    let Some(w) = World::new().await else { return };
    let user = w.user("5901").await;
    let t = w.extension(&user).await;
    let id = w.db.public(user.id).await;

    // Queries every other app may run, and ones none may.
    for query in [
        "{ me { id } }".to_owned(),
        "{ mySets { id } }".to_owned(),
        "{ myCosmetics { paintId } }".to_owned(),
        "{ globalSet { id } }".to_owned(),
        "{ mySessions { id } }".to_owned(),
        format!("{{ user(id: \"{id}\") {{ id }} }}"),
        "{ userByConnection(platform: TWITCH, id: \"5901\") { id } }".to_owned(),
        "{ x: me { id } }".to_owned(),
        "{ ...F } fragment F on Query { me { id } }".to_owned(),
        "{ myFavoriteEmotes { version } me { id } }".to_owned(),
    ] {
        let r = w.gql(&t.access, &query, json!({})).await;
        assert_eq!(code(&r), "insufficient_scope", "{query}: {r}");
        nothing_else(&query, &r);
    }
    for query in [
        "mutation { addSetEmote(setId: \"1\", emoteId: \"1\") { name } }",
        "mutation { selectCosmetics(paintId: null) { paintId } }",
        "mutation { exportMyData }",
        "mutation { signOutEverywhere }",
        "mutation { revokeOtherSessions }",
        "mutation { createSet(input: { name: \"n\", kind: CHANNEL }) { id } }",
    ] {
        let r = w.gql(&t.access, query, json!({})).await;
        assert_eq!(code(&r), "insufficient_scope", "{query}: {r}");
    }
    let r = w
        .gql(
            &t.access,
            "subscription { events(topics: [\"cosmetics\"]) { __typename } }",
            json!({}),
        )
        .await;
    assert!(!r["errors"].is_null(), "{r}");

    for (method, path) in [
        ("POST", "/v1/emotes"),
        ("POST", "/v1/me/avatar"),
        ("POST", "/v1/me/offline-screen/uploads"),
        ("POST", "/v1/cosmetics/images"),
        ("POST", "/v1/cosmetics/images/uploads"),
        ("GET", "/v1/auth/twitch/login"),
    ] {
        let a = w
            .send(
                Request::builder()
                    .method(method)
                    .uri(path)
                    .header("authorization", format!("Bearer {}", t.access))
                    .header("content-type", "multipart/form-data; boundary=x")
                    .body(Body::from("--x--\r\n"))
                    .unwrap(),
            )
            .await;
        assert_eq!(
            a.status,
            StatusCode::FORBIDDEN,
            "{method} {path}: {}",
            a.body
        );
        assert_eq!(a.body["error"], "insufficient_scope", "{method} {path}");
    }
    let a = w
        .send(
            Request::post("/v1/auth/token/export")
                .header("authorization", format!("Bearer {}", t.access))
                .body(Body::empty())
                .unwrap(),
        )
        .await;
    assert_eq!(a.status, StatusCode::FORBIDDEN, "{}", a.body);
    assert_eq!(a.body["error"], "insufficient_scope");

    // Refreshed, it is as narrow as before; signed out, it is nothing.
    let a = w
        .form_post(
            "/v1/auth/app/token",
            &[
                ("grant_type", "refresh_token"),
                ("client_id", EXTENSION),
                ("refresh_token", &t.refresh),
            ],
        )
        .await;
    assert_eq!(a.status, StatusCode::OK, "{}", a.body);
    assert_eq!(a.body["scope"], SCOPE);
    assert_eq!(a.body["expires_in"], 86_400);
    let access = a.body["access_token"].as_str().unwrap().to_owned();
    ok(&w.gql(&access, LIST, json!({})).await);
    let r = w.gql(&access, "{ me { id } }", json!({})).await;
    assert_eq!(code(&r), "insufficient_scope", "{r}");
    let a = w
        .send(
            Request::post("/v1/auth/logout")
                .header("authorization", format!("Bearer {access}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await;
    assert!(a.status.is_success(), "{}: {}", a.status, a.body);
    let r = w.gql(&access, LIST, json!({})).await;
    assert_eq!(code(&r), "signed_out", "{r}");
    ok(&w.site(&user, "{ me { id } }", json!({})).await);
    w.db.close().await;
}

#[tokio::test]
async fn over_get_an_extension_token_is_worth_no_more() {
    let Some(w) = World::new().await else { return };
    let user = w.user("5921").await;
    let t = w.extension(&user).await;
    let before = w.changed(&user, &keys(0, 2), &[]).await;
    let id = w.db.public(user.id).await;

    let a = w.gql_get(&t.access, LIST).await;
    assert_eq!(a.status, StatusCode::OK, "{}", a.body);
    assert_eq!(favorites(&a.body, "myFavoriteEmotes"), before);
    for query in [
        "{ me { id } }".to_owned(),
        "{ mySets { id } }".to_owned(),
        "{ globalSet { id } }".to_owned(),
        format!("{{ user(id: \"{id}\") {{ id }} }}"),
        "{ x: me { id } }".to_owned(),
        "{ ...F } fragment F on Query { me { id } }".to_owned(),
        "{ myFavoriteEmotes { version } me { id } }".to_owned(),
    ] {
        let a = w.gql_get(&t.access, &query).await;
        assert_eq!(code(&a.body), "insufficient_scope", "{query}: {}", a.body);
        nothing_else(&query, &a.body);
    }
    // Not even its own change runs over GET.
    let a = w
        .gql_get(
            &t.access,
            "mutation { changeFavoriteEmotes(remove: [\"7tv:e0\"]) { version } }",
        )
        .await;
    assert_eq!(a.status, StatusCode::METHOD_NOT_ALLOWED, "{}", a.body);
    assert_eq!(code(&a.body), "post_required", "{}", a.body);
    assert_eq!(w.list(&user).await, before);
    w.db.close().await;
}

#[tokio::test]
async fn registered_apps_cannot_ask_for_favorites() {
    let Some(w) = World::new().await else { return };
    let dev = w.user("5951").await;
    let input = |scopes: &[&str]| {
        json!({ "i": {
            "name": "Overlay",
            "description": "Shows your emotes on a stream deck.",
            "homepage": "https://example.com/tool",
            "scopes": scopes,
            "deviceSignIn": true,
            "redirectPath": null,
        } })
    };
    let create = "mutation($i: DeveloperAppInput!) { createApp(input: $i) { id clientId } }";
    for scopes in [&[SCOPE][..], &["sets.emotes", SCOPE]] {
        let r = w.site(&dev, create, input(scopes)).await;
        assert_eq!(code(&r), "bad_scopes", "{r}");
    }
    let r = w.site(&dev, create, input(&["sets.emotes"])).await;
    ok(&r);
    let app = &r["data"]["createApp"];
    let mut update = input(&["sets.emotes", SCOPE]);
    update["id"] = app["id"].clone();
    let r = w
        .site(
            &dev,
            "mutation($id: String!, $i: DeveloperAppInput!) { updateApp(id: $id, input: $i) { id } }",
            update,
        )
        .await;
    assert_eq!(code(&r), "bad_scopes", "{r}");
    let d = w
        .form_post(
            "/v1/auth/app/device",
            &[
                ("client_id", app["clientId"].as_str().unwrap()),
                ("scope", SCOPE),
            ],
        )
        .await;
    assert_eq!(d.body["error"], "invalid_scope", "{}", d.body);
    w.db.close().await;
}
