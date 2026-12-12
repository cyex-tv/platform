//! Seasonal emotes, phase 1 (ADR 0063): "emote V is the Christmas version of this emote".
//!
//! - **Seasons** are a list staff with `seasons.manage` keep (`seasons`).
//! - **Links** are made at upload (`seasonal_season` and `seasonal_original` on `POST
//!   /v1/emotes`, in the upload's transaction) or later from an emote page
//!   (`suggestSeasonalVersion`). Suggesting needs an account at least 14 days old in good
//!   standing, 10 an hour per account and 30 per IP, at most 20 pending and 40 a day per account
//!   ([`permit`]); holders of `seasonal.review` skip the age, standing and hourly checks.
//! - **Families** group the copies of one emote; a link points at the original's family, so every
//!   copy shows the version (`families`).
//! - **Review** (`review`, `seasonal.review`): never by the link's creator or the version's owner,
//!   a low score needs two different moderators, and only once the version's own listing is
//!   approved. Rejecting, changing or a report never touches anyone's standing (karma).
//! - **Reports** pull a link until a moderator keeps or rejects it (`reports`).
//! - **Public reads** (`emote_seasonal`) show served links only: approved, not pulled, the version
//!   listed and still the file the link was locked to, and the other side listed too.
//!
//! Every write is audited in its own transaction.

pub mod families;
pub mod reports;
pub mod review;
pub mod seasons;

use std::collections::HashMap;

use chrono::{Duration, Utc};
use cyex_tv_auth::Caller;
use cyex_tv_db::seasonal::{self as db, NewLink};
use cyex_tv_db::{accounts, ids, karma, reads};
use cyex_tv_shared::error::{ApiError, ApiResult};
use cyex_tv_shared::model::{AccountSummary, Emote, EmoteState};
use cyex_tv_shared::permissions;
use cyex_tv_shared::seasonal::{
    self as rules, EmoteSeasonal, Season, SeasonYear, SeasonalLink, SeasonalLinkSource,
    SeasonalLinkState, SeasonalPermit, SeasonalVersion, SuggestSeasonalInput, errors,
};
use serde_json::json;
use sqlx::{Connection, PgConnection};
use uuid::Uuid;

use crate::catalog::holds;
use crate::errors::{Audit, db_error, limited, not_found, record_audit, sqlx_error};
use crate::state::AppState;
use crate::views;

/// Who reviews links and families.
pub(crate) const REVIEW: &[&str] = &[permissions::SEASONAL_REVIEW];

// Views

fn season_view(row: &db::Season, years: &[db::SeasonYear]) -> Season {
    let day = |v: Option<i16>| {
        v.and_then(rules::MonthDay::from_stored)
            .map(|d| d.to_string())
    };
    Season {
        id: ids::to_text(row.id),
        key: row.key.clone(),
        name: row.name.clone(),
        default_start: day(row.default_start),
        default_end: day(row.default_end),
        moving: row.default_start.is_none(),
        retired: row.retired_at.is_some(),
        years: years
            .iter()
            .filter(|y| y.season_id == row.id)
            .map(|y| SeasonYear {
                year: y.year,
                starts_on: y.starts_on.format("%Y-%m-%d").to_string(),
                ends_on: y.ends_on.format("%Y-%m-%d").to_string(),
            })
            .collect(),
    }
}

/// The API shapes of `rows`, with their years.
pub(crate) async fn season_views(
    conn: &mut PgConnection,
    rows: &[db::Season],
) -> ApiResult<Vec<Season>> {
    let ids: Vec<Uuid> = rows.iter().map(|s| s.id).collect();
    let years = db::years_of(conn, &ids).await.map_err(db_error)?;
    Ok(rows.iter().map(|s| season_view(s, &years)).collect())
}

/// The seasons with these IDs, by ID.
async fn seasons_by_id(conn: &mut PgConnection, ids: &[Uuid]) -> ApiResult<HashMap<Uuid, Season>> {
    let rows = db::seasons_by_ids(conn, ids).await.map_err(db_error)?;
    let built = season_views(conn, &rows).await?;
    Ok(rows.iter().map(|r| r.id).zip(built).collect())
}

