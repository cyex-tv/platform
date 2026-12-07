//! Unlocked emote slots (ADR 0057): how many slots an account's channel sets may have.
//!
//! - Everyone starts at [`SET_SLOTS_BASE`]. The first subscribed moment unlocks [`SET_SLOTS_STEP`]
//!   more, and every whole month of subscribed time (the months subscriber rewards count:
//!   [`crate::subscriber_rewards::MONTH_SECONDS`], refunded periods left out) another step, up to
//!   [`SET_SLOTS_MAX`]. Rule: [`unlocked`]; the same in SQL: `account_set_slots`.
//! - The number is stored (`accounts.set_slots_unlocked`) and only ever goes up: a lapse or a
//!   refund never takes slots back.
//! - Raising it ([`raise`]) moves every channel set of the account that sat at the old number to
//!   the new one; a set its owner set lower, or staff set higher, keeps its number. It is raised
//!   wherever subscribed time is added and by the twice-daily subscriber run ([`raise_due`]).

use serde_json::json;
use sqlx::{Connection, PgConnection};
use uuid::Uuid;

use crate::audit;
use crate::error::DbResult;
use crate::subscriber_rewards::MONTH_SECONDS;

/// Slots every account has.
pub const SET_SLOTS_BASE: i32 = 1000;
/// Slots the first subscribed moment and every subscribed month after it unlock.
pub const SET_SLOTS_STEP: i32 = 50;
/// The most slots subscribed time unlocks.
pub const SET_SLOTS_MAX: i32 = 2500;
/// The audit action of a raise. Not a billing action: every staff member with the audit log sees it.
pub const RAISED_ACTION: &str = "account.set_slots_unlocked";

// Pure rules

/// What subscribed time unlocks: [`SET_SLOTS_BASE`] when no period ever started (`started`),
/// else one step for starting and one for every whole month in `months`, at most [`SET_SLOTS_MAX`].
pub fn unlocked(started: bool, months: u32) -> i32 {
    if !started {
        return SET_SLOTS_BASE;
    }
    let steps = i64::from(months) + 1;
    let slots = i64::from(SET_SLOTS_BASE) + i64::from(SET_SLOTS_STEP) * steps;
    i32::try_from(slots.min(i64::from(SET_SLOTS_MAX))).unwrap_or(SET_SLOTS_MAX)
}

/// The next number after `slots`, or `None` at [`SET_SLOTS_MAX`].
pub fn next_after(slots: i32) -> Option<i32> {
    (slots < SET_SLOTS_MAX).then(|| (slots + SET_SLOTS_STEP).min(SET_SLOTS_MAX))
}

/// Subscribed seconds at which `slots` is unlocked (the start of its month): 0 for the first step
/// (and below it), else one month per step after the first.
pub fn seconds_for(slots: i32) -> i64 {
    let steps = i64::from((slots - SET_SLOTS_BASE).max(0) / SET_SLOTS_STEP);
    (steps - 1).max(0) * MONTH_SECONDS
}

// Reads

/// An account's subscribed time, as far as slots are concerned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Standing {
    /// What is stored: unlocked so far.
    pub stored: i32,
    /// A period (not refunded) has started.
    pub started: bool,
    /// Subscribed seconds so far.
    pub seconds: i64,
    /// A period is running now.
    pub running: bool,
}

impl Standing {
    /// What the account has unlocked: the stored number, or more when its time earned more
    /// and it wasn't raised yet.
    pub fn unlocked(&self) -> i32 {
        let months = crate::subscriber_rewards::months_of(self.seconds);
        self.stored.max(unlocked(self.started, months))
    }
}

/// `account`'s [`Standing`] now.
pub async fn standing(conn: &mut PgConnection, account: Uuid) -> DbResult<Standing> {
    let (stored, started, seconds, running): (i32, bool, i64, bool) = sqlx::query_as(
        "SELECT a.set_slots_unlocked,
                EXISTS (SELECT 1 FROM account_subscriptions s
                         WHERE s.account_id = a.id AND s.revoked_at IS NULL
                           AND s.starts_at <= now()),
                account_subscribed_seconds(a.id, now()),
                EXISTS (SELECT 1 FROM account_subscriptions s
                         WHERE s.account_id = a.id AND s.revoked_at IS NULL
                           AND s.starts_at <= now() AND s.ends_at > now())
           FROM accounts a
          WHERE a.id = $1",
    )
    .bind(account)
    .fetch_one(conn)
    .await?;
    Ok(Standing {
        stored,
        started,
        seconds,
        running,
    })
}

// Raising

/// A raise: the number before and after, and the channel sets that moved with it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Raised {
    pub old: i32,
    pub new: i32,
    pub moved: Vec<Uuid>,
}

