//! Unlocked emote slots (ADR 0057, 0103): how many slots an account's channel sets may have.
//!
//! - The numbers are [`Rules`], one settings row staff change at runtime (`emote_slot_settings`).
//!   Everyone starts at `base`. The first subscribed moment unlocks `step` more, and every whole
//!   month of subscribed time (the months subscriber rewards count:
//!   [`crate::subscriber_rewards::MONTH_SECONDS`], refunded periods left out) another step, up to
//!   `max`. Rule: [`Rules::unlocked`]; the same in SQL: `account_set_slots`.
//! - The number is stored (`accounts.set_slots_unlocked`) and only ever goes up: a lapse, a refund
//!   or lower settings never take slots back.
//! - Raising it ([`raise`], [`apply`]) moves every channel set of the account that sat at the old
//!   number to the new one; a set its owner set lower, or staff set higher, keeps its number. It
//!   is raised wherever subscribed time is added, by the twice-daily subscriber run
//!   ([`raise_due`]) and for everyone when the settings change ([`apply`]).

use chrono::{DateTime, Utc};
use serde_json::json;
use sqlx::{Connection, FromRow, PgConnection};
use uuid::Uuid;

use crate::audit;
use crate::error::DbResult;
use crate::subscriber_rewards::MONTH_SECONDS;

/// The audit action of a raise. Not a billing action: every staff member with the audit log sees it.
pub const RAISED_ACTION: &str = "account.set_slots_unlocked";

// Pure rules

/// The numbers of the rule (ADR 0103).
#[derive(Clone, Copy, Debug, PartialEq, Eq, FromRow)]
pub struct Rules {
    /// Slots every account has.
    pub base: i32,
    /// Slots the first subscribed moment and every subscribed month after it unlock.
    pub step: i32,
    /// The most slots subscribed time unlocks.
    #[sqlx(rename = "most")]
    pub max: i32,
}

impl Rules {
    /// What the code used before the numbers could be changed, and the table's defaults.
    pub const DEFAULTS: Self = Self {
        base: 1000,
        step: 50,
        max: 2500,
    };

    /// What subscribed time unlocks: `base` when no period ever started (`started`), else one
    /// step for starting and one for every whole month in `months`, at most `max`.
    pub fn unlocked(&self, started: bool, months: u32) -> i32 {
        if !started {
            return self.base;
        }
        let steps = i64::from(months) + 1;
        let slots = i64::from(self.base) + i64::from(self.step) * steps;
        i32::try_from(slots.min(i64::from(self.max))).unwrap_or(self.max)
    }

    /// The next number the rule reaches above `slots`, or `None` from `max` on. `slots` may lie
    /// between two steps: it was unlocked under other settings and kept.
    pub fn next_after(&self, slots: i32) -> Option<i32> {
        if slots >= self.max {
            return None;
        }
        let steps = (slots - self.base).max(0) / self.step.max(1) + 1;
        Some((self.base + steps * self.step).min(self.max))
    }

    /// Subscribed seconds at which `slots` is unlocked (the start of its month): 0 for the first
    /// step (and below it), else one month per step after the first.
    pub fn seconds_for(&self, slots: i32) -> i64 {
        let above = i64::from((slots - self.base).max(0));
        let step = i64::from(self.step.max(1));
        let steps = (above + step - 1) / step;
        (steps - 1).max(0) * MONTH_SECONDS
    }
}

// Settings

/// The settings, with when and by whom they were last saved.
#[derive(Clone, Copy, Debug, PartialEq, Eq, FromRow)]
pub struct Settings {
    #[sqlx(flatten)]
    pub rules: Rules,
    pub updated_at: DateTime<Utc>,
    pub updated_by: Option<Uuid>,
}

const SETTINGS: &str = "base, step, most, updated_at, updated_by";

/// The settings row (the migration makes it; `None` only if it was removed by hand).
pub async fn settings(conn: &mut PgConnection) -> DbResult<Option<Settings>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {SETTINGS} FROM emote_slot_settings WHERE id"
    ))
    .fetch_optional(conn)
    .await?)
}

/// [`settings`], locked until the transaction ends, so two staff saving at once take turns.
pub async fn lock_settings(conn: &mut PgConnection) -> DbResult<Option<Settings>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {SETTINGS} FROM emote_slot_settings WHERE id FOR UPDATE"
    ))
    .fetch_optional(conn)
    .await?)
}