/// The emotes with these IDs that aren't deleted, as anyone with the right to see them sees them,
/// by ID. The caller decides who may see which.
pub(crate) async fn emote_views(
    state: &AppState,
    conn: &mut PgConnection,
    ids: &[Uuid],
) -> ApiResult<HashMap<Uuid, Emote>> {
    let mut ids = ids.to_vec();
    ids.sort_unstable();
    ids.dedup();
    let rows = reads::emotes(conn, &ids).await.map_err(db_error)?;
    let built = views::emotes(conn, &rows, &state.cdn_url)
        .await
        .map_err(db_error)?;
    Ok(rows.iter().map(|r| r.id).zip(built).collect())
}

/// The links as moderators see them.
pub(crate) async fn link_views(
    state: &AppState,
    conn: &mut PgConnection,
    rows: &[db::Link],
) -> ApiResult<Vec<SeasonalLink>> {
    let emote_ids: Vec<Uuid> = rows
        .iter()
        .flat_map(|l| [l.version_emote_id, l.original_emote_id])
        .collect();
    let emotes = emote_views(state, conn, &emote_ids).await?;
    let season_ids: Vec<Uuid> = rows.iter().map(|l| l.season_id).collect();
    let seasons = seasons_by_id(conn, &season_ids).await?;
    let mut people: Vec<Uuid> = rows
        .iter()
        .flat_map(|l| {
            [
                l.created_by,
                l.first_reviewer_id,
                l.second_reviewer_id,
                l.decided_by,
            ]
        })
        .flatten()
        .collect();
    people.sort_unstable();
    people.dedup();
    let summaries: HashMap<Uuid, AccountSummary> = reads::summaries(conn, &people)
        .await
        .map_err(db_error)?
        .iter()
        .map(|(id, s)| (*id, AccountSummary::from(s)))
        .collect();
    let who = |id: Option<Uuid>| id.and_then(|id| summaries.get(&id).cloned());
    let mut out = Vec::with_capacity(rows.len());
    for l in rows {
        let season = seasons
            .get(&l.season_id)
            .cloned()
            .ok_or_else(ApiError::internal)?;
        let score = l.similarity.and_then(|s| u8::try_from(s).ok());
        out.push(SeasonalLink {
            id: ids::to_text(l.id),
            state: SeasonalLinkState::parse(&l.state).unwrap_or(SeasonalLinkState::Pending),
            season,
            version: emotes.get(&l.version_emote_id).cloned(),
            original: emotes.get(&l.original_emote_id).cloned(),
            family_id: ids::to_text(l.family_id),
            similarity: score.map(u32::from),
            needs_second: rules::needs_second(score),
            near_identical: rules::near_identical(score),
            source: SeasonalLinkSource::parse(&l.source).unwrap_or(SeasonalLinkSource::Suggestion),
            creator: who(l.created_by),
            first_reviewer: who(l.first_reviewer_id),
            first_reviewed_at: l.first_reviewed_at.map(views::time),
            second_reviewer: who(l.second_reviewer_id),
            decided_by: who(l.decided_by),
            decided_at: l.decided_at.map(views::time),
            reason: l.reason.clone(),
            pulled_at: l.pulled_at.map(views::time),
            open_reports: u32::try_from(l.open_reports).unwrap_or(u32::MAX),
            version_listed: l.version_listed,
            file_changed: l.file_changed(),
            served: l.served(),
            created_at: views::time(l.created_at),
            queued_at: views::time(l.queued_at),
        });
    }
    Ok(out)
}

pub(crate) async fn link_view(
    state: &AppState,
    conn: &mut PgConnection,
    row: &db::Link,
) -> ApiResult<SeasonalLink> {
    link_views(state, conn, std::slice::from_ref(row))
        .await?
        .pop()
        .ok_or_else(ApiError::internal)
}