/// Raises `account`'s unlocked slots to what its subscribed time unlocks, when that is more than
/// stored: stores it, moves its channel sets at the old number to the new one and audits it
/// once, in a nested transaction. `None` when nothing changed.
pub async fn raise(conn: &mut PgConnection, account: Uuid) -> DbResult<Option<Raised>> {
    let now = standing(conn, account).await?;
    let want = now.unlocked();
    if want <= now.stored {
        return Ok(None);
    }
    let mut tx = conn.begin().await?;
    // The row lock makes two raises at once wait for each other; the second finds nothing to do.
    let old: Option<i32> = sqlx::query_scalar(
        "WITH o AS (SELECT id, set_slots_unlocked FROM accounts WHERE id = $1 FOR UPDATE)
         UPDATE accounts a SET set_slots_unlocked = $2
           FROM o
          WHERE a.id = o.id AND o.set_slots_unlocked < $2
          RETURNING o.set_slots_unlocked",
    )
    .bind(account)
    .bind(want)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(old) = old else {
        return Ok(None);
    };
    let moved: Vec<Uuid> = sqlx::query_scalar(
        "UPDATE emote_sets SET capacity = $3, updated_at = now()
          WHERE owner_account_id = $1 AND kind = 'channel' AND capacity = $2
          RETURNING id",
    )
    .bind(account)
    .bind(old)
    .bind(want)
    .fetch_all(&mut *tx)
    .await?;
    let target = crate::ids::to_text(account);
    audit::write(
        &mut tx,
        &audit::NewEntry {
            actor: None,
            action: RAISED_ACTION,
            target_kind: "account",
            target_id: &target,
            before: Some(json!({ "set_slots_unlocked": old })),
            after: Some(json!({
                "set_slots_unlocked": want,
                "moved_set_ids": moved.iter().map(|id| crate::ids::to_text(*id)).collect::<Vec<_>>(),
            })),
        },
    )
    .await?;
    tx.commit().await?;
    Ok(Some(Raised {
        old,
        new: want,
        moved,
    }))
}

/// Raises every account whose subscribed time unlocked more than it has stored, `batch` accounts
/// looked at per transaction (only accounts with a started period and room to grow). Months grow
/// while a period runs, so this also reaches accounts whose subscription lapsed since the last
/// run. Returns how many accounts were raised.
pub async fn raise_due(conn: &mut PgConnection, batch: i64) -> DbResult<usize> {
    let mut after: Option<Uuid> = None;
    let mut raised = 0;
    loop {
        let page: Vec<(Uuid, bool)> = sqlx::query_as(
            "SELECT p.id, account_set_slots(p.id) > p.set_slots_unlocked
               FROM (SELECT a.id, a.set_slots_unlocked FROM accounts a
                      WHERE a.set_slots_unlocked < $3
                        AND ($1::uuid IS NULL OR a.id > $1)
                        AND EXISTS (SELECT 1 FROM account_subscriptions s
                                     WHERE s.account_id = a.id AND s.revoked_at IS NULL
                                       AND s.starts_at <= now())
                      ORDER BY a.id
                      LIMIT $2) p
              ORDER BY p.id",
        )
        .bind(after)
        .bind(batch)
        .bind(SET_SLOTS_MAX)
        .fetch_all(&mut *conn)
        .await?;
        let Some(last) = page.last() else {
            break;
        };
        after = Some(last.0);
        let due: Vec<Uuid> = page.iter().filter(|(_, d)| *d).map(|(id, _)| *id).collect();
        if !due.is_empty() {
            let mut tx = conn.begin().await?;
            for account in due {
                if raise(&mut tx, account).await?.is_some() {
                    raised += 1;
                }
            }
            tx.commit().await?;
        }
        if i64::try_from(page.len()).unwrap_or(i64::MAX) < batch {
            break;
        }
    }
    Ok(raised)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::subscriber_rewards::months_of;

    const DAY: i64 = 86_400;

    fn at(started: bool, seconds: i64) -> i32 {
        unlocked(started, months_of(seconds))
    }

    #[test]
    fn subscribed_time_unlocks_fifty_a_month_up_to_the_most() {
        assert_eq!(at(false, 0), 1000, "never subscribed");
        assert_eq!(at(true, 0), 1050, "just subscribed");
        assert_eq!(at(true, 29 * DAY), 1050);
        assert_eq!(at(true, 30 * DAY), 1100);
        assert_eq!(at(true, 59 * DAY), 1100);
        assert_eq!(at(true, 60 * DAY), 1150);
        assert_eq!(at(true, 29 * MONTH_SECONDS), 2500, "the 30th month");
        assert_eq!(at(true, 28 * MONTH_SECONDS), 2450);
        assert_eq!(at(true, 400 * MONTH_SECONDS), 2500, "never above the most");
        assert_eq!(unlocked(true, u32::MAX), SET_SLOTS_MAX);
    }

    #[test]
    fn the_next_step_and_when_it_comes() {
        assert_eq!(next_after(1000), Some(1050));
        assert_eq!(next_after(1050), Some(1100));
        assert_eq!(next_after(2450), Some(2500));
        assert_eq!(next_after(2500), None);
        assert_eq!(seconds_for(1050), 0);
        assert_eq!(seconds_for(1100), MONTH_SECONDS);
        assert_eq!(seconds_for(2500), 29 * MONTH_SECONDS);
        for months in 0..40 {
            let slots = unlocked(true, months);
            assert!(months_of(seconds_for(slots)) <= months);
            assert_eq!(unlocked(true, months_of(seconds_for(slots))), slots);
        }
    }

    #[test]
    fn what_is_stored_is_never_lowered() {
        let refunded = Standing {
            stored: 1300,
            started: false,
            seconds: 0,
            running: false,
        };
        assert_eq!(refunded.unlocked(), 1300);
        let grown = Standing {
            stored: 1050,
            started: true,
            seconds: 31 * DAY,
            running: true,
        };
        assert_eq!(grown.unlocked(), 1100);
    }
}
