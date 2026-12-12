//! Scripts for emote names (ADR 0071): which scripts new emote names may use, switched at runtime
//! by staff with `names.settings`. The rule itself is `cyex_tv_shared::name_rules`.
//!
//! Every instance keeps the switched off scripts for [`TTL`]; a change drops them here at once
//! and on the other instances through a `cache.forget` event ([`NAMES_KEY`]), with the same
//! generation guard as the standing settings (ADR 0070).

use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use cyex_tv_auth::Caller;
use cyex_tv_db::{name_settings as db, reads};
use cyex_tv_shared::error::{ApiError, ApiResult};
use cyex_tv_shared::model::{AccountSummary, NameRuleScript, NameRules};
use cyex_tv_shared::name_rules::{self, Problem};
use cyex_tv_shared::permissions;
use serde_json::json;
use sqlx::{Connection, PgConnection};
use uuid::Uuid;

use crate::catalog::{holds_any, require_any};
use crate::errors::{Audit, bad, db_error, record_audit, sqlx_error};
pub use crate::read_cache::NAMES_KEY;
use crate::state::AppState;
use crate::views;

/// How long an instance keeps the settings it read.
pub const TTL: Duration = Duration::from_secs(30);

/// The settings as read from the database.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Live {
    /// Ids of the switched off scripts, sorted.
    pub blocked: Vec<String>,
    pub updated_at: Option<DateTime<Utc>>,
    pub updated_by: Option<Uuid>,
}

/// The live settings as last read, and when; `clear` bumps a generation so a read that started
/// before it doesn't store what it loaded (see `standing::RulesCache`).
#[derive(Default)]
pub struct NamesCache {
    slot: Mutex<(u64, Option<(Instant, Live)>)>,
}

impl NamesCache {
    fn lock(&self) -> std::sync::MutexGuard<'_, (u64, Option<(Instant, Live)>)> {
        self.slot.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn get(&self, ttl: Duration) -> Option<Live> {
        match &self.lock().1 {
            Some((at, live)) if at.elapsed() < ttl => Some(live.clone()),
            _ => None,
        }
    }

    fn generation(&self) -> u64 {
        self.lock().0
    }

    fn put(&self, generation: u64, live: Live) {
        let mut slot = self.lock();
        if slot.0 == generation {
            slot.1 = Some((Instant::now(), live));
        }
    }

    /// Forgets them: the next read loads them again.
    pub fn clear(&self) {
        let mut slot = self.lock();
        slot.0 = slot.0.wrapping_add(1);
        slot.1 = None;
    }
}

fn live_of(row: Option<db::Stored>) -> Live {
    row.map_or_else(Live::default, |row| Live {
        blocked: row.blocked_scripts,
        updated_at: Some(row.updated_at),
        updated_by: row.updated_by,
    })
}

/// The live settings, from this instance's cache or read through `conn`.
pub async fn live(state: &AppState, conn: &mut PgConnection) -> ApiResult<Live> {
    if let Some(live) = state.names.get(TTL) {
        return Ok(live);
    }
    let generation = state.names.generation();
    let live = live_of(db::get(conn).await.map_err(db_error)?);
    state.names.put(generation, live.clone());
    Ok(live)
}

/// The switched off scripts, read through `conn` on a cache miss.
pub async fn blocked(state: &AppState, conn: &mut PgConnection) -> ApiResult<Vec<String>> {
    Ok(live(state, conn).await?.blocked)
}

/// The switched off scripts, taking a connection from the pool on a cache miss.
pub async fn blocked_now(state: &AppState) -> ApiResult<Vec<String>> {
    if let Some(live) = state.names.get(TTL) {
        return Ok(live.blocked);
    }
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    blocked(state, &mut conn).await
}

/// The error for a name the rule refuses: `bad_name`, or `name_script_off` naming the script.
pub fn name_error(problem: &Problem) -> ApiError {
    let code = match problem {
        Problem::ScriptOff(_) => "name_script_off",
        _ => "bad_name",
    };
    bad(code, problem.message())
}

/// Checks a new emote name (an upload, a rename, a name in a set, an import) against the rule
/// with the scripts switched off in `blocked`.
pub fn check_name<'a>(raw: &'a str, blocked: &[String]) -> ApiResult<&'a str> {
    name_rules::check(raw, blocked).map_err(|p| name_error(&p))?;
    Ok(raw)
}

fn view(live: &Live, updated_by: Option<AccountSummary>) -> NameRules {
    NameRules {
        scripts: name_rules::SCRIPTS
            .iter()
            .map(|s| NameRuleScript {
                id: s.id.to_owned(),
                name: s.name.to_owned(),
                sample: s.sample.to_owned(),
                enabled: !live.blocked.iter().any(|b| b == s.id),
            })
            .collect(),
        symbols: name_rules::SYMBOLS.to_owned(),
        updated_at: live.updated_at.map(views::time),
        updated_by,
    }
}

