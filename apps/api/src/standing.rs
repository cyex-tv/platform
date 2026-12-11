//! Upload standing settings (ADR 0070): the numbers of uploader karma ([`crate::karma::Rules`]),
//! tuned at runtime by staff with `standing.settings`.
//!
//! Every instance keeps the live settings for [`TTL`]. A change drops them here at once and on
//! the other instances when their feeder hands over the `cache.forget` event it published
//! ([`STANDING_KEY`]), so it applies within moments everywhere. A read that started before a
//! change never stores what it loaded (the same generation guard as the site announcement).
//! Changing the settings never rewrites stored points (see `karma`).

use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use cyex_tv_auth::Caller;
use cyex_tv_db::{reads, standing as db};
use cyex_tv_shared::error::ApiResult;
use cyex_tv_shared::model::{AccountSummary, StandingSettings, StandingSettingsInput};
use cyex_tv_shared::permissions;
use serde_json::json;
use sqlx::{Connection, PgConnection};
use uuid::Uuid;

use crate::catalog::{holds_any, require_any};
use crate::errors::{Audit, bad, db_error, record_audit, sqlx_error};
use crate::karma::Rules;
pub use crate::read_cache::STANDING_KEY;
use crate::state::AppState;
use crate::views;

/// How long an instance keeps the settings it read.
pub const TTL: Duration = Duration::from_secs(30);

/// The settings as read from the database.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Live {
    pub rules: Rules,
    /// When and by whom they were last saved; `None` without a row (the defaults).
    pub updated_at: Option<DateTime<Utc>>,
    pub updated_by: Option<Uuid>,
}

impl Live {
    fn defaults() -> Self {
        Self {
            rules: Rules::DEFAULTS,
            updated_at: None,
            updated_by: None,
        }
    }
}

/// The live settings as last read, and when. `clear` bumps a generation; a read that started
/// before it doesn't store what it loaded, so a slow read can't bring back the numbers a change
/// replaced.
#[derive(Default)]
pub struct RulesCache {
    slot: Mutex<Slot>,
}

/// The generation, and the settings read (with when) if they are kept.
type Slot = (u64, Option<(Instant, Live)>);

impl RulesCache {
    fn lock(&self) -> std::sync::MutexGuard<'_, Slot> {
        self.slot.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn get(&self, ttl: Duration) -> Option<Live> {
        match &self.lock().1 {
            Some((at, live)) if at.elapsed() < ttl => Some(live.clone()),
            _ => None,
        }
    }

    /// The generation now: take it before reading, hand it to `put`.
    pub fn generation(&self) -> u64 {
        self.lock().0
    }

    /// Stores `live`, read since `generation`, unless a `clear` ran meanwhile.
    pub fn put(&self, generation: u64, live: Live) {
        let mut slot = self.lock();
        if slot.0 == generation {
            slot.1 = Some((Instant::now(), live));
        }
    }

    /// Forgets them: the next read loads them again, and reads already running don't store theirs.
    pub fn clear(&self) {
        let mut slot = self.lock();
        slot.0 = slot.0.wrapping_add(1);
        slot.1 = None;
    }
}

fn rules_of(s: &db::Settings) -> Rules {
    Rules {
        threshold: s.threshold,
        floor: s.floor,
        decay_floor: s.decay_floor,
        denied_penalty: s.denied_penalty,
        removed_penalty: s.removed_penalty,
        decay_points: s.decay_points,
        decay_days: s.decay_days,
        imported_points: s.imported_points,
        step1_points: s.step1_points,
        step1_up_to: s.step1_up_to,
        step2_points: s.step2_points,
        step2_up_to: s.step2_up_to,
        step3_points: s.step3_points,
        seasonal_min_points: s.seasonal_min_points,
    }
}

fn settings_of(r: &Rules) -> db::Settings {
    db::Settings {
        threshold: r.threshold,
        floor: r.floor,
        decay_floor: r.decay_floor,
        denied_penalty: r.denied_penalty,
        removed_penalty: r.removed_penalty,
        decay_points: r.decay_points,
        decay_days: r.decay_days,
        imported_points: r.imported_points,
        step1_points: r.step1_points,
        step1_up_to: r.step1_up_to,
        step2_points: r.step2_points,
        step2_up_to: r.step2_up_to,
        step3_points: r.step3_points,
        seasonal_min_points: r.seasonal_min_points,
    }
}

fn live_of(row: Option<db::Stored>) -> Live {
    row.map_or_else(Live::defaults, |row| Live {
        rules: rules_of(&row.settings),
        updated_at: Some(row.updated_at),
        updated_by: row.updated_by,
    })
}

/// The live settings, from this instance's cache or read through `conn` (any transaction the
/// caller is in; the read takes no lock).
pub async fn live(state: &AppState, conn: &mut PgConnection) -> ApiResult<Live> {
    if let Some(live) = state.standing.get(TTL) {
        return Ok(live);
    }
    let generation = state.standing.generation();
    let row = db::get(conn).await.map_err(db_error)?;
    let live = live_of(row);
    state.standing.put(generation, live.clone());
    Ok(live)
}

