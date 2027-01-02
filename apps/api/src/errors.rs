//! Error helpers the api modules share: the 400, 403, 404, 409 and 429 answers, the database error
//! and the lookups every route starts with.

use axum::http::StatusCode;
use cyex_tv_auth::AuthError;
use cyex_tv_db::{DbError, audit as db_audit, ids};
use cyex_tv_shared::error::{ApiError, ApiResult};
use cyex_tv_shared::ratelimit::Limiter;
use serde_json::Value;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::limits::AccountLimit;
use crate::state::AppState;

pub fn bad(code: &'static str, message: impl Into<String>) -> ApiError {
    ApiError::new(StatusCode::BAD_REQUEST, code, message)
}

pub fn conflict(code: &'static str, message: &str) -> ApiError {
    ApiError::new(StatusCode::CONFLICT, code, message)
}

/// `429 rate_limited` with what to tell the person.
pub fn rate_limited(message: &str) -> ApiError {
    ApiError::new(StatusCode::TOO_MANY_REQUESTS, "rate_limited", message)
}

/// `rate_limited`, telling the client to wait `wait` (`Retry-After`).
pub fn rate_limited_in(message: &str, wait: std::time::Duration) -> ApiError {
    rate_limited(message).retry_after(wait.as_secs() + u64::from(wait.subsec_nanos() > 0))
}

/// Counts one use of `key` against `limiter`; over the limit it is `429 rate_limited` with the
/// feature's own `message`.
pub fn limited(limiter: &Limiter, key: &str, message: &str) -> ApiResult<()> {
    limiter
        .check(key)
        .map_err(|wait| rate_limited_in(message, wait))
}

/// Counts one use of the per-account `limit` for `key`, at what `account`'s roles allow
/// (`Limits::take`); over it is `429 rate_limited` with the feature's own `message`.
pub fn limited_as(
    state: &AppState,
    limit: AccountLimit,
    key: &str,
    account: Uuid,
    message: &str,
) -> ApiResult<()> {
    state
        .limits
        .take(limit, key, Some(account))
        .map_err(|wait| rate_limited_in(message, wait))
}

pub fn sqlx_error(err: sqlx::Error) -> ApiError {
    db_error(DbError::Sqlx(err))
}

pub fn not_found() -> ApiError {
    ApiError::new(StatusCode::NOT_FOUND, "not_found", "Not found.")
}

/// An app session asked for something its scopes don't cover.
pub fn insufficient_scope() -> ApiError {
    ApiError::new(
        StatusCode::FORBIDDEN,
        "insufficient_scope",
        "This app doesn't have permission for this action. Use cyex.tv instead.",
    )
}

pub fn forbidden(message: &str) -> ApiError {
    ApiError::new(StatusCode::FORBIDDEN, "forbidden", message)
}

