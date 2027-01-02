//! Messages staff write to accounts, what shows of restrictions, and the order of an emote's
//! channels (ADR 0123), attacked from every side. Through the real router against a real
//! Postgres; runs when `CYEX_TV_TEST_DATABASE_URL` is set (CI sets it), skips otherwise.

mod common;

use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::Request;
use chrono::Duration;
use common::TestDb;
use cyex_tv_api::state::AppState;
use cyex_tv_auth::{Auth, AuthConfig, tokens};
use cyex_tv_db::accounts::{self, Profile};
use cyex_tv_db::sessions::{self, SessionKind};
use cyex_tv_db::{ids, privacy, roles};
use cyex_tv_shared::model::Platform;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;

const SEND: &str = "mutation($i: StaffMessageInput!) { sendStaffMessage(input: $i) { id types showSender sentBy { id } recipientCount seenCount } }";
const SENT: &str = "query($b: String, $a: String) { staffMessages(before: $b, accountId: $a) { id title text showSender sentBy { id displayName } withdrawnAt recipientCount seenCount } }";
const RECIPIENTS: &str =
    "query($id: String!) { staffMessageRecipients(id: $id) { account { id } seenAt } }";
const WITHDRAW: &str = "mutation($id: String!) { withdrawStaffMessage(id: $id) }";
const MINE: &str = "{ myStaffMessages { id tone title text senderName open createdAt } }";
const CLOSE: &str =
    "mutation($id: String!, $p: AnnouncementType!) { closeStaffMessage(id: $id, place: $p) }";
const INBOX: &str = "{ myNotifications { id kind payload read } unreadNotificationCount }";
const SEEN_BY_ANYONE: &str =
    "query($a: String!) { publicRestriction(accountId: $a) { wholeAccount temporary } }";
const OWN: &str = "{ myRestrictions { kind endsAt } }";

struct User {
    id: Uuid,
    token: String,
}

struct World {
    db: TestDb,
    app: Router,
}

fn code(response: &Value) -> &str {
    response["errors"][0]["extensions"]["code"]
        .as_str()
        .unwrap_or_default()
}

fn message(to: &[&User]) -> Value {
    json!({
        "accountIds": to.iter().map(|u| ids::to_text(u.id)).collect::<Vec<_>>(),
        "tone": "WARNING",
        "types": ["INBOX", "BANNER", "POPUP"],
        "title": "Please read this",
        "text": "First line\n<script>alert(1)</script>",
        "showSender": false,
    })
}

impl World {
    async fn new() -> Option<Self> {
        let db = TestDb::new().await?;
        let cfg = AuthConfig::from_source(|name| {
            (name == "CYEX_TV_OWNER_IDS").then(|| "twitch:900".to_owned())
        })
        .unwrap();
        let state = AppState::new(db.pool.clone(), Arc::new(Auth::new(cfg).unwrap()));
        Some(Self {
            app: cyex_tv_api::app(state),
            db,
        })
    }

    /// Signs in `twitch_id`; with `perms`, holding a role that grants them.
    async fn user(&self, twitch_id: &str, login: &str, perms: &[&str]) -> User {
        let mut conn = self.db.conn().await;
        let signed = accounts::sign_in(
            &mut conn,
            Profile {
                platform: Platform::Twitch,
                platform_user_id: twitch_id,
                login,
                display_name: login,
                avatar: None,
            },
        )
        .await
        .unwrap();
        let id = signed.account.id;
        if !perms.is_empty() {
            let role = roles::create(
                &mut conn,
                &roles::NewRole {
                    name: &format!("staff {twitch_id}"),
                    description: None,
                    position: 10,
                    permissions: perms,
                    created_by: None,
                },
            )
            .await
            .unwrap();
            roles::assign(&mut conn, id, role.id, None).await.unwrap();
        }
        User {
            id,
            token: self.session(id, SessionKind::Site).await,
        }
    }