/// The live rules (see [`live`]).
pub async fn rules(state: &AppState, conn: &mut PgConnection) -> ApiResult<Rules> {
    Ok(live(state, conn).await?.rules)
}

fn view(live: &Live, updated_by: Option<AccountSummary>) -> StandingSettings {
    let r = &live.rules;
    StandingSettings {
        threshold: r.threshold,
        floor: r.floor,
        decay_floor: r.decay_floor,
        denied_penalty: r.denied_penalty,
        removed_penalty: r.removed_penalty,
        decay_points: r.decay_points,
        decay_days: r.decay_days,
        imported_points: r.imported_points,
        step1_points: r.step1_points,
        step1_up_to: r.step1_up_to,
        step2_points: r.step2_points,
        step2_up_to: r.step2_up_to,
        step3_points: r.step3_points,
        seasonal_min_points: r.seasonal_min_points,
        updated_at: live.updated_at.map(views::time),
        updated_by,
    }
}

/// Who saved `live` last, for callers with `standing.settings`.
async fn saved_by(
    conn: &mut PgConnection,
    caller: Option<&Caller>,
    live: &Live,
) -> ApiResult<Option<AccountSummary>> {
    let (Some(caller), Some(by)) = (caller, live.updated_by) else {
        return Ok(None);
    };
    if !holds_any(&mut *conn, caller, &[permissions::STANDING_SETTINGS]).await? {
        return Ok(None);
    }
    let summaries = reads::summaries(conn, &[by]).await.map_err(db_error)?;
    Ok(summaries.get(&by).map(AccountSummary::from))
}

/// The settings everyone is held to now. Public; who saved them last only for callers with
/// `standing.settings`.
pub async fn settings(state: &AppState, caller: Option<&Caller>) -> ApiResult<StandingSettings> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let live = live(state, &mut conn).await?;
    let by = saved_by(&mut conn, caller, &live).await?;
    Ok(view(&live, by))
}

/// The defaults (what the code used before the settings could be tuned). Public.
pub fn defaults() -> StandingSettings {
    view(&Live::defaults(), None)
}

/// `1.000`: thousands split by dots, as cyex writes numbers.
fn number(n: i32) -> String {
    let digits = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push('.');
        }
        out.push(c);
    }
    if n < 0 { format!("-{out}") } else { out }
}

fn within(label: &str, value: i32, min: i32, max: i32) -> ApiResult<()> {
    if (min..=max).contains(&value) {
        Ok(())
    } else {
        Err(bad(
            "bad_standing_settings",
            format!(
                "{label} must be between {} and {}.",
                number(min),
                number(max)
            ),
        ))
    }
}

/// The rules `input` asks for, or `bad_standing_settings` naming the first field out of range.
/// The same bounds as the table's CHECKs, which stay as the backstop.
pub fn check(input: &StandingSettingsInput) -> ApiResult<Rules> {
    let i = input;
    within("Instant approval", i.threshold, 1, 10_000)?;
    within("Floor", i.floor, -1000, 0)?;
    within("Decay floor", i.decay_floor, i.floor, i.threshold - 1)?;
    within(
        "Seasonal minimum",
        i.seasonal_min_points,
        i.floor,
        i.threshold,
    )?;
    within("Step 1 points", i.step1_points, 0, 100)?;
    within("Step 1 streak", i.step1_up_to, 1, 9_999)?;
    within("Step 2 points", i.step2_points, 0, 100)?;
    within("Step 2 streak", i.step2_up_to, i.step1_up_to + 1, 10_000)?;
    within("Step 3 points", i.step3_points, 0, 100)?;
    within("Imported points", i.imported_points, 0, 100)?;
    within("Denied penalty", i.denied_penalty, 0, 1000)?;
    within("Removed penalty", i.removed_penalty, i.denied_penalty, 1000)?;
    within("Decay points", i.decay_points, 0, 1000)?;
    within("Decay days", i.decay_days, 1, 365)?;
    Ok(Rules {
        threshold: i.threshold,
        floor: i.floor,
        decay_floor: i.decay_floor,
        denied_penalty: i.denied_penalty,
        removed_penalty: i.removed_penalty,
        decay_points: i.decay_points,
        decay_days: i.decay_days,
        imported_points: i.imported_points,
        step1_points: i.step1_points,
        step1_up_to: i.step1_up_to,
        step2_points: i.step2_points,
        step2_up_to: i.step2_up_to,
        step3_points: i.step3_points,
        seasonal_min_points: i.seasonal_min_points,
    })
}

fn audit_json(r: &Rules) -> serde_json::Value {
    json!({
        "threshold": r.threshold,
        "floor": r.floor,
        "decay_floor": r.decay_floor,
        "denied_penalty": r.denied_penalty,
        "removed_penalty": r.removed_penalty,
        "decay_points": r.decay_points,
        "decay_days": r.decay_days,
        "imported_points": r.imported_points,
        "step1_points": r.step1_points,
        "step1_up_to": r.step1_up_to,
        "step2_points": r.step2_points,
        "step2_up_to": r.step2_up_to,
        "step3_points": r.step3_points,
        "seasonal_min_points": r.seasonal_min_points,
    })
}

