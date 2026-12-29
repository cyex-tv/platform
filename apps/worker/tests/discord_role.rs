//! The Discord subscriber role against a fake Discord API. Who should hold it is read from a real
//! Postgres when `CYEX_TV_TEST_DATABASE_URL` is set (CI sets it); that test skips otherwise.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, put};
use axum::{Json, Router};
use cyex_tv_db::testing::TestDb;
use cyex_tv_db::{ids, subscriptions};
use cyex_tv_worker::discord_role::{Changes, DiscordRole, RoleError};
use serde_json::json;

const ROLE: &str = "77";

#[derive(Default)]
struct Fake {
    /// User ID to its roles, in ID order like Discord's list. IDs are padded to one length.
    members: Mutex<BTreeMap<String, BTreeSet<String>>>,
    bots: BTreeSet<String>,
    /// Answers to give before the real ones.
    first: Mutex<Vec<StatusCode>>,
    changes: Mutex<Vec<String>>,
}

impl Fake {
    fn held(&self) -> Vec<String> {
        let members = self.members.lock().unwrap();
        let held = members.iter().filter(|(_, r)| r.contains(ROLE));
        held.map(|(id, _)| id.clone()).collect()
    }

    fn early(&self, headers: &HeaderMap) -> Option<Response> {
        assert_eq!(headers["authorization"], "Bot secret");
        let status = self.first.lock().unwrap().pop()?;
        Some((status, Json(json!({ "retry_after": 0.01 }))).into_response())
    }
}

async fn list(
    State(f): State<Arc<Fake>>,
    headers: HeaderMap,
    Query(q): Query<BTreeMap<String, String>>,
) -> Response {
    if let Some(res) = f.early(&headers) {
        return res;
    }
    let limit: usize = q["limit"].parse().unwrap();
    let members = f.members.lock().unwrap();
    let page: Vec<_> = members
        .iter()
        .filter(|(id, _)| q["after"] == "0" || **id > q["after"])
        .take(limit)
        .map(|(id, roles)| {
            json!({ "user": { "id": id, "bot": f.bots.contains(id) }, "roles": roles })
        })
        .collect();
    Json(page).into_response()
}

async fn change(
    State(f): State<Arc<Fake>>,
    headers: HeaderMap,
    method: axum::http::Method,
    Path((user, role)): Path<(String, String)>,
) -> Response {
    if let Some(res) = f.early(&headers) {
        return res;
    }
    let mut members = f.members.lock().unwrap();
    let Some(roles) = members.get_mut(&user) else {
        return (StatusCode::NOT_FOUND, Json(json!({ "code": 10007 }))).into_response();
    };
    f.changes.lock().unwrap().push(format!("{method} {user}"));
    if method == axum::http::Method::PUT {
        roles.insert(role);
    } else {
        roles.remove(&role);
    }
    StatusCode::NO_CONTENT.into_response()
}

