//! The built-in roles and the hierarchy rules added on 2026/11/19 (ADR 0010 amendment): the
//! User role everyone holds, Admin, the owners' hidden top role, editing the roles you hold, locks,
//! `roles.assign`, and the editable/assignable flags. Through the real router against a real
//! Postgres; runs when `CYEX_TV_TEST_DATABASE_URL` is set (CI sets it), skips otherwise. The
//! owner here is `twitch:900`.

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
}

fn code(response: &Value) -> &str {
    response["errors"][0]["extensions"]["code"]
        .as_str()
        .unwrap_or_default()
}

const ROLES: &str = "{ roles { id name position permissions builtIn locked editable movable lockable assignable } }";
const LOCK: &str = "mutation($id: String!, $on: Boolean!) { setRoleLocked(id: $id, locked: $on) { id locked editable movable lockable } }";
const DELETE: &str = "mutation($id: String!) { deleteRole(id: $id) }";
const LIMITS: &str = "mutation($id: String!) { setRoleLimits(id: $id, limits: [{ key: \"uploads_per_hour\", value: 500 }]) { key value } }";
const UPDATE: &str = "mutation($id: String!, $p: Int, $perms: [String!], $n: String) { updateRole(id: $id, input: { position: $p, permissions: $perms, name: $n }) { id name position permissions } }";
const ASSIGN: &str = "mutation($a: String!, $r: String!) { assignRole(accountId: $a, roleId: $r) }";
const UNASSIGN: &str =
    "mutation($a: String!, $r: String!) { unassignRole(accountId: $a, roleId: $r) }";
const CREATE: &str = "mutation($n: String!, $p: Int!, $perms: [String!]!) { createRole(input: { name: $n, position: $p, permissions: $perms }) { id } }";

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

    async fn gql(&self, user: &User, query: &str, variables: Value) -> Value {
        let request = Request::post("/v1/gql")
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
        let response = self.app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        serde_json::from_slice(&bytes).unwrap()
    }

    async fn system(&self, key: &str) -> String {
        let mut conn = self.db.conn().await;
        ids::to_text(roles::system(&mut conn, key).await.unwrap().unwrap().id)
    }
}

fn role_named<'a>(roles: &'a Value, name: &str) -> &'a Value {
    roles
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["name"] == name)
        .unwrap_or_else(|| panic!("no role {name} in {roles}"))
}