/// Saves `rules`, by `by`. The caller checked the ranges; the table's CHECKs are the backstop.
/// Nobody's slots move yet: see [`apply`].
pub async fn save_settings(conn: &mut PgConnection, rules: Rules, by: Uuid) -> DbResult<Settings> {
    Ok(sqlx::query_as(&format!(
        "INSERT INTO emote_slot_settings (id, base, step, most, updated_at, updated_by)
         VALUES (true, $1, $2, $3, now(), $4)
         ON CONFLICT (id) DO UPDATE SET
             base = EXCLUDED.base, step = EXCLUDED.step, most = EXCLUDED.most,
             updated_at = now(), updated_by = EXCLUDED.updated_by
         RETURNING {SETTINGS}"
    ))
    .bind(rules.base)
    .bind(rules.step)
    .bind(rules.max)
    .bind(by)
    .fetch_one(conn)
    .await?)
}

/// The rules in force.
pub async fn rules(conn: &mut PgConnection) -> DbResult<Rules> {
    Ok(settings(conn).await?.map_or(Rules::DEFAULTS, |s| s.rules))
}

// Reads

/// An account's subscribed time, as far as slots are concerned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Standing {
    /// The rules in force.
    pub rules: Rules,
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
        self.stored.max(self.rules.unlocked(self.started, months))
    }
}

/// `account`'s [`Standing`] now.
pub async fn standing(conn: &mut PgConnection, account: Uuid) -> DbResult<Standing> {
    let rules = rules(conn).await?;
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
        rules,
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

/// How many accounts and channel sets [`apply`] moved.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Applied {
    pub accounts: i64,
    pub sets: i64,
}

/// Raises everyone the rules in force give more than they have stored, with their channel sets at
/// the old number, `batch` accounts per statement (each its own transaction outside one, so no
/// lock is held for long). `everyone` also looks at subscribers' months, for a change of the
/// settings; without it only accounts under the base are raised. Nobody is lowered. The change of
/// the settings is what is audited, not each account.
pub async fn apply(conn: &mut PgConnection, batch: i64, everyone: bool) -> DbResult<Applied> {
    let rules = rules(conn).await?;
    let mut after: Option<Uuid> = None;
    let mut out = Applied::default();
    loop {
        let (last, seen, accounts, sets): (Option<Uuid>, i64, i64, i64) = sqlx::query_as(
            "WITH page AS (
                 SELECT a.id, a.set_slots_unlocked AS old, account_set_slots(a.id) AS want
                   FROM accounts a
                  WHERE ($1::uuid IS NULL OR a.id > $1)
                    AND a.set_slots_unlocked < $3
                    AND (a.set_slots_unlocked < $4
                         OR ($5 AND EXISTS (SELECT 1 FROM account_subscriptions s
                                             WHERE s.account_id = a.id AND s.revoked_at IS NULL
                                               AND s.starts_at <= now())))
                  ORDER BY a.id
                  LIMIT $2
                    FOR UPDATE OF a),
             raised AS (
                 UPDATE accounts a SET set_slots_unlocked = p.want
                   FROM page p WHERE a.id = p.id AND p.want > p.old
                 RETURNING a.id),
             moved AS (
                 UPDATE emote_sets e SET capacity = p.want, updated_at = now()
                   FROM page p
                  WHERE e.owner_account_id = p.id AND e.kind = 'channel'
                    AND e.capacity = p.old AND p.want > p.old
                 RETURNING e.id)
             SELECT (SELECT id FROM page ORDER BY id DESC LIMIT 1),
                    (SELECT count(*) FROM page),
                    (SELECT count(*) FROM raised),
                    (SELECT count(*) FROM moved)",
        )
        .bind(after)
        .bind(batch)
        .bind(rules.max)
        .bind(rules.base)
        .bind(everyone)
        .fetch_one(&mut *conn)
        .await?;
        out.accounts += accounts;
        out.sets += sets;
        if last.is_none() || seen < batch {
            return Ok(out);
        }
        after = last;
    }
}

/// What [`apply`] would do under other rules.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, FromRow)]
pub struct Preview {
    /// Accounts that would get more slots.
    pub accounts: i64,
    /// Their channel sets that would move up.
    pub sets: i64,
    /// Their channel sets that keep a number of their own.
    pub kept: i64,
}

