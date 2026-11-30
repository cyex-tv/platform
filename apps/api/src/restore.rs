//! `restoreEmote` (owner request 2026/11/30): staff with `emotes.restore` bring a deleted emote
//! back within `permissions::RESTORE_DAYS` (7) days of its deletion.
//!
//! - **What comes back.** The emote as it was: its state, both approvals, name, tags and flags
//!   (a deletion only stamps `deleted_at`). Its set memberships come back where the set still
//!   exists and can take it: the name is free there, the set has room, and the emote still fits
//!   the set's rules (a personal or event set takes only emotes approved for personal use). The
//!   others are skipped and counted in the audit row; nothing else in those sets changes.
//! - **What can't.** A live emote (`not_deleted`), a merged one (`already_merged`: its ID answers
//!   the emote it was merged into, ADR 0040), and one deleted more than 7 days ago
//!   (`restore_window_passed`). Unknown IDs are `not_found`.
//! - Audited as `emote.restored` (with how many memberships came back and how many didn't); the
//!   owner is told (`emote.restored`). Sets that take it back announce the addition as usual.

use chrono::Utc;
use cyex_tv_auth::Caller;
use cyex_tv_db::{emotes, ids, sets};
use cyex_tv_shared::error::{ApiError, ApiResult};
use cyex_tv_shared::model::{Emote, EventType};
use cyex_tv_shared::permissions;
use serde_json::json;
use sqlx::Connection;

use crate::catalog::{db_error, not_found, parse_id, publish_member_event, require_any};
use crate::errors::{Audit, conflict, record_audit, sqlx_error};
use crate::state::AppState;

fn not_deleted() -> ApiError {
    conflict(
        "not_deleted",
        "This emote isn't deleted, so there is nothing to restore.",
    )
}

fn window_passed() -> ApiError {
    conflict(
        "restore_window_passed",
        "This emote was deleted more than 7 days ago and can no longer be restored.",
    )
}

fn merged() -> ApiError {
    conflict(
        "already_merged",
        "This emote has already been merged into another emote.",
    )
}

/// Restores the deleted emote `id`; the emote as it reads now.
pub async fn restore(state: &AppState, caller: &Caller, id: &str) -> ApiResult<Emote> {
    let id = parse_id(id)?;
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    require_any(&mut conn, caller, &[permissions::EMOTES_RESTORE]).await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let found = emotes::deletion_for_update(&mut tx, id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    if found.merged_into.is_some() {
        return Err(merged());
    }
    let Some(deleted_at) = found.deleted_at else {
        return Err(not_deleted());
    };
    if Utc::now() - deleted_at > chrono::Duration::days(permissions::RESTORE_DAYS) {
        return Err(window_passed());
    }
    if !emotes::undelete(&mut tx, id).await.map_err(db_error)? {
        return Err(not_deleted());
    }
    // Back into the sets that can still take it; each in its own savepoint, so one that refuses
    // (name taken, full, not allowed any more) leaves the others.
    let kept = emotes::kept_memberships(&mut tx, id)
        .await
        .map_err(db_error)?;
    let mut back = 0u32;
    let mut skipped = 0u32;
    for m in &kept {
        let added = sets::add_member(
            &mut tx,
            m.set_id,
            sets::NewMember {
                emote_id: id,
                name: Some(&m.name),
                zero_width: Some(m.zero_width),
                added_by: m.added_by,
            },
        )
        .await;
        match added {
            Ok(_) => {
                back += 1;
                if let Some(set) = sets::get(&mut tx, m.set_id).await.map_err(db_error)? {
                    publish_member_event(
                        &mut tx,
                        &set,
                        EventType::SetEmoteAdded,
                        id,
                        Some(&m.name),
                    )
                    .await?;
                }
            }
            Err(_) => skipped += 1,
        }
    }
    emotes::forget_memberships(&mut tx, id)
        .await
        .map_err(db_error)?;
    let row = crate::moderation::row(&mut tx, id)
        .await?
        .ok_or_else(not_found)?;
    record_audit(
        &mut tx,
        caller.account_id,
        Audit::new("emote.restored", "emote", &ids::to_text(id)).change(
            Some(json!({ "deleted_at": deleted_at.to_rfc3339() })),
            Some(json!({ "sets_restored": back, "sets_skipped": skipped })),
        ),
    )
    .await?;
    if let Some(owner) = row.owner
        && owner != caller.account_id
    {
        crate::account::notify(
            &mut tx,
            owner,
            "emote.restored",
            &json!({ "emote_id": ids::to_text(id), "name": row.name, "sets": back }),
        )
        .await?;
    }
    let built = crate::moderation::build(state, &mut tx, &row).await?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(built)
}
