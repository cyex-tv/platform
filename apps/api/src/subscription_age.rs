//! An account's public sub age (owner request, 2026/12/22): whether it is subscribed, since
//! when without a gap, how many days in total, and who gifted the time running now unless the
//! gift was anonymous. `GET /v1/accounts/{id}/subscription` and GraphQL `subscriptionAge`.
//!
//! - Days are whole 24-hour days of UTC time, rounded down, as `SubscriberProgress.totalDays`
//!   counts them. The union of periods comes from one helper
//!   (`subscriber_rewards::subscribed_spans`): overlaps count once, refunded (revoked) periods
//!   never. No period length (30, 31 or 365 days) is assumed here; each period's stored end
//!   decides.
//! - "Still subscribed" is a period that wasn't revoked with `starts_at <= now < ends_at`, as
//!   `account_has_subscription`. Any grace is already in the stored `ends_at` (a day
//!   after the billing end of whatever a renewal follows, ADR 0104), so nothing is added here. Renewals, gifts and codes
//!   queue at or before the last period's end, so they continue a run; any gap ends it.
//! - `totalDays` is `account_subscribed_seconds` (SQL) / 86 400, worked out by its Rust twin
//!   `subscriber_rewards::subscribed_seconds` from the same rows, so it costs no extra query.
//! - Privacy: who sees it is who sees the profile (`accountProfile`). No setting hides
//!   subscriber status today, so a live account's sub age is public. A deleted or blocked
//!   account answers `not_found`, except to itself and to staff who see billing
//!   ([`SEES_HIDDEN`]).
//! - An anonymous gift never names its buyer here, not even to the recipient or staff (staff
//!   have `accountSubscriptionGifts`). The buyer's ID isn't read unless the gift is named.

use chrono::{DateTime, Utc};
use cyex_tv_auth::Caller;
use cyex_tv_db::subscriber_rewards::{self as rewards, Period};
use cyex_tv_db::{accounts, ids, reads, subscriptions};
use cyex_tv_shared::error::ApiResult;
use cyex_tv_shared::model::{AccountSummary, SubscriptionAge, SubscriptionAgeGift};
use cyex_tv_shared::permissions;

use crate::catalog::{db_error, holds_any};
use crate::errors;
use crate::state::AppState;
use crate::views::time;

/// Staff who see a hidden account's sub age: the ones who see its gifts and billing.
pub const SEES_HIDDEN: &[&str] = &[
    permissions::BILLING_VIEW,
    permissions::SUBSCRIPTIONS_MANAGE,
    permissions::SHOP_ORDERS,
];

const DAY_SECONDS: i64 = 86_400;

/// Whole days in `seconds`, rounded down; never negative.
pub fn whole_days(seconds: i64) -> u32 {
    u32::try_from(seconds.max(0) / DAY_SECONDS).unwrap_or(u32::MAX)
}

/// The day math, pure: `(since, streak_days, total_days)` from the account's periods at `now`.
pub fn day_counts(periods: &[Period], now: DateTime<Utc>) -> (Option<DateTime<Utc>>, u32, u32) {
    // A period that starts this very instant runs but has no time yet: its run begins now.
    let since = rewards::streak_since(periods, now)
        .or_else(|| rewards::running_at(periods, now).then_some(now));
    let streak = since.map_or(0, |s| whole_days((now - s).num_seconds()));
    let total = whole_days(rewards::subscribed_seconds(periods, now));
    (since, streak, total)
}

