//! Emote slot settings (ADR 0103): what everyone's channel sets start with and what subscribed
//! time adds ([`cyex_tv_db::set_slots::Rules`]), changed at runtime by staff with `slots.manage`.
//!
//! A change is saved and audited first, then everyone it gives more is raised in batches
//! ([`slots::apply`]). Reads count the rule themselves, so the new numbers hold at once; a raise
//! that is cut off is finished by the next subscriber run. Nobody ever loses slots.

use std::time::Duration;

use cyex_tv_auth::Caller;
use cyex_tv_db::{reads, set_slots as slots};
use cyex_tv_shared::error::ApiResult;
use cyex_tv_shared::model::{
    AccountSummary, EmoteSlotChange, EmoteSlotPreview, EmoteSlotSettings, EmoteSlotSettingsInput,
};
use cyex_tv_shared::permissions::{SLOTS_MANAGE, SLOTS_VIEW};
use serde_json::json;
use sqlx::{Connection, PgConnection};

use crate::catalog::{dotted, holds_any, require_any};
use crate::errors::{Audit, bad, db_error, record_audit, sqlx_error};
use crate::limits::AccountLimit;
use crate::shop::{limited, staff_rate_limited};
use crate::state::AppState;
use crate::views;

/// The ranges, the same as the table's CHECKs.
pub const BASE: (i32, i32) = (100, 10_000);
pub const STEP: (i32, i32) = (1, 1000);
pub const MOST: i32 = 10_000;
/// The most emotes a set may have to be read whole over GraphQL: as many as an account can get.
/// Staff can give a set more, which is read in pages.
pub const WHOLE_SET_MAX: u32 = MOST.unsigned_abs();

/// Accounts raised per statement.
const BATCH: i64 = 500;
/// How long the answer waits for the raise; past it the raise goes on by itself.
const WAIT: Duration = Duration::from_secs(20);
/// One raise at a time: another waits here, without a database connection.
static RAISING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn within(label: &str, value: i32, min: i32, max: i32) -> ApiResult<()> {
    if (min..=max).contains(&value) {
        return Ok(());
    }
    let n = |v: i32| dotted(v.unsigned_abs());
    Err(bad(
        "bad_emote_slot_settings",
        format!("{label} must be between {} and {}.", n(min), n(max)),
    ))
}

/// The rules `input` asks for, or `bad_emote_slot_settings` naming the first field out of range.
pub fn check(input: &EmoteSlotSettingsInput) -> ApiResult<slots::Rules> {
    within("Starting slots", input.base, BASE.0, BASE.1)?;
    within("Slots per month", input.step, STEP.0, STEP.1)?;
    within("The most", input.max, input.base, MOST)?;
    Ok(slots::Rules {
        base: input.base,
        step: input.step,
        max: input.max,
    })
}

fn view(row: Option<slots::Settings>, updated_by: Option<AccountSummary>) -> EmoteSlotSettings {
    let r = row.map_or(slots::Rules::DEFAULTS, |s| s.rules);
    EmoteSlotSettings {
        base: r.base,
        step: r.step,
        max: r.max,
        updated_at: row.map(|s| views::time(s.updated_at)),
        updated_by,
    }
}

/// Who saved the settings last, for staff who may see the page.
async fn saved_by(
    conn: &mut PgConnection,
    caller: Option<&Caller>,
    row: Option<slots::Settings>,
) -> ApiResult<Option<AccountSummary>> {
    let (Some(caller), Some(by)) = (caller, row.and_then(|s| s.updated_by)) else {
        return Ok(None);
    };
    if !holds_any(&mut *conn, caller, &[SLOTS_VIEW, SLOTS_MANAGE]).await? {
        return Ok(None);
    }
    let summaries = reads::summaries(conn, &[by]).await.map_err(db_error)?;
    Ok(summaries.get(&by).map(AccountSummary::from))
}

/// The numbers in force. Public; who saved them only for staff.
pub async fn settings(state: &AppState, caller: Option<&Caller>) -> ApiResult<EmoteSlotSettings> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let row = slots::settings(&mut conn).await.map_err(db_error)?;
    let by = saved_by(&mut conn, caller, row).await?;
    Ok(view(row, by))
}

/// The rules in force; the defaults when they can't be read.
pub async fn rules(state: &AppState) -> slots::Rules {
    let read = async {
        let mut conn = state.db.acquire().await.ok()?;
        slots::rules(&mut conn).await.ok()
    };
    read.await.unwrap_or(slots::Rules::DEFAULTS)
}