// Public reads

/// The seasons, by their default start. Retired ones only for staff with `seasons.manage` or
/// `seasonal.review` (`forbidden` for anyone else).
pub async fn seasons(
    state: &AppState,
    caller: Option<&Caller>,
    include_retired: bool,
) -> ApiResult<Vec<Season>> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    if include_retired {
        let staff = match caller {
            Some(c) => {
                crate::catalog::holds_any(
                    &mut conn,
                    c,
                    &[permissions::SEASONS_MANAGE, permissions::SEASONAL_REVIEW],
                )
                .await?
            }
            None => false,
        };
        if !staff {
            return Err(crate::errors::forbidden(
                "Requires seasons.manage or seasonal.review to see retired seasons.",
            ));
        }
    }
    let rows = db::seasons(&mut conn, include_retired)
        .await
        .map_err(db_error)?;
    season_views(&mut conn, &rows).await
}

/// Whether anyone may see `id` and what it links to: approved, not private, not deleted, and its
/// owner not pending deletion. Unlisted emotes count (their page is open by link).
async fn public(conn: &mut PgConnection, id: Uuid) -> ApiResult<bool> {
    crate::catalog::public_emote(conn, id).await
}

/// The seasonal side of an emote page: the served versions of its family, and what it is a
/// served version of. Empty for an emote anyone can't see (unknown, pending, private, deleted),
/// so nothing about it leaks; the emotes on the other side are listed ones only.
pub async fn emote_seasonal(state: &AppState, id: &str) -> ApiResult<EmoteSeasonal> {
    let Some(id) = ids::from_text(id.trim()) else {
        return Ok(EmoteSeasonal::default());
    };
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    if !public(&mut conn, id).await? {
        return Ok(EmoteSeasonal::default());
    }
    let versions = db::served_versions(&mut conn, id).await.map_err(db_error)?;
    let originals = db::served_originals(&mut conn, id)
        .await
        .map_err(db_error)?;
    let emote_ids: Vec<Uuid> = versions
        .iter()
        .chain(&originals)
        .map(|l| l.emote_id)
        .collect();
    let emotes = emote_views(state, &mut conn, &emote_ids).await?;
    let season_ids: Vec<Uuid> = versions
        .iter()
        .chain(&originals)
        .map(|l| l.season_id)
        .collect();
    let seasons = seasons_by_id(&mut conn, &season_ids).await?;
    let built = |rows: &[db::ServedLink]| -> Vec<SeasonalVersion> {
        rows.iter()
            .filter_map(|l| {
                Some(SeasonalVersion {
                    link_id: ids::to_text(l.link_id),
                    season: seasons.get(&l.season_id)?.clone(),
                    emote: emotes.get(&l.emote_id)?.clone(),
                })
            })
            .collect()
    };
    Ok(EmoteSeasonal {
        versions: built(&versions),
        version_of: built(&originals),
    })
}

// Who may suggest

/// Whether the caller reviews links (`seasonal.review`).
pub(crate) async fn is_reviewer(conn: &mut PgConnection, caller: &Caller) -> ApiResult<bool> {
    holds(conn, caller, permissions::SEASONAL_REVIEW).await
}