/// Counts what saving `rules` would raise; changes nothing.
pub async fn preview(conn: &mut PgConnection, rules: Rules) -> DbResult<Preview> {
    Ok(sqlx::query_as(
        "WITH up AS (
             SELECT d.id, d.old
               FROM (SELECT a.id, a.set_slots_unlocked AS old,
                            account_set_slots_by(a.id, $1, $2, $3) AS want
                       FROM accounts a
                      WHERE a.set_slots_unlocked < $3
                        AND (a.set_slots_unlocked < $1
                             OR EXISTS (SELECT 1 FROM account_subscriptions s
                                         WHERE s.account_id = a.id AND s.revoked_at IS NULL
                                           AND s.starts_at <= now()))) d
              WHERE d.want > d.old)
         SELECT (SELECT count(*) FROM up) AS accounts,
                count(e.id) FILTER (WHERE e.capacity = up.old) AS sets,
                count(e.id) FILTER (WHERE e.capacity <> up.old) AS kept
           FROM up JOIN emote_sets e ON e.owner_account_id = up.id AND e.kind = 'channel'",
    )
    .bind(rules.base)
    .bind(rules.step)
    .bind(rules.max)
    .fetch_one(conn)
    .await?)
}

/// Raises every account whose subscribed time unlocked more than it has stored, `batch` accounts
/// looked at per transaction (only accounts with a started period and room to grow). Months grow
/// while a period runs, so this also reaches accounts whose subscription lapsed since the last
/// run. Accounts still under the base (a change of the settings that was cut off) are caught up
/// first. Returns how many accounts were raised.
pub async fn raise_due(conn: &mut PgConnection, batch: i64) -> DbResult<usize> {
    let max = rules(conn).await?.max;
    let mut after: Option<Uuid> = None;
    let mut raised = usize::try_from(apply(conn, batch, false).await?.accounts).unwrap_or(0);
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
        .bind(max)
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
    const RULES: Rules = Rules::DEFAULTS;

    fn at(started: bool, seconds: i64) -> i32 {
        RULES.unlocked(started, months_of(seconds))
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
        assert_eq!(RULES.unlocked(true, u32::MAX), RULES.max);
    }

    #[test]
    fn the_next_step_and_when_it_comes() {
        assert_eq!(RULES.next_after(1000), Some(1050));
        assert_eq!(RULES.next_after(1050), Some(1100));
        assert_eq!(RULES.next_after(2450), Some(2500));
        assert_eq!(RULES.next_after(2500), None);
        assert_eq!(RULES.seconds_for(1050), 0);
        assert_eq!(RULES.seconds_for(1100), MONTH_SECONDS);
        assert_eq!(RULES.seconds_for(2500), 29 * MONTH_SECONDS);
        for months in 0..40 {
            let slots = RULES.unlocked(true, months);
            assert!(months_of(RULES.seconds_for(slots)) <= months);
            assert_eq!(
                RULES.unlocked(true, months_of(RULES.seconds_for(slots))),
                slots
            );
        }
    }

    #[test]
    fn what_is_stored_is_never_lowered() {
        let refunded = Standing {
            rules: RULES,
            stored: 1300,
            started: false,
            seconds: 0,
            running: false,
        };
        assert_eq!(refunded.unlocked(), 1300);
        let grown = Standing {
            rules: RULES,
            stored: 1050,
            started: true,
            seconds: 31 * DAY,
            running: true,
        };
        assert_eq!(grown.unlocked(), 1100);
    }

    #[test]
    fn other_settings_move_every_step() {
        let r = Rules {
            base: 1500,
            step: 100,
            max: 3050,
        };
        assert_eq!(r.unlocked(false, 0), 1500);
        assert_eq!(r.unlocked(true, 0), 1600);
        assert_eq!(r.unlocked(true, 5), 2100);
        assert_eq!(r.unlocked(true, 100), 3050);
        // The last step is a short one.
        assert_eq!(r.next_after(3000), Some(3050));
        assert_eq!(r.seconds_for(3050), 15 * MONTH_SECONDS);
        assert_eq!(r.unlocked(true, 15), 3050);
        assert_eq!(r.unlocked(true, 14), 3000);
        // Slots kept from other settings sit between two steps: the next one is the rule's.
        assert_eq!(r.next_after(1650), Some(1700));
        assert_eq!(r.seconds_for(1700), MONTH_SECONDS);
        assert_eq!(r.next_after(5000), None);
        let kept = Standing {
            rules: Rules {
                base: 500,
                step: 10,
                max: 600,
            },
            stored: 1350,
            started: true,
            seconds: 0,
            running: true,
        };
        assert_eq!(kept.unlocked(), 1350, "lower settings take nothing");
    }
}
