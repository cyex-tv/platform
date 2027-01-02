//! Developer apps for staff (ADR 0100): every app with its usage in numbers, revoking and
//! restoring one, and its scopes.
//!
//! - `apps.view` sees them, `apps.scopes` changes scopes, `apps.revoke` revokes and restores. The
//!   last two see them too; none is part of another permission.
//! - Nothing here names who an app signed in, and there is no secret to show: apps are public
//!   clients and tokens are only kept as hashes.
//! - Staff don't act on their own app, nor on one of an owner or of someone at or above their own
//!   highest role, so nobody undoes what was decided about them.
//! - Every change is one transaction with its audit entry and the notice to the app's owner.

use std::collections::{BTreeMap, HashMap};

use axum::http::StatusCode;
use chrono::{Duration, NaiveDate, Utc};
use cyex_tv_auth::{Caller, app as app_auth};
use cyex_tv_db::developer_apps::{self as db, StaffApp};
use cyex_tv_db::{ids, reads, roles};
use cyex_tv_shared::error::{ApiError, ApiResult};
use cyex_tv_shared::model::{
    AccountSummary, DeveloperAppDay, DeveloperAppFilter, DeveloperAppScopeStats, DeveloperAppSort,
    DeveloperAppStats, DeveloperAppStatus, StaffDeveloperApp, StaffDeveloperAppPage,
};
use cyex_tv_shared::permissions::{APPS_REVOKE, APPS_SCOPES, APPS_VIEW};
use serde_json::{Value, json};
use sqlx::{Connection, PgConnection};
use uuid::Uuid;

use crate::admin::{actor, rule};
use crate::app_usage::{Metric, SCOPE_PREFIX};
use crate::catalog::require_any;
use crate::errors::{Audit, bad, db_error, not_found, parse_id, record_audit, sqlx_error};
use crate::paging::Paged;
use crate::state::AppState;
use crate::views;

/// Who sees developer apps: each finer write permission passes the read check too.
const SEE: &[&str] = &[APPS_VIEW, APPS_SCOPES, APPS_REVOKE];
/// Days of counts shown when none are asked for.
const DAYS: u32 = 30;
/// The longest search text used.
const SEARCH_MAX: usize = 100;

async fn views_of(conn: &mut PgConnection, rows: &[StaffApp]) -> ApiResult<Vec<StaffDeveloperApp>> {
    let mut people: Vec<Uuid> = rows
        .iter()
        .flat_map(|r| [Some(r.app.owner_id), r.app.revoked_by])
        .flatten()
        .collect();
    people.sort_unstable();
    people.dedup();
    let names: HashMap<Uuid, AccountSummary> = reads::summaries(conn, &people)
        .await
        .map_err(db_error)?
        .iter()
        .map(|(id, s)| (*id, AccountSummary::from(s)))
        .collect();
    Ok(rows
        .iter()
        .map(|r| {
            let a = &r.app;
            StaffDeveloperApp {
                id: ids::to_text(a.id),
                client_id: a.client_id.clone(),
                name: a.name.clone(),
                description: a.description.clone(),
                homepage: a.homepage.clone(),
                owner: names.get(&a.owner_id).cloned(),
                status: if a.revoked_at.is_some() {
                    DeveloperAppStatus::Revoked
                } else if r.paused {
                    DeveloperAppStatus::Paused
                } else {
                    DeveloperAppStatus::Active
                },
                scopes: a.scopes.clone(),
                blocked_scopes: a.blocked_scopes.clone(),
                device_sign_in: a.device_sign_in,
                redirect_path: a.redirect_path.clone(),
                redirect_uris: a.redirect_uris.clone(),
                created_at: views::time(a.created_at),
                updated_at: views::time(a.updated_at),
                last_used_at: a.last_used_at.map(views::time),
                users: r.users,
                revoked_at: a.revoked_at.map(views::time),
                revoked_reason: a.revoked_reason.clone(),
                revoked_by: a.revoked_by.and_then(|id| names.get(&id).cloned()),
            }
        })
        .collect())
}