/// The age and standing checks for making links: skipped for reviewers. Returns whether the
/// caller is one.
async fn standing(state: &AppState, conn: &mut PgConnection, caller: &Caller) -> ApiResult<bool> {
    if is_reviewer(&mut *conn, caller).await? {
        return Ok(true);
    }
    let me = accounts::get(&mut *conn, caller.account_id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    let from = me.created_at + Duration::days(rules::ACCOUNT_AGE_DAYS);
    if from > Utc::now() {
        return Err(errors::account_too_new(from));
    }
    if me.restricted_at.is_some() || me.tickets_blocked_at.is_some() || me.blocked_at.is_some() {
        return Err(errors::not_in_good_standing());
    }
    if !holds(&mut *conn, caller, permissions::EMOTES_UPLOAD).await? {
        return Err(errors::not_in_good_standing());
    }
    // ADR 0070: the least points that may suggest links is a standing setting (default 0).
    let rules = crate::standing::rules(state, &mut *conn).await?;
    let k = karma::get(&mut *conn, caller.account_id)
        .await
        .map_err(db_error)?;
    if !crate::karma::seasonal_standing(&rules, &k, Utc::now()) {
        return Err(errors::not_in_good_standing());
    }
    Ok(false)
}

/// The database caps on the links one account makes (20 pending, 40 in 24 hours). Under
/// [`db::lock_creator`] inside a write.
async fn caps(conn: &mut PgConnection, creator: Uuid) -> ApiResult<()> {
    let (pending, day) = db::creator_counts(conn, creator).await.map_err(db_error)?;
    if pending >= rules::PENDING_PER_CREATOR {
        return Err(errors::too_many_links(rules::PENDING_PER_CREATOR, true));
    }
    if day >= rules::LINKS_PER_DAY {
        return Err(errors::too_many_links(rules::LINKS_PER_DAY, false));
    }
    Ok(())
}

/// Takes one suggestion off the caller's hourly allowance and off the IP's (skipped when the IP
/// isn't known, which would put everyone in one bucket).
fn hourly(state: &AppState, caller: &Caller, ip: &str) -> ApiResult<()> {
    limited(
        &state.limits.seasonal_links_account,
        &ids::to_text(caller.account_id),
        "You've suggested a lot of seasonal versions this hour. Please wait a bit.",
    )?;
    let ip = ip.trim();
    if ip.is_empty() || ip == "unknown" {
        return Ok(());
    }
    limited(
        &state.limits.seasonal_links_ip,
        ip,
        "Too many seasonal versions have come from your network this hour. Please try again later.",
    )
}

/// `seasonalPermit`: whether the caller may suggest now, and if not, the code a suggestion
/// would answer and why. Takes nothing off the hourly limits.
pub async fn permit(state: &AppState, caller: &Caller) -> ApiResult<SeasonalPermit> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let reviewer = is_reviewer(&mut conn, caller).await?;
    let checked = match standing(state, &mut conn, caller).await {
        Ok(_) => caps(&mut conn, caller.account_id).await,
        Err(err) => Err(err),
    };
    let allowed_from = match &checked {
        Err(e) if e.code == "account_too_new" => accounts::get(&mut conn, caller.account_id)
            .await
            .map_err(db_error)?
            .map(|a| views::time(a.created_at + Duration::days(rules::ACCOUNT_AGE_DAYS))),
        _ => None,
    };
    Ok(match checked {
        Ok(()) => SeasonalPermit {
            allowed: true,
            code: None,
            message: None,
            reviewer,
            allowed_from: None,
        },
        Err(e) if e.status.is_server_error() => return Err(e),
        Err(e) => SeasonalPermit {
            allowed: false,
            code: Some(e.code.to_owned()),
            message: Some(e.message),
            reviewer,
            allowed_from,
        },
    })
}

// Making links

/// A season named by its key, taking links: `unknown_season` for a malformed, unknown or retired
/// key.
pub(crate) async fn taking_season(conn: &mut PgConnection, key: &str) -> ApiResult<db::Season> {
    let key = key.trim();
    if !rules::valid_key(key) {
        return Err(errors::unknown_season());
    }
    db::season_by_key(conn, key)
        .await
        .map_err(db_error)?
        .filter(|s| s.retired_at.is_none())
        .ok_or_else(errors::unknown_season)
}

