//! The Seasonal review tab (ADR 0063), for staff with `seasonal.review`: the queue and its
//! counts, one link with its family and reports, and the verdicts.
//!
//! - Nobody reviews a link they made or whose version they own (`own_link`).
//! - Approving needs the version's own public listing approved (`version_not_listed`) and its
//!   file to be the one the link was made with (`version_file_changed`).
//! - A score below 70, or none, needs two different moderators: the first approval is kept and
//!   the link stays pending; the same moderator can't give the second (`second_moderator_needed`).
//! - Changing the season or the original sends the link back with every approval gone.
//! - None of it touches anyone's standing (karma): the version's own listing review does that.
//!
//! The permission is checked before anything else, every verdict is audited in its transaction,
//! and the creator hears about approvals and rejections.

use cyex_tv_auth::Caller;
use cyex_tv_db::seasonal::{self as db, LinkChange, Section};
use cyex_tv_db::{ids, reads};
use cyex_tv_shared::error::{ApiError, ApiResult};
use cyex_tv_shared::model::AccountSummary;
use cyex_tv_shared::seasonal::{
    self as rules, SeasonalCounts, SeasonalLink, SeasonalLinkChange, SeasonalLinkDetail,
    SeasonalLinkPage, SeasonalLinkReport, SeasonalQueueSection, errors,
};
use serde_json::json;
use sqlx::{Connection, PgConnection};
use uuid::Uuid;

use super::{REVIEW, link_view, link_views};
use crate::catalog::require_any;
use crate::errors::{Audit, bad, db_error, not_found, parse_id, record_audit, sqlx_error};
use crate::paging::Paged;
use crate::state::AppState;
use crate::views;

/// A page of one section of the tab. `perPage` is 1 to 100, default 50.
pub async fn queue(
    state: &AppState,
    caller: &Caller,
    section: SeasonalQueueSection,
    page: u32,
    per_page: u32,
) -> ApiResult<SeasonalLinkPage> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    require_any(&mut conn, caller, REVIEW).await?;
    let section = match section {
        SeasonalQueueSection::Pending => Section::Pending,
        SeasonalQueueSection::SecondApproval => Section::SecondApproval,
        SeasonalQueueSection::Reported => Section::Reported,
        SeasonalQueueSection::Decided => Section::Decided,
    };
    let paged = Paged::SeasonalLinks.paging(Some(page), Some(per_page));
    let (rows, total) = db::queue(&mut conn, section, paged.limit, paged.offset)
        .await
        .map_err(db_error)?;
    Ok(SeasonalLinkPage {
        items: link_views(state, &mut conn, &rows).await?,
        total: u64::try_from(total).unwrap_or(0),
        page: paged.page,
        per_page: paged.per_page,
    })
}

/// How many links each section holds.
pub async fn counts(state: &AppState, caller: &Caller) -> ApiResult<SeasonalCounts> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    require_any(&mut conn, caller, REVIEW).await?;
    let c = db::counts(&mut conn).await.map_err(db_error)?;
    let n = |v: i64| u64::try_from(v).unwrap_or(0);
    Ok(SeasonalCounts {
        pending: n(c.pending),
        second_approval: n(c.second_approval),
        reported: n(c.reported),
    })
}

/// One link with its family, reports and the version's other links; `None` for an unknown ID.
pub async fn link(
    state: &AppState,
    caller: &Caller,
    id: &str,
) -> ApiResult<Option<SeasonalLinkDetail>> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    require_any(&mut conn, caller, REVIEW).await?;
    let Some(id) = ids::from_text(id.trim()) else {
        return Ok(None);
    };
    let Some(row) = db::link(&mut conn, id).await.map_err(db_error)? else {
        return Ok(None);
    };
    let built = link_view(state, &mut conn, &row).await?;
    let family = super::families::family_view(state, &mut conn, row.family_id).await?;
    let reports = db::reports_of(&mut conn, id).await.map_err(db_error)?;
    let mut people: Vec<Uuid> = reports.iter().filter_map(|r| r.reporter_id).collect();
    people.sort_unstable();
    people.dedup();
    let names = reads::summaries(&mut conn, &people)
        .await
        .map_err(db_error)?;
    let reports = reports
        .iter()
        .map(|r| SeasonalLinkReport {
            id: ids::to_text(r.id),
            reporter: r
                .reporter_id
                .and_then(|id| names.get(&id))
                .map(AccountSummary::from),
            reason: r.reason.clone(),
            state: r.state.clone(),
            created_at: views::time(r.created_at),
            resolved_at: r.resolved_at.map(views::time),
        })
        .collect();
    let others = db::live_links_of_version(&mut conn, row.version_emote_id, id)
        .await
        .map_err(db_error)?;
    Ok(Some(SeasonalLinkDetail {
        link: built,
        family,
        reports,
        other_links: link_views(state, &mut conn, &others).await?,
    }))
}

