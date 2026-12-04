//! The staff account dashboard's reads and its notes (ADR 0010 amendment 2026/11/19):
//!
//! - **Notes:** staff with `users.notes` keep short notes on an account, with author and time.
//!   Adding and deleting one is audited; a deleted note stays in the database for the trail.
//! - **Sessions:** where an account is signed in (`users.sessions`). Never tokens.
//! - **Subscriptions:** none exist yet; the read is there so pages and clients can be built
//!   against it, and returns nothing until they do (`billing.view`, `subscriptions.manage` or
//!   `shop.orders`).
//! - **Entitlement graph:** for an account, every badge, paint and role it holds or held and where
//!   each came from (a staff grant, an order, a redeem code, an event, the User role everyone
//!   holds, the owner list), who gave it, when, and when and by whom it was taken away; and the
//!   reverse for one badge, paint or role. Built from the entitlement tables, the shop's order
//!   entitlements, code redemptions, role assignments and the audit log. Needs
//!   `entitlements.view` or `cosmetics.grant`.

use std::collections::{HashMap, HashSet};

use axum::http::StatusCode;
use cyex_tv_auth::Caller;
use cyex_tv_db::cosmetics as cosmetics_db;
use cyex_tv_db::{accounts, ids, roles, sessions, staff};
use cyex_tv_shared::error::{ApiError, ApiResult};
use cyex_tv_shared::model::{
    AccountSession, AccountSubscription, CosmeticKind, EntitlementGrant, GrantKind, GrantSource,
    StaffNote,
};
use cyex_tv_shared::permissions;
use cyex_tv_shared::text;
use serde_json::{Value, json};
use sqlx::{Connection, PgConnection};
use uuid::Uuid;

use crate::catalog::{db_error, forbidden, not_found, parse_id, require_any};
use crate::cosmetics::cosmetic_display_name;
use crate::errors::sqlx_error;
use crate::errors::{Audit, record_audit};
use crate::state::AppState;
use crate::views;

/// The longest note.
pub const MAX_NOTE_LEN: usize = 2000;
/// Notes, sessions and grants one read returns at most.
const LIMIT: i64 = 200;

async fn live_account(conn: &mut PgConnection, id: Uuid) -> ApiResult<accounts::Account> {
    accounts::get(conn, id)
        .await
        .map_err(db_error)?
        .filter(|a| a.deleted_at.is_none())
        .ok_or_else(not_found)
}

// Notes

fn note_body(raw: &str) -> ApiResult<String> {
    let body = raw.trim();
    let len = body.chars().count();
    if len == 0 || len > MAX_NOTE_LEN || text::has_unsafe(body, true) {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "bad_note",
            "Notes must be 1 to 2.000 characters.",
        ));
    }
    Ok(body.to_owned())
}

fn note_view(n: &staff::Note) -> StaffNote {
    StaffNote {
        id: ids::to_text(n.id),
        account_id: ids::to_text(n.account_id),
        author_id: n.author_id.map(ids::to_text),
        body: n.body.clone(),
        created_at: views::time(n.created_at),
    }
}

pub async fn notes(
    state: &AppState,
    caller: &Caller,
    account_id: &str,
) -> ApiResult<Vec<StaffNote>> {
    let account_id = parse_id(account_id)?;
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    require_any(
        &mut conn,
        caller,
        &[
            permissions::USERS_NOTES,
            permissions::USERS_NOTES_VIEW,
            permissions::USERS_NOTES_ADD,
            permissions::USERS_NOTES_DELETE,
        ],
    )
    .await?;
    Ok(staff::notes(&mut conn, account_id, LIMIT)
        .await
        .map_err(db_error)?
        .iter()
        .map(note_view)
        .collect())
}