/// An emote the caller may name in a link: not deleted or private, and either anyone may see it
/// (approved, owner not pending deletion), or it is the caller's own, or the caller reviews
/// links. Anything else reads as missing (`not_found`), so a link never tells whether a pending
/// or private emote exists.
pub(crate) async fn nameable(
    conn: &mut PgConnection,
    caller: &Caller,
    reviewer: bool,
    raw: &str,
) -> ApiResult<reads::EmoteRow> {
    let id = ids::from_text(raw.trim()).ok_or_else(not_found)?;
    let row = crate::moderation::row(conn, id)
        .await?
        .filter(|e| {
            !e.private && e.state != EmoteState::Rejected && e.state != EmoteState::TakenDown
        })
        .ok_or_else(not_found)?;
    let mine = row.owner == Some(caller.account_id);
    let open = row.state == EmoteState::Approved
        && !crate::moderation::owner_hidden(conn, row.owner).await?;
    if open || mine || reviewer {
        Ok(row)
    } else {
        Err(not_found())
    }
}

/// What a link at upload names, checked before the file is decoded.
pub struct UploadLink {
    pub season: db::Season,
    pub original: Uuid,
}

/// The seasonal fields of an upload (`seasonal_season`, `seasonal_original`), checked before
/// the file is decoded: the caller may make links (age, standing, the caps; the hourly limits
/// are taken), the season takes links and the original may be named. The link itself is made in
/// the upload's transaction ([`link_upload`]).
pub async fn check_upload(
    state: &AppState,
    caller: &Caller,
    ip: &str,
    season: &str,
    original: &str,
) -> ApiResult<UploadLink> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let reviewer = standing(state, &mut conn, caller).await?;
    let season = taking_season(&mut conn, season).await?;
    // An upload answers one status for every bad form field (400), so an original nobody can
    // see is `bad_seasonal_upload` here, saying no more than `not_found` would.
    let original = nameable(&mut conn, caller, reviewer, original)
        .await
        .map_err(|e| {
            if e.code == "not_found" {
                errors::bad_seasonal_upload("seasonal_original names no emote you can use.")
            } else {
                e
            }
        })?
        .id;
    caps(&mut conn, caller.account_id).await?;
    if !reviewer {
        hourly(state, caller, ip)?;
    }
    Ok(UploadLink { season, original })
}

/// Makes the link of an upload in its transaction: `version` is the new emote, `sha256` and
/// `dhash` its file.
pub async fn link_upload(
    tx: &mut PgConnection,
    caller: &Caller,
    version: Uuid,
    link: &UploadLink,
    sha256: &[u8],
    dhash: i64,
) -> ApiResult<Uuid> {
    db::lock_creator(&mut *tx, caller.account_id)
        .await
        .map_err(db_error)?;
    caps(&mut *tx, caller.account_id).await?;
    make_link(
        tx,
        caller,
        &Made {
            version,
            original: link.original,
            season: &link.season,
            sha256,
            dhash: Some(dhash),
            source: SeasonalLinkSource::Upload,
        },
    )
    .await
}

/// A link to make, its parts checked.
struct Made<'a> {
    version: Uuid,
    original: Uuid,
    season: &'a db::Season,
    sha256: &'a [u8],
    dhash: Option<i64>,
    source: SeasonalLinkSource,
}

/// The family `original` is in (made when it has none), refusing a version that is the original
/// or in its family; and the version's score against the family, refusing the same file.
pub(crate) async fn family_and_score(
    conn: &mut PgConnection,
    caller: &Caller,
    version: Uuid,
    original: Uuid,
    sha256: &[u8],
    dhash: Option<i64>,
) -> ApiResult<(Uuid, Option<i16>)> {
    if version == original {
        return Err(errors::version_in_family());
    }
    let family = db::ensure_family(&mut *conn, original, Some(caller.account_id))
        .await
        .map_err(db_error)?;
    if db::family_of(&mut *conn, version).await.map_err(db_error)? == Some(family) {
        return Err(errors::version_in_family());
    }
    let close = db::closeness(&mut *conn, family, sha256, dhash, version)
        .await
        .map_err(db_error)?;
    if close.same_file {
        return Err(errors::version_same_file());
    }
    let score = close
        .distance
        .map(|d| i16::from(rules::similarity(u32::try_from(d).unwrap_or(64))));
    Ok((family, score))
}

