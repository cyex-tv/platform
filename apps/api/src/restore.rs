//! `restoreEmote` (owner request 2026/11/30): staff with `emotes.restore` bring a deleted emote of
//! an account they reach, as for deleting it (`moderation::staff_reach`),
//! back within `permissions::RESTORE_DAYS` (7) days of its deletion.
//!
//! - **What comes back.** The emote as it was: its state, both approvals, name, tags and flags
//!   (a deletion only stamps `deleted_at`). Its set memberships come back where the set still
//!   exists and can take it: the name is free there, the set has room, and the emote still fits
//!   the set's rules (a personal or event set takes only emotes approved for personal use). The
//!   others are skipped and counted in the audit row; nothing else in those sets changes.
//! - **What can't.** A live emote (`not_deleted`), a merged one (`already_merged`: its ID answers
//!   the emote it was merged into, ADR 0040), one that was taken down or whose file is blocked
//!   (`already_taken_down`), and one deleted more than 7 days ago or whose files are gone from
//!   storage (`restore_window_passed`). Unknown IDs are `not_found`.
//! - Audited as `emote.restored` (with how many memberships came back and how many didn't); the
//!   owner is told (`emote.restored`). Sets that take it back announce the addition as usual. An
//!   emote that was in more than `emotes::INLINE_SLOTS` slots gets the rest back from the worker
//!   (`emotes::RESTORE_JOB`).

use chrono::Utc;
use cyex_tv_auth::Caller;
use cyex_tv_db::{emotes, ids};
use cyex_tv_shared::error::{ApiError, ApiResult};
use cyex_tv_shared::model::{Emote, EmoteState};
use cyex_tv_shared::permissions;
use serde_json::json;
use sqlx::Connection;

use crate::catalog::{db_error, not_found, parse_id, require_any};
use crate::errors::{Audit, conflict, record_audit, sqlx_error};
use crate::moderation::{changed, forget_reads, sets_of, staff_reach};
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

fn taken_down() -> ApiError {
    conflict(
        "already_taken_down",
        "This emote was taken down, so it can't be restored.",
    )
}

fn files_gone() -> ApiError {
    conflict(
        "restore_window_passed",
        "This emote's picture has been deleted from storage, so it can no longer be restored.",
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
    staff_reach(state, &mut tx, caller, found.owner).await?;
    if found.merged_into.is_some() {
        return Err(merged());
    }
    let Some(deleted_at) = found.deleted_at else {
        return Err(not_deleted());
    };
    if found.state == EmoteState::TakenDown || found.blocked {
        return Err(taken_down());
    }
    if Utc::now() - deleted_at > chrono::Duration::days(permissions::RESTORE_DAYS) {
        return Err(window_passed());
    }
    if found.purged {
        return Err(files_gone());
    }
    // Sets the worker hadn't taken it out of yet show it again.
    let sets = sets_of(&mut tx, id, emotes::INLINE_SLOTS).await?;
    if !emotes::undelete(&mut tx, id).await.map_err(db_error)? {
        return Err(not_deleted());
    }
    changed(&mut tx, sets).await?;
    // Back into the sets that can still take it.
    let done = emotes::restore_next_sets(&mut tx, id, emotes::INLINE_SLOTS)
        .await
        .map_err(db_error)?;
    if done.more {
        emotes::restore_later(&mut tx, id).await.map_err(db_error)?;
    }
    forget_reads(&mut tx, &[id]).await?;
    let row = crate::moderation::row(&mut tx, id)
        .await?
        .ok_or_else(not_found)?;
    record_audit(
        &mut tx,
        caller.account_id,
        Audit::new("emote.restored", "emote", &ids::to_text(id)).change(
            Some(json!({ "deleted_at": deleted_at.to_rfc3339() })),
            Some(json!({
                "sets_restored": done.back,
                "sets_skipped": done.skipped,
                "more_sets_later": done.more,
            })),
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
            &json!({ "emote_id": ids::to_text(id), "name": row.name, "sets": done.back }),
        )
        .await?;
    }
    let built = crate::moderation::build(state, &mut tx, &row).await?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(built)
}
