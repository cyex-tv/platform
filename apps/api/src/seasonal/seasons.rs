//! The season list (ADR 0063), kept by staff with `seasons.manage`: add, rename, move, retire and
//! delete seasons, and set a year's dates. Users never type a season of their own. Every change is
//! audited.

use cyex_tv_auth::Caller;
use cyex_tv_db::ids;
use cyex_tv_db::seasonal::{self as db, NewSeason, SeasonChange, SeasonYear};
use cyex_tv_shared::error::{ApiError, ApiResult};
use cyex_tv_shared::permissions;
use cyex_tv_shared::seasonal::{
    self as rules, MonthDay, Season, SeasonInput, SeasonUpdate, errors,
};
use serde_json::{Value, json};
use sqlx::{Connection, PgConnection};
use uuid::Uuid;

use super::season_views;
use crate::catalog::require_any;
use crate::errors::{Audit, db_error, not_found, parse_id, record_audit, sqlx_error};
use crate::state::AppState;

const MANAGE: &[&str] = &[permissions::SEASONS_MANAGE];

/// A default window from the input: both days or neither (a moving season).
fn window(start: Option<&str>, end: Option<&str>) -> ApiResult<Option<(MonthDay, MonthDay)>> {
    let day = |raw: &str| {
        MonthDay::parse(raw)
            .ok_or_else(|| errors::bad_season("Days are MM-DD, a day every year has (not 02-29)."))
    };
    match (start, end) {
        (None, None) => Ok(None),
        (Some(s), Some(e)) => Ok(Some((day(s)?, day(e)?))),
        _ => Err(errors::bad_season(
            "Give both the default start and end, or neither for a moving season.",
        )),
    }
}

fn name(raw: &str) -> ApiResult<String> {
    rules::clean_name(raw).ok_or_else(|| errors::bad_season("A season name is 1 to 50 characters."))
}

fn facts(s: &db::Season) -> Value {
    let day = |v: Option<i16>| v.and_then(MonthDay::from_stored).map(|d| d.to_string());
    json!({
        "key": s.key,
        "name": s.name,
        "default_start": day(s.default_start),
        "default_end": day(s.default_end),
        "retired": s.retired_at.is_some(),
    })
}

async fn view(conn: &mut PgConnection, row: &db::Season) -> ApiResult<Season> {
    season_views(conn, std::slice::from_ref(row))
        .await?
        .pop()
        .ok_or_else(ApiError::internal)
}

/// `createSeason`.
pub async fn create(state: &AppState, caller: &Caller, input: &SeasonInput) -> ApiResult<Season> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    require_any(&mut conn, caller, MANAGE).await?;
    let key = input.key.trim();
    if !rules::valid_key(key) {
        return Err(errors::bad_season(
            "A key is 2 to 32 of a-z, 0-9 and _, starting with a letter.",
        ));
    }
    let name = name(&input.name)?;
    let days = window(input.default_start.as_deref(), input.default_end.as_deref())?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let made = db::create_season(
        &mut tx,
        &NewSeason {
            key,
            name: &name,
            default_start: days.map(|(s, _)| s.stored()),
            default_end: days.map(|(_, e)| e.stored()),
            created_by: caller.account_id,
        },
    )
    .await
    .map_err(db_error)?
    .ok_or_else(errors::season_key_taken)?;
    record_audit(
        &mut tx,
        caller.account_id,
        Audit::new("season.created", "season", &ids::to_text(made.id))
            .change(None, Some(facts(&made))),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    view(&mut conn, &made).await
}