/// Locks the link in `tx` and reads it, refusing the caller's own: one they made or whose
/// version they own.
async fn locked(tx: &mut PgConnection, caller: &Caller, id: Uuid) -> ApiResult<db::Link> {
    if !db::lock_link(&mut *tx, id).await.map_err(db_error)? {
        return Err(not_found());
    }
    let row = db::link(&mut *tx, id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    if row.created_by == Some(caller.account_id) || row.version_owner == Some(caller.account_id) {
        return Err(errors::own_link());
    }
    Ok(row)
}

/// What an audit row and a notification say about a link.
fn facts(row: &db::Link, season: &str) -> serde_json::Value {
    json!({
        "state": row.state,
        "season": season,
        "version_id": ids::to_text(row.version_emote_id),
        "original_id": ids::to_text(row.original_emote_id),
        "family_id": ids::to_text(row.family_id),
        "similarity": row.similarity,
    })
}

/// The season's key, for audit rows.
async fn season_key(conn: &mut PgConnection, id: Uuid) -> ApiResult<String> {
    Ok(db::seasons_by_ids(conn, &[id])
        .await
        .map_err(db_error)?
        .pop()
        .map(|s| s.key)
        .unwrap_or_default())
}

/// Tells the link's creator (not the moderator who acted) that it was approved or rejected.
async fn tell_creator(
    conn: &mut PgConnection,
    caller: &Caller,
    row: &db::Link,
    kind: &str,
    season: &str,
    reason: Option<&str>,
) -> ApiResult<()> {
    let Some(creator) = row.created_by.filter(|c| *c != caller.account_id) else {
        return Ok(());
    };
    let name = crate::moderation::row(conn, row.version_emote_id)
        .await?
        .map(|e| e.name);
    crate::account::notify(
        conn,
        creator,
        kind,
        &json!({
            "link_id": ids::to_text(row.id),
            "emote_id": ids::to_text(row.version_emote_id),
            "name": name,
            "season": season,
            "reason": reason,
        }),
    )
    .await
}

/// `approveSeasonalLink`. A link that needs two moderators and has no approval yet keeps this
/// one and stays pending ("1 of 2"); the second, from someone else, approves it. Approving earns
/// nobody points.
pub async fn approve(state: &AppState, caller: &Caller, id: &str) -> ApiResult<SeasonalLink> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    require_any(&mut conn, caller, REVIEW).await?;
    let id = parse_id(id)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let row = locked(&mut tx, caller, id).await?;
    if row.state != "pending" {
        return Err(errors::link_not_pending());
    }
    if !row.version_listed {
        return Err(errors::version_not_listed());
    }
    if row.file_changed() {
        return Err(errors::version_file_changed());
    }
    let season = season_key(&mut tx, row.season_id).await?;
    let score = row.similarity.and_then(|s| u8::try_from(s).ok());
    let two = rules::needs_second(score);
    let action = match (two, row.first_reviewer_id) {
        (true, None) => {
            if !db::first_approve(&mut tx, id, caller.account_id)
                .await
                .map_err(db_error)?
            {
                return Err(errors::link_not_pending());
            }
            "seasonal_link.first_approved"
        }
        (true, Some(first)) if first == caller.account_id => {
            return Err(errors::second_moderator_needed());
        }
        (second, _) => {
            if !db::approve(&mut tx, id, caller.account_id, second)
                .await
                .map_err(db_error)?
            {
                return Err(errors::link_not_pending());
            }
            "seasonal_link.approved"
        }
    };
    let after = db::link(&mut tx, id)
        .await
        .map_err(db_error)?
        .ok_or_else(ApiError::internal)?;
    record_audit(
        &mut tx,
        caller.account_id,
        Audit::new(action, "seasonal_link", &ids::to_text(id))
            .change(Some(facts(&row, &season)), Some(facts(&after, &season))),
    )
    .await?;
    if action == "seasonal_link.approved" {
        tell_creator(
            &mut tx,
            caller,
            &after,
            "seasonal_link.approved",
            &season,
            None,
        )
        .await?;
    }
    tx.commit().await.map_err(sqlx_error)?;
    link_view(state, &mut conn, &after).await
}