#[tokio::test]
async fn the_built_in_roles_exist_and_the_top_one_is_hidden() {
    let Some(w) = World::new().await else { return };
    let owner = w.user("900").await;
    let admin = w.user("901").await;
    let admin_role = w.system("admin").await;
    let root = w.system("root").await;
    let user_role = w.system("user").await;
    assert_eq!(
        w.gql(&owner, ASSIGN, json!({ "a": admin.tid(), "r": admin_role }))
            .await["data"]["assignRole"],
        true
    );

    // The owner sees all three, top first, with every permission on the top role.
    let r = w.gql(&owner, ROLES, json!({})).await;
    let list = &r["data"]["roles"];
    let names: Vec<&str> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["name"].as_str().unwrap())
        .collect();
    // "Subscriber" is the migration's own role (ADR 0038), just above User.
    assert_eq!(names, ["Owner", "Admin", "Subscriber", "User"], "{r}");
    assert_eq!(list[0]["builtIn"], "ROOT");
    assert_eq!(list[0]["position"], roles::ROOT_POSITION);
    assert_eq!(
        list[0]["permissions"].as_array().unwrap().len(),
        cyex_tv_shared::permissions::ALL.len()
    );
    assert_eq!(list[0]["editable"], false);
    assert_eq!(list[0]["assignable"], false);
    assert_eq!(list[1]["builtIn"], "ADMIN");
    assert_eq!(list[1]["editable"], true);
    assert_eq!(list[2]["name"], "Subscriber");
    assert_eq!(list[2]["permissions"], json!([]));
    assert_eq!(list[3]["builtIn"], "USER");
    // The everyday permissions (migration `role_deny_invisible`).
    assert_eq!(
        list[3]["permissions"],
        json!(["apps.register", "emotes.upload", "reports.file"])
    );
    assert_eq!(list[3]["assignable"], false);

    // An admin never sees the top role, not in the list and not on the owner's account.
    let r = w.gql(&admin, ROLES, json!({})).await;
    let names: Vec<&str> = r["data"]["roles"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Admin", "Subscriber", "User"], "{r}");
    let q = "query($a: String!) { accountRoles(accountId: $a) { name builtIn } }";
    let r = w.gql(&admin, q, json!({ "a": owner.tid() })).await;
    assert_eq!(r["data"]["accountRoles"], json!([]), "{r}");
    let r = w.gql(&owner, q, json!({ "a": owner.tid() })).await;
    assert_eq!(
        r["data"]["accountRoles"],
        json!([{ "name": "Owner", "builtIn": "ROOT" }]),
        "{r}"
    );
    assert!(
        !r.to_string().contains("User"),
        "User is implicit, not listed: {r}"
    );

    // The owner's own `me.roles` lists the top role, hidden, first; an admin's does not.
    let q = "{ me { roles { name public } } }";
    let r = w.gql(&owner, q, json!({})).await;
    assert_eq!(
        r["data"]["me"]["roles"][0],
        json!({ "name": "Owner", "public": false }),
        "{r}"
    );
    let r = w.gql(&admin, q, json!({})).await;
    assert!(!r.to_string().contains("Owner"), "{r}");

    // Nobody grants, edits or deletes the top role; not even the owner through the API.
    for (who, query, vars) in [
        (&owner, ASSIGN, json!({ "a": admin.tid(), "r": root })),
        (&owner, UPDATE, json!({ "id": root, "n": "Mine" })),
        (
            &owner,
            "mutation($id: String!) { deleteRole(id: $id) }",
            json!({ "id": root }),
        ),
    ] {
        assert_eq!(code(&w.gql(who, query, vars).await), "built_in_role");
    }
    // To anyone else it doesn't exist, even asked for by its ID.
    for (query, vars) in [
        (ASSIGN, json!({ "a": admin.tid(), "r": root })),
        (UNASSIGN, json!({ "a": owner.tid(), "r": root })),
        (UPDATE, json!({ "id": root, "n": "x" })),
        (
            "mutation($id: String!) { deleteRole(id: $id) }",
            json!({ "id": root }),
        ),
    ] {
        assert_eq!(
            code(&w.gql(&admin, query, vars).await),
            "not_found",
            "{query}"
        );
    }

    // User and Admin can't be deleted; User is never assigned and stays at 0.
    for id in [&admin_role, &user_role] {
        assert_eq!(
            code(
                &w.gql(
                    &owner,
                    "mutation($id: String!) { deleteRole(id: $id) }",
                    json!({ "id": id })
                )
                .await
            ),
            "built_in_role"
        );
    }
    assert_eq!(
        code(
            &w.gql(&owner, ASSIGN, json!({ "a": admin.tid(), "r": user_role }))
                .await
        ),
        "built_in_role"
    );
    assert_eq!(
        code(
            &w.gql(&owner, UPDATE, json!({ "id": user_role, "p": 5 }))
                .await
        ),
        "built_in_role"
    );
    // No custom role reaches the top role's position, or sits at the User role's.
    for p in [0, roles::ROOT_POSITION] {
        let r = w
            .gql(
                &owner,
                CREATE,
                json!({ "n": "Too far", "p": p, "perms": [] }),
            )
            .await;
        assert_eq!(code(&r), "bad_position", "{p}: {r}");
    }
    w.db.close().await;
}

#[tokio::test]
async fn the_user_role_is_everyones() {
    let Some(w) = World::new().await else { return };
    let owner = w.user("900").await;
    let plain = w.user("910").await;
    let user_role = w.system("user").await;

    let me = "{ me { permissions } }";
    assert_eq!(
        w.gql(&plain, me, json!({})).await["data"]["me"]["permissions"],
        json!(["apps.register", "emotes.upload", "reports.file"])
    );
    let r = w
        .gql(
            &owner,
            UPDATE,
            json!({ "id": user_role, "perms": ["audit.view"], "n": "Members" }),
        )
        .await;
    assert_eq!(r["data"]["updateRole"]["name"], "Members", "{r}");
    // Every account holds it, without an assignment.
    assert_eq!(
        w.gql(&plain, me, json!({})).await["data"]["me"]["permissions"],
        json!(["audit.view"])
    );
    let later = w.user("911").await;
    assert_eq!(
        w.gql(&later, me, json!({})).await["data"]["me"]["permissions"],
        json!(["audit.view"])
    );
    // And it is audited like any role change.
    let log = w
        .gql(
            &owner,
            "{ auditLog(targetKind: \"role\") { action targetId } }",
            json!({}),
        )
        .await;
    assert_eq!(
        log["data"]["auditLog"][0]["action"], "role.updated",
        "{log}"
    );
    assert_eq!(log["data"]["auditLog"][0]["targetId"], user_role.as_str());
    w.db.close().await;
}

