//! Bug reports (ADR 0062) through the real router against a real Postgres: filing (trimmed,
//! cleaned, the page kept to a site path), the summary and details limits, one report per 10
//! minutes, the bug report hold (placed and lifted like the others, shown on `me` and the account
//! status), who may read and change reports, assigning, `doneAt`, the audit row, and the counts.
//! Runs when `CYEX_TV_TEST_DATABASE_URL` is set (CI sets it) and skips otherwise.

mod common;

use std::net::SocketAddr;
use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{Request, StatusCode};
use chrono::Duration;
use common::TestDb;
use cyex_tv_api::state::AppState;
use cyex_tv_auth::{Auth, AuthConfig, tokens};
use cyex_tv_db::accounts::{self, Profile};
use cyex_tv_db::roles::{self, NewRole};
use cyex_tv_db::sessions::{self, SessionKind};
use cyex_tv_shared::model::Platform;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;

const PEER: SocketAddr = SocketAddr::new(
    std::net::IpAddr::V4(std::net::Ipv4Addr::new(127, 0, 0, 1)),
    40062,
);

const FIELDS: &str = "id summary details page client status priority createdAt updatedAt doneAt
    reporter { id displayName } assignee { id displayName }";

fn report_bug() -> String {
    format!("mutation($i: BugReportInput!) {{ reportBug(input: $i) {{ {FIELDS} }} }}")
}

fn list() -> String {
    format!(
        "query($p: Int!, $n: Int!, $f: BugReportFilter) {{
            bugReports(page: $p, perPage: $n, filter: $f) {{ total page perPage items {{ {FIELDS} }} }} }}"
    )
}

fn one() -> String {
    format!("query($id: String!) {{ bugReport(id: $id) {{ {FIELDS} }} }}")
}

fn update() -> String {
    format!(
        "mutation($id: String!, $i: BugReportUpdate!) {{ updateBugReport(id: $id, input: $i) {{ {FIELDS} }} }}"
    )
}

const COUNTS: &str = "{ bugReportCounts { open inProgress done closed mine } }";
const ASSIGNEES: &str = "{ bugAssignees { id displayName } }";
const ME: &str = "{ me { bugReportsBlocked } }";
const PLACE: &str = "mutation($a: String!, $u: String) {
    placeRestriction(accountId: $a, input: { kind: BUG_REPORTS, until: $u, reason: \"spam\" }) {
        bugReportsBlocked bugReportsBlockedUntil ticketsBlocked } }";
const LIFT: &str = "mutation($a: String!) {
    liftRestriction(accountId: $a, kind: BUG_REPORTS) { bugReportsBlocked bugReportsBlockedUntil } }";
const HISTORY: &str = "query($a: String!) { accountRestrictions(accountId: $a) { kind active } }";
const ADMIN: &str = "query($a: String!) { adminAccount(accountId: $a) { bugReportsBlocked bugReportsBlockedUntil } }";

struct World {
    db: TestDb,
    app: Router,
}

struct User {
    id: Uuid,
    token: String,
}

fn code(response: &Value) -> &str {
    response["errors"][0]["extensions"]["code"]
        .as_str()
        .unwrap_or_default()
}