    async fn session(&self, account: Uuid, kind: SessionKind) -> String {
        let token = tokens::random_token();
        let mut conn = self.db.conn().await;
        // An app's session always belongs to a registered app.
        if kind == SessionKind::App {
            cyex_tv_db::app_auth::create_session(
                &mut conn,
                &tokens::hash(&token),
                account,
                "cyex-deck",
                Duration::days(1),
                Duration::days(1),
                None,
            )
            .await
            .unwrap();
            return token;
        }
        sessions::create(
            &mut conn,
            &tokens::hash(&token),
            account,
            kind,
            Duration::days(1),
        )
        .await
        .unwrap();
        token
    }

    async fn ask(&self, header: Option<(&str, String)>, query: &str, variables: Value) -> Value {
        let mut request = Request::post("/v1/gql")
            .header("content-type", "application/json")
            .header("origin", "https://cyex.tv");
        if let Some((name, value)) = header {
            request = request.header(name, value);
        }
        let request = request
            .body(Body::from(
                json!({ "query": query, "variables": variables }).to_string(),
            ))
            .unwrap();
        let response = self.app.clone().oneshot(request).await.unwrap();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        serde_json::from_slice(&bytes).unwrap()
    }

    async fn gql(&self, user: Option<&User>, query: &str, variables: Value) -> Value {
        let cookie = user.map(|u| {
            (
                "cookie",
                format!("{}={}", cyex_tv_auth::cookies::SESSION, u.token),
            )
        });
        self.ask(cookie, query, variables).await
    }

    async fn ok(&self, user: Option<&User>, query: &str, variables: Value) -> Value {
        let r = self.gql(user, query, variables).await;
        assert!(r["errors"].is_null(), "{query}: {r}");
        r["data"].clone()
    }

    async fn send(&self, from: &User, input: Value) -> String {
        self.ok(Some(from), SEND, json!({ "i": input })).await["sendStaffMessage"]["id"]
            .as_str()
            .unwrap()
            .to_owned()
    }

    async fn sql(&self, sql: &str, id: Uuid) {
        let mut conn = self.db.conn().await;
        sqlx::query(sql).bind(id).execute(&mut *conn).await.unwrap();
    }

    async fn count(&self, sql: &str) -> i64 {
        let mut conn = self.db.conn().await;
        sqlx::query_scalar(sql).fetch_one(&mut *conn).await.unwrap()
    }
}

#[tokio::test]
async fn each_right_does_only_its_own_part() {
    let Some(w) = World::new().await else { return };
    let writer = w.user("101", "writer", &["users.message"]).await;
    let viewer = w.user("102", "viewer", &["users.messages_view"]).await;
    let taker = w.user("103", "taker", &["users.messages_withdraw"]).await;
    let other = w
        .user(
            "104",
            "other",
            &["users.view", "users.notes", "site.announce"],
        )
        .await;
    let to = w.user("105", "target", &[]).await;

    let id = w.send(&writer, message(&[&to])).await;
    for (who, sends, sees, takes) in [
        (&writer, true, false, false),
        (&viewer, false, true, false),
        (&other, false, false, false),
        (&to, false, false, false),
        (&taker, false, false, true),
    ] {
        let allowed = |r: &Value| code(r) != "forbidden";
        let r = w
            .gql(Some(who), SEND, json!({ "i": message(&[&to]) }))
            .await;
        assert_eq!(allowed(&r), sends, "{r}");
        let r = w.gql(Some(who), SENT, json!({})).await;
        assert_eq!(allowed(&r), sees, "{r}");
        let r = w.gql(Some(who), RECIPIENTS, json!({ "id": id })).await;
        assert_eq!(allowed(&r), sees, "{r}");
        let r = w.gql(Some(who), WITHDRAW, json!({ "id": id })).await;
        assert_eq!(allowed(&r), takes, "{r}");
    }
    for (query, vars) in [
        (SEND, json!({ "i": message(&[&to]) })),
        (SENT, json!({})),
        (RECIPIENTS, json!({ "id": id })),
        (WITHDRAW, json!({ "id": id })),
        (MINE, json!({})),
        (CLOSE, json!({ "id": id, "p": "POPUP" })),
        (OWN, json!({})),
    ] {
        assert_eq!(
            code(&w.gql(None, query, vars).await),
            "signed_out",
            "{query}"
        );
    }
    w.db.close().await;
}