/// Two admins who also hold Mods (50), and its ID. The second holds Admin alone.
async fn two_admins(w: &World, owner: &User) -> (User, User, String, String) {
    let admin = w.user("920").await;
    let peer = w.user("922").await;
    let admin_role = w.system("admin").await;
    let mods = w
        .gql(
            owner,
            CREATE,
            json!({ "n": "Mods", "p": 50, "perms": ["emotes.review", "roles.assign"] }),
        )
        .await["data"]["createRole"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    for (who, role) in [(&admin, &admin_role), (&admin, &mods), (&peer, &admin_role)] {
        let r = w
            .gql(owner, ASSIGN, json!({ "a": who.tid(), "r": role }))
            .await;
        assert_eq!(r["data"]["assignRole"], true, "{r}");
    }
    (admin, peer, admin_role, mods)
}

#[tokio::test]
async fn staff_edit_the_roles_they_hold_but_never_rise_by_it() {
    let Some(w) = World::new().await else { return };
    let owner = w.user("900").await;
    let (admin, peer, admin_role, mods) = two_admins(&w, &owner).await;

    // A role they hold, and their highest one too: name, permissions, limits.
    for id in [&mods, &admin_role] {
        let r = w
            .gql(&admin, UPDATE, json!({ "id": id, "n": "Ours" }))
            .await;
        assert_eq!(r["data"]["updateRole"]["name"], "Ours", "{r}");
        let r = w
            .gql(
                &admin,
                UPDATE,
                json!({ "id": id, "n": if id == &mods { "Mods" } else { "Admin" } }),
            )
            .await;
        assert!(r["errors"].is_null(), "{r}");
        let r = w.gql(&admin, LIMITS, json!({ "id": id })).await;
        assert!(r["errors"].is_null(), "{r}");
    }
    // The flags say the same.
    let r = w.gql(&admin, ROLES, json!({})).await;
    let list = &r["data"]["roles"];
    for (name, editable, movable, assignable) in
        [("Mods", true, true, true), ("Admin", true, false, false)]
    {
        let role = role_named(list, name);
        assert_eq!(
            [
                &role["editable"],
                &role["movable"],
                &role["assignable"],
                &role["lockable"]
            ],
            [
                &json!(editable),
                &json!(movable),
                &json!(assignable),
                &json!(false)
            ],
            "{r}"
        );
    }

    // Their highest role stays where it is. Lowered, it would take the other admin down with it
    // and leave them above by Mods.
    for p in [1, 49, 999, 1001, 999_999] {
        let r = w
            .gql(&admin, UPDATE, json!({ "id": admin_role, "p": p }))
            .await;
        assert_eq!(code(&r), "not_below_you", "{p}: {r}");
    }
    // Naming the place it has is no move.
    let r = w
        .gql(&admin, UPDATE, json!({ "id": admin_role, "p": 1000 }))
        .await;
    assert!(r["errors"].is_null(), "{r}");
    // Nor does a lower one of theirs go up to it or above.
    for p in [1000, 1001] {
        let r = w.gql(&admin, UPDATE, json!({ "id": mods, "p": p })).await;
        assert_eq!(code(&r), "not_below_you", "{p}: {r}");
    }
    let r = w.gql(&admin, UPDATE, json!({ "id": mods, "p": 60 })).await;
    assert_eq!(r["data"]["updateRole"]["position"], 60, "{r}");

    // A role at their height that they don't hold isn't theirs.
    let r = w
        .gql(
            &owner,
            CREATE,
            json!({ "n": "Peers", "p": 1000, "perms": [] }),
        )
        .await;
    let peers = r["data"]["createRole"]["id"].as_str().unwrap().to_owned();
    let r = w
        .gql(&admin, UPDATE, json!({ "id": peers, "n": "x" }))
        .await;
    assert_eq!(code(&r), "not_below_you", "{r}");

    // Still nobody gives themselves a role, or their highest to someone else.
    let r = w
        .gql(&admin, ASSIGN, json!({ "a": admin.tid(), "r": mods }))
        .await;
    assert_eq!(code(&r), "own_account", "{r}");
    let carol = w.user("921").await;
    let r = w
        .gql(&admin, ASSIGN, json!({ "a": carol.tid(), "r": admin_role }))
        .await;
    assert_eq!(code(&r), "not_below_you", "{r}");

    // A role they hold below their highest may go; the other admin is untouched by all of it.
    let r = w.gql(&admin, DELETE, json!({ "id": mods })).await;
    assert_eq!(r["data"]["deleteRole"], true, "{r}");
    let r = w.gql(&peer, ROLES, json!({})).await;
    assert_eq!(role_named(&r["data"]["roles"], "Admin")["position"], 1000);
    w.db.close().await;
}

#[tokio::test]
async fn a_held_role_gives_no_permission_you_lack() {
    let Some(w) = World::new().await else { return };
    let owner = w.user("900").await;
    let lead = w.user("925").await;
    let make = async |n: &str, p: i32, allows: Value, denies: Value| {
        let r = w
            .gql(
                &owner,
                "mutation($i: CreateRoleInput!) { createRole(input: $i) { id } }",
                json!({ "i": { "name": n, "position": p, "permissions": allows, "denies": denies } }),
            )
            .await;
        let id = r["data"]["createRole"]["id"].as_str().unwrap().to_owned();
        w.gql(&owner, ASSIGN, json!({ "a": lead.tid(), "r": id }))
            .await;
        id
    };
    let leads = make("Leads", 100, json!(["roles.manage"]), json!([])).await;
    // Held back on purpose: the role below would allow the audit log, this one denies it.
    let held_back = make("Held back", 50, json!([]), json!(["audit.view"])).await;
    let readers = make("Readers", 10, json!(["audit.view"]), json!([])).await;
    let effects =
        "mutation($id: String!, $i: UpdateRoleInput!) { updateRole(id: $id, input: $i) { id } }";

    for (id, input) in [
        (
            &leads,
            json!({ "permissions": ["roles.manage", "audit.view"] }),
        ),
        (&leads, json!({ "permissions": permissions_all() })),
        (&held_back, json!({ "denies": [] })),
        (&held_back, json!({ "permissions": ["audit.view"] })),
        // By moving one past the other.
        (&held_back, json!({ "position": 5 })),
        (&readers, json!({ "position": 60 })),
    ] {
        let r = w.gql(&lead, effects, json!({ "id": id, "i": input })).await;
        assert_eq!(code(&r), "escalation", "{input}: {r}");
    }
    let r = w.gql(&lead, DELETE, json!({ "id": held_back })).await;
    assert_eq!(code(&r), "escalation", "{r}");
    let me = w.gql(&lead, "{ me { permissions } }", json!({})).await;
    assert!(!me.to_string().contains("audit.view"), "{me}");

    // Giving up the last roles.manage besides the owner's is still refused.
    let r = w
        .gql(
            &lead,
            effects,
            json!({ "id": leads, "i": { "permissions": [] } }),
        )
        .await;
    assert_eq!(code(&r), "last_manager", "{r}");
    // The User role is everyone's: staff permissions there stay the owner's to give.
    let user_role = w.system("user").await;
    let r = w
        .gql(
            &lead,
            effects,
            json!({ "id": user_role, "i": { "permissions": ["roles.manage"] } }),
        )
        .await;
    assert_eq!(code(&r), "owner_only", "{r}");
    w.db.close().await;
}

fn permissions_all() -> Vec<&'static str> {
    cyex_tv_shared::permissions::ALL.to_vec()
}