fn input(summary: &str) -> Value {
    json!({ "i": { "summary": summary, "details": "", "page": "/", "client": "test" } })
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

    async fn user(&self, twitch_id: &str) -> User {
        let mut conn = self.db.conn().await;
        let login = format!("bugs{twitch_id}");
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

    async fn staff(&self, twitch_id: &str, perms: &[&str]) -> User {
        let user = self.user(twitch_id).await;
        let mut conn = self.db.conn().await;
        let role = roles::create(
            &mut conn,
            &NewRole {
                name: &format!("role{twitch_id}"),
                description: None,
                position: 10,
                permissions: perms,
                created_by: None,
            },
        )
        .await
        .unwrap();
        roles::assign(&mut conn, user.id, role.id, None)
            .await
            .unwrap();
        user
    }

    async fn gql(&self, user: &User, query: &str, variables: Value) -> Value {
        let mut request = Request::post("/v1/gql")
            .header("content-type", "application/json")
            .header(
                "cookie",
                format!("{}={}", cyex_tv_auth::cookies::SESSION, user.token),
            )
            .header("origin", "https://cyex.tv")
            .body(Body::from(
                json!({ "query": query, "variables": variables }).to_string(),
            ))
            .unwrap();
        request.extensions_mut().insert(ConnectInfo(PEER));
        let response = self.app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        serde_json::from_slice(&bytes).unwrap()
    }

    /// Moves the account's bug reports back in time, so the 10 minutes have passed.
    async fn age_reports(&self, account: Uuid, minutes: i32) {
        let mut conn = self.db.conn().await;
        sqlx::query(
            "UPDATE bug_reports SET created_at = created_at - make_interval(mins => $2)
              WHERE reporter_id = $1",
        )
        .bind(account)
        .bind(minutes)
        .execute(&mut *conn)
        .await
        .unwrap();
    }

    /// Files a report as `user` and returns its ID, the wait cleared first.
    async fn file(&self, user: &User, summary: &str) -> String {
        self.age_reports(user.id, 11).await;
        let r = self.gql(user, &report_bug(), input(summary)).await;
        assert!(r["errors"].is_null(), "{r}");
        r["data"]["reportBug"]["id"].as_str().unwrap().to_owned()
    }
}

#[tokio::test]
async fn filing_cleans_the_input_and_waits_ten_minutes() {
    let Some(w) = World::new().await else {
        return;
    };
    let u = w.user("62001").await;

    let r = w
        .gql(
            &u,
            &report_bug(),
            json!({ "i": {
                "summary": "  The save button\tis gone \n",
                "details": " \r\nClicked it.\r\nNothing happened.\u{7}\n ",
                "page": "https://elsewhere.example/emotes",
                "client": "Firefox 140\n1920x1080, dark, mouse",
            } }),
        )
        .await;
    assert!(r["errors"].is_null(), "{r}");
    let b = &r["data"]["reportBug"];
    assert_eq!(b["summary"], "The save button is gone");
    assert_eq!(b["details"], "Clicked it.\nNothing happened.");
    assert_eq!(b["page"], "/");
    assert_eq!(b["client"], "Firefox 140 1920x1080, dark, mouse");
    assert_eq!(b["status"], "OPEN");
    assert!(b["priority"].is_null() && b["assignee"].is_null() && b["doneAt"].is_null());
    assert_eq!(b["reporter"]["id"], w.db.public(u.id).await);

    // A second one within 10 minutes waits, saying how long.
    let r = w.gql(&u, &report_bug(), input("Another one")).await;
    assert_eq!(code(&r), "bug_report_too_soon", "{r}");
    assert_eq!(
        r["errors"][0]["message"],
        "You can send another bug report in 10 minutes."
    );
    w.age_reports(u.id, 9).await;
    let r = w.gql(&u, &report_bug(), input("Another one")).await;
    assert_eq!(
        r["errors"][0]["message"], "You can send another bug report in 1 minute.",
        "{r}"
    );
    // After 10 minutes it goes through; the page is kept when it is a site path.
    w.age_reports(u.id, 2).await;
    let r = w
        .gql(
            &u,
            &report_bug(),
            json!({ "i": { "summary": "Search", "details": "", "page": "/emotes?q=pog", "client": "" } }),
        )
        .await;
    assert!(r["errors"].is_null(), "{r}");
    assert_eq!(r["data"]["reportBug"]["page"], "/emotes?q=pog");

    // The limits: a summary of 3 to 120, details up to 4.000 (after trimming).
    w.age_reports(u.id, 11).await;
    for (summary, details) in [
        ("  ab  ".to_owned(), String::new()),
        ("x".repeat(121), String::new()),
        ("Fine".to_owned(), "y".repeat(4001)),
    ] {
        let r = w
            .gql(
                &u,
                &report_bug(),
                json!({ "i": { "summary": summary, "details": details, "page": "/", "client": "" } }),
            )
            .await;
        assert_eq!(code(&r), "invalid_input", "{r}");
    }
    let r = w
        .gql(
            &u,
            &report_bug(),
            json!({ "i": { "summary": "x".repeat(120), "details": format!("  {}  ", "y".repeat(4000)), "page": "/", "client": "" } }),
        )
        .await;
    assert!(r["errors"].is_null(), "{r}");

    w.db.close().await;
}

#[tokio::test]
async fn an_account_may_file_five_an_hour() {
    let Some(w) = World::new().await else {
        return;
    };
    let u = w.user("62101").await;
    for n in 0..5 {
        w.file(&u, &format!("Report {n}")).await;
    }
    // The ten minute wait is over, the hour's five are not.
    w.age_reports(u.id, 11).await;
    let r = w.gql(&u, &report_bug(), input("One too many")).await;
    assert_eq!(code(&r), "rate_limited", "{r}");
    assert!(
        r["errors"][0]["message"]
            .as_str()
            .unwrap()
            .contains("bug reports this hour"),
        "{r}"
    );
    w.db.close().await;
}

#[tokio::test]
async fn an_ip_may_file_five_an_hour_across_accounts() {
    let Some(w) = World::new().await else {
        return;
    };
    // Every test request comes from 127.0.0.1.
    for n in 0..5 {
        let u = w.user(&format!("6220{n}")).await;
        w.file(&u, "From the same network").await;
    }
    let late = w.user("62209").await;
    let r = w.gql(&late, &report_bug(), input("Sixth from here")).await;
    assert_eq!(code(&r), "rate_limited", "{r}");
    assert!(
        r["errors"][0]["message"]
            .as_str()
            .unwrap()
            .contains("your network"),
        "{r}"
    );
    w.db.close().await;
}

#[tokio::test]
async fn the_bug_report_hold_stops_filing() {
    let Some(w) = World::new().await else {
        return;
    };
    let u = w.user("62101").await;
    let restrictor = w
        .staff(
            "62102",
            &["users.restrict_bug_reports", "users.restriction_history"],
        )
        .await;
    let tickets_only = w.staff("62103", &["users.restrict_tickets"]).await;
    let target = w.db.public(u.id).await;

    let r = w.gql(&u, ME, json!({})).await;
    assert_eq!(r["data"]["me"]["bugReportsBlocked"], false, "{r}");

    // users.restrict_tickets doesn't place this hold.
    let r = w
        .gql(&tickets_only, PLACE, json!({ "a": target, "u": null }))
        .await;
    assert_eq!(code(&r), "forbidden", "{r}");

    // For good: the message says so.
    let r = w
        .gql(&restrictor, PLACE, json!({ "a": target, "u": null }))
        .await;
    let s = &r["data"]["placeRestriction"];
    assert_eq!(s["bugReportsBlocked"], true, "{r}");
    assert!(s["bugReportsBlockedUntil"].is_null());
    assert_eq!(s["ticketsBlocked"], false);
    let r = w.gql(&u, ME, json!({})).await;
    assert_eq!(r["data"]["me"]["bugReportsBlocked"], true, "{r}");
    let r = w.gql(&u, &report_bug(), input("Blocked")).await;
    assert_eq!(code(&r), "bug_reports_blocked", "{r}");
    assert_eq!(
        r["errors"][0]["message"],
        "Your account can't send bug reports."
    );
    let r = w.gql(&restrictor, ADMIN, json!({ "a": target })).await;
    assert_eq!(r["data"]["adminAccount"]["bugReportsBlocked"], true, "{r}");

    // Until a time: the message names it.
    let until =
        (chrono::Utc::now() + Duration::days(2)).to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    let r = w
        .gql(&restrictor, PLACE, json!({ "a": target, "u": until }))
        .await;
    assert!(
        r["data"]["placeRestriction"]["bugReportsBlockedUntil"].is_string(),
        "{r}"
    );
    let r = w.gql(&u, &report_bug(), input("Blocked")).await;
    assert_eq!(code(&r), "bug_reports_blocked", "{r}");
    assert!(
        r["errors"][0]["message"]
            .as_str()
            .unwrap()
            .starts_with("Your account can't send bug reports until "),
        "{r}"
    );

    // In the history, as its own kind.
    let r = w.gql(&restrictor, HISTORY, json!({ "a": target })).await;
    let kinds: Vec<&Value> = r["data"]["accountRestrictions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|h| &h["kind"])
        .collect();
    assert!(kinds.iter().all(|k| *k == "BUG_REPORTS"), "{r}");
    assert_eq!(kinds.len(), 2, "{r}");

    // Lifted: filing works again.
    let r = w.gql(&restrictor, LIFT, json!({ "a": target })).await;
    assert_eq!(
        r["data"]["liftRestriction"]["bugReportsBlocked"], false,
        "{r}"
    );
    let r = w.gql(&u, &report_bug(), input("Free again")).await;
    assert!(r["errors"].is_null(), "{r}");
    let mut conn = w.db.conn().await;
    let audited: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_log WHERE action IN ('account.restriction_placed', 'account.restriction_lifted')
            AND target_id = $1",
    )
    .bind(cyex_tv_db::ids::to_text(u.id))
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    assert_eq!(audited, 3);
    drop(conn);
    w.db.close().await;
}

#[tokio::test]
async fn staff_read_assign_and_close_reports() {
    let Some(w) = World::new().await else {
        return;
    };
    let reporter = w.user("62201").await;
    let plain = w.user("62202").await;
    let viewer = w.staff("62203", &["bugs.view"]).await;
    let manager = w.staff("62204", &["bugs.manage"]).await;
    let other = w.staff("62205", &["emotes.review"]).await;

    let first = w.file(&reporter, "First bug").await;
    let second = w.file(&reporter, "Second bug").await;

    // Nobody without a bug permission reads or changes anything.
    for (query, vars) in [
        (list(), json!({ "p": 1, "n": 30 })),
        (one(), json!({ "id": first })),
        (COUNTS.to_owned(), json!({})),
        (ASSIGNEES.to_owned(), json!({})),
        (update(), json!({ "id": first, "i": { "status": "DONE" } })),
    ] {
        let r = w.gql(&plain, &query, vars).await;
        assert_eq!(code(&r), "forbidden", "{query}: {r}");
    }
    // bugs.view reads but doesn't change, and doesn't list assignees.
    let r = w.gql(&viewer, &list(), json!({ "p": 1, "n": 30 })).await;
    let page = &r["data"]["bugReports"];
    assert_eq!(page["total"], 2, "{r}");
    assert_eq!(page["perPage"], 30);
    assert_eq!(page["items"][0]["id"], second, "newest first: {r}");
    let r = w.gql(&viewer, &one(), json!({ "id": first })).await;
    assert_eq!(r["data"]["bugReport"]["summary"], "First bug", "{r}");
    let r = w
        .gql(
            &viewer,
            &one(),
            json!({ "id": cyex_tv_db::ids::to_text(cyex_tv_db::ids::new_id()) }),
        )
        .await;
    assert!(
        r["data"]["bugReport"].is_null() && r["errors"].is_null(),
        "{r}"
    );
    let r = w
        .gql(
            &viewer,
            &update(),
            json!({ "id": first, "i": { "status": "DONE" } }),
        )
        .await;
    assert_eq!(code(&r), "forbidden", "{r}");
    let r = w.gql(&viewer, ASSIGNEES, json!({})).await;
    assert_eq!(code(&r), "forbidden", "{r}");

    // The assignees: both bug permissions, nobody else.
    let r = w.gql(&manager, ASSIGNEES, json!({})).await;
    let mut listed: Vec<String> = r["data"]["bugAssignees"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["id"].as_str().unwrap().to_owned())
        .collect();
    listed.sort();
    let mut expected = vec![w.db.public(viewer.id).await, w.db.public(manager.id).await];
    expected.sort();
    assert_eq!(listed, expected, "{r}");

    // Assigning someone without a bug permission fails.
    let r = w
        .gql(
            &manager,
            &update(),
            json!({ "id": first, "i": { "assigneeId": w.db.public(other.id).await } }),
        )
        .await;
    assert_eq!(code(&r), "invalid_assignee", "{r}");
    // Contradicting fields fail.
    let r = w
        .gql(
            &manager,
            &update(),
            json!({ "id": first, "i": { "priority": "HIGH", "clearPriority": true } }),
        )
        .await;
    assert_eq!(code(&r), "invalid_input", "{r}");

    // Assign, prioritise, start.
    let viewer_id = w.db.public(viewer.id).await;
    let r = w
        .gql(
            &manager,
            &update(),
            json!({ "id": first, "i": { "assigneeId": viewer_id, "priority": "HIGH", "status": "IN_PROGRESS" } }),
        )
        .await;
    let b = &r["data"]["updateBugReport"];
    assert_eq!(b["assignee"]["id"], viewer_id, "{r}");
    assert_eq!(b["priority"], "HIGH");
    assert_eq!(b["status"], "IN_PROGRESS");
    assert!(b["doneAt"].is_null());
    assert_ne!(b["updatedAt"], b["createdAt"]);

    // The counts, and "mine" for the assignee.
    let r = w.gql(&viewer, COUNTS, json!({})).await;
    assert_eq!(
        r["data"]["bugReportCounts"],
        json!({ "open": 1, "inProgress": 1, "done": 0, "closed": 0, "mine": 1 }),
        "{r}"
    );
    let r = w.gql(&manager, COUNTS, json!({})).await;
    assert_eq!(r["data"]["bugReportCounts"]["mine"], 0, "{r}");

    // The filters: by assignee ("me", "none", an ID), by priority, by status.
    for (who, filter, want) in [
        (&viewer, json!({ "assignee": "me" }), vec![first.clone()]),
        (&viewer, json!({ "assignee": "none" }), vec![second.clone()]),
        (
            &manager,
            json!({ "assignee": viewer_id }),
            vec![first.clone()],
        ),
        (&manager, json!({ "priority": "HIGH" }), vec![first.clone()]),
        (
            &manager,
            json!({ "statuses": ["OPEN"] }),
            vec![second.clone()],
        ),
        (&manager, json!({ "statuses": ["DONE"] }), vec![]),
    ] {
        let r = w
            .gql(who, &list(), json!({ "p": 1, "n": 30, "f": filter }))
            .await;
        let got: Vec<&str> = r["data"]["bugReports"]["items"]
            .as_array()
            .unwrap_or_else(|| panic!("{filter}: {r}"))
            .iter()
            .map(|i| i["id"].as_str().unwrap())
            .collect();
        assert_eq!(got, want, "{filter}: {r}");
    }
    let r = w
        .gql(
            &manager,
            &list(),
            json!({ "p": 1, "n": 30, "f": { "assignee": "not-an-id" } }),
        )
        .await;
    assert_eq!(code(&r), "invalid_input", "{r}");

    // Done sets doneAt; closed keeps it; back to open clears it.
    let r = w
        .gql(
            &manager,
            &update(),
            json!({ "id": first, "i": { "status": "DONE" } }),
        )
        .await;
    let done_at = r["data"]["updateBugReport"]["doneAt"].clone();
    assert!(done_at.is_string(), "{r}");
    let r = w
        .gql(
            &manager,
            &update(),
            json!({ "id": first, "i": { "status": "CLOSED" } }),
        )
        .await;
    assert_eq!(r["data"]["updateBugReport"]["doneAt"], done_at, "{r}");
    let r = w
        .gql(
            &manager,
            &update(),
            json!({ "id": first, "i": { "status": "OPEN" } }),
        )
        .await;
    assert!(r["data"]["updateBugReport"]["doneAt"].is_null(), "{r}");

    // Unassign (null and the flag both do), clear the priority.
    let r = w
        .gql(
            &manager,
            &update(),
            json!({ "id": first, "i": { "assigneeId": null, "clearPriority": true } }),
        )
        .await;
    let b = &r["data"]["updateBugReport"];
    assert!(b["assignee"].is_null() && b["priority"].is_null(), "{r}");
    let r = w
        .gql(
            &manager,
            &update(),
            json!({ "id": second, "i": { "unassign": true } }),
        )
        .await;
    assert!(r["data"]["updateBugReport"]["assignee"].is_null(), "{r}");

    // Every change is audited with the fields that changed; the no-op isn't.
    let mut conn = w.db.conn().await;
    let rows: Vec<(Value, Value)> = sqlx::query_as(
        "SELECT before_json, after_json FROM audit_log
          WHERE action = 'bug_report.updated' AND target_id = $1 ORDER BY created_at, id",
    )
    .bind(&first)
    .fetch_all(&mut *conn)
    .await
    .unwrap();
    assert_eq!(rows.len(), 5, "{rows:?}");
    assert_eq!(
        rows[0].0,
        json!({ "status": "open", "priority": null, "assignee_id": null })
    );
    assert_eq!(rows[0].1["status"], "in_progress");
    assert_eq!(rows[0].1["priority"], "high");
    assert_eq!(
        rows[0].1["assignee_id"],
        cyex_tv_db::ids::to_text(viewer.id)
    );
    assert_eq!(
        rows[1],
        (
            json!({ "status": "in_progress" }),
            json!({ "status": "done" })
        )
    );
    let noop: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_log WHERE action = 'bug_report.updated' AND target_id = $1",
    )
    .bind(&second)
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    assert_eq!(noop, 0);
    drop(conn);

    // A page past the end is empty, the total still counted; perPage is clamped.
    let r = w
        .gql(
            &manager,
            &list(),
            json!({ "p": 2, "n": 500, "f": { "statuses": ["OPEN", "IN_PROGRESS", "DONE", "CLOSED"] } }),
        )
        .await;
    let page = &r["data"]["bugReports"];
    assert_eq!(page["total"], 2, "{r}");
    assert_eq!(page["perPage"], 100);
    assert_eq!(page["items"], json!([]));
    w.db.close().await;
}