pub async fn add_note(
    state: &AppState,
    caller: &Caller,
    account_id: &str,
    body: &str,
) -> ApiResult<StaffNote> {
    let account_id = parse_id(account_id)?;
    let body = note_body(body)?;
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    require_any(
        &mut tx,
        caller,
        &[permissions::USERS_NOTES, permissions::USERS_NOTES_ADD],
    )
    .await?;
    live_account(&mut tx, account_id).await?;
    let note = staff::add_note(&mut tx, account_id, caller.account_id, &body)
        .await
        .map_err(db_error)?;
    record_audit(
        &mut tx,
        caller.account_id,
        Audit::new("account.note_added", "account", &ids::to_text(account_id)).change(
            None,
            Some(json!({ "note_id": ids::to_text(note.id), "body": body })),
        ),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(note_view(&note))
}

/// Deletes a note: its author may, and so may the owner. False if it was gone.
pub async fn delete_note(state: &AppState, caller: &Caller, id: &str) -> ApiResult<bool> {
    let id = parse_id(id)?;
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    require_any(
        &mut tx,
        caller,
        &[permissions::USERS_NOTES, permissions::USERS_NOTES_DELETE],
    )
    .await?;
    let Some(note) = staff::note(&mut tx, id).await.map_err(db_error)? else {
        return Ok(false);
    };
    if note.author_id != Some(caller.account_id) && !caller.owner {
        return Err(forbidden("Only the note's author can delete it."));
    }
    let done = staff::delete_note(&mut tx, id, caller.account_id)
        .await
        .map_err(db_error)?;
    if done {
        record_audit(
            &mut tx,
            caller.account_id,
            Audit::new(
                "account.note_deleted",
                "account",
                &ids::to_text(note.account_id),
            )
            .change(
                Some(json!({ "note_id": ids::to_text(note.id), "body": note.body })),
                None,
            ),
        )
        .await?;
    }
    tx.commit().await.map_err(sqlx_error)?;
    Ok(done)
}

// Sessions and subscriptions

pub async fn account_sessions(
    state: &AppState,
    caller: &Caller,
    account_id: &str,
) -> ApiResult<Vec<AccountSession>> {
    let account_id = parse_id(account_id)?;
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    require_any(&mut conn, caller, &[permissions::USERS_SESSIONS]).await?;
    live_account(&mut conn, account_id).await?;
    Ok(sessions::list_for_account(&mut conn, account_id)
        .await
        .map_err(db_error)?
        .iter()
        .map(|s| crate::account::session_view(s, caller))
        .collect())
}

/// An account's subscriptions, past, current and to come. None exist yet: always empty.
pub async fn account_subscriptions(
    state: &AppState,
    caller: &Caller,
    account_id: &str,
) -> ApiResult<Vec<AccountSubscription>> {
    let account_id = parse_id(account_id)?;
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    require_any(
        &mut conn,
        caller,
        &[
            permissions::BILLING_VIEW,
            permissions::SUBSCRIPTIONS_MANAGE,
            permissions::SHOP_ORDERS,
        ],
    )
    .await?;
    live_account(&mut conn, account_id).await?;
    // Periods of the subscriber plan (ADR 0047), newest first.
    let now = chrono::Utc::now();
    Ok(cyex_tv_db::subscriptions::of_account(&mut conn, account_id)
        .await
        .map_err(db_error)?
        .into_iter()
        .map(|s| AccountSubscription {
            id: ids::to_text(s.id),
            plan: s.plan,
            state: if s.revoked_at.is_some() || s.ends_at <= now {
                cyex_tv_shared::model::SubscriptionState::Past
            } else if s.starts_at > now {
                cyex_tv_shared::model::SubscriptionState::Future
            } else {
                cyex_tv_shared::model::SubscriptionState::Current
            },
            starts_at: views::time(s.starts_at),
            ends_at: Some(views::time(
                s.revoked_at.unwrap_or(s.ends_at).min(s.ends_at),
            )),
            source: s.source,
        })
        .collect())
}

/// How many of an account's subscription payments staff see, newest first.
pub const PAYMENTS_SHOWN: i64 = 50;

/// An account's payments of the renewing subscription (ADR 0049), newest first, for staff to
/// see and refund. Reading needs `billing.view`, `subscriptions.manage` or `shop.orders`, never
/// a refund permission alone.
pub async fn account_subscription_payments(
    state: &AppState,
    caller: &Caller,
    account_id: &str,
) -> ApiResult<Vec<cyex_tv_shared::model::SubscriptionPayment>> {
    let account_id = parse_id(account_id)?;
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    require_any(
        &mut conn,
        caller,
        &[
            permissions::BILLING_VIEW,
            permissions::SUBSCRIPTIONS_MANAGE,
            permissions::SHOP_ORDERS,
        ],
    )
    .await?;
    live_account(&mut conn, account_id).await?;
    Ok(
        cyex_tv_db::polar_subscriptions::payments_of_account(&mut conn, account_id, PAYMENTS_SHOWN)
            .await
            .map_err(db_error)?
            .iter()
            .map(crate::subscription::payment_view)
            .collect(),
    )
}

/// Where an account's renewing subscription stands (ADR 0049), for staff: read-only. Same
/// permissions as `account_subscriptions`.
pub async fn account_billing(
    state: &AppState,
    caller: &Caller,
    account_id: &str,
) -> ApiResult<cyex_tv_shared::model::SubscriptionBilling> {
    let account_id = parse_id(account_id)?;
    let prices = crate::subscription::prices(state).await;
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    require_any(
        &mut conn,
        caller,
        &[
            permissions::BILLING_VIEW,
            permissions::SUBSCRIPTIONS_MANAGE,
            permissions::SHOP_ORDERS,
        ],
    )
    .await?;
    live_account(&mut conn, account_id).await?;
    crate::subscription::billing_of(&mut conn, account_id, prices).await
}

// The entitlement graph

const GRAPH_PERMISSIONS: [&str; 2] = [permissions::ENTITLEMENTS_VIEW, permissions::COSMETICS_GRANT];

fn cosmetic_kind(raw: &str) -> GrantKind {
    match raw {
        "paint" => GrantKind::Paint,
        _ => GrantKind::Badge,
    }
}

fn source_of(raw: &str) -> GrantSource {
    match raw {
        "purchase" => GrantSource::Purchase,
        "code" => GrantSource::Code,
        "event" => GrantSource::Event,
        "subscriber" => GrantSource::Subscriber,
        "gift_goal" => GrantSource::Event,
        _ => GrantSource::Staff,
    }
}

/// What "all cosmetics" adds, as grants: one per badge and paint the account holds through no
/// row (for an account), or one per flagged account lacking the item (for one cosmetic). They
/// are computed, so they last as long as the flag does and have no revoke of their own.
async fn all_cosmetics_grants(
    conn: &mut PgConnection,
    account: Option<Uuid>,
    cosmetic: Option<(&str, Uuid)>,
    held: &HashSet<(String, String)>,
) -> ApiResult<Vec<EntitlementGrant>> {
    let flagged: Vec<(Uuid, chrono::DateTime<chrono::Utc>, Option<Uuid>)> = match account {
        Some(a) => cosmetics_db::all_cosmetics(conn, a)
            .await
            .map_err(db_error)?
            .map(|(at, by)| vec![(a, at, by)])
            .unwrap_or_default(),
        None => cosmetics_db::all_cosmetics_accounts(conn, LIMIT)
            .await
            .map_err(db_error)?,
    };
    if flagged.is_empty() {
        return Ok(Vec::new());
    }
    let mut items: Vec<(&str, Uuid, String)> = Vec::new();
    match cosmetic {
        Some((kind, id)) => {
            let name = item_name(conn, cosmetic_kind(kind), id)
                .await?
                .unwrap_or_default();
            items.push((kind, id, name));
        }
        None => {
            for kind in ["badge", "paint"] {
                for (id, name) in staff::catalog_names(conn, kind).await.map_err(db_error)? {
                    items.push((kind, id, name));
                }
            }
        }
    }
    let mut out = Vec::new();
    for (who, at, by) in flagged {
        for (kind, id, name) in &items {
            if held.contains(&(ids::to_text(who), ids::to_text(*id))) {
                continue;
            }
            out.push(EntitlementGrant {
                kind: cosmetic_kind(kind),
                item_id: ids::to_text(*id),
                item_name: name.clone(),
                account_id: ids::to_text(who),
                source: GrantSource::AllCosmetics,
                reason: None,
                granted_by: by.map(ids::to_text),
                granted_at: Some(views::time(at)),
                order_id: None,
                order_name: None,
                order_status: None,
                code_batch_id: None,
                code_batch_name: None,
                revoked_at: None,
                revoked_by: None,
                revoke_reason: None,
                active: true,
                reward_id: None,
                reward_months: None,
                months: None,
            });
        }
    }
    Ok(out)
}

fn s(v: &Option<Value>, key: &str) -> Option<String> {
    v.as_ref()
        .and_then(|j| j.get(key))
        .and_then(Value::as_str)
        .map(str::to_owned)
}

/// Builds the grants for an account (`account`) or one item (`item`), current and past.
async fn grants(
    conn: &mut PgConnection,
    caller: &Caller,
    owner_target: bool,
    account: Option<Uuid>,
    item: Option<(GrantKind, Uuid)>,
) -> ApiResult<Vec<EntitlementGrant>> {
    let mut out: Vec<EntitlementGrant> = Vec::new();
    let cosmetic = match item {
        Some((GrantKind::Badge, id)) => Some(("badge", id)),
        Some((GrantKind::Paint, id)) => Some(("paint", id)),
        _ => None,
    };
    let want_cosmetics = item.is_none() || cosmetic.is_some();
    let want_roles = item.is_none() || matches!(item, Some((GrantKind::Role, _)));
    let want_events = item.is_none() || matches!(item, Some((GrantKind::EventSet, _)));

    // Held now.
    if want_cosmetics {
        for g in staff::cosmetic_grants(
            conn,
            account,
            cosmetic.map(|c| c.0),
            cosmetic.map(|c| c.1),
            LIMIT,
        )
        .await
        .map_err(db_error)?
        {
            out.push(EntitlementGrant {
                kind: cosmetic_kind(&g.kind),
                item_id: ids::to_text(g.item_id),
                item_name: g.item_name,
                account_id: ids::to_text(g.account_id),
                source: source_of(&g.source),
                reason: g.reason,
                granted_by: g.granted_by.map(ids::to_text),
                granted_at: Some(views::time(g.granted_at)),
                order_id: g.order_id.map(ids::to_text),
                order_name: g.order_name,
                order_status: g.order_status,
                code_batch_id: g.batch_id.map(ids::to_text),
                code_batch_name: g.batch_name,
                revoked_at: None,
                revoked_by: None,
                revoke_reason: None,
                active: true,
                reward_id: g.reward_id.map(ids::to_text),
                reward_months: g.reward_months.and_then(|m| u32::try_from(m).ok()),
                months: g.months.and_then(|m| u32::try_from(m).ok()),
            });
        }
        // What the "all cosmetics" flag adds, for items held through no row.
        let held: HashSet<(String, String)> = out
            .iter()
            .map(|g| (g.account_id.clone(), g.item_id.clone()))
            .collect();
        out.extend(all_cosmetics_grants(conn, account, cosmetic, &held).await?);
        // Taken back by a refund.
        for g in staff::refunded_grants(
            conn,
            account,
            cosmetic.map(|c| c.0),
            cosmetic.map(|c| c.1),
            LIMIT,
        )
        .await
        .map_err(db_error)?
        {
            out.push(EntitlementGrant {
                kind: cosmetic_kind(&g.kind),
                item_id: ids::to_text(g.item_id),
                item_name: g.item_name.unwrap_or_default(),
                account_id: ids::to_text(g.account_id),
                source: GrantSource::Purchase,
                reason: None,
                granted_by: None,
                granted_at: g.paid_at.map(views::time),
                order_id: Some(ids::to_text(g.order_id)),
                order_name: Some(g.order_name),
                order_status: Some("refunded".to_owned()),
                code_batch_id: None,
                code_batch_name: None,
                revoked_at: g.refunded_at.map(views::time),
                revoked_by: None,
                revoke_reason: Some("Order refunded".to_owned()),
                active: false,
                reward_id: None,
                reward_months: None,
                months: None,
            });
        }
    }
    if want_roles {
        let role = match item {
            Some((GrantKind::Role, id)) => Some(id),
            _ => None,
        };
        for g in staff::role_grants(conn, account, role, LIMIT)
            .await
            .map_err(db_error)?
        {
            if g.system.as_deref() == Some(roles::SYSTEM_ROOT) && !caller.owner {
                continue;
            }
            out.push(EntitlementGrant {
                kind: GrantKind::Role,
                item_id: ids::to_text(g.role_id),
                item_name: g.role_name,
                account_id: ids::to_text(g.account_id),
                source: GrantSource::Staff,
                reason: None,
                granted_by: g.granted_by.map(ids::to_text),
                granted_at: Some(views::time(g.granted_at)),
                order_id: None,
                order_name: None,
                order_status: None,
                code_batch_id: None,
                code_batch_name: None,
                revoked_at: None,
                revoked_by: None,
                revoke_reason: None,
                active: true,
                reward_id: None,
                reward_months: None,
                months: None,
            });
        }
        // The built-in ones nobody assigns: User for everyone, the top role for the owners.
        if let Some(account) = account {
            if let Some(user) = roles::system(conn, roles::SYSTEM_USER)
                .await
                .map_err(db_error)?
            {
                out.push(implicit(&user, account, GrantSource::Default));
            }
            if owner_target
                && caller.owner
                && let Some(root) = roles::system(conn, roles::SYSTEM_ROOT)
                    .await
                    .map_err(db_error)?
            {
                out.push(implicit(&root, account, GrantSource::Owner));
            }
        }
    }

    // Event sets held now (ADR 0044): `itemId` is the set, `itemName` its event's title.
    if want_events {
        let held = match (account, item) {
            (Some(a), _) => cyex_tv_db::events::all_held_by(conn, a)
                .await
                .map_err(db_error)?,
            (None, Some((GrantKind::EventSet, set))) => {
                cyex_tv_db::events::holders_page(conn, set, None, LIMIT, 0)
                    .await
                    .map_err(db_error)?
                    .0
            }
            _ => Vec::new(),
        };
        for h in held {
            out.push(EntitlementGrant {
                kind: GrantKind::EventSet,
                item_id: ids::to_text(h.set_id),
                item_name: String::new(),
                account_id: ids::to_text(h.account_id),
                source: match h.source.as_str() {
                    "code" => GrantSource::Code,
                    "claim" => GrantSource::Event,
                    _ => GrantSource::Staff,
                },
                reason: h.reason,
                granted_by: h.granted_by.map(ids::to_text),
                granted_at: Some(views::time(h.granted_at)),
                order_id: None,
                order_name: None,
                order_status: None,
                code_batch_id: h
                    .source_ref
                    .filter(|_| h.source == "code")
                    .map(ids::to_text),
                code_batch_name: None,
                revoked_at: None,
                revoked_by: None,
                revoke_reason: None,
                active: true,
                reward_id: None,
                reward_months: None,
                months: None,
            });
        }
    }

    // Taken away by staff, from the audit log. A grant event before it says when it was given.
    let account_text = account.map(ids::to_text);
    let item_text = item.map(|(_, id)| ids::to_text(id));
    // The latest events, replayed oldest first.
    let mut events = staff::grant_events(conn, account_text.as_deref(), item_text.as_deref(), 2000)
        .await
        .map_err(db_error)?;
    events.reverse();
    // (account, item) -> (granted at, granted by) of the latest grant seen so far.
    let mut given: HashMap<(String, String), (String, Option<String>)> = HashMap::new();
    for e in &events {
        let actor = e.actor.map(ids::to_text);
        let at = views::time(e.created_at);
        match e.action.as_str() {
            "cosmetic.granted" => {
                if let Some(c) = s(&e.after_json, "cosmetic_id") {
                    given.insert((e.target_id.clone(), c), (at, actor));
                }
            }
            "role.assigned" => {
                if let Some(r) = s(&e.after_json, "role_id") {
                    given.insert((e.target_id.clone(), r), (at, actor));
                }
            }
            "cosmetic.revoked" => {
                let Some(c) = s(&e.before_json, "cosmetic_id") else {
                    continue;
                };
                if cosmetic.is_none() && item.is_some() {
                    continue;
                }
                let kind = s(&e.before_json, "kind").unwrap_or_default();
                let from = given.remove(&(e.target_id.clone(), c.clone()));
                out.push(EntitlementGrant {
                    kind: cosmetic_kind(&kind),
                    item_id: c,
                    item_name: String::new(),
                    account_id: e.target_id.clone(),
                    source: source_of(&s(&e.before_json, "source").unwrap_or_default()),
                    reason: s(&e.before_json, "reason"),
                    granted_by: from.as_ref().and_then(|f| f.1.clone()),
                    granted_at: from.map(|f| f.0),
                    order_id: None,
                    order_name: None,
                    order_status: None,
                    code_batch_id: None,
                    code_batch_name: None,
                    revoked_at: Some(at),
                    revoked_by: actor,
                    revoke_reason: s(&e.after_json, "reason"),
                    active: false,
                    reward_id: None,
                    reward_months: None,
                    months: None,
                });
            }
            "role.unassigned" => {
                if !want_roles {
                    continue;
                }
                let Some(r) = s(&e.before_json, "role_id") else {
                    continue;
                };
                let from = given.remove(&(e.target_id.clone(), r.clone()));
                out.push(EntitlementGrant {
                    kind: GrantKind::Role,
                    item_name: s(&e.before_json, "role").unwrap_or_default(),
                    item_id: r,
                    account_id: e.target_id.clone(),
                    source: GrantSource::Staff,
                    reason: None,
                    granted_by: from.as_ref().and_then(|f| f.1.clone()),
                    granted_at: from.map(|f| f.0),
                    order_id: None,
                    order_name: None,
                    order_status: None,
                    code_batch_id: None,
                    code_batch_name: None,
                    revoked_at: Some(at),
                    revoked_by: actor,
                    revoke_reason: None,
                    active: false,
                    reward_id: None,
                    reward_months: None,
                    months: None,
                });
            }
            "role.deleted" => {
                if !want_roles {
                    continue;
                }
                let name = s(&e.before_json, "name").unwrap_or_default();
                let members: Vec<String> = e
                    .before_json
                    .as_ref()
                    .and_then(|j| j.get("members"))
                    .and_then(Value::as_array)
                    .map(|m| {
                        m.iter()
                            .filter_map(|v| v.as_str().map(str::to_owned))
                            .collect()
                    })
                    .unwrap_or_default();
                for m in members {
                    if account_text.as_ref().is_some_and(|a| *a != m) {
                        continue;
                    }
                    let from = given.remove(&(m.clone(), e.target_id.clone()));
                    out.push(EntitlementGrant {
                        kind: GrantKind::Role,
                        item_id: e.target_id.clone(),
                        item_name: name.clone(),
                        account_id: m,
                        source: GrantSource::Staff,
                        reason: None,
                        granted_by: from.as_ref().and_then(|f| f.1.clone()),
                        granted_at: from.map(|f| f.0),
                        order_id: None,
                        order_name: None,
                        order_status: None,
                        code_batch_id: None,
                        code_batch_name: None,
                        revoked_at: Some(at.clone()),
                        revoked_by: actor.clone(),
                        revoke_reason: Some("Role deleted".to_owned()),
                        active: false,
                        reward_id: None,
                        reward_months: None,
                        months: None,
                    });
                }
            }
            _ => {}
        }
    }
    // Names for what was taken away, from what is still known (a deleted cosmetic stays unnamed).
    let names: HashMap<String, String> = out
        .iter()
        .filter(|g| !g.item_name.is_empty())
        .map(|g| (g.item_id.clone(), g.item_name.clone()))
        .collect();
    for g in out.iter_mut().filter(|g| g.item_name.is_empty()) {
        if let Some(n) = names.get(&g.item_id) {
            g.item_name = n.clone();
        } else if let Some(id) = ids::from_text(&g.item_id) {
            g.item_name = item_name(conn, g.kind, id).await?.unwrap_or_default();
        }
    }
    // Held first, then newest first.
    out.sort_by(|a, b| {
        b.active
            .cmp(&a.active)
            .then_with(|| b.revoked_at.cmp(&a.revoked_at))
            .then_with(|| b.granted_at.cmp(&a.granted_at))
    });
    Ok(out)
}

fn implicit(role: &roles::Role, account: Uuid, source: GrantSource) -> EntitlementGrant {
    EntitlementGrant {
        kind: GrantKind::Role,
        item_id: ids::to_text(role.id),
        item_name: role.name.clone(),
        account_id: ids::to_text(account),
        source,
        reason: None,
        granted_by: None,
        granted_at: None,
        order_id: None,
        order_name: None,
        order_status: None,
        code_batch_id: None,
        code_batch_name: None,
        revoked_at: None,
        revoked_by: None,
        revoke_reason: None,
        active: true,
        reward_id: None,
        reward_months: None,
        months: None,
    }
}

/// What a grant's item is called now, `None` when it is gone.
async fn item_name(
    conn: &mut PgConnection,
    kind: GrantKind,
    id: Uuid,
) -> ApiResult<Option<String>> {
    match kind {
        GrantKind::Badge => cosmetic_display_name(conn, CosmeticKind::Badge, id).await,
        GrantKind::Paint => cosmetic_display_name(conn, CosmeticKind::Paint, id).await,
        GrantKind::Role => Ok(roles::get(conn, id)
            .await
            .map_err(db_error)?
            .map(|r| r.name)),
        GrantKind::EventSet => Ok(cyex_tv_db::events::by_set(conn, id)
            .await
            .map_err(db_error)?
            .map(|e| e.title)),
    }
}

/// Everything an account holds or held, and where each came from.
pub async fn graph(
    state: &AppState,
    caller: &Caller,
    account_id: &str,
) -> ApiResult<Vec<EntitlementGrant>> {
    let account_id = parse_id(account_id)?;
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    require_any(&mut conn, caller, &GRAPH_PERMISSIONS).await?;
    live_account(&mut conn, account_id).await?;
    let owner_target = state
        .auth
        .is_owner(&mut conn, account_id)
        .await
        .map_err(ApiError::from)?;
    grants(&mut conn, caller, owner_target, Some(account_id), None).await
}

/// Who holds or held one badge, paint or role, and how each got it (the latest 200).
pub async fn holders(
    state: &AppState,
    caller: &Caller,
    kind: GrantKind,
    id: &str,
) -> ApiResult<Vec<EntitlementGrant>> {
    let id = parse_id(id)?;
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    require_any(&mut conn, caller, &GRAPH_PERMISSIONS).await?;
    if kind == GrantKind::Role {
        let role = roles::get(&mut conn, id)
            .await
            .map_err(db_error)?
            .ok_or_else(not_found)?;
        if role.is(roles::SYSTEM_ROOT) && !caller.owner {
            return Err(not_found());
        }
        if role.is(roles::SYSTEM_USER) || role.is(roles::SYSTEM_ROOT) {
            return Err(ApiError::new(
                StatusCode::BAD_REQUEST,
                "implicit_role",
                "This built-in role can't be assigned manually. Every account holds the User role, and owners hold the top role.",
            ));
        }
    }
    grants(&mut conn, caller, false, None, Some((kind, id))).await
}