#[tokio::test]
async fn only_the_owner_changes_a_locked_role() {
    let Some(w) = World::new().await else { return };
    let owner = w.user("900").await;
    let (admin, peer, admin_role, mods) = two_admins(&w, &owner).await;
    let plain = w.user("926").await;

    // Only the owner locks, and never the top role.
    for who in [&admin, &peer] {
        let r = w.gql(who, LOCK, json!({ "id": mods, "on": true })).await;
        assert_eq!(code(&r), "owner_only", "{r}");
    }
    let r = w.gql(&plain, LOCK, json!({ "id": mods, "on": true })).await;
    assert_eq!(code(&r), "forbidden", "{r}");
    let root = w.system("root").await;
    let r = w.gql(&admin, LOCK, json!({ "id": root, "on": true })).await;
    assert_eq!(code(&r), "not_found", "{r}");
    let r = w.gql(&owner, LOCK, json!({ "id": root, "on": true })).await;
    assert_eq!(code(&r), "built_in_role", "{r}");

    let user_role = w.system("user").await;
    for id in [&mods, &admin_role, &user_role] {
        // Twice: the second changes nothing.
        for _ in 0..2 {
            let r = w.gql(&owner, LOCK, json!({ "id": id, "on": true })).await;
            let role = &r["data"]["setRoleLocked"];
            assert_eq!(role["locked"], true, "{r}");
            assert_eq!(role["editable"], true, "{r}");
            assert_eq!(role["lockable"], true, "{r}");
        }
        // Every way in, for someone who holds it and for someone who doesn't.
        for who in [&admin, &peer] {
            for input in [
                json!({ "id": id, "n": "Mine" }),
                json!({ "id": id, "perms": [] }),
                json!({ "id": id, "p": 40 }),
                json!({ "id": id }),
            ] {
                let r = w.gql(who, UPDATE, input.clone()).await;
                assert_eq!(code(&r), "role_locked", "{input}: {r}");
            }
            let r = w.gql(who, LIMITS, json!({ "id": id })).await;
            assert_eq!(code(&r), "role_locked", "{r}");
            let r = w.gql(who, LOCK, json!({ "id": id, "on": false })).await;
            assert_eq!(code(&r), "owner_only", "{r}");
        }
    }
    let r = w.gql(&admin, DELETE, json!({ "id": mods })).await;
    assert_eq!(code(&r), "role_locked", "{r}");
    let r = w.gql(&admin, ROLES, json!({})).await;
    let role = role_named(&r["data"]["roles"], "Mods");
    assert_eq!(
        [
            &role["locked"],
            &role["editable"],
            &role["movable"],
            &role["lockable"]
        ],
        [&json!(true), &json!(false), &json!(false), &json!(false)],
        "{r}"
    );
    // Giving and taking it stays as it was.
    for query in [ASSIGN, UNASSIGN] {
        let r = w
            .gql(&admin, query, json!({ "a": plain.tid(), "r": mods }))
            .await;
        assert!(r["errors"].is_null(), "{r}");
    }

    // The owner changes a locked role, one they hold too, and it stays locked.
    w.gql(&owner, ASSIGN, json!({ "a": owner.tid(), "r": mods }))
        .await;
    let r = w
        .gql(
            &owner,
            UPDATE,
            json!({ "id": mods, "n": "Moderators", "p": 70 }),
        )
        .await;
    assert_eq!(r["data"]["updateRole"]["name"], "Moderators", "{r}");
    let r = w.gql(&owner, LIMITS, json!({ "id": mods })).await;
    assert!(r["errors"].is_null(), "{r}");
    let r = w.gql(&admin, UPDATE, json!({ "id": mods, "n": "x" })).await;
    assert_eq!(code(&r), "role_locked", "{r}");

    // In the log once each way.
    w.gql(&owner, LOCK, json!({ "id": mods, "on": false }))
        .await;
    let r = w
        .gql(&admin, UPDATE, json!({ "id": mods, "n": "Mods" }))
        .await;
    assert_eq!(r["data"]["updateRole"]["name"], "Mods", "{r}");
    for (action, times) in [("role.locked", 3_i64), ("role.unlocked", 1)] {
        let mut conn = w.db.conn().await;
        let n: i64 = sqlx::query_scalar("SELECT count(*) FROM audit_log WHERE action = $1")
            .bind(action)
            .fetch_one(&mut *conn)
            .await
            .unwrap();
        assert_eq!(n, times, "{action}");
    }
    let r = w.gql(&owner, DELETE, json!({ "id": mods })).await;
    assert_eq!(r["data"]["deleteRole"], true, "{r}");
    w.db.close().await;
}