/// The slots a `set_capacity_max` limit gives by itself: the built-in default isn't a grant (what
/// everyone gets is the base, which may be lower), so only more than it counts.
pub fn granted(limit: i32) -> i32 {
    if limit > cyex_tv_db::sets::CHANNEL_CAPACITY {
        limit
    } else {
        0
    }
}

fn small(n: i64) -> i32 {
    i32::try_from(n).unwrap_or(i32::MAX)
}

/// What saving `input` would raise. Needs `slots.view` or `slots.manage`.
pub async fn preview(
    state: &AppState,
    caller: &Caller,
    input: &EmoteSlotSettingsInput,
) -> ApiResult<EmoteSlotPreview> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    require_any(&mut conn, caller, &[SLOTS_VIEW, SLOTS_MANAGE]).await?;
    limited(state, AccountLimit::HeavyReads, caller)?;
    let p = slots::preview(&mut conn, check(input)?)
        .await
        .map_err(db_error)?;
    Ok(EmoteSlotPreview {
        accounts: small(p.accounts),
        sets: small(p.sets),
        kept: small(p.kept),
    })
}

fn audit_json(r: slots::Rules) -> serde_json::Value {
    json!({ "base": r.base, "step": r.step, "max": r.max })
}

/// Saves new numbers and raises everyone they give more. Needs `slots.manage`. Audited
/// (`emote_slots.settings_changed`); the same numbers again do nothing.
pub async fn set(
    state: &AppState,
    caller: &Caller,
    input: &EmoteSlotSettingsInput,
) -> ApiResult<EmoteSlotChange> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    require_any(&mut conn, caller, &[SLOTS_MANAGE]).await?;
    staff_rate_limited(state, caller)?;
    let next = check(input)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let held = slots::lock_settings(&mut tx).await.map_err(db_error)?;
    let before = held.map_or(slots::Rules::DEFAULTS, |s| s.rules);
    let row = if before == next {
        held
    } else {
        let row = slots::save_settings(&mut tx, next, caller.account_id)
            .await
            .map_err(db_error)?;
        record_audit(
            &mut tx,
            caller.account_id,
            Audit::new(
                "emote_slots.settings_changed",
                "emote_slot_settings",
                "emote_slots",
            )
            .change(Some(audit_json(before)), Some(audit_json(next))),
        )
        .await?;
        Some(row)
    };
    tx.commit().await.map_err(sqlx_error)?;
    let by = saved_by(&mut conn, Some(caller), row).await?;
    drop(conn);
    if before == next {
        return Ok(EmoteSlotChange {
            settings: view(row, by),
            accounts: Some(0),
            sets: Some(0),
        });
    }

    // Its own task: a closed browser doesn't stop it halfway.
    let db = state.db.clone();
    let raise = tokio::spawn(async move {
        let _turn = RAISING.lock().await;
        let mut conn = db.acquire().await?;
        slots::apply(&mut conn, BATCH, true).await
    });
    let applied = match tokio::time::timeout(WAIT, raise).await {
        Ok(Ok(Ok(applied))) => Some(applied),
        Ok(Ok(Err(err))) => {
            tracing::error!(error = %err, "raising emote slots failed; the next subscriber run goes on");
            None
        }
        Ok(Err(err)) => {
            tracing::error!(error = %err, "raising emote slots stopped; the next subscriber run goes on");
            None
        }
        Err(_) => None,
    };
    Ok(EmoteSlotChange {
        settings: view(row, by),
        accounts: applied.map(|a| small(a.accounts)),
        sets: applied.map(|a| small(a.sets)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(base: i32, step: i32, max: i32) -> EmoteSlotSettingsInput {
        EmoteSlotSettingsInput { base, step, max }
    }

    #[test]
    fn numbers_are_checked_against_their_ranges() {
        assert_eq!(
            check(&input(1000, 50, 2500)).unwrap(),
            slots::Rules::DEFAULTS
        );
        assert!(check(&input(1500, 100, 1500)).is_ok());
        for (bad, message) in [
            (
                input(99, 50, 2500),
                "Starting slots must be between 100 and 10.000.",
            ),
            (
                input(1000, 0, 2500),
                "Slots per month must be between 1 and 1.000.",
            ),
            (
                input(3000, 50, 2500),
                "The most must be between 3.000 and 10.000.",
            ),
            (
                input(1000, 50, 10_001),
                "The most must be between 1.000 and 10.000.",
            ),
        ] {
            let err = check(&bad).unwrap_err();
            assert_eq!(err.code, "bad_emote_slot_settings");
            assert_eq!(err.message, message);
        }
    }
}