async fn make_link(tx: &mut PgConnection, caller: &Caller, m: &Made<'_>) -> ApiResult<Uuid> {
    let (family, score) =
        family_and_score(&mut *tx, caller, m.version, m.original, m.sha256, m.dhash).await?;
    let id = db::create_link(
        &mut *tx,
        &NewLink {
            version: m.version,
            family,
            original: m.original,
            season: m.season.id,
            file_sha256: m.sha256,
            similarity: score,
            source: m.source.as_str(),
            created_by: caller.account_id,
        },
    )
    .await
    .map_err(db_error)?
    .ok_or_else(errors::link_exists)?;
    record_audit(
        &mut *tx,
        caller.account_id,
        Audit::new("seasonal_link.created", "seasonal_link", &ids::to_text(id)).change(
            None,
            Some(json!({
                "version_id": ids::to_text(m.version),
                "original_id": ids::to_text(m.original),
                "family_id": ids::to_text(family),
                "season": m.season.key,
                "similarity": score,
                "source": m.source.as_str(),
            })),
        ),
    )
    .await?;
    Ok(id)
}

/// `suggestSeasonalVersion`: the caller says `versionId` is the `season` version of
/// `originalId`. The link waits for review.
pub async fn suggest(
    state: &AppState,
    caller: &Caller,
    ip: &str,
    input: &SuggestSeasonalInput,
) -> ApiResult<SeasonalLink> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let reviewer = standing(state, &mut conn, caller).await?;
    let season = taking_season(&mut conn, &input.season).await?;
    let version = nameable(&mut conn, caller, reviewer, &input.version_id).await?;
    let original = nameable(&mut conn, caller, reviewer, &input.original_id).await?;
    if version.id == original.id {
        return Err(errors::version_in_family());
    }
    let (sha256, dhash) = db::file_of(&mut conn, version.id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    caps(&mut conn, caller.account_id).await?;
    if !reviewer {
        hourly(state, caller, ip)?;
    }
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    db::lock_creator(&mut tx, caller.account_id)
        .await
        .map_err(db_error)?;
    caps(&mut tx, caller.account_id).await?;
    let id = make_link(
        &mut tx,
        caller,
        &Made {
            version: version.id,
            original: original.id,
            season: &season,
            sha256: &sha256,
            dhash,
            source: SeasonalLinkSource::Suggestion,
        },
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    let row = db::link(&mut conn, id)
        .await
        .map_err(db_error)?
        .ok_or_else(ApiError::internal)?;
    link_view(state, &mut conn, &row).await
}

/// An emote merge (ADR 0040) in its transaction: `source` is retired into `target`, and its
/// seasonal part moves with it ([`db::emote_merged`]). Every link it changed is audited.
pub async fn emote_merged(
    conn: &mut PgConnection,
    caller: &Caller,
    source: Uuid,
    target: Uuid,
) -> ApiResult<()> {
    let moves = db::emote_merged(&mut *conn, source, target, caller.account_id)
        .await
        .map_err(db_error)?;
    let groups = [
        ("original_moved", &moves.originals),
        ("version_moved", &moves.versions),
        ("requeued", &moves.requeued),
        ("rejected", &moves.rejected),
    ];
    for (what, links) in groups {
        for link in links {
            record_audit(
                &mut *conn,
                caller.account_id,
                Audit::new(
                    "seasonal_link.merged",
                    "seasonal_link",
                    &ids::to_text(*link),
                )
                .change(
                    None,
                    Some(json!({
                        "change": what,
                        "source_id": ids::to_text(source),
                        "target_id": ids::to_text(target),
                    })),
                ),
            )
            .await?;
        }
    }
    if let Some((kept, dropped)) = moves.families {
        record_audit(
            &mut *conn,
            caller.account_id,
            Audit::new("emote_family.merged", "emote_family", &ids::to_text(kept)).change(
                Some(json!({ "family_id": ids::to_text(dropped) })),
                Some(json!({ "family_id": ids::to_text(kept), "via": "emote_merge" })),
            ),
        )
        .await?;
    }
    Ok(())
}