/// A lock and an edit at the same moment: whichever comes second sees the first.
#[tokio::test]
async fn an_edit_never_slips_past_a_lock() {
    let Some(w) = World::new().await else { return };
    let owner = w.user("900").await;
    let (admin, _, _, mods) = two_admins(&w, &owner).await;
    for i in 0..5 {
        let name = format!("Race {i}");
        let (edit, lock) = tokio::join!(
            w.gql(&admin, UPDATE, json!({ "id": mods, "n": name })),
            w.gql(&owner, LOCK, json!({ "id": mods, "on": true })),
        );
        assert_eq!(lock["data"]["setRoleLocked"]["locked"], true, "{lock}");
        assert!(
            edit["errors"].is_null() || code(&edit) == "role_locked",
            "{edit}"
        );
        // Neither undid the other.
        let r = w.gql(&owner, ROLES, json!({})).await;
        let role = r["data"]["roles"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["id"] == mods.as_str())
            .unwrap();
        assert_eq!(role["locked"], true, "{r}");
        assert_eq!(
            role["name"] == name.as_str(),
            edit["errors"].is_null(),
            "{r}"
        );
        w.gql(&owner, LOCK, json!({ "id": mods, "on": false }))
            .await;
    }
    w.db.close().await;
}

#[tokio::test]
async fn roles_assign_gives_and_takes_without_editing() {
    let Some(w) = World::new().await else { return };
    let owner = w.user("900").await;
    let lead = w.user("930").await;
    let dan = w.user("931").await;
    let id = |r: Value| r["data"]["createRole"]["id"].as_str().unwrap().to_owned();
    let leads = id(w
        .gql(
            &owner,
            CREATE,
            json!({ "n": "Leads", "p": 100, "perms": ["roles.assign", "emotes.review"] }),
        )
        .await);
    let helpers = id(w
        .gql(
            &owner,
            CREATE,
            json!({ "n": "Helpers", "p": 10, "perms": ["emotes.review"] }),
        )
        .await);
    let auditors = id(w
        .gql(
            &owner,
            CREATE,
            json!({ "n": "Auditors", "p": 20, "perms": ["audit.view"] }),
        )
        .await);
    w.gql(&owner, ASSIGN, json!({ "a": lead.tid(), "r": leads }))
        .await;

    // Below them, granting only what they hold: yes.
    assert_eq!(
        w.gql(&lead, ASSIGN, json!({ "a": dan.tid(), "r": helpers }))
            .await["data"]["assignRole"],
        true
    );
    assert_eq!(
        w.gql(&lead, UNASSIGN, json!({ "a": dan.tid(), "r": helpers }))
            .await["data"]["unassignRole"],
        true
    );
    // A role granting what they don't hold: no.
    assert_eq!(
        code(
            &w.gql(&lead, ASSIGN, json!({ "a": dan.tid(), "r": auditors }))
                .await
        ),
        "escalation"
    );
    // Making or editing roles still needs roles.manage.
    assert_eq!(
        code(
            &w.gql(&lead, CREATE, json!({ "n": "New", "p": 5, "perms": [] }))
                .await
        ),
        "forbidden"
    );
    assert_eq!(
        code(
            &w.gql(&lead, UPDATE, json!({ "id": helpers, "n": "x" }))
                .await
        ),
        "forbidden"
    );
    // They can read the list to pick from; the editable flag is off everywhere.
    let r = w.gql(&lead, ROLES, json!({})).await;
    assert!(
        r["data"]["roles"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["editable"] == false),
        "{r}"
    );
    w.db.close().await;
}