#[tokio::test]
async fn an_unnamed_sender_is_told_to_staff_only() {
    let Some(w) = World::new().await else { return };
    let writer = w.user("201", "secretwriter", &["users.message"]).await;
    let viewer = w.user("202", "viewer", &["users.messages_view"]).await;
    let to = w.user("203", "target", &[]).await;
    let id = w.send(&writer, message(&[&to])).await;

    // Everything the recipient can read: the open message, the inbox, the whole data export.
    let mine = w.ok(Some(&to), MINE, json!({})).await;
    assert!(mine["myStaffMessages"][0]["senderName"].is_null(), "{mine}");
    assert_eq!(
        mine["myStaffMessages"][0]["open"],
        json!(["BANNER", "POPUP"])
    );
    assert_eq!(
        mine["myStaffMessages"][0]["text"],
        "First line\n<script>alert(1)</script>"
    );
    let inbox = w.ok(Some(&to), INBOX, json!({})).await;
    let export = w
        .ok(Some(&to), "mutation { exportMyData }", json!({}))
        .await;
    assert!(export.to_string().contains("Please read this"));
    let writer_id = w.db.public(writer.id).await;
    for said in [&mine, &inbox, &export] {
        for leak in ["secretwriter", writer_id.as_str(), &ids::to_text(writer.id)] {
            assert!(!said.to_string().contains(leak), "{leak} in {said}");
        }
    }

    // Staff who may see sent messages read who it was.
    let sent = w.ok(Some(&viewer), SENT, json!({})).await;
    assert_eq!(
        sent["staffMessages"][0]["sentBy"]["displayName"],
        "secretwriter"
    );
    assert_eq!(sent["staffMessages"][0]["showSender"], false);

    // With a name, both places say it.
    let mut named = message(&[&to]);
    named["showSender"] = json!(true);
    let named = w.send(&writer, named).await;
    let mine = w.ok(Some(&to), MINE, json!({})).await;
    assert_eq!(mine["myStaffMessages"][0]["id"], named.as_str());
    assert_eq!(mine["myStaffMessages"][0]["senderName"], "secretwriter");
    assert_ne!(named, id);
    let inbox = w.ok(Some(&to), INBOX, json!({})).await.to_string();
    assert!(inbox.contains("secretwriter"), "{inbox}");
    w.db.close().await;
}

#[tokio::test]
async fn a_message_belongs_to_its_recipients() {
    let Some(w) = World::new().await else { return };
    let writer = w
        .user("301", "writer", &["users.message", "users.messages_view"])
        .await;
    let a = w.user("302", "alpha", &[]).await;
    let b = w.user("303", "beta", &[]).await;
    let stranger = w.user("304", "stranger", &[]).await;
    let id = w.send(&writer, message(&[&a, &b, &a])).await;

    // Named twice, told once.
    let inbox = w.ok(Some(&a), INBOX, json!({})).await;
    assert_eq!(inbox["myNotifications"].as_array().unwrap().len(), 1);

    // Someone else neither sees it nor closes it.
    let none = w.ok(Some(&stranger), MINE, json!({})).await;
    assert_eq!(none["myStaffMessages"], json!([]));
    let r = w
        .gql(Some(&stranger), CLOSE, json!({ "id": id, "p": "POPUP" }))
        .await;
    assert_eq!(code(&r), "not_found", "{r}");
    let r = w
        .gql(Some(&a), CLOSE, json!({ "id": id, "p": "INBOX" }))
        .await;
    assert_eq!(code(&r), "bad_types", "{r}");

    // One place at a time, twice is fine, and only for the one who closed it.
    for _ in 0..2 {
        w.ok(Some(&a), CLOSE, json!({ "id": id, "p": "POPUP" }))
            .await;
        let mine = w.ok(Some(&a), MINE, json!({})).await;
        assert_eq!(mine["myStaffMessages"][0]["open"], json!(["BANNER"]));
    }
    assert_eq!(
        w.ok(Some(&a), INBOX, json!({})).await["unreadNotificationCount"],
        0
    );
    w.ok(Some(&a), CLOSE, json!({ "id": id, "p": "BANNER" }))
        .await;
    let mine = w.ok(Some(&a), MINE, json!({})).await;
    assert_eq!(mine["myStaffMessages"], json!([]));
    let mine = w.ok(Some(&b), MINE, json!({})).await;
    assert_eq!(
        mine["myStaffMessages"][0]["open"],
        json!(["BANNER", "POPUP"])
    );

    let sent = w
        .ok(Some(&writer), SENT, json!({ "a": ids::to_text(b.id) }))
        .await;
    assert_eq!(sent["staffMessages"][0]["recipientCount"], 2);
    assert_eq!(sent["staffMessages"][0]["seenCount"], 1);
    let to = w.ok(Some(&writer), RECIPIENTS, json!({ "id": id })).await;
    let seen: Vec<bool> = to["staffMessageRecipients"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["seenAt"].is_string())
        .collect();
    assert_eq!(seen, [true, false], "{to}");
    w.db.close().await;
}

