//! Switchable global sets (ADR 0045). Staff with `global_set.edit` keep several global sets
//! ("Global", "Global – Winter"); staff with `global_set.switch` pick the active one, now or at
//! a set time and optionally back. Every read of the global set (`globalSet`, `GET /v1/sets/global`) answers the active
//! one. A switch publishes `global.set_changed` on the `global` topic and on the topic of the set
//! that was active, so clients showing it refetch.

use chrono::Utc;
use cyex_tv_auth::Caller;
use cyex_tv_db::global_sets::{self as db, Switch};
use cyex_tv_db::{ids, outbox, sets};
use cyex_tv_shared::error::{ApiError, ApiResult};
use cyex_tv_shared::events::{GlobalSetEntry, GlobalSetSchedule, GlobalSets};
use cyex_tv_shared::model::EventType;
use cyex_tv_shared::permissions;
use serde_json::json;
use sqlx::{Connection, PgConnection};
use uuid::Uuid;

use crate::catalog::{db_error, parse_id, require_any, viewer};
use crate::errors::{self, Audit, bad, record_audit, sqlx_error};
use crate::shop::timestamp;
use crate::state::AppState;
use crate::views::{self, OpenSet, time};

const EDIT: &[&str] = &[permissions::GLOBAL_SET_EDIT];
/// Picking the active set is its own permission (ADR 0045).
const SWITCH: &[&str] = &[permissions::GLOBAL_SET_SWITCH];
const ANY: &[&str] = &[permissions::GLOBAL_SET_EDIT, permissions::GLOBAL_SET_SWITCH];

async fn overview(conn: &mut PgConnection) -> ApiResult<GlobalSets> {
    sets::ensure_global(&mut *conn).await.map_err(db_error)?;
    let state = db::state(&mut *conn)
        .await
        .map_err(db_error)?
        .ok_or_else(cyex_tv_shared::error::ApiError::internal)?;
    let rows = db::list(&mut *conn).await.map_err(db_error)?;
    let ids_: Vec<Uuid> = rows.iter().map(|s| s.id).collect();
    let counts = sets::counts(&mut *conn, &ids_).await.map_err(db_error)?;
    Ok(GlobalSets {
        sets: rows
            .iter()
            .map(|s| GlobalSetEntry {
                id: ids::to_text(s.id),
                name: s.name.clone(),
                emote_count: counts
                    .get(&s.id)
                    .map_or(0, |n| u32::try_from(*n).unwrap_or(u32::MAX)),
                capacity: u32::try_from(s.capacity).unwrap_or(0),
                active: s.id == state.active_set_id,
                created_at: time(s.created_at),
            })
            .collect(),
        active_id: ids::to_text(state.active_set_id),
        return_set_id: state
            .revert_set_id
            .filter(|_| state.scheduled_set_id.is_none())
            .map(ids::to_text),
        return_at: state
            .revert_at
            .filter(|_| state.scheduled_set_id.is_none())
            .map(time),
        schedule: match (state.scheduled_set_id, state.scheduled_at) {
            (Some(set), Some(at)) => Some(GlobalSetSchedule {
                set_id: ids::to_text(set),
                starts_at: time(at),
                ends_at: state.revert_at.map(time),
                revert_set_id: state.revert_set_id.map(ids::to_text),
            }),
            _ => None,
        },
    })
}

/// Every global set, the active one and the schedule (staff).
pub async fn global_sets(state: &AppState, caller: &Caller) -> ApiResult<GlobalSets> {
    let mut conn = errors::conn(state).await?;
    require_any(&mut conn, caller, ANY).await?;
    overview(&mut conn).await
}

/// Publishes a switch: `global.set_changed` for clients, and every instance forgets its cached
/// global set. Returns the keys for this instance to drop after the commit.
async fn publish_switch(conn: &mut PgConnection, switch: Switch) -> ApiResult<Vec<String>> {
    outbox::publish(
        conn,
        &outbox::NewEvent {
            event_type: EventType::GlobalSetChanged,
            topics: vec![
                outbox::GLOBAL_TOPIC.to_owned(),
                outbox::set_topic(switch.from),
            ],
            set_id: Some(switch.to),
            payload: json!({
                "set_id": ids::to_text(switch.to),
                "previous_set_id": ids::to_text(switch.from),
            }),
        },
    )
    .await
    .map_err(db_error)?;
    let keys = vec![
        crate::read_cache::GLOBAL_SET_KEY.to_owned(),
        crate::read_cache::set_key(switch.from),
        crate::read_cache::set_key(switch.to),
    ];
    outbox::publish_cache_forget(conn, &keys)
        .await
        .map_err(db_error)?;
    Ok(keys)
}

fn name_of(raw: &str) -> ApiResult<String> {
    let name = raw.trim();
    let len = name.chars().count();
    if len == 0 || len > 100 || cyex_tv_shared::text::has_unsafe(name, false) {
        return Err(bad("bad_name", "Set names must be 1 to 100 characters."));
    }
    Ok(name.to_owned())
}

