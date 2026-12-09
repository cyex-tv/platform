//! Families (ADR 0063): the copies of one emote, grouped by staff with `seasonal.review`. A link
//! points at the original's family, so every copy shows its versions. Suggestions come from the
//! file and the dHash; nothing joins a family without a moderator. Every change is audited.

use cyex_tv_auth::Caller;
use cyex_tv_db::ids;
use cyex_tv_db::seasonal as db;
use cyex_tv_shared::error::ApiResult;
use cyex_tv_shared::seasonal::{self as rules, EmoteFamily, FamilySuggestion, errors};
use serde_json::json;
use sqlx::{Connection, PgConnection};
use uuid::Uuid;

use super::{REVIEW, emote_views};
use crate::catalog::require_any;
use crate::errors::{Audit, db_error, not_found, parse_id, record_audit, sqlx_error};
use crate::state::AppState;

/// A family with its members that aren't deleted, oldest first.
pub(crate) async fn family_view(
    state: &AppState,
    conn: &mut PgConnection,
    family: Uuid,
) -> ApiResult<EmoteFamily> {
    let members = db::members(&mut *conn, family).await.map_err(db_error)?;
    let emotes = emote_views(state, conn, &members).await?;
    Ok(EmoteFamily {
        id: ids::to_text(family),
        members: members
            .iter()
            .filter_map(|id| emotes.get(id).cloned())
            .collect(),
    })
}

/// An emote that isn't deleted, by ID (`not_found` otherwise).
async fn emote_id(conn: &mut PgConnection, raw: &str) -> ApiResult<Uuid> {
    let id = parse_id(raw)?;
    crate::moderation::row(conn, id)
        .await?
        .map(|e| e.id)
        .ok_or_else(not_found)
}

/// `emoteFamily`: the family the emote is in; null when it has none.
pub async fn of_emote(
    state: &AppState,
    caller: &Caller,
    emote: &str,
) -> ApiResult<Option<EmoteFamily>> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    require_any(&mut conn, caller, REVIEW).await?;
    let Some(id) = ids::from_text(emote.trim()) else {
        return Ok(None);
    };
    let Some(family) = db::family_of(&mut conn, id).await.map_err(db_error)? else {
        return Ok(None);
    };
    family_view(state, &mut conn, family).await.map(Some)
}

/// `emoteFamilySuggestions`: emotes that may be copies of the emote and its family.
pub async fn suggestions(
    state: &AppState,
    caller: &Caller,
    emote: &str,
) -> ApiResult<Vec<FamilySuggestion>> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    require_any(&mut conn, caller, REVIEW).await?;
    let Some(id) = ids::from_text(emote.trim()) else {
        return Ok(Vec::new());
    };
    let found = db::family_suggestions(
        &mut conn,
        id,
        rules::FAMILY_NAME_SIMILARITY,
        i32::try_from(rules::FAMILY_SUGGESTION_BITS).unwrap_or(8),
        i64::try_from(rules::FAMILY_SUGGESTIONS_MAX).unwrap_or(24),
    )
    .await
    .map_err(db_error)?;
    let ids: Vec<Uuid> = found.iter().map(|s| s.emote_id).collect();
    let emotes = emote_views(state, &mut conn, &ids).await?;
    Ok(found
        .iter()
        .filter_map(|s| {
            Some(FamilySuggestion {
                emote: emotes.get(&s.emote_id)?.clone(),
                similarity: s
                    .distance
                    .map(|d| u32::from(rules::similarity(u32::try_from(d).unwrap_or(64)))),
                same_file: s.same_file,
            })
        })
        .collect())
}