/// `rejectSeasonalLink`: a pending or approved link is rejected, with an optional reason (1 to
/// 500 characters); its open reports close with it. The version emote keeps its own approval,
/// and nobody's standing changes.
pub async fn reject(
    state: &AppState,
    caller: &Caller,
    id: &str,
    reason: Option<&str>,
) -> ApiResult<SeasonalLink> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    require_any(&mut conn, caller, REVIEW).await?;
    let reason = match reason.map(str::trim).filter(|r| !r.is_empty()) {
        Some(raw) => Some(
            rules::clean_reason(raw)
                .ok_or_else(|| bad("bad_reason", "Enter a reason between 1 and 500 characters."))?,
        ),
        None => None,
    };
    let id = parse_id(id)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let row = locked(&mut tx, caller, id).await?;
    if row.state == "rejected" {
        return Err(errors::link_not_pending());
    }
    let season = season_key(&mut tx, row.season_id).await?;
    db::reject(&mut tx, id, caller.account_id, reason.as_deref())
        .await
        .map_err(db_error)?;
    let closed = db::resolve_reports(&mut tx, id, "rejected", caller.account_id)
        .await
        .map_err(db_error)?;
    let after = db::link(&mut tx, id)
        .await
        .map_err(db_error)?
        .ok_or_else(ApiError::internal)?;
    let mut new = facts(&after, &season);
    new["reason"] = json!(reason);
    new["reports_closed"] = json!(closed);
    record_audit(
        &mut tx,
        caller.account_id,
        Audit::new("seasonal_link.rejected", "seasonal_link", &ids::to_text(id))
            .change(Some(facts(&row, &season)), Some(new)),
    )
    .await?;
    tell_creator(
        &mut tx,
        caller,
        &after,
        "seasonal_link.rejected",
        &season,
        reason.as_deref(),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    link_view(state, &mut conn, &after).await
}

/// `updateSeasonalLink`: another season or another original for a live link. It goes back to
/// review with every approval gone and its score worked out again; nobody's standing changes.
pub async fn update(
    state: &AppState,
    caller: &Caller,
    id: &str,
    input: &SeasonalLinkChange,
) -> ApiResult<SeasonalLink> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    require_any(&mut conn, caller, REVIEW).await?;
    if input.season.is_none() && input.original_id.is_none() {
        return Err(bad(
            "invalid_input",
            "Give a new season, a new original or both.",
        ));
    }
    let id = parse_id(id)?;
    let season = match input.season.as_deref() {
        Some(key) => Some(super::taking_season(&mut conn, key).await?),
        None => None,
    };
    let original = match input.original_id.as_deref() {
        Some(raw) => Some(super::nameable(&mut conn, caller, true, raw).await?.id),
        None => None,
    };
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let row = locked(&mut tx, caller, id).await?;
    if row.state == "rejected" {
        return Err(errors::link_not_pending());
    }
    let season_id = season.as_ref().map_or(row.season_id, |s| s.id);
    let original = original.unwrap_or(row.original_emote_id);
    if season_id == row.season_id && original == row.original_emote_id {
        return Err(bad(
            "invalid_input",
            "That's the season and original the link has already.",
        ));
    }
    let dhash = db::file_of(&mut tx, row.version_emote_id)
        .await
        .map_err(db_error)?
        .and_then(|(sha, dhash)| (sha == row.file_sha256).then_some(dhash).flatten());
    let (family, score) = super::family_and_score(
        &mut tx,
        caller,
        row.version_emote_id,
        original,
        &row.file_sha256,
        dhash,
    )
    .await?;
    db::change(
        &mut tx,
        id,
        &LinkChange {
            season: season_id,
            original,
            family,
            similarity: score,
        },
    )
    .await
    .map_err(db_error)?
    .ok_or_else(errors::link_exists)?;
    let before_season = season_key(&mut tx, row.season_id).await?;
    let after_season = season_key(&mut tx, season_id).await?;
    let after = db::link(&mut tx, id)
        .await
        .map_err(db_error)?
        .ok_or_else(ApiError::internal)?;
    record_audit(
        &mut tx,
        caller.account_id,
        Audit::new("seasonal_link.changed", "seasonal_link", &ids::to_text(id)).change(
            Some(facts(&row, &before_season)),
            Some(facts(&after, &after_season)),
        ),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    link_view(state, &mut conn, &after).await
}

/// `keepSeasonalLink`: a reported link stays. It is served again (when it is approved) and its
/// open reports close as kept.
pub async fn keep(state: &AppState, caller: &Caller, id: &str) -> ApiResult<SeasonalLink> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    require_any(&mut conn, caller, REVIEW).await?;
    let id = parse_id(id)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let row = locked(&mut tx, caller, id).await?;
    if row.state == "rejected" {
        return Err(errors::link_not_pending());
    }
    if row.pulled_at.is_none() && row.open_reports == 0 {
        return Err(errors::link_not_reported());
    }
    db::keep(&mut tx, id).await.map_err(db_error)?;
    let closed = db::resolve_reports(&mut tx, id, "kept", caller.account_id)
        .await
        .map_err(db_error)?;
    let season = season_key(&mut tx, row.season_id).await?;
    let after = db::link(&mut tx, id)
        .await
        .map_err(db_error)?
        .ok_or_else(ApiError::internal)?;
    let mut new = facts(&after, &season);
    new["pulled"] = json!(false);
    new["reports_closed"] = json!(closed);
    record_audit(
        &mut tx,
        caller.account_id,
        Audit::new("seasonal_link.kept", "seasonal_link", &ids::to_text(id)).change(
            Some(json!({ "pulled_at": row.pulled_at.map(views::time) })),
            Some(new),
        ),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    link_view(state, &mut conn, &after).await
}
