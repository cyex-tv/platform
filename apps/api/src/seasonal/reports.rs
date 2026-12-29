//! Reports on seasonal links (ADR 0063). Anyone who may file reports can report a link they can
//! see (a served one); the report pulls it at once, until a moderator keeps or rejects it in the
//! Seasonal review tab. One a moderator kept already stays served when the same person reports it
//! again, or anyone within 30 days (`db::kept_before`): moderators still get the report. The same
//! gates and hourly cap as emote reports (`abuse::may_report`), one open report per link and
//! reporter. A report never touches anyone's standing.

use cyex_tv_auth::Caller;
use cyex_tv_db::ids;
use cyex_tv_db::seasonal as db;
use cyex_tv_shared::error::ApiResult;
use cyex_tv_shared::seasonal as rules;
use serde_json::json;
use sqlx::Connection;

use crate::errors::{
    Audit, bad, conflict, db_error, not_found, parse_id, record_audit, sqlx_error,
};
use crate::state::AppState;

/// `reportSeasonalLink`: true once filed.
pub async fn report(state: &AppState, caller: &Caller, id: &str, reason: &str) -> ApiResult<bool> {
    let reason = rules::clean_reason(reason)
        .ok_or_else(|| bad("bad_reason", "Enter a reason between 1 and 500 characters."))?;
    let id = parse_id(id)?;
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    crate::abuse::may_report(&mut tx, caller).await?;
    if !db::lock_link(&mut tx, id).await.map_err(db_error)?
        || !db::is_served(&mut tx, id).await.map_err(db_error)?
    {
        return Err(not_found());
    }
    let report = db::create_report(&mut tx, id, caller.account_id, &reason)
        .await
        .map_err(db_error)?
        .ok_or_else(|| {
            conflict(
                "already_reported",
                "You've already reported this seasonal version. A moderator will review it.",
            )
        })?;
    let pulled = !db::kept_before(&mut tx, id, caller.account_id)
        .await
        .map_err(db_error)?;
    if pulled {
        db::pull(&mut tx, id).await.map_err(db_error)?;
    }
    record_audit(
        &mut tx,
        caller.account_id,
        Audit::new("seasonal_link.reported", "seasonal_link", &ids::to_text(id)).change(
            None,
            Some(json!({ "report_id": ids::to_text(report), "pulled": pulled })),
        ),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(true)
}