#[tokio::test]
async fn a_withdrawn_message_is_gone_everywhere() {
    let Some(w) = World::new().await else { return };
    let staff = w
        .user(
            "401",
            "staff",
            &[
                "users.message",
                "users.messages_view",
                "users.messages_withdraw",
            ],
        )
        .await;
    let a = w.user("402", "alpha", &[]).await;
    let b = w.user("403", "beta", &[]).await;
    let id = w.send(&staff, message(&[&a, &b])).await;
    w.ok(Some(&a), "mutation { markNotificationsRead }", json!({}))
        .await;

    let r = w.ok(Some(&staff), WITHDRAW, json!({ "id": id })).await;
    assert_eq!(r["withdrawStaffMessage"], true);
    let r = w.ok(Some(&staff), WITHDRAW, json!({ "id": id })).await;
    assert_eq!(r["withdrawStaffMessage"], false);
    for who in [&a, &b] {
        assert_eq!(
            w.ok(Some(who), MINE, json!({})).await["myStaffMessages"],
            json!([])
        );
        let inbox = w.ok(Some(who), INBOX, json!({})).await;
        assert_eq!(inbox["myNotifications"], json!([]));
        assert_eq!(inbox["unreadNotificationCount"], 0);
    }
    // Staff still see it, with who had read it.
    let sent = w.ok(Some(&staff), SENT, json!({})).await;
    assert!(sent["staffMessages"][0]["withdrawnAt"].is_string());
    assert_eq!(sent["staffMessages"][0]["seenCount"], 1);
    assert_eq!(
        w.count("SELECT count(*) FROM audit_log WHERE action LIKE 'staff_message.%'")
            .await,
        2
    );
    w.db.close().await;
}