async fn saved_by(
    conn: &mut PgConnection,
    caller: Option<&Caller>,
    live: &Live,
) -> ApiResult<Option<AccountSummary>> {
    let (Some(caller), Some(by)) = (caller, live.updated_by) else {
        return Ok(None);
    };
    if !holds_any(&mut *conn, caller, &[permissions::NAMES_SETTINGS]).await? {
        return Ok(None);
    }
    let summaries = reads::summaries(conn, &[by]).await.map_err(db_error)?;
    Ok(summaries.get(&by).map(AccountSummary::from))
}

/// The rule names are held to now. Public; who changed it last only for callers with
/// `names.settings`.
pub async fn rules(state: &AppState, caller: Option<&Caller>) -> ApiResult<NameRules> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let live = live(state, &mut conn).await?;
    let by = saved_by(&mut conn, caller, &live).await?;
    Ok(view(&live, by))
}

/// The ids to save: known, each once, sorted, and at least one script left on.
pub fn checked(blocked: &[String]) -> ApiResult<Vec<String>> {
    let mut ids: Vec<String> = blocked.iter().map(|b| b.trim().to_owned()).collect();
    if let Some(unknown) = ids.iter().find(|b| name_rules::script(b).is_none()) {
        return Err(bad(
            "bad_name_scripts",
            format!("There is no script called “{unknown}”."),
        ));
    }
    ids.sort();
    ids.dedup();
    if !name_rules::valid_blocked(&ids) {
        return Err(bad(
            "bad_name_scripts",
            "At least one script has to stay on.",
        ));
    }
    Ok(ids)
}

/// Switches off exactly the scripts in `blocked` (the rest on). Needs `names.settings`. Saving
/// the same list changes nothing; a change is audited (`names.scripts_changed`) and applies at
/// once here and within moments elsewhere. Names already in use are never touched.
pub async fn set_scripts(
    state: &AppState,
    caller: &Caller,
    blocked: &[String],
) -> ApiResult<NameRules> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    require_any(&mut conn, caller, &[permissions::NAMES_SETTINGS]).await?;
    let next = checked(blocked)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let before = live_of(db::lock(&mut tx).await.map_err(db_error)?);
    let live = if before.blocked == next {
        before
    } else {
        let row = db::set(&mut tx, &next, caller.account_id)
            .await
            .map_err(db_error)?;
        record_audit(
            &mut tx,
            caller.account_id,
            Audit::new("names.scripts_changed", "name_settings", "names").change(
                Some(json!({ "blocked_scripts": before.blocked })),
                Some(json!({ "blocked_scripts": next })),
            ),
        )
        .await?;
        cyex_tv_db::outbox::publish_cache_forget(&mut tx, &[NAMES_KEY.to_owned()])
            .await
            .map_err(db_error)?;
        live_of(Some(row))
    };
    tx.commit().await.map_err(sqlx_error)?;
    state.forget_cached(&[NAMES_KEY.to_owned()]);
    let by = saved_by(&mut conn, Some(caller), &live).await?;
    Ok(view(&live, by))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn saved_lists_are_known_sorted_and_leave_one_on() {
        assert_eq!(
            checked(&ids(&["latin", " arabic", "latin"])).unwrap(),
            ids(&["arabic", "latin"])
        );
        assert_eq!(checked(&[]).unwrap(), Vec::<String>::new());
        assert_eq!(
            checked(&ids(&["klingon"])).unwrap_err().code,
            "bad_name_scripts"
        );
        let all: Vec<String> = name_rules::SCRIPTS
            .iter()
            .map(|s| s.id.to_owned())
            .collect();
        let err = checked(&all).unwrap_err();
        assert_eq!(err.message, "At least one script has to stay on.");
    }

    #[test]
    fn names_get_the_right_code() {
        let off = ids(&["cyrillic"]);
        assert_eq!(check_name("Kappa", &off).unwrap(), "Kappa");
        let err = check_name("Привет", &off).unwrap_err();
        assert_eq!(
            (err.code, err.message.as_str()),
            (
                "name_script_off",
                "Names in Cyrillic are switched off for now."
            )
        );
        assert_eq!(check_name("a b", &off).unwrap_err().code, "bad_name");
        assert_eq!(check_name("", &off).unwrap_err().code, "bad_name");
    }

    #[test]
    fn the_view_lists_every_script() {
        let v = view(
            &Live {
                blocked: ids(&["han"]),
                ..Live::default()
            },
            None,
        );
        assert_eq!(v.scripts.len(), name_rules::SCRIPTS.len());
        assert!(!v.scripts.iter().find(|s| s.id == "han").unwrap().enabled);
        assert!(v.scripts.iter().find(|s| s.id == "latin").unwrap().enabled);
        assert_eq!(v.symbols, "_-.:;!?'()<>=+*&#^~");
    }
}
