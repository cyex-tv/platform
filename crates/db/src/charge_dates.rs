//! When a renewing subscription is charged next (ADR 0117): free days go first, so the charge
//! comes when everything the account has runs out. Time lives in `subscriptions` (periods), the
//! charge at the provider; this module decides the date, and the worker sets it there
//! ([`SYNC_JOB`]), because no database connection waits for a provider.
//!
//! The job names an account, not a date: whoever runs it works out the date again from what the
//! account has by then. So a job run twice, late or out of order ends at the same date, and days
//! that were refunded meanwhile are left out.

use chrono::{DateTime, Duration, Utc};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::error::DbResult;
use crate::polar_subscriptions::{self, PolarSubscriptionRow};
use crate::subscriptions;

/// The worker job that sets the date of the next charge at the provider (payload `account_id`).
pub const SYNC_JOB: &str = "subscription.charge_sync";
/// Tries it gets, the most a job may have. With the jobs' backoff (an hour at most) that is almost
/// four days; failed ones are queued again after that.
pub const SYNC_ATTEMPTS: i32 = 100;
/// In the payload of a job whose date the provider won't take: it asks for none any more, and only
/// finishes what else is left to do.
pub const REFUSED: &str = "refused";

/// A difference below this isn't worth a move: a renewal that is paid an hour late, or a trial
/// rounded up to whole days. A day given is always more.
const SLACK_HOURS: i64 = 23;
/// Two dates this close are the same charge.
const SAME_HOURS: i64 = 1;
/// The furthest ahead a charge is set: Stripe takes up to 730 days. What is over that is moved on
/// when the date comes closer.
pub const AHEAD_DAYS: i64 = 729;
/// How long after a move to [`AHEAD_DAYS`] the rest follows.
const STEP_DAYS: i64 = 60;
/// How long before a charge its date may still move towards today: when days are taken back, nobody
/// is charged without this much notice.
pub const NOTICE_HOURS: i64 = 72;

/// How long somebody has to change a subscription at the provider before another may.
const LEASE_SECS: i32 = 90;

/// What decides the date of a charge.
#[derive(Clone, Copy, Debug)]
pub struct Charge {
    /// When the provider charges next.
    pub due: DateTime<Utc>,
    /// The last move of the charge: from and to. Over when `due` is another date by now.
    pub moved: Option<(DateTime<Utc>, DateTime<Utc>)>,
    /// When everything the account has runs out.
    pub free_until: DateTime<Utc>,
    pub now: DateTime<Utc>,
}

/// A new date for a charge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Move {
    pub to: DateTime<Utc>,
    /// When it was due before any free days; `None` when it is back there.
    pub from: Option<DateTime<Utc>>,
}

fn same(a: DateTime<Utc>, b: DateTime<Utc>) -> bool {
    (a - b).abs() <= Duration::hours(SAME_HOURS)
}

/// When a charge now due at `due` was due before it was put off, while it is: until the provider
/// has another date.
pub fn put_off_from(
    due: DateTime<Utc>,
    moved: Option<(DateTime<Utc>, DateTime<Utc>)>,
) -> Option<DateTime<Utc>> {
    moved.filter(|(_, to)| same(*to, due)).map(|(from, _)| from)
}

impl Move {
    /// Whether a charge due at `due` is where this moves it.
    pub fn reached(&self, due: DateTime<Utc>) -> bool {
        same(self.to, due)
    }
}

impl Charge {
    fn put_off_from(&self) -> Option<DateTime<Utc>> {
        put_off_from(self.due, self.moved)
    }

    /// The date the charge should have instead, if it should have another.
    ///
    /// Later: to the end of everything the account has. Earlier: only a charge we put off, when
    /// days were taken back; never before the date it had first, nor with less than
    /// [`NOTICE_HOURS`] of notice.
    pub fn next(&self) -> Option<Move> {
        let put_off = self.put_off_from();
        let slack = Duration::hours(SLACK_HOURS);
        if self.free_until >= self.due + slack {
            let to = self.free_until.min(self.now + Duration::days(AHEAD_DAYS));
            return (to >= self.due + slack).then_some(Move {
                to,
                from: Some(put_off.unwrap_or(self.due)),
            });
        }
        let from = put_off?;
        let to = self
            .free_until
            .max(from)
            .max(self.now + Duration::hours(NOTICE_HOURS));
        (to < self.due - Duration::hours(SAME_HOURS)).then_some(Move {
            to,
            from: (!same(to, from)).then_some(from),
        })
    }
}