/// `updateSeason`: the name, the default window (or `moving`), and retiring. The key never
/// changes.
pub async fn update(
    state: &AppState,
    caller: &Caller,
    id: &str,
    input: &SeasonUpdate,
) -> ApiResult<Season> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    require_any(&mut conn, caller, MANAGE).await?;
    let id = parse_id(id)?;
    let new_name = input.name.as_deref().map(name).transpose()?;
    let days = window(input.default_start.as_deref(), input.default_end.as_deref())?;
    let moving = input.moving == Some(true);
    if moving && days.is_some() {
        return Err(errors::bad_season(
            "A moving season has no default window: leave the days out.",
        ));
    }
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let before = db::season_for_update(&mut tx, id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    let (default_start, default_end) = match (days, moving) {
        (Some((s, e)), _) => (Some(s.stored()), Some(e.stored())),
        (None, true) => (None, None),
        (None, false) => {
            if input.moving == Some(false) && before.default_start.is_none() {
                return Err(errors::bad_season(
                    "Give the default start and end to make a moving season fixed.",
                ));
            }
            (before.default_start, before.default_end)
        }
    };
    let change = SeasonChange {
        name: new_name.as_deref().unwrap_or(&before.name),
        default_start,
        default_end,
        retired: input.retired.unwrap_or(before.retired_at.is_some()),
    };
    let after = db::update_season(&mut tx, id, &change)
        .await
        .map_err(db_error)?
        .ok_or_else(errors::season_key_taken)?;
    if facts(&after) != facts(&before) {
        record_audit(
            &mut tx,
            caller.account_id,
            Audit::new("season.updated", "season", &ids::to_text(id))
                .change(Some(facts(&before)), Some(facts(&after))),
        )
        .await?;
    }
    tx.commit().await.map_err(sqlx_error)?;
    view(&mut conn, &after).await
}

/// The season, locked in `tx`.
async fn locked(tx: &mut PgConnection, id: Uuid) -> ApiResult<db::Season> {
    db::season_for_update(tx, id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)
}

/// `setSeasonYear`: one year's dates (`YYYY-MM-DD`, both included), for a moving season or to
/// shift a fixed one that year.
pub async fn set_year(
    state: &AppState,
    caller: &Caller,
    id: &str,
    year: i32,
    starts_on: &str,
    ends_on: &str,
) -> ApiResult<Season> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    require_any(&mut conn, caller, MANAGE).await?;
    let id = parse_id(id)?;
    let (Some(starts), Some(ends)) = (rules::parse_date(starts_on), rules::parse_date(ends_on))
    else {
        return Err(errors::bad_season("Dates are YYYY-MM-DD."));
    };
    if !rules::valid_year_window(year, starts, ends) {
        return Err(errors::bad_season(
            "The window starts in its year (2000 to 2200), ends on or after its start, and lasts at most 93 days.",
        ));
    }
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let season = locked(&mut tx, id).await?;
    let before = db::set_year(
        &mut tx,
        &SeasonYear {
            season_id: id,
            year,
            starts_on: starts,
            ends_on: ends,
        },
        caller.account_id,
    )
    .await
    .map_err(db_error)?;
    let dates = |(s, e): (chrono::NaiveDate, chrono::NaiveDate)| json!({ "year": year, "starts_on": s.to_string(), "ends_on": e.to_string() });
    record_audit(
        &mut tx,
        caller.account_id,
        Audit::new("season.year_set", "season", &ids::to_text(id))
            .change(before.map(dates), Some(dates((starts, ends)))),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    view(&mut conn, &season).await
}

/// `clearSeasonYear`: removes one year's dates; `not_found` when none were set.
pub async fn clear_year(
    state: &AppState,
    caller: &Caller,
    id: &str,
    year: i32,
) -> ApiResult<Season> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    require_any(&mut conn, caller, MANAGE).await?;
    let id = parse_id(id)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let season = locked(&mut tx, id).await?;
    let (starts, ends) = db::clear_year(&mut tx, id, year)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    record_audit(
        &mut tx,
        caller.account_id,
        Audit::new("season.year_cleared", "season", &ids::to_text(id)).change(
            Some(json!({ "year": year, "starts_on": starts.to_string(), "ends_on": ends.to_string() })),
            None,
        ),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    view(&mut conn, &season).await
}

/// `deleteSeason`: removes the season for good, with its links and their reports; the emotes
/// stay. Returns how many links went.
pub async fn delete(state: &AppState, caller: &Caller, id: &str) -> ApiResult<i64> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    require_any(&mut conn, caller, MANAGE).await?;
    let id = parse_id(id)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let season = locked(&mut tx, id).await?;
    let links = db::delete_season(&mut tx, id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    let mut before = facts(&season);
    before["links"] = json!(links);
    record_audit(
        &mut tx,
        caller.account_id,
        Audit::new("season.deleted", "season", &ids::to_text(id)).change(Some(before), None),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(links)
}