/// Only the owner gives the User role a staff permission: an Admin with `roles.manage` adding
/// one there would hand it to every account. Renaming it and taking permissions away stay open.
#[tokio::test]
async fn only_the_owner_adds_staff_permissions_to_the_user_role() {
    let Some(w) = World::new().await else { return };
    let owner = w.user("900").await;
    let admin = w.user("930").await;
    let plain = w.user("931").await;
    let user_role = w.system("user").await;
    let admin_role = w.system("admin").await;
    w.gql(&owner, ASSIGN, json!({ "a": admin.tid(), "r": admin_role }))
        .await;
    let me = "{ me { permissions } }";

    let r = w
        .gql(
            &admin,
            UPDATE,
            json!({ "id": user_role, "perms": ["users.block"] }),
        )
        .await;
    assert_eq!(r["errors"][0]["extensions"]["code"], "owner_only", "{r}");
    assert_eq!(
        w.gql(&plain, me, json!({})).await["data"]["me"]["permissions"],
        json!(["apps.register", "emotes.upload", "reports.file"])
    );
    // A rename is fine.
    let r = w
        .gql(&admin, UPDATE, json!({ "id": user_role, "n": "Members" }))
        .await;
    assert_eq!(r["data"]["updateRole"]["name"], "Members", "{r}");
    // The owner may; then the Admin may take it away again.
    let r = w
        .gql(
            &owner,
            UPDATE,
            json!({ "id": user_role, "perms": ["audit.view"] }),
        )
        .await;
    assert!(r["errors"].is_null(), "{r}");
    let r = w
        .gql(&admin, UPDATE, json!({ "id": user_role, "perms": [] }))
        .await;
    assert!(r["errors"].is_null(), "{r}");
    assert_eq!(
        w.gql(&plain, me, json!({})).await["data"]["me"]["permissions"],
        json!([])
    );
    w.db.close().await;
}