/// A new, inactive global set, empty or a copy of `copy_from` (any global set).
pub async fn create(
    state: &AppState,
    caller: &Caller,
    name: &str,
    copy_from: Option<&str>,
) -> ApiResult<OpenSet> {
    let name = name_of(name)?;
    let copy_from = copy_from
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(parse_id)
        .transpose()?;
    let mut conn = errors::conn(state).await?;
    require_any(&mut conn, caller, EDIT).await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    if let Some(from) = copy_from {
        let source = sets::get(&mut tx, from).await.map_err(db_error)?;
        if source.is_none_or(|s| s.kind != cyex_tv_shared::model::SetKind::Global) {
            return Err(bad("bad_set", "Copies can only be made of a global set."));
        }
    }
    let set = db::create(&mut tx, &name, copy_from, Some(caller.account_id))
        .await
        .map_err(db_error)?;
    record_audit(
        &mut tx,
        Some(caller.account_id),
        Audit::new("set.created", "set", &ids::to_text(set.id)).change(
            None,
            Some(json!({
                "name": set.name,
                "kind": set.kind,
                "copy_of": copy_from.map(ids::to_text),
            })),
        ),
    )
    .await?;
    let viewer = viewer(&mut tx, Some(caller)).await?;
    let mut opened = views::open_sets(&mut tx, &[set], &viewer, &state.cdn_url)
        .await
        .map_err(db_error)?;
    tx.commit().await.map_err(sqlx_error)?;
    opened.pop().ok_or_else(ApiError::internal)
}

/// Makes a global set the active one now. Optionally keep upcoming switches.
pub async fn set_active(
    state: &AppState,
    caller: &Caller,
    id: &str,
    keep: bool,
) -> ApiResult<GlobalSets> {
    let id = parse_id(id)?;
    let mut conn = errors::conn(state).await?;
    require_any(&mut conn, caller, SWITCH).await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let switch = db::pick(&mut tx, id, keep).await.map_err(db_error)?;
    let mut forget = Vec::new();
    if let Some(sw) = switch {
        forget = publish_switch(&mut tx, sw).await?;
        record_audit(
            &mut tx,
            Some(caller.account_id),
            Audit::new("global_set.activated", "set", &ids::to_text(sw.to)).change(
                Some(json!({ "active_set_id": ids::to_text(sw.from) })),
                Some(json!({ "active_set_id": ids::to_text(sw.to) })),
            ),
        )
        .await?;
    }
    let out = overview(&mut tx).await?;
    tx.commit().await.map_err(sqlx_error)?;
    state.forget_cached(&forget);
    Ok(out)
}

/// Schedules a switch to a global set at `starts_at` and, with `ends_at`, back to the set
/// active now. Replaces a pending schedule.
pub async fn schedule(
    state: &AppState,
    caller: &Caller,
    id: &str,
    starts_at: &str,
    ends_at: Option<&str>,
) -> ApiResult<GlobalSets> {
    let id = parse_id(id)?;
    let mut conn = errors::conn(state).await?;
    require_any(&mut conn, caller, SWITCH).await?;
    let starts = timestamp(Some(starts_at))?
        .ok_or_else(|| bad("bad_time", "Pick when the switch happens."))?;
    let ends = timestamp(ends_at)?;
    if starts <= Utc::now() {
        return Err(bad("bad_time", "The switch must be in the future."));
    }
    if ends.is_some_and(|e| e <= starts) {
        return Err(bad(
            "bad_time",
            "The switch back must come after the switch.",
        ));
    }
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let s = db::schedule(&mut tx, id, starts, ends)
        .await
        .map_err(db_error)?;
    if s.active_set_id == id && ends.is_none() {
        return Err(bad("bad_set", "That set is active already."));
    }
    record_audit(
        &mut tx,
        Some(caller.account_id),
        Audit::new("global_set.scheduled", "set", &ids::to_text(id)).change(
            None,
            Some(json!({
                "set_id": ids::to_text(id),
                "starts_at": time(starts),
                "ends_at": ends.map(time),
                "revert_set_id": s.revert_set_id.map(ids::to_text),
            })),
        ),
    )
    .await?;
    let out = overview(&mut tx).await?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(out)
}

/// Drops a pending switch.
pub async fn cancel_schedule(state: &AppState, caller: &Caller) -> ApiResult<GlobalSets> {
    let mut conn = errors::conn(state).await?;
    require_any(&mut conn, caller, SWITCH).await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    if db::cancel_schedule(&mut tx).await.map_err(db_error)? {
        record_audit(
            &mut tx,
            Some(caller.account_id),
            Audit::new("global_set.schedule_cancelled", "set", "global").change(None, None),
        )
        .await?;
    }
    let out = overview(&mut tx).await?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(out)
}

/// Writes a due scheduled switch down and tells clients. Run every minute by every api
/// instance; the state row's lock lets one of them do it. True when a switch happened.
pub async fn apply_due(state: &AppState) -> ApiResult<bool> {
    let mut conn = errors::conn(state).await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let Some(sw) = db::apply_due(&mut tx).await.map_err(db_error)? else {
        return Ok(false);
    };
    let forget = publish_switch(&mut tx, sw).await?;
    record_audit(
        &mut tx,
        None,
        Audit::new("global_set.activated", "set", &ids::to_text(sw.to)).change(
            Some(json!({ "active_set_id": ids::to_text(sw.from) })),
            Some(json!({ "active_set_id": ids::to_text(sw.to), "via": "schedule" })),
        ),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    state.forget_cached(&forget);
    Ok(true)
}