/// The account's subscription whose charge can have another date: it renews, and no payment is
/// outstanding. With when everything the account has runs out.
async fn renewing(
    conn: &mut PgConnection,
    account: Uuid,
) -> DbResult<Option<(PolarSubscriptionRow, DateTime<Utc>)>> {
    let Some(row) = polar_subscriptions::live_of_account(conn, account)
        .await?
        .filter(|r| matches!(r.status.as_str(), "active" | "trialing") && !r.cancel_at_period_end)
    else {
        return Ok(None);
    };
    let free_until = subscriptions::next_start(conn, account).await?;
    Ok(Some((row, free_until)))
}

/// The date the charge of `row` should have instead, if it should have another.
fn wanted(row: &PolarSubscriptionRow, free_until: DateTime<Utc>) -> Option<Move> {
    Charge {
        due: row.current_period_end?,
        moved: row.charge_moved(),
        free_until,
        now: Utc::now(),
    }
    .next()
}

/// Queues [`SYNC_JOB`] when the account's next charge should have another date, or a switch of
/// plan still has to be planned again. Called in the transaction that gave or took the days, so
/// neither happens without the other. It only reads the subscription: a webhook locks that before
/// the account.
pub async fn ask(conn: &mut PgConnection, account: Uuid) -> DbResult<bool> {
    let Some((row, free_until)) = renewing(conn, account).await? else {
        return Ok(false);
    };
    let needed = wanted(&row, free_until).is_some() || row.charge_switch_to.is_some();
    if needed {
        queue(conn, account, Duration::zero()).await?;
    }
    Ok(needed)
}

/// Queues [`SYNC_JOB`], due after `wait`.
pub async fn queue(conn: &mut PgConnection, account: Uuid, wait: Duration) -> DbResult<i64> {
    let payload = serde_json::json!({ "account_id": crate::ids::to_text(account) });
    queue_again(conn, &payload, wait).await
}

/// Queues a [`SYNC_JOB`] that had to wait, with what it knew.
pub async fn queue_again(
    conn: &mut PgConnection,
    payload: &serde_json::Value,
    wait: Duration,
) -> DbResult<i64> {
    crate::jobs::enqueue_in(conn, SYNC_JOB, payload, SYNC_ATTEMPTS, wait).await
}

/// The date the account's charge is being moved to, while the worker hasn't got the provider to
/// take it yet. `None` when nothing is on its way, or the provider won't have it ([`REFUSED`]).
pub async fn on_its_way(
    conn: &mut PgConnection,
    row: &PolarSubscriptionRow,
) -> DbResult<Option<DateTime<Utc>>> {
    let queued: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM jobs
                         WHERE kind = $1 AND state IN ('queued', 'running', 'failed')
                           AND payload ->> 'account_id' = $2 AND payload -> $3 IS NULL
                           AND run_after < now() + interval '1 day')",
    )
    .bind(SYNC_JOB)
    .bind(crate::ids::to_text(row.account_id))
    .bind(REFUSED)
    .fetch_one(&mut *conn)
    .await?;
    if !queued {
        return Ok(None);
    }
    let free_until = subscriptions::next_start(conn, row.account_id).await?;
    Ok(wanted(row, free_until).map(|m| m.to))
}

/// What a [`SYNC_JOB`] found.
#[derive(Clone, Debug)]
pub enum Work {
    /// Nothing renews: the days run after what is paid for.
    Nothing,
    /// Not now: another worker is at it, or a checkout that takes the subscription over can still
    /// be paid and was made with the date it has.
    Later(Duration),
    Ready {
        row: Box<PolarSubscriptionRow>,
        free_until: DateTime<Utc>,
        /// What [`let_go`] gives back.
        lease: DateTime<Utc>,
    },
}