async fn discord(fake: Fake) -> (DiscordRole, Arc<Fake>) {
    let fake = Arc::new(fake);
    let app = Router::new()
        .route("/guilds/9/members", get(list))
        .route(
            "/guilds/9/members/{user}/roles/{role}",
            put(change).delete(change),
        )
        .with_state(fake.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let role = DiscordRole::new(&format!("http://{addr}/"), "secret", "9", ROLE).unwrap();
    (role, fake)
}

fn members(list: &[(&str, &[&str])]) -> Mutex<BTreeMap<String, BTreeSet<String>>> {
    let set = |roles: &[&str]| roles.iter().map(|r| (*r).to_owned()).collect();
    Mutex::new(list.iter().map(|(id, r)| ((*id).into(), set(r))).collect())
}

fn wanted(ids: &[&str]) -> BTreeSet<String> {
    ids.iter().map(|id| (*id).to_owned()).collect()
}

#[tokio::test]
async fn a_full_check_gives_and_takes_only_the_subscriber_role() {
    let (role, fake) = discord(Fake {
        members: members(&[
            ("101", &["5"]),
            ("102", &[ROLE, "5"]),
            ("103", &[ROLE]),
            ("104", &[]),
            ("105", &[ROLE]),
        ]),
        bots: wanted(&["105"]),
        ..Fake::default()
    })
    .await;
    // 999 subscribes but isn't in the server.
    let who = wanted(&["101", "103", "999"]);
    let done = role.check_all(&who).await.unwrap();
    assert_eq!(done, Changes { given: 1, taken: 1 });
    assert_eq!(fake.held(), ["101", "103", "105"], "a bot is left alone");
    assert!(fake.members.lock().unwrap()["102"].contains("5"));
    assert_eq!(role.check_all(&who).await.unwrap(), Changes::default());
    assert_eq!(fake.changes.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn servers_over_a_thousand_members_are_read_to_the_end() {
    let all: BTreeMap<_, _> = (0..2000)
        .map(|n| (format!("{}", 10_000 + n), BTreeSet::new()))
        .collect();
    let (role, fake) = discord(Fake {
        members: Mutex::new(all),
        ..Fake::default()
    })
    .await;
    role.check_all(&wanted(&["10000", "11999"])).await.unwrap();
    assert_eq!(fake.held(), ["10000", "11999"]);
}

#[tokio::test]
async fn between_checks_only_what_changed_is_sent() {
    let (role, fake) = discord(Fake {
        members: members(&[("101", &[ROLE]), ("102", &[]), ("103", &[ROLE])]),
        ..Fake::default()
    })
    .await;
    let done = role
        .apply_changes(&wanted(&["101", "103"]), &wanted(&["102", "103", "999"]))
        .await
        .unwrap();
    assert_eq!(done, Changes { given: 1, taken: 1 });
    assert_eq!(*fake.changes.lock().unwrap(), ["PUT 102", "DELETE 101"]);
}

#[tokio::test]
async fn it_waits_when_discord_says_so_and_changes_nothing_when_refused() {
    let (role, fake) = discord(Fake {
        members: members(&[("101", &[]), ("102", &[ROLE])]),
        ..Fake::default()
    })
    .await;
    *fake.first.lock().unwrap() = vec![StatusCode::FORBIDDEN, StatusCode::TOO_MANY_REQUESTS];
    let err = role.check_all(&wanted(&["101"])).await.unwrap_err();
    assert!(
        matches!(err, RoleError::Answer { status, .. } if status == StatusCode::FORBIDDEN),
        "{err}"
    );
    assert!(fake.changes.lock().unwrap().is_empty());
    *fake.first.lock().unwrap() = vec![StatusCode::TOO_MANY_REQUESTS; 2];
    role.check_all(&wanted(&["101"])).await.unwrap();
    assert_eq!(fake.held(), ["101"]);
}

#[tokio::test]
async fn every_running_subscription_counts_whatever_its_source() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let mut conn = db.conn().await;
    // (Discord ID, source, days until the end, revoked)
    let rows = [
        ("201", "gift", 20, false),
        ("202", "code", 20, false),
        ("203", "staff", 20, false),
        ("204", "staff", -1, false),
        ("205", "staff", 20, true),
    ];
    for (discord, source, days, revoked) in rows {
        let account = ids::new_id();
        sqlx::query("INSERT INTO accounts (id) VALUES ($1)")
            .bind(account)
            .execute(&mut *conn)
            .await
            .unwrap();
        for (platform, id) in [
            ("discord", discord.to_owned()),
            ("twitch", format!("9{discord}")),
        ] {
            sqlx::query(
                "INSERT INTO identities (platform, platform_user_id, account_id, login, display_name)
                 VALUES ($1, $2, $3, 'someone', 'someone')",
            )
            .bind(platform)
            .bind(id)
            .bind(account)
            .execute(&mut *conn)
            .await
            .unwrap();
        }
        sqlx::query(
            "INSERT INTO account_subscriptions (id, account_id, source, starts_at, ends_at, revoked_at)
             VALUES ($1, $2, $3, now() - interval '30 days', now() + make_interval(days => $4),
                     CASE WHEN $5 THEN now() END)",
        )
        .bind(ids::new_id())
        .bind(account)
        .bind(source)
        .bind(days)
        .bind(revoked)
        .execute(&mut *conn)
        .await
        .unwrap();
    }
    let mut got = subscriptions::discord_subscribers(&mut conn).await.unwrap();
    got.sort();
    assert_eq!(got, ["201", "202", "203"]);
    // Blocked for good, blocked until a time that has passed, and waiting to be erased.
    for (discord, change) in [
        ("201", "blocked_at = now()"),
        (
            "202",
            "blocked_at = now() - interval '2 days', blocked_until = now() - interval '1 day'",
        ),
        (
            "203",
            "deleted_at = now(), erase_after = now() + interval '30 days'",
        ),
    ] {
        sqlx::query(&format!(
            "UPDATE accounts SET {change} WHERE id = (SELECT account_id FROM identities
              WHERE platform = 'discord' AND platform_user_id = $1)"
        ))
        .bind(discord)
        .execute(&mut *conn)
        .await
        .unwrap();
    }
    let got = subscriptions::discord_subscribers(&mut conn).await.unwrap();
    assert_eq!(got, ["202"]);
    drop(conn);
    db.close().await;
}