#[tokio::test]
async fn nobody_warns_or_overrules_those_above_them() {
    let Some(w) = World::new().await else { return };
    let junior = w
        .user(
            "451",
            "junior",
            &["users.message", "users.messages_withdraw"],
        )
        .await;
    let senior = w
        .user(
            "452",
            "senior",
            &["users.message", "users.messages_withdraw"],
        )
        .await;
    w.sql(
        "UPDATE roles SET position = 20 WHERE id IN
         (SELECT role_id FROM account_roles WHERE account_id = $1)",
        senior.id,
    )
    .await;
    let to = w.user("453", "target", &[]).await;

    // Hidden among others or alone, and nobody of the list gets it.
    for list in [vec![&senior], vec![&to, &senior]] {
        let r = w
            .gql(Some(&junior), SEND, json!({ "i": message(&list) }))
            .await;
        assert_eq!(code(&r), "not_below_you", "{r}");
    }
    assert_eq!(w.count("SELECT count(*) FROM staff_messages").await, 0);

    let theirs = w.send(&senior, message(&[&to, &junior])).await;
    let r = w
        .gql(Some(&junior), WITHDRAW, json!({ "id": theirs }))
        .await;
    assert_eq!(code(&r), "not_below_you", "{r}");
    // An owner has no role to compare, and is out of reach all the same.
    let owner = w.user("900", "owner", &[]).await;
    let r = w
        .gql(Some(&senior), SEND, json!({ "i": message(&[&to, &owner]) }))
        .await;
    assert_eq!(code(&r), "owner_protected", "{r}");
    w.send(&owner, message(&[&owner, &senior])).await;
    // Their own, and to themselves, is fine; the senior one may take it back.
    let own = w.send(&junior, message(&[&junior, &to])).await;
    let r = w.ok(Some(&senior), WITHDRAW, json!({ "id": own })).await;
    assert_eq!(r["withdrawStaffMessage"], true);
    let r = w.ok(Some(&senior), WITHDRAW, json!({ "id": theirs })).await;
    assert_eq!(r["withdrawStaffMessage"], true);
    w.db.close().await;
}

#[tokio::test]
async fn one_sender_cannot_flood() {
    let Some(w) = World::new().await else { return };
    let writer = w.user("501", "writer", &["users.message"]).await;
    let second = w.user("502", "second", &["users.message"]).await;
    let to = w.user("503", "target", &[]).await;

    let mut bad = message(&[&to]);
    bad["accountIds"] = json!(vec![ids::to_text(to.id); 101]);
    let r = w.gql(Some(&writer), SEND, json!({ "i": bad })).await;
    assert_eq!(code(&r), "bad_recipients", "{r}");
    // One unknown account and nobody gets it.
    let mut bad = message(&[&to]);
    bad["accountIds"] = json!([ids::to_text(to.id), ids::to_text(ids::new_id())]);
    let r = w.gql(Some(&writer), SEND, json!({ "i": bad })).await;
    assert_eq!(code(&r), "bad_recipients", "{r}");
    assert_eq!(w.count("SELECT count(*) FROM staff_messages").await, 0);

    // 58 in the last hour; of eight sent at once only two more go out.
    w.sql(
        "INSERT INTO staff_messages (id, tone, types, title, body, show_sender, created_by)
         SELECT gen_random_uuid(), 'info', ARRAY['inbox'], 't', 'b', false, $1 FROM generate_series(1, 58)",
        writer.id,
    )
    .await;
    let input = json!({ "i": message(&[&to]) });
    let sends = (0..8).map(|_| w.gql(Some(&writer), SEND, input.clone()));
    let answers = futures_util::future::join_all(sends).await;
    let sent = answers.iter().filter(|r| r["errors"].is_null()).count();
    let refused = answers.iter().filter(|r| code(r) == "rate_limited").count();
    assert_eq!((sent, refused), (2, 6), "{answers:?}");
    // Another staff member's limit is their own.
    w.send(&second, message(&[&to])).await;
    w.db.close().await;
}

#[tokio::test]
async fn an_erased_account_takes_its_messages_along() {
    let Some(w) = World::new().await else { return };
    let writer = w.user("601", "writer", &["users.message"]).await;
    let gone = w.user("602", "gone", &[]).await;
    let stays = w.user("603", "stays", &[]).await;
    w.send(&writer, message(&[&gone])).await;
    w.send(&writer, message(&[&gone, &stays])).await;
    {
        let mut conn = w.db.conn().await;
        privacy::erase_account(&mut conn, gone.id).await.unwrap();
    }
    assert_eq!(w.count("SELECT count(*) FROM staff_messages").await, 1);
    // The audit rows that stay hold nothing that was written.
    assert_eq!(
        w.count("SELECT count(*) FROM audit_log WHERE after_json::text LIKE '%Please read this%'")
            .await,
        0
    );
    assert_eq!(
        w.count("SELECT count(*) FROM staff_message_recipients")
            .await,
        1
    );
    // And an erased account can't be written to.
    let r = w
        .gql(Some(&writer), SEND, json!({ "i": message(&[&gone]) }))
        .await;
    assert_eq!(code(&r), "bad_recipients", "{r}");
    w.db.close().await;
}