/// Starts a [`SYNC_JOB`]: reads what the account has and takes the subscription's lease. Nothing is
/// held afterwards; [`let_go`] gives the lease back, or it runs out.
pub async fn begin(conn: &mut PgConnection, account: Uuid) -> DbResult<Work> {
    let Some((row, _)) = renewing(conn, account).await? else {
        return Ok(Work::Nothing);
    };
    let moving: Option<DateTime<Utc>> = sqlx::query_scalar(
        "SELECT max(coalesce(checkout_expires_at, created_at + interval '1 day'))
           FROM polar_subscriptions
          WHERE moves_from = $1 AND status = 'pending' AND polar_subscription_id IS NULL
            AND coalesce(checkout_expires_at, created_at + interval '1 day') > now()",
    )
    .bind(row.id)
    .fetch_one(&mut *conn)
    .await?;
    if let Some(until) = moving {
        return Ok(Work::Later(until - Utc::now() + Duration::minutes(5)));
    }
    let Some(lease) = take(conn, row.id).await? else {
        return Ok(Work::Later(Duration::seconds(i64::from(LEASE_SECS))));
    };
    // Read again: who had it before may have changed it.
    match renewing(conn, account).await? {
        Some((now, free_until)) if now.id == row.id => Ok(Work::Ready {
            row: Box::new(now),
            free_until,
            lease,
        }),
        _ => {
            let_go(conn, row.id, lease).await?;
            Ok(Work::Nothing)
        }
    }
}

/// Takes the lease of a subscription, for changing it at its provider. `None` while another has
/// it. [`let_go`] gives it back, or it runs out.
pub async fn take(conn: &mut PgConnection, id: Uuid) -> DbResult<Option<DateTime<Utc>>> {
    Ok(sqlx::query_scalar(
        "UPDATE polar_subscriptions SET charge_sync_until = now() + make_interval(secs => $2)
          WHERE id = $1 AND (charge_sync_until IS NULL OR charge_sync_until < now())
          RETURNING charge_sync_until",
    )
    .bind(id)
    .bind(f64::from(LEASE_SECS))
    .fetch_optional(conn)
    .await?)
}

/// Gives the `lease` of [`begin`] or [`take`] back, unless it ran out and is another's by now.
pub async fn let_go(conn: &mut PgConnection, id: Uuid, lease: DateTime<Utc>) -> DbResult<()> {
    sqlx::query(
        "UPDATE polar_subscriptions SET charge_sync_until = NULL
          WHERE id = $1 AND charge_sync_until = $2",
    )
    .bind(id)
    .bind(lease)
    .execute(conn)
    .await?;
    Ok(())
}

/// Writes down what the provider is about to be asked for: the move, and the product of the switch
/// of plan (`switch_to`) that goes away with it. Before the call, as its answer may never come: any
/// later job finds both. `false`, with nothing written, when the subscription doesn't renew any more.
pub async fn intend(
    conn: &mut PgConnection,
    id: Uuid,
    made: Move,
    switch_to: Option<&str>,
) -> DbResult<bool> {
    let done = sqlx::query(
        "UPDATE polar_subscriptions
            SET charge_move_from = $2, charge_move_to = $3,
                charge_switch_to = coalesce($4, charge_switch_to), updated_at = now()
          WHERE id = $1 AND status IN ('active', 'trialing') AND NOT cancel_at_period_end",
    )
    .bind(id)
    .bind(made.from)
    .bind(made.to)
    .bind(switch_to)
    .execute(conn)
    .await?;
    Ok(done.rows_affected() > 0)
}

/// The move the provider was asked for wasn't made, and won't be.
pub async fn give_up(conn: &mut PgConnection, id: Uuid) -> DbResult<()> {
    sqlx::query(
        "UPDATE polar_subscriptions
            SET charge_move_from = NULL, charge_move_to = NULL, updated_at = now()
          WHERE id = $1",
    )
    .bind(id)
    .execute(conn)
    .await?;
    Ok(())
}