/// Saves new settings for everyone. Needs `standing.settings`. Saving the same numbers changes
/// nothing; a change is audited (`standing.settings_changed`, before and after) and applies at
/// once here and within moments on the other instances. Stored points are never rewritten.
pub async fn set(
    state: &AppState,
    caller: &Caller,
    input: &StandingSettingsInput,
) -> ApiResult<StandingSettings> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    require_any(&mut conn, caller, &[permissions::STANDING_SETTINGS]).await?;
    let next = check(input)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let before = live_of(db::lock(&mut tx).await.map_err(db_error)?);
    let live = if before.rules == next {
        before
    } else {
        let row = db::set(&mut tx, &settings_of(&next), caller.account_id)
            .await
            .map_err(db_error)?;
        record_audit(
            &mut tx,
            caller.account_id,
            Audit::new("standing.settings_changed", "standing_settings", "standing")
                .change(Some(audit_json(&before.rules)), Some(audit_json(&next))),
        )
        .await?;
        cyex_tv_db::outbox::publish_cache_forget(&mut tx, &[STANDING_KEY.to_owned()])
            .await
            .map_err(db_error)?;
        live_of(Some(row))
    };
    tx.commit().await.map_err(sqlx_error)?;
    state.forget_cached(&[STANDING_KEY.to_owned()]);
    let by = saved_by(&mut conn, Some(caller), &live).await?;
    Ok(view(&live, by))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(r: &Rules) -> StandingSettingsInput {
        StandingSettingsInput {
            threshold: r.threshold,
            floor: r.floor,
            decay_floor: r.decay_floor,
            denied_penalty: r.denied_penalty,
            removed_penalty: r.removed_penalty,
            decay_points: r.decay_points,
            decay_days: r.decay_days,
            imported_points: r.imported_points,
            step1_points: r.step1_points,
            step1_up_to: r.step1_up_to,
            step2_points: r.step2_points,
            step2_up_to: r.step2_up_to,
            step3_points: r.step3_points,
            seasonal_min_points: r.seasonal_min_points,
        }
    }

    fn message(i: &StandingSettingsInput) -> String {
        let err = check(i).unwrap_err();
        assert_eq!(err.code, "bad_standing_settings");
        err.message.clone()
    }

    #[test]
    fn the_defaults_pass_and_round_trip() {
        assert_eq!(check(&input(&Rules::DEFAULTS)).unwrap(), Rules::DEFAULTS);
        assert_eq!(rules_of(&settings_of(&Rules::DEFAULTS)), Rules::DEFAULTS);
        let d = defaults();
        assert_eq!((d.threshold, d.floor, d.updated_at), (100, -50, None));
    }

    #[test]
    fn each_field_is_checked_against_its_range() {
        let ok = input(&Rules::DEFAULTS);
        let m = message(&StandingSettingsInput {
            threshold: 10_001,
            ..ok.clone()
        });
        assert_eq!(m, "Instant approval must be between 1 and 10.000.");
        let m = message(&StandingSettingsInput {
            floor: -1001,
            ..ok.clone()
        });
        assert_eq!(m, "Floor must be between -1.000 and 0.");
        // The decay floor stays under the threshold.
        let m = message(&StandingSettingsInput {
            decay_floor: 100,
            ..ok.clone()
        });
        assert_eq!(m, "Decay floor must be between -50 and 99.");
        let m = message(&StandingSettingsInput {
            seasonal_min_points: -51,
            ..ok.clone()
        });
        assert_eq!(m, "Seasonal minimum must be between -50 and 100.");
        // Step 2 ends after step 1.
        let m = message(&StandingSettingsInput {
            step2_up_to: 10,
            ..ok.clone()
        });
        assert_eq!(m, "Step 2 streak must be between 11 and 10.000.");
        // A removal costs at least what a denial does.
        let m = message(&StandingSettingsInput {
            removed_penalty: 2,
            ..ok.clone()
        });
        assert_eq!(m, "Removed penalty must be between 3 and 1.000.");
        let m = message(&StandingSettingsInput {
            decay_days: 0,
            ..ok.clone()
        });
        assert_eq!(m, "Decay days must be between 1 and 365.");
        let m = message(&StandingSettingsInput {
            imported_points: 101,
            ..ok
        });
        assert_eq!(m, "Imported points must be between 0 and 100.");
    }

    #[test]
    fn numbers_use_dots_for_thousands() {
        assert_eq!(number(0), "0");
        assert_eq!(number(999), "999");
        assert_eq!(number(1000), "1.000");
        assert_eq!(number(-1000), "-1.000");
        assert_eq!(number(1_234_567), "1.234.567");
    }

    #[test]
    fn a_read_from_before_a_clear_is_not_stored() {
        let cache = RulesCache::default();
        let slow = cache.generation();
        cache.clear();
        cache.put(slow, Live::defaults());
        assert!(cache.get(TTL).is_none());
        let fresh = cache.generation();
        cache.put(fresh, Live::defaults());
        assert_eq!(cache.get(TTL), Some(Live::defaults()));
    }
}