/// A page of every developer app.
pub async fn list(
    state: &AppState,
    caller: &Caller,
    page: u32,
    per_page: Option<u32>,
    filter: Option<&DeveloperAppFilter>,
    sort: DeveloperAppSort,
) -> ApiResult<StaffDeveloperAppPage> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    require_any(&mut conn, caller, SEE).await?;
    let filter = filter.cloned().unwrap_or_default();
    let search: Option<String> = filter
        .search
        .as_deref()
        .map(str::trim)
        .filter(|q| !q.is_empty())
        .map(|q| q.chars().take(SEARCH_MAX).collect());
    if let Some(scope) = filter.scope.as_deref() {
        known(scope)?;
    }
    let paged = Paged::DeveloperApps.paging(Some(page), per_page);
    let (rows, total) = db::staff_list(
        &mut conn,
        &db::Filter {
            search: search.as_deref(),
            state: filter.status.map(|s| match s {
                DeveloperAppStatus::Active => db::State::Active,
                DeveloperAppStatus::Paused => db::State::Paused,
                DeveloperAppStatus::Revoked => db::State::Revoked,
            }),
            scope: filter.scope.as_deref(),
            limited: filter.limited == Some(true),
            sort: match sort {
                DeveloperAppSort::Newest => db::Sort::Newest,
                DeveloperAppSort::LastUsed => db::Sort::LastUsed,
                DeveloperAppSort::Users => db::Sort::Users,
                DeveloperAppSort::Name => db::Sort::Name,
            },
        },
        paged.limit,
        paged.offset,
    )
    .await
    .map_err(db_error)?;
    Ok(StaffDeveloperAppPage {
        items: views_of(&mut conn, &rows).await?,
        total: u64::try_from(total).unwrap_or(0),
        page: paged.page,
        per_page: paged.per_page,
    })
}

async fn one(conn: &mut PgConnection, id: Uuid) -> ApiResult<Option<StaffDeveloperApp>> {
    let Some(row) = db::staff_get(conn, id).await.map_err(db_error)? else {
        return Ok(None);
    };
    Ok(views_of(conn, std::slice::from_ref(&row)).await?.pop())
}

/// One app, or `None` when there is none with that ID.
pub async fn get(
    state: &AppState,
    caller: &Caller,
    id: &str,
) -> ApiResult<Option<StaffDeveloperApp>> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    require_any(&mut conn, caller, SEE).await?;
    match ids::from_text(id.trim()) {
        Some(id) => one(&mut conn, id).await,
        None => Ok(None),
    }
}

/// Every day from `from` to `today` with what was counted on it.
fn per_day(
    from: NaiveDate,
    today: NaiveDate,
    counts: &[(NaiveDate, String, i64)],
) -> Vec<DeveloperAppDay> {
    let mut by: BTreeMap<NaiveDate, DeveloperAppDay> = from
        .iter_days()
        .take_while(|d| *d <= today)
        .map(|d| {
            (
                d,
                DeveloperAppDay {
                    day: d.to_string(),
                    requests: 0,
                    sign_ins: 0,
                    refused: 0,
                },
            )
        })
        .collect();
    for (day, metric, n) in counts {
        let Some(row) = by.get_mut(day) else { continue };
        if *metric == Metric::Request.key() {
            row.requests = *n;
        } else if *metric == Metric::SignIn.key() {
            row.sign_ins = *n;
        } else if *metric == Metric::Refused.key() {
            row.refused = *n;
        }
    }
    by.into_values().collect()
}

/// What an app is used for over the last `days` UTC days (1 to 90), today included.
pub async fn stats(
    state: &AppState,
    caller: &Caller,
    id: &str,
    days: Option<u32>,
) -> ApiResult<Option<DeveloperAppStats>> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    require_any(&mut conn, caller, SEE).await?;
    let Some(id) = ids::from_text(id.trim()) else {
        return Ok(None);
    };
    let Some(app) = db::get(&mut conn, id).await.map_err(db_error)? else {
        return Ok(None);
    };
    let days = i64::from(days.unwrap_or(DAYS)).clamp(1, db::USAGE_KEEP_DAYS);
    let today = Utc::now().date_naive();
    let from = (today - Duration::days(days - 1)).max(app.counted_from);
    let counts = db::usage_since(&mut conn, app.id, from)
        .await
        .map_err(db_error)?;
    let signed_in = db::signed_in(&mut conn, &app.client_id)
        .await
        .map_err(db_error)?;
    let users: HashMap<String, i64> = db::scope_users(&mut conn, &app.client_id, &app.scopes)
        .await
        .map_err(db_error)?
        .into_iter()
        .collect();
    let uses = |scope: &str| -> i64 {
        counts
            .iter()
            .filter(|(_, m, _)| m.strip_prefix(SCOPE_PREFIX) == Some(scope))
            .map(|(_, _, n)| n)
            .sum()
    };
    Ok(Some(DeveloperAppStats {
        users: signed_in.users,
        sessions: signed_in.sessions,
        active_week: signed_in.active_7d,
        active_month: signed_in.active_30d,
        counted_from: app.counted_from.to_string(),
        days: per_day(from, today, &counts),
        scopes: app
            .scopes
            .iter()
            .map(|s| DeveloperAppScopeStats {
                scope: s.clone(),
                users: users.get(s).copied().unwrap_or(0),
                uses: uses(s),
            })
            .collect(),
    }))
}