/// `addEmoteFamilyMember`: `member` joins the family of `emote` (made when it has none).
/// `family_conflict` when `member` is in another family, `version_in_family` when it is a
/// version linked to this family, `family_full` past 200 members.
pub async fn add(
    state: &AppState,
    caller: &Caller,
    emote: &str,
    member: &str,
) -> ApiResult<EmoteFamily> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    require_any(&mut conn, caller, REVIEW).await?;
    let emote = emote_id(&mut conn, emote).await?;
    let member = emote_id(&mut conn, member).await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let family = db::ensure_family(&mut tx, emote, Some(caller.account_id))
        .await
        .map_err(db_error)?;
    if !db::lock_family(&mut tx, family).await.map_err(db_error)? {
        return Err(not_found());
    }
    match db::family_of(&mut tx, member).await.map_err(db_error)? {
        Some(f) if f == family => {
            tx.commit().await.map_err(sqlx_error)?;
            return family_view(state, &mut conn, family).await;
        }
        Some(_) => return Err(errors::family_conflict()),
        None => {}
    }
    if db::is_version_of(&mut tx, family, member)
        .await
        .map_err(db_error)?
    {
        return Err(errors::version_in_family());
    }
    if db::member_count(&mut tx, family).await.map_err(db_error)? >= rules::FAMILY_MEMBERS_MAX {
        return Err(errors::family_full(rules::FAMILY_MEMBERS_MAX));
    }
    if !db::add_member(&mut tx, family, member, caller.account_id)
        .await
        .map_err(db_error)?
    {
        return Err(errors::family_conflict());
    }
    record_audit(
        &mut tx,
        caller.account_id,
        Audit::new(
            "emote_family.member_added",
            "emote_family",
            &ids::to_text(family),
        )
        .change(
            None,
            Some(json!({
                "emote_id": ids::to_text(member),
                "family_of": ids::to_text(emote),
            })),
        ),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    family_view(state, &mut conn, family).await
}

/// `removeEmoteFamilyMember`: the emote leaves its family. The family's links stay with the
/// family. Returns the family as it is now.
pub async fn remove(state: &AppState, caller: &Caller, emote: &str) -> ApiResult<EmoteFamily> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    require_any(&mut conn, caller, REVIEW).await?;
    let emote = parse_id(emote)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let family = db::family_of(&mut tx, emote)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    db::lock_family(&mut tx, family).await.map_err(db_error)?;
    if !db::remove_member(&mut tx, family, emote)
        .await
        .map_err(db_error)?
    {
        return Err(not_found());
    }
    record_audit(
        &mut tx,
        caller.account_id,
        Audit::new(
            "emote_family.member_removed",
            "emote_family",
            &ids::to_text(family),
        )
        .change(Some(json!({ "emote_id": ids::to_text(emote) })), None),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    family_view(state, &mut conn, family).await
}

/// `mergeEmoteFamilies`: the family of `from` joins the family of `into`, members and links.
/// Refused when a version linked to one family is a member of the other (`version_in_family`)
/// or the two together pass 200 members (`family_full`).
pub async fn merge(
    state: &AppState,
    caller: &Caller,
    into: &str,
    from: &str,
) -> ApiResult<EmoteFamily> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    require_any(&mut conn, caller, REVIEW).await?;
    let into = parse_id(into)?;
    let from = parse_id(from)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let keep = db::family_of(&mut tx, into)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    let gone = db::family_of(&mut tx, from)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    if keep == gone {
        tx.commit().await.map_err(sqlx_error)?;
        return family_view(state, &mut conn, keep).await;
    }
    let (first, second) = if keep < gone {
        (keep, gone)
    } else {
        (gone, keep)
    };
    for family in [first, second] {
        if !db::lock_family(&mut tx, family).await.map_err(db_error)? {
            return Err(not_found());
        }
    }
    let crossed: bool = sqlx::query_scalar(
        "SELECT EXISTS (
             SELECT 1 FROM seasonal_links l
             JOIN emote_family_members m ON m.emote_id = l.version_emote_id
             WHERE l.state <> 'rejected'
               AND ((l.family_id = $1 AND m.family_id = $2) OR (l.family_id = $2 AND m.family_id = $1)))",
    )
    .bind(keep)
    .bind(gone)
    .fetch_one(&mut *tx)
    .await
    .map_err(sqlx_error)?;
    if crossed {
        return Err(errors::version_in_family());
    }
    let total = db::member_count(&mut tx, keep).await.map_err(db_error)?
        + db::member_count(&mut tx, gone).await.map_err(db_error)?;
    if total > rules::FAMILY_MEMBERS_MAX {
        return Err(errors::family_full(rules::FAMILY_MEMBERS_MAX));
    }
    let (members, links) = db::merge_families(&mut tx, keep, gone)
        .await
        .map_err(db_error)?;
    record_audit(
        &mut tx,
        caller.account_id,
        Audit::new("emote_family.merged", "emote_family", &ids::to_text(keep)).change(
            Some(json!({ "family_id": ids::to_text(gone) })),
            Some(json!({
                "family_id": ids::to_text(keep),
                "members_moved": members,
                "links_moved": links,
            })),
        ),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    family_view(state, &mut conn, keep).await
}