/// The account's sub age as `caller` may see it; `None` when the account is unknown, or hidden
/// from this caller.
pub async fn subscription_age(
    state: &AppState,
    caller: Option<&Caller>,
    account_id: &str,
) -> ApiResult<Option<SubscriptionAge>> {
    let Some(id) = ids::from_text(account_id.trim()) else {
        return Ok(None);
    };
    let mut conn = errors::conn(state).await?;
    let Some(account) = accounts::get(&mut conn, id).await.map_err(db_error)? else {
        return Ok(None);
    };
    // The same accounts the public profile hides.
    if account.deleted_at.is_some() || account.blocked_at.is_some() {
        let sees = match caller {
            Some(c) if c.account_id == id => true,
            Some(c) => holds_any(&mut conn, c, SEES_HIDDEN).await?,
            None => false,
        };
        if !sees {
            return Ok(None);
        }
    }
    let rows = subscriptions::age_periods(&mut conn, id)
        .await
        .map_err(db_error)?;
    let now = Utc::now();
    let periods: Vec<Period> = rows
        .iter()
        .map(|r| Period {
            starts_at: r.starts_at,
            ends_at: r.ends_at,
            revoked: false,
        })
        .collect();
    let (since, streak_days, total_days) = day_counts(&periods, now);
    // The period running now; the latest started if two overlap.
    let current = rows
        .iter()
        .filter(|r| r.starts_at <= now && r.ends_at > now)
        .max_by_key(|r| r.starts_at);
    let gift = match current {
        Some(r) if r.gifted => {
            // A deleted (or erased) or blocked gifter is treated as anonymous: the query only
            // names a buyer whose account is live, and a buyer without a public summary is
            // never shown either. Their ID goes nowhere.
            let gifter = match r.gifter_id {
                Some(buyer) => reads::summaries(&mut conn, &[buyer])
                    .await
                    .map_err(db_error)?
                    .get(&buyer)
                    .map(AccountSummary::from),
                None => None,
            };
            Some(SubscriptionAgeGift {
                anonymous: gifter.is_none(),
                gifter,
            })
        }
        _ => None,
    };
    Ok(Some(SubscriptionAge {
        subscribed: since.is_some(),
        since: since.map(time),
        streak_days,
        total_days,
        gift,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration;

    fn at(s: &str) -> DateTime<Utc> {
        s.parse().unwrap()
    }

    fn p(start: &str, end: &str) -> Period {
        Period {
            starts_at: at(start),
            ends_at: at(end),
            revoked: false,
        }
    }

    #[test]
    fn whole_days_round_down_and_never_go_negative() {
        assert_eq!(whole_days(0), 0);
        assert_eq!(whole_days(DAY_SECONDS - 1), 0);
        assert_eq!(whole_days(DAY_SECONDS), 1);
        assert_eq!(whole_days(10 * DAY_SECONDS + 5), 10);
        assert_eq!(whole_days(-5), 0);
    }

    #[test]
    fn never_subscribed_is_all_zero() {
        assert_eq!(day_counts(&[], at("2026-12-22T00:00:00Z")), (None, 0, 0));
    }

    #[test]
    fn a_period_starting_now_is_subscribed_with_no_days_yet() {
        let now = at("2026-12-22T00:00:00Z");
        let periods = [p("2026-12-22T00:00:00Z", "2027-01-22T00:00:00Z")];
        assert_eq!(day_counts(&periods, now), (Some(now), 0, 0));
    }

    #[test]
    fn a_running_period_counts_from_its_start() {
        let now = at("2026-12-22T12:00:00Z");
        let periods = [p("2026-12-01T12:00:00Z", "2026-12-31T12:00:00Z")];
        assert_eq!(
            day_counts(&periods, now),
            (Some(at("2026-12-01T12:00:00Z")), 21, 21)
        );
        // An hour short of a full day is still the day before.
        let early = now - Duration::hours(1);
        assert_eq!(day_counts(&periods, early).1, 20);
    }

    #[test]
    fn a_renewal_that_follows_on_or_overlaps_continues_the_run() {
        let now = at("2026-12-22T00:00:00Z");
        // Back to back, then one overlapping its predecessor by a day: one run, counted once.
        let periods = [
            p("2026-10-01T00:00:00Z", "2026-10-31T00:00:00Z"),
            p("2026-10-31T00:00:00Z", "2026-12-01T00:00:00Z"),
            p("2026-11-30T00:00:00Z", "2026-12-31T00:00:00Z"),
        ];
        let (since, streak, total) = day_counts(&periods, now);
        assert_eq!(since, Some(at("2026-10-01T00:00:00Z")));
        assert_eq!(streak, 82);
        assert_eq!(total, 82);
    }

    #[test]
    fn a_gap_starts_a_new_run_and_keeps_the_total() {
        let now = at("2026-12-22T00:00:00Z");
        let periods = [
            p("2026-09-01T00:00:00Z", "2026-10-01T00:00:00Z"),
            // A second's gap is a gap: no grace is added past the stored end.
            p("2026-12-01T00:00:01Z", "2026-12-31T00:00:01Z"),
        ];
        let (since, streak, total) = day_counts(&periods, now);
        assert_eq!(since, Some(at("2026-12-01T00:00:01Z")));
        assert_eq!(streak, 20);
        assert_eq!(total, 30 + 20);
    }

    #[test]
    fn lapsed_keeps_the_total_without_a_run() {
        let now = at("2026-12-22T00:00:00Z");
        let periods = [p("2026-09-01T00:00:00Z", "2026-10-01T00:00:00Z")];
        assert_eq!(day_counts(&periods, now), (None, 0, 30));
        // Ending exactly now is over.
        let ended = [p("2026-12-12T00:00:00Z", "2026-12-22T00:00:00Z")];
        assert_eq!(day_counts(&ended, now), (None, 0, 10));
    }

    #[test]
    fn refunded_time_never_counts_and_can_break_the_run() {
        let now = at("2026-12-22T00:00:00Z");
        let mut refunded = p("2026-11-01T00:00:00Z", "2026-12-01T00:00:00Z");
        refunded.revoked = true;
        let periods = [
            p("2026-10-01T00:00:00Z", "2026-11-01T00:00:00Z"),
            refunded,
            p("2026-12-01T00:00:00Z", "2026-12-31T00:00:00Z"),
        ];
        let (since, streak, total) = day_counts(&periods, now);
        assert_eq!(since, Some(at("2026-12-01T00:00:00Z")));
        assert_eq!(streak, 21);
        assert_eq!(total, 31 + 21);
    }

    #[test]
    fn days_are_utc_instants_not_calendar_days() {
        // 23:30 to 00:30 the next day is an hour, not a day, in every time zone.
        let periods = [p("2026-12-21T23:30:00Z", "2027-01-21T23:30:00Z")];
        assert_eq!(day_counts(&periods, at("2026-12-22T00:30:00Z")).1, 0);
        assert_eq!(day_counts(&periods, at("2026-12-22T23:30:00Z")).1, 1);
    }
}