/// A subscription that takes over one whose charge was put off is put off from the same date, `from`:
/// days that are taken back later still bring its charge back there.
pub async fn carry_over(
    conn: &mut PgConnection,
    id: Uuid,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
) -> DbResult<()> {
    if same(from, to) || from > to {
        return Ok(());
    }
    sqlx::query(
        "UPDATE polar_subscriptions SET charge_moved_from = $2, charge_moved_to = $3 WHERE id = $1",
    )
    .bind(id)
    .bind(from)
    .bind(to)
    .execute(conn)
    .await?;
    Ok(())
}

/// The provider took the new date: the subscription has it, access lasts until the payment, and
/// days that came or went meanwhile queue the next move. `seen_at` is how new the provider's answer
/// is, so an older event doesn't bring the old date back. A subscription that isn't renewing any
/// more keeps what it has. Returns whether that was news: `false` when the row had it all.
pub async fn finish(
    conn: &mut PgConnection,
    id: Uuid,
    made: Move,
    seen_at: Option<DateTime<Utc>>,
) -> DbResult<bool> {
    let account: Option<Uuid> = sqlx::query_scalar(
        "UPDATE polar_subscriptions
            SET status = 'trialing', current_period_end = $2,
                charge_moved_from = $3, charge_moved_to = CASE WHEN $3 IS NOT NULL THEN $2 END,
                charge_move_from = NULL, charge_move_to = NULL,
                pending_applies_at = CASE WHEN pending_plan IS NOT NULL THEN $2 END,
                polar_modified_at = greatest(polar_modified_at, $4), updated_at = now()
          WHERE id = $1 AND status IN ('active', 'trialing')
            AND (current_period_end IS DISTINCT FROM $2 OR charge_moved_from IS DISTINCT FROM $3
                 OR charge_move_to IS NOT NULL)
          RETURNING account_id",
    )
    .bind(id)
    .bind(made.to)
    .bind(made.from)
    .bind(seen_at)
    .fetch_optional(&mut *conn)
    .await?;
    let Some(account) = account else {
        return Ok(false);
    };
    subscriptions::cover_renewal(conn, account, made.to).await?;
    if let Some((row, free_until)) = renewing(conn, account).await? {
        if wanted(&row, free_until).is_some() {
            queue(conn, account, Duration::zero()).await?;
        } else if free_until > made.to + Duration::hours(SLACK_HOURS) {
            // More days than a charge can be put off by at once: on when the date is closer.
            queue(conn, account, Duration::days(STEP_DAYS)).await?;
        }
    }
    Ok(true)
}