#[tokio::test]
async fn an_app_reads_neither_messages_nor_restrictions() {
    let Some(w) = World::new().await else { return };
    let me = w
        .user("701", "me", &["users.message", "users.messages_view"])
        .await;
    for (kind, refusal) in [
        (SessionKind::App, "insufficient_scope"),
        (SessionKind::Console, "website_only"),
    ] {
        let token = w.session(me.id, kind).await;
        for (query, vars) in [
            (MINE, json!({})),
            (OWN, json!({})),
            (CLOSE, json!({ "id": ids::to_text(me.id), "p": "POPUP" })),
        ] {
            let bearer = ("authorization", format!("Bearer {token}"));
            let r = w.ask(Some(bearer), query, vars).await;
            assert_eq!(code(&r), refusal, "{query}: {r}");
        }
    }
    w.db.close().await;
}

#[tokio::test]
async fn anyone_learns_only_that_there_is_a_restriction() {
    let Some(w) = World::new().await else { return };
    let me = w.user("801", "restricted", &[]).await;
    let other = w.user("802", "someone", &[]).await;
    let a = json!({ "a": ids::to_text(me.id) });
    let see = |r: Value| {
        let r = r["publicRestriction"].clone();
        (!r.is_null()).then(|| {
            (
                r["wholeAccount"].as_bool().unwrap(),
                r["temporary"].as_bool().unwrap(),
            )
        })
    };
    assert_eq!(see(w.ok(None, SEEN_BY_ANYONE, a.clone()).await), None);

    w.sql(
        "UPDATE accounts SET restricted_at = now(), restricted_until = now() + interval '2 days',
            tickets_blocked_at = now() - interval '2 days', tickets_blocked_until = now() - interval '1 day'
         WHERE id = $1",
        me.id,
    )
    .await;
    for who in [None, Some(&other), Some(&me)] {
        assert_eq!(
            see(w.ok(who, SEEN_BY_ANYONE, a.clone()).await),
            Some((false, true))
        );
    }
    // The person reads what and until when; the one that ran out is gone.
    let own = w.ok(Some(&me), OWN, json!({})).await;
    let own = own["myRestrictions"].as_array().unwrap();
    assert_eq!(own.len(), 1, "{own:?}");
    assert_eq!(own[0]["kind"], "UPLOADS");
    assert!(own[0]["endsAt"].is_string());
    assert_eq!(
        w.ok(Some(&other), OWN, json!({})).await["myRestrictions"],
        json!([])
    );

    w.sql(
        "INSERT INTO avatar_restrictions (id, account_id, until, reason)
         VALUES (gen_random_uuid(), $1, NULL, 'secret reason')",
        me.id,
    )
    .await;
    assert_eq!(
        see(w.ok(None, SEEN_BY_ANYONE, a.clone()).await),
        Some((false, false))
    );
    let own = w.ok(Some(&me), OWN, json!({})).await;
    assert_eq!(own["myRestrictions"][1]["kind"], "AVATARS");
    assert!(own["myRestrictions"][1]["endsAt"].is_null());

    // The whole account: that is all there is to see of it.
    w.sql(
        "UPDATE accounts SET blocked_at = now(), blocked_until = now() + interval '1 day' WHERE id = $1",
        me.id,
    )
    .await;
    assert_eq!(
        see(w.ok(None, SEEN_BY_ANYONE, a.clone()).await),
        Some((true, true))
    );
    w.sql(
        "UPDATE accounts SET deleted_at = now() WHERE id = $1",
        me.id,
    )
    .await;
    assert_eq!(see(w.ok(None, SEEN_BY_ANYONE, a).await), None);
    for nobody in ["", "x", "' OR 1=1 --"] {
        let r = w.ok(None, SEEN_BY_ANYONE, json!({ "a": nobody })).await;
        assert_eq!(see(r), None);
    }
    w.db.close().await;
}