/// A database error as an API error with its rule's code.
pub fn db_error(err: DbError) -> ApiError {
    match err {
        DbError::NotFound => not_found(),
        DbError::PersonalSetExists => {
            conflict("personal_set_exists", "You already have a personal set.")
        }
        DbError::InvalidSetKind => bad(
            "invalid_set_kind",
            "Sets of this kind can't be created or edited this way.",
        ),
        DbError::SetFull => conflict("set_full", "The set is full."),
        DbError::CapacityTooLow => conflict(
            "capacity_too_low",
            "The set already contains more emotes than that.",
        ),
        DbError::NameTaken => conflict("name_taken", "That name is already in use in this set."),
        DbError::AlreadyInSet => conflict("already_in_set", "That emote is already in this set."),
        DbError::TooManyNames => conflict(
            "already_in_set",
            "That emote is already in this set under 25 names, the most it can have.",
        ),
        DbError::MemberAmbiguous => conflict(
            "member_ambiguous",
            "This emote is in the set more than once; name the one to change.",
        ),
        DbError::NotApproved => conflict(
            "not_approved",
            "This emote isn't approved yet. Until it is, only channel sets take it, and a private one only its owner's.",
        ),
        DbError::PersonalUseNotApproved(state) => conflict(
            "personal_use_not_approved",
            if state == cyex_tv_shared::model::ApprovalState::Denied {
                "This emote wasn't approved for personal use and can't be added to a personal set."
            } else {
                "This emote isn't approved for personal use yet. Personal sets only allow emotes approved for personal use."
            },
        ),
        DbError::EmoteUnavailable => conflict("emote_unavailable", "This emote can't be used."),
        DbError::RoleNameTaken => conflict("role_name_taken", "A role with that name exists."),
        DbError::UnknownPermission(_) => bad("unknown_permission", "Unknown permission name."),
        DbError::BadStandingSettings(_) => bad(
            "bad_standing_settings",
            "Those standing settings don't fit together. Check the ranges and try again.",
        ),
        DbError::TooManyEditors => crate::editors::too_many_editors(),
        DbError::AlreadyEditor => conflict("already_editor", "That account is already an editor."),
        DbError::CosmeticNameTaken => conflict(
            "name_taken",
            "A badge or paint with that name exists already.",
        ),
        DbError::NotOwned => conflict("not_owned", "You can only use cosmetics the account owns."),
        DbError::CodeTaken => {
            tracing::error!("a new redeem code collided with an existing one");
            ApiError::internal()
        }
        DbError::PendingOrder => conflict(
            "checkout_busy",
            "A checkout for this is starting already. Try again in a moment.",
        ),
        DbError::InvalidVisibility => bad(
            "bad_visibility",
            "Personal sets can't be private, and the global set is always listed.",
        ),
        DbError::GlobalSetInUse => conflict(
            "set_in_use",
            "This global set is active or scheduled. Pick another one first.",
        ),
        DbError::SlugTaken => conflict("slug_taken", "Another event uses that address."),
        DbError::MonthsTaken => conflict(
            "months_taken",
            "There is a subscriber reward for that many months already. Add the cosmetics to it instead.",
        ),
        DbError::CosmeticInReward => conflict(
            "cosmetic_in_reward",
            "One of those cosmetics is in another subscriber reward. Take it out there first.",
        ),
        DbError::GoalTaken => conflict(
            "goal_taken",
            "This event has a gift goal for that many gifts already. Change that one instead.",
        ),
        DbError::CosmeticInGoal => conflict(
            "cosmetic_in_goal",
            "One of those cosmetics is in another gift goal. Take it out there first.",
        ),
        err @ (DbError::IdentityTaken | DbError::PlatformAlreadyLinked | DbError::LastIdentity) => {
            AuthError::from(err).into()
        }
        DbError::Sqlx(err) => {
            tracing::error!(error = %err, "database error");
            ApiError::internal()
        }
    }
}

pub(crate) async fn conn(
    state: &AppState,
) -> ApiResult<sqlx::pool::PoolConnection<sqlx::Postgres>> {
    state.db.acquire().await.map_err(sqlx_error)
}

/// One audit row to write: what was done to what, and how it looked before and after.
pub struct Audit<'a> {
    action: &'a str,
    target_kind: &'a str,
    target_id: &'a str,
    before: Option<Value>,
    after: Option<Value>,
    subject: Option<Uuid>,
}

impl<'a> Audit<'a> {
    pub fn new(action: &'a str, target_kind: &'a str, target_id: &'a str) -> Self {
        Self {
            action,
            target_kind,
            target_id,
            before: None,
            after: None,
            subject: None,
        }
    }

    pub fn change(mut self, before: Option<Value>, after: Option<Value>) -> Self {
        self.before = before;
        self.after = after;
        self
    }

    /// The account whose public activity feed shows the change, if any.
    pub fn subject(mut self, subject: Option<Uuid>) -> Self {
        self.subject = subject;
        self
    }
}

/// Writes `entry` in the caller's transaction. `actor` is the account that acted, or `None` for
/// the system (a payment webhook).
pub async fn record_audit(
    conn: &mut PgConnection,
    actor: impl Into<Option<Uuid>>,
    entry: Audit<'_>,
) -> ApiResult<()> {
    db_audit::write_for(
        conn,
        &db_audit::NewEntry {
            actor: actor.into(),
            action: entry.action,
            target_kind: entry.target_kind,
            target_id: entry.target_id,
            before: entry.before,
            after: entry.after,
        },
        entry.subject,
    )
    .await
    .map_err(db_error)?;
    Ok(())
}

/// Parses an ID from the API. A malformed one names nothing, so it is `not_found`.
pub fn parse_id(raw: &str) -> ApiResult<Uuid> {
    ids::from_text(raw.trim()).ok_or_else(not_found)
}

#[cfg(test)]
mod tests {
    use cyex_tv_shared::ratelimit::{Limiter, Rate};

    use super::*;

    #[test]
    fn limited_passes_until_the_burst_is_used_then_says_the_features_message() {
        let limiter = Limiter::new(Rate::per_hour(2));
        assert!(limited(&limiter, "a", "Slow down.").is_ok());
        assert!(limited(&limiter, "a", "Slow down.").is_ok());
        let err = limited(&limiter, "a", "Slow down.").unwrap_err();
        assert_eq!(err.status, StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(err.code, "rate_limited");
        assert_eq!(err.message, "Slow down.");
        // Another key has its own count.
        assert!(limited(&limiter, "b", "Slow down.").is_ok());
    }
}