/// Queues the [`SYNC_JOB`]s that failed again, an hour after they did, and returns how many.
pub async fn requeue_failed(conn: &mut PgConnection) -> DbResult<u64> {
    let done = sqlx::query(
        "UPDATE jobs SET state = 'queued', attempts = 0, run_after = now(), updated_at = now()
          WHERE kind = $1 AND state = 'failed' AND updated_at < now() - interval '1 hour'",
    )
    .bind(SYNC_JOB)
    .execute(conn)
    .await?;
    Ok(done.rows_affected())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc)
    }

    /// A subscription charged on 2027/02/01, seen on 2027/01/10.
    fn charge(free_until: &str) -> Charge {
        Charge {
            due: at("2027-02-01T10:00:00Z"),
            moved: None,
            free_until: at(free_until),
            now: at("2027-01-10T08:00:00Z"),
        }
    }

    fn put_off(free_until: &str) -> Charge {
        Charge {
            due: at("2027-03-03T10:00:00Z"),
            moved: Some((at("2027-02-01T10:00:00Z"), at("2027-03-03T10:00:00Z"))),
            ..charge(free_until)
        }
    }

    #[test]
    fn free_days_put_the_charge_off_by_their_length() {
        assert_eq!(
            charge("2027-03-03T10:00:00Z").next(),
            Some(Move {
                to: at("2027-03-03T10:00:00Z"),
                from: Some(at("2027-02-01T10:00:00Z")),
            })
        );
        // One day is enough.
        assert!(charge("2027-02-02T10:00:00Z").next().is_some());
        // A renewal paid a few hours late isn't a free day.
        assert_eq!(charge("2027-02-01T15:00:00Z").next(), None);
        assert_eq!(charge("2027-02-01T10:00:00Z").next(), None);
    }

    #[test]
    fn a_charge_nobody_put_off_never_comes_earlier() {
        // Renewed already at the provider, its payment still on its way to us.
        assert_eq!(charge("2027-01-12T10:00:00Z").next(), None);
        // Put off once, and renewed since: that move is over.
        let over = Charge {
            due: at("2027-04-03T10:00:00Z"),
            ..put_off("2027-01-12T10:00:00Z")
        };
        assert_eq!(over.put_off_from(), None);
        assert_eq!(over.next(), None);
    }

    #[test]
    fn more_days_keep_the_first_date() {
        assert_eq!(
            put_off("2027-04-02T10:00:00Z").next(),
            Some(Move {
                to: at("2027-04-02T10:00:00Z"),
                from: Some(at("2027-02-01T10:00:00Z")),
            })
        );
        // Asked again with nothing new: nothing.
        assert_eq!(put_off("2027-03-03T10:00:00Z").next(), None);
    }

    #[test]
    fn days_taken_back_bring_it_back_to_its_first_date() {
        assert_eq!(
            put_off("2027-02-01T10:00:00Z").next(),
            Some(Move {
                to: at("2027-02-01T10:00:00Z"),
                from: None,
            })
        );
        // One of two sources: only its days.
        assert_eq!(
            put_off("2027-02-11T10:00:00Z").next(),
            Some(Move {
                to: at("2027-02-11T10:00:00Z"),
                from: Some(at("2027-02-01T10:00:00Z")),
            })
        );
        // Everything else ended too (a refund of all of it): still not before the first date.
        assert_eq!(
            put_off("2027-01-10T08:00:00Z").next().map(|m| m.to),
            Some(at("2027-02-01T10:00:00Z"))
        );
    }

    #[test]
    fn nobody_is_charged_without_notice() {
        // The first date has passed: the days were running when they were taken back.
        let late = Charge {
            now: at("2027-02-15T09:00:00Z"),
            ..put_off("2027-02-15T09:00:00Z")
        };
        assert_eq!(
            late.next(),
            Some(Move {
                to: at("2027-02-18T09:00:00Z"),
                from: Some(at("2027-02-01T10:00:00Z")),
            })
        );
        // The charge is sooner than that anyway: it stays.
        let close = Charge {
            now: at("2027-03-01T12:00:00Z"),
            ..put_off("2027-03-01T12:00:00Z")
        };
        assert_eq!(close.next(), None);
    }

    #[test]
    fn years_of_days_are_set_in_steps() {
        let far = charge("2035-01-01T00:00:00Z");
        let first = far.next().unwrap();
        assert_eq!(first.to, far.now + Duration::days(AHEAD_DAYS));
        let then = Charge {
            due: first.to,
            moved: Some((far.due, first.to)),
            ..far
        };
        // As far as it goes for now.
        assert_eq!(then.next(), None);
        // Two months on it goes further, and still knows its first date.
        let on = Charge {
            now: far.now + Duration::days(60),
            ..then
        };
        let second = on.next().unwrap();
        assert_eq!(second.to, first.to + Duration::days(60));
        assert_eq!(second.from, Some(far.due));
    }

    /// Whatever is given and taken back in any order, the charge ends at the same date.
    #[test]
    fn the_date_doesnt_depend_on_the_order() {
        let start = charge("2027-02-01T10:00:00Z");
        let apply = |ends: &[&str]| {
            let mut c = start;
            for end in ends {
                c.free_until = at(end);
                if let Some(m) = c.next() {
                    c.due = m.to;
                    c.moved = m.from.map(|from| (from, m.to));
                }
            }
            c.due
        };
        let a = "2027-02-08T10:00:00Z";
        let b = "2027-03-03T10:00:00Z";
        let both = "2027-03-10T10:00:00Z";
        assert_eq!(apply(&[a, both, a]), at(a));
        assert_eq!(apply(&[b, both, a]), at(a));
        assert_eq!(apply(&[both, both, both]), at(both));
        assert_eq!(apply(&[a, both, "2027-02-01T10:00:00Z"]), start.due);
    }
}