/// Whether staff may act on an app of `owner_id`: not their own, not an owner's, not one of
/// someone at or above their own highest role. The owners may act on any.
async fn may_act(
    state: &AppState,
    conn: &mut PgConnection,
    caller: &Caller,
    owner_id: Uuid,
) -> ApiResult<()> {
    if caller.owner {
        return Ok(());
    }
    if owner_id == caller.account_id {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "own_app",
            "This is your own app. Ask someone else on the team.",
        ));
    }
    if state
        .auth
        .is_owner(conn, owner_id)
        .await
        .map_err(ApiError::from)?
    {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "owner_protected",
            "Only an owner can change an owner's app.",
        ));
    }
    let highest = roles::highest_position(conn, owner_id)
        .await
        .map_err(db_error)?;
    actor(conn, caller).await?.may_act_on(highest).map_err(rule)
}

async fn locked(conn: &mut PgConnection, id: &str) -> ApiResult<db::DeveloperApp> {
    db::lock(conn, parse_id(id)?)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)
}

fn audited(app: &db::DeveloperApp) -> Value {
    json!({
        "name": app.name,
        "client_id": app.client_id,
        "scopes": app.scopes,
        "blocked_scopes": app.blocked_scopes,
        "revoked": app.revoked_at.is_some(),
        "reason": app.revoked_reason,
    })
}

async fn record(
    conn: &mut PgConnection,
    caller: &Caller,
    action: &str,
    before: &db::DeveloperApp,
    after: Value,
) -> ApiResult<()> {
    record_audit(
        conn,
        caller.account_id,
        Audit::new(action, "developer_app", &ids::to_text(before.id))
            .change(Some(audited(before)), Some(after)),
    )
    .await
}

/// Revokes an app: everyone signed in with it is signed out, its codes and waiting device
/// sign-ins go, and nobody signs in with it until staff restore it. One revoked already stays as
/// it is.
pub async fn revoke(
    state: &AppState,
    caller: &Caller,
    id: &str,
    reason: Option<&str>,
) -> ApiResult<StaffDeveloperApp> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    require_any(&mut tx, caller, &[APPS_REVOKE]).await?;
    let reason = reason
        .map(str::trim)
        .filter(|r| !r.is_empty())
        .map(|r| crate::abuse::text(r, "reason"))
        .transpose()?;
    let before = locked(&mut tx, id).await?;
    may_act(state, &mut tx, caller, before.owner_id).await?;
    if before.revoked_at.is_none() {
        let after = db::revoke(&mut tx, before.id, caller.account_id, reason.as_deref())
            .await
            .map_err(db_error)?;
        let ended = db::end_sign_ins(&mut tx, &before.client_id)
            .await
            .map_err(db_error)?;
        let mut snapshot = audited(&after);
        snapshot["sessions_ended"] = json!(ended);
        record(&mut tx, caller, "developer_app.revoked", &before, snapshot).await?;
        let mut note = json!({ "name": before.name });
        if let Some(reason) = &reason {
            note["reason"] = json!(reason);
        }
        crate::account::notify(&mut tx, before.owner_id, "developer_app.revoked", &note).await?;
    }
    let view = one(&mut tx, before.id).await?.ok_or_else(not_found)?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(view)
}

/// Lets a revoked app sign people in again. The sessions that ended stay ended.
pub async fn restore(state: &AppState, caller: &Caller, id: &str) -> ApiResult<StaffDeveloperApp> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    require_any(&mut tx, caller, &[APPS_REVOKE]).await?;
    let before = locked(&mut tx, id).await?;
    may_act(state, &mut tx, caller, before.owner_id).await?;
    if before.revoked_at.is_some() {
        // A sign-in that was finishing in the moment of the revoke may have left a session.
        db::end_sign_ins(&mut tx, &before.client_id)
            .await
            .map_err(db_error)?;
        let after = db::restore(&mut tx, before.id).await.map_err(db_error)?;
        record(
            &mut tx,
            caller,
            "developer_app.restored",
            &before,
            audited(&after),
        )
        .await?;
        crate::account::notify(
            &mut tx,
            before.owner_id,
            "developer_app.restored",
            &json!({ "name": before.name }),
        )
        .await?;
    }
    let view = one(&mut tx, before.id).await?.ok_or_else(not_found)?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(view)
}

fn known(scope: &str) -> ApiResult<()> {
    if app_auth::offered_scope(scope).is_none() {
        return Err(bad("bad_scopes", format!("{scope:?} is not a scope.")));
    }
    Ok(())
}

/// The scopes asked for, known ones only, in the consent page's order, each once.
fn picked(raw: &[String]) -> ApiResult<Vec<String>> {
    if raw.len() > app_auth::offered_scopes().count() {
        return Err(bad(
            "bad_scopes",
            "That list is longer than there are scopes.",
        ));
    }
    for scope in raw {
        known(scope)?;
    }
    let scopes: Vec<String> = app_auth::offered_scopes()
        .filter(|s| raw.iter().any(|id| id == s.id))
        .map(|s| s.id.to_owned())
        .collect();
    if scopes.is_empty() {
        return Err(bad(
            "bad_scopes",
            "An app needs at least one scope. To stop it, revoke it.",
        ));
    }
    Ok(scopes)
}

/// What a change of scopes comes to.
#[derive(Debug, PartialEq, Eq)]
struct Change {
    removed: Vec<String>,
    added: Vec<String>,
    /// What the owner can't put back from now on.
    blocked: Vec<String>,
    /// What sign-ins there are may keep.
    kept: Vec<String>,
}

fn change(before: &[String], blocked: &[String], after: &[String]) -> Change {
    let without = |list: &[String], out: &[String]| -> Vec<String> {
        list.iter().filter(|s| !out.contains(s)).cloned().collect()
    };
    let removed = without(before, after);
    let mut now_blocked = without(blocked, after);
    now_blocked.extend(without(&removed, &now_blocked));
    Change {
        added: without(after, before),
        kept: without(before, &removed),
        blocked: now_blocked,
        removed,
    }
}

/// Sets an app's scopes. One taken off stops at once for everyone signed in, and its owner can't
/// put it back. One added counts only for sign-ins from now on, each with its own consent.
pub async fn set_scopes(
    state: &AppState,
    caller: &Caller,
    id: &str,
    scopes: &[String],
) -> ApiResult<StaffDeveloperApp> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    require_any(&mut tx, caller, &[APPS_SCOPES]).await?;
    let scopes = picked(scopes)?;
    let before = locked(&mut tx, id).await?;
    may_act(state, &mut tx, caller, before.owner_id).await?;
    let c = change(&before.scopes, &before.blocked_scopes, &scopes);
    if !c.removed.is_empty() || !c.added.is_empty() {
        let after = db::set_scopes(&mut tx, &before, &scopes, &c.blocked, &c.kept)
            .await
            .map_err(db_error)?;
        record(
            &mut tx,
            caller,
            "developer_app.scopes_changed",
            &before,
            audited(&after),
        )
        .await?;
        crate::account::notify(
            &mut tx,
            before.owner_id,
            "developer_app.scopes_changed",
            &json!({ "name": before.name, "removed": c.removed, "added": c.added }),
        )
        .await?;
    }
    let view = one(&mut tx, before.id).await?.ok_or_else(not_found)?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(view)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(list: &[&str]) -> Vec<String> {
        list.iter().map(|x| (*x).to_owned()).collect()
    }

    #[test]
    fn scopes_are_known_ordered_and_never_none() {
        assert_eq!(
            picked(&s(&["cosmetics.select", "sets.emotes", "sets.emotes"])).unwrap(),
            s(&["sets.emotes", "cosmetics.select"])
        );
        for bad in [
            s(&[]),
            s(&["made.up"]),
            s(&["sets.emotes", ""]),
            s(&["sets.emotes", "emotes.favorites"]),
        ] {
            assert_eq!(picked(&bad).unwrap_err().code, "bad_scopes");
        }
    }

    #[test]
    fn a_scope_taken_off_is_blocked_until_staff_give_it_back() {
        let took = change(&s(&["a", "b"]), &[], &s(&["a"]));
        assert_eq!(took.removed, s(&["b"]));
        assert_eq!(took.blocked, s(&["b"]));
        assert_eq!(took.kept, s(&["a"]));
        // Given back: free again, but no sign-in there is keeps it.
        let gave = change(&s(&["a"]), &s(&["b"]), &s(&["a", "b"]));
        assert_eq!(gave.added, s(&["b"]));
        assert!(gave.blocked.is_empty());
        assert_eq!(gave.kept, s(&["a"]));
        // Another change leaves an older block alone.
        let more = change(&s(&["a", "c"]), &s(&["b"]), &s(&["a"]));
        assert_eq!(more.blocked, s(&["b", "c"]));
    }

    #[test]
    fn days_start_when_counting_did_and_have_no_gaps() {
        let d = |n| NaiveDate::from_ymd_opt(2026, 12, n).unwrap();
        let days = per_day(
            d(24),
            d(26),
            &[
                (d(23), "requests".to_owned(), 9),
                (d(25), "requests".to_owned(), 5),
                (d(25), "sign_ins".to_owned(), 2),
                (d(25), "scope:sets.emotes".to_owned(), 4),
                (d(26), "refused".to_owned(), 1),
            ],
        );
        let rows: Vec<_> = days
            .iter()
            .map(|x| (x.day.as_str(), x.requests, x.sign_ins, x.refused))
            .collect();
        assert_eq!(
            rows,
            [
                ("2026-12-24", 0, 0, 0),
                ("2026-12-25", 5, 2, 0),
                ("2026-12-26", 0, 0, 1)
            ]
        );
    }
}
