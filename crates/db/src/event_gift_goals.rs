//! Event gift goals (ADR 0053): badges and paints an account unlocks by gifting subscription
//! months during an event's window. A 1-year gift counts as 12 months.
//!
//! Counting reads `subscription_gifts` (status `paid`, `paid_at` inside `[counts_from,
//! counts_until)`), so a refund drops the count by itself. [`recount_buyers`] brings the grants
//! and the cosmetics in line with that count; it is idempotent and takes a per-buyer lock, so two
//! recounts of one buyer (a payment and a refund landing together, or a goal being edited) run
//! one after the other and the second sees the first's result.
//!
//! Ownership stays in the entitlement tables, with source `gift_goal` and `event_id` set. A row
//! another source holds is never touched: only a row held as `subscriber` (ADR 0050) is taken
//! over, and taking back goes through [`cosmetics::revoke`], which puts such a row back to
//! `subscriber` when a reward record exists, and deletes only a row that is `gift_goal`.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use cyex_tv_shared::model::CosmeticKind;
use cyex_tv_shared::model::EventType;
use serde_json::json;
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::error::{DbError, DbResult, unique_violation};
use crate::ids::new_id;
use crate::{cosmetics, notifications, outbox};

/// Most cosmetics in one goal.
pub const MAX_ITEMS: usize = 20;
/// Most gifts (months) a goal can ask for.
pub const MAX_NEEDED: u32 = 1000;
/// Buyers handled per transaction when a goal is created or changed.
pub const BATCH: i64 = 1000;

#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct GoalRow {
    pub id: Uuid,
    pub event_id: Uuid,
    pub gifts_needed: i32,
    pub counts_from: DateTime<Utc>,
    pub counts_until: DateTime<Utc>,
    pub note: Option<String>,
    pub created_by: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

const GOAL: &str = "id, event_id, gifts_needed, counts_from, counts_until, note, created_by, \
                    created_at, updated_at";

/// One badge or paint of a goal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Item {
    pub goal_id: Uuid,
    pub kind: CosmeticKind,
    pub cosmetic_id: Uuid,
}

/// What a goal is to be.
#[derive(Clone, Debug)]
pub struct GoalFields<'a> {
    pub gifts_needed: i32,
    pub counts_from: DateTime<Utc>,
    pub counts_until: DateTime<Utc>,
    pub note: Option<&'a str>,
}

fn goal_error(err: sqlx::Error) -> DbError {
    match unique_violation(&err) {
        Some("event_gift_goals_step") => DbError::GoalTaken,
        Some(c) if c.starts_with("event_gift_goal_items_") => DbError::CosmeticInGoal,
        _ => match err.as_database_error() {
            Some(db) if db.is_foreign_key_violation() => DbError::NotFound,
            _ => err.into(),
        },
    }
}

// Goals

/// The goals of the events, by event then gifts needed.
pub async fn list(conn: &mut PgConnection, events: &[Uuid]) -> DbResult<Vec<GoalRow>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {GOAL} FROM event_gift_goals WHERE event_id = ANY($1)
          ORDER BY event_id, gifts_needed"
    ))
    .bind(events)
    .fetch_all(conn)
    .await?)
}

pub async fn get(conn: &mut PgConnection, id: Uuid) -> DbResult<Option<GoalRow>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {GOAL} FROM event_gift_goals WHERE id = $1"
    ))
    .bind(id)
    .fetch_optional(conn)
    .await?)
}

/// The cosmetics of these goals (empty: of every goal), in the order they were added.
pub async fn items(conn: &mut PgConnection, goals: Option<&[Uuid]>) -> DbResult<Vec<Item>> {
    let rows: Vec<(Uuid, Option<Uuid>, Option<Uuid>)> = sqlx::query_as(
        "SELECT goal_id, badge_id, paint_id FROM event_gift_goal_items
          WHERE $1::uuid[] IS NULL OR goal_id = ANY($1)
          ORDER BY added_at, badge_id NULLS LAST, paint_id",
    )
    .bind(goals)
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|(goal_id, badge, paint)| match (badge, paint) {
            (Some(id), _) => Some(Item {
                goal_id,
                kind: CosmeticKind::Badge,
                cosmetic_id: id,
            }),
            (None, Some(id)) => Some(Item {
                goal_id,
                kind: CosmeticKind::Paint,
                cosmetic_id: id,
            }),
            _ => None,
        })
        .collect())
}

/// Makes a goal. `GoalTaken` when the event has one for that many gifts, `NotFound` for an
/// unknown event.
pub async fn create(
    conn: &mut PgConnection,
    event: Uuid,
    fields: &GoalFields<'_>,
    created_by: Uuid,
) -> DbResult<GoalRow> {
    sqlx::query_as(&format!(
        "INSERT INTO event_gift_goals (id, event_id, gifts_needed, counts_from, counts_until,
                                       note, created_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7)
         RETURNING {GOAL}"
    ))
    .bind(new_id())
    .bind(event)
    .bind(fields.gifts_needed)
    .bind(fields.counts_from)
    .bind(fields.counts_until)
    .bind(fields.note)
    .bind(created_by)
    .fetch_one(conn)
    .await
    .map_err(goal_error)
}

/// Changes a goal. `None` when it doesn't exist.
pub async fn update(
    conn: &mut PgConnection,
    id: Uuid,
    fields: &GoalFields<'_>,
) -> DbResult<Option<GoalRow>> {
    sqlx::query_as(&format!(
        "UPDATE event_gift_goals SET gifts_needed = $2, counts_from = $3, counts_until = $4,
                note = $5, updated_at = now()
          WHERE id = $1
          RETURNING {GOAL}"
    ))
    .bind(id)
    .bind(fields.gifts_needed)
    .bind(fields.counts_from)
    .bind(fields.counts_until)
    .bind(fields.note)
    .fetch_optional(conn)
    .await
    .map_err(goal_error)
}

/// Puts exactly these cosmetics in a goal. Taken-out ones stay with whoever got them.
/// `CosmeticInGoal` when one is in another goal, `NotFound` for an unknown one.
pub async fn set_items(
    conn: &mut PgConnection,
    goal: Uuid,
    wanted: &[(CosmeticKind, Uuid)],
) -> DbResult<()> {
    let badges: Vec<Uuid> = wanted
        .iter()
        .filter(|(k, _)| *k == CosmeticKind::Badge)
        .map(|(_, id)| *id)
        .collect();
    let paints: Vec<Uuid> = wanted
        .iter()
        .filter(|(k, _)| *k == CosmeticKind::Paint)
        .map(|(_, id)| *id)
        .collect();
    sqlx::query(
        "DELETE FROM event_gift_goal_items
          WHERE goal_id = $1
            AND NOT (coalesce(badge_id = ANY($2), false) OR coalesce(paint_id = ANY($3), false))",
    )
    .bind(goal)
    .bind(&badges)
    .bind(&paints)
    .execute(&mut *conn)
    .await?;
    for (kind, id) in wanted {
        let (badge, paint) = match kind {
            CosmeticKind::Badge => (Some(*id), None),
            CosmeticKind::Paint => (None, Some(*id)),
        };
        let here: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM event_gift_goal_items
                             WHERE goal_id = $1 AND (badge_id = $2 OR paint_id = $3))",
        )
        .bind(goal)
        .bind(badge)
        .bind(paint)
        .fetch_one(&mut *conn)
        .await?;
        if here {
            continue;
        }
        sqlx::query(
            "INSERT INTO event_gift_goal_items (goal_id, badge_id, paint_id) VALUES ($1, $2, $3)",
        )
        .bind(goal)
        .bind(badge)
        .bind(paint)
        .execute(&mut *conn)
        .await
        .map_err(goal_error)?;
    }
    Ok(())
}

/// Removes a goal. What it gave stays (nothing is taken back). False when it didn't exist.
pub async fn delete(conn: &mut PgConnection, id: Uuid) -> DbResult<bool> {
    let done = sqlx::query("DELETE FROM event_gift_goals WHERE id = $1")
        .bind(id)
        .execute(conn)
        .await?;
    Ok(done.rows_affected() > 0)
}

// Counting

/// How many accounts hold each goal now (a grant that isn't revoked).
pub async fn reached(conn: &mut PgConnection, goals: &[Uuid]) -> DbResult<HashMap<Uuid, i64>> {
    let rows: Vec<(Uuid, i64)> = sqlx::query_as(
        "SELECT goal_id, count(*) FROM event_gift_goal_grants
          WHERE goal_id = ANY($1) AND revoked_at IS NULL GROUP BY goal_id",
    )
    .bind(goals)
    .fetch_all(conn)
    .await?;
    Ok(rows.into_iter().collect())
}

/// The months of gifts `buyer` has paid inside each goal's window (a year counts 12), whether
/// or not the goal is reached.
pub async fn months_for(
    conn: &mut PgConnection,
    buyer: Uuid,
    goals: &[Uuid],
) -> DbResult<HashMap<Uuid, i64>> {
    let rows: Vec<(Uuid, i64)> = sqlx::query_as(
        "SELECT g.id, coalesce((SELECT sum(s.months) FROM subscription_gifts s
                                 WHERE s.buyer_id = $1 AND s.status = 'paid'
                                   AND s.paid_at >= g.counts_from AND s.paid_at < g.counts_until), 0)::bigint
           FROM event_gift_goals g WHERE g.id = ANY($2)",
    )
    .bind(buyer)
    .bind(goals)
    .fetch_all(conn)
    .await?;
    Ok(rows.into_iter().collect())
}

/// The next page of buyers a goal may concern: accounts with paid gifts inside its window and
/// accounts holding it now (they may have dropped below), after `after`, by ID.
pub async fn buyers_of(
    conn: &mut PgConnection,
    goal: Uuid,
    after: Option<Uuid>,
    limit: i64,
) -> DbResult<Vec<Uuid>> {
    Ok(sqlx::query_scalar(
        "SELECT buyer FROM (
             SELECT s.buyer_id AS buyer FROM subscription_gifts s
               JOIN event_gift_goals g ON g.id = $1
              WHERE s.status = 'paid' AND s.buyer_id IS NOT NULL
                AND s.paid_at >= g.counts_from AND s.paid_at < g.counts_until
             UNION
             SELECT account_id FROM event_gift_goal_grants
              WHERE goal_id = $1 AND revoked_at IS NULL
         ) b
          WHERE $2::uuid IS NULL OR buyer > $2
          ORDER BY buyer LIMIT $3",
    )
    .bind(goal)
    .bind(after)
    .bind(limit)
    .fetch_all(conn)
    .await?)
}

/// A cosmetic a recount gave an account.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Given {
    pub account_id: Uuid,
    pub goal_id: Uuid,
    pub event_id: Uuid,
    pub kind: CosmeticKind,
    pub cosmetic_id: Uuid,
}

/// What a recount changed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Changes {
    /// Entitlements created or taken over from a subscriber reward (the account is told).
    pub given: Vec<Given>,
    /// Goals newly reached: (account, goal).
    pub reached: Vec<(Uuid, Uuid)>,
    /// Goals no longer reached: (account, goal).
    pub dropped: Vec<(Uuid, Uuid)>,
    /// Entitlements taken back: (account, kind, cosmetic). A selection of one may have cleared.
    pub taken: Vec<(Uuid, CosmeticKind, Uuid)>,
}

/// Takes the per-buyer locks, in ID order so two callers never wait on each other in a circle.
/// Held until the transaction ends.
async fn lock_buyers(conn: &mut PgConnection, buyers: &[Uuid]) -> DbResult<()> {
    sqlx::query(
        "SELECT pg_advisory_xact_lock(hashtextextended('event_gift_goals:' || b::text, 0))
           FROM (SELECT DISTINCT b FROM unnest($1::uuid[]) AS b ORDER BY b OFFSET 0) s",
    )
    .bind(buyers)
    .execute(conn)
    .await?;
    Ok(())
}

type GiveRow = (Uuid, Option<Uuid>, Option<Uuid>, Uuid, Uuid);

/// Brings the grants and cosmetics of `buyers` in line with their paid gifts, for every goal or
/// for `only_goal`. In the caller's transaction (it holds the buyers' locks until it ends).
///
/// - A goal reached with no live grant records one and gives its cosmetics.
/// - A goal no longer reached (a refund, a changed goal) marks its live grant revoked and takes
///   back what source `gift_goal` holds; a row another source holds stays.
/// - `refill`: also gives a goal's cosmetics to accounts that hold it already, which is how a
///   cosmetic added to a goal reaches them. Without it a cosmetic staff took away from an
///   account isn't given again.
///
/// Safe to run twice and side by side.
pub async fn recount_buyers(
    conn: &mut PgConnection,
    buyers: &[Uuid],
    only_goal: Option<Uuid>,
    refill: bool,
) -> DbResult<Changes> {
    let mut changes = Changes::default();
    if buyers.is_empty() {
        return Ok(changes);
    }
    lock_buyers(conn, buyers).await?;
    // Who stands where, once (the gifts are read under the lock).
    let standing = "n AS (
            SELECT b.buyer, g.id AS goal_id,
                   coalesce((SELECT sum(s.months) FROM subscription_gifts s
                              WHERE s.buyer_id = b.buyer AND s.status = 'paid'
                                AND s.paid_at >= g.counts_from AND s.paid_at < g.counts_until), 0)
                       >= g.gifts_needed AS reached
              FROM (SELECT DISTINCT unnest($1::uuid[]) AS buyer) b
             CROSS JOIN event_gift_goals g
             WHERE $2::uuid IS NULL OR g.id = $2
        )";
    let dropped: Vec<(Uuid, Uuid)> = sqlx::query_as(&format!(
        "WITH {standing}
         UPDATE event_gift_goal_grants gr SET revoked_at = now()
           FROM n
          WHERE gr.goal_id = n.goal_id AND gr.account_id = n.buyer
            AND gr.revoked_at IS NULL AND NOT n.reached
         RETURNING gr.account_id, gr.goal_id"
    ))
    .bind(buyers)
    .bind(only_goal)
    .fetch_all(&mut *conn)
    .await?;
    let reached: Vec<(Uuid, Uuid)> = sqlx::query_as(&format!(
        "WITH {standing}
         INSERT INTO event_gift_goal_grants (goal_id, account_id)
         SELECT goal_id, buyer FROM n WHERE reached
         ON CONFLICT (goal_id, account_id) DO UPDATE SET revoked_at = NULL, given_at = now()
          WHERE event_gift_goal_grants.revoked_at IS NOT NULL
         RETURNING account_id, goal_id"
    ))
    .bind(buyers)
    .bind(only_goal)
    .fetch_all(&mut *conn)
    .await?;
    let mut to_give = reached.clone();
    if refill {
        let held: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT account_id, goal_id FROM event_gift_goal_grants
              WHERE account_id = ANY($1) AND revoked_at IS NULL
                AND ($2::uuid IS NULL OR goal_id = $2)",
        )
        .bind(buyers)
        .bind(only_goal)
        .fetch_all(&mut *conn)
        .await?;
        for pair in held {
            if !to_give.contains(&pair) {
                to_give.push(pair);
            }
        }
    }
    changes.given = give(conn, &to_give).await?;
    for (account, goal) in &dropped {
        changes
            .taken
            .extend(take_back(conn, *account, *goal).await?);
    }
    changes.reached = reached;
    changes.dropped = dropped;
    tell(conn, &changes.given).await?;
    Ok(changes)
}

/// Gives the cosmetics of each (account, goal) pair. An account holding one through another
/// source keeps that source; one held as `subscriber` (ADR 0050) takes `gift_goal`, so it is
/// no longer locked without a subscription. Returns what was created or taken over.
async fn give(conn: &mut PgConnection, pairs: &[(Uuid, Uuid)]) -> DbResult<Vec<Given>> {
    if pairs.is_empty() {
        return Ok(Vec::new());
    }
    let (accounts, goals): (Vec<Uuid>, Vec<Uuid>) = pairs.iter().copied().unzip();
    let rows: Vec<GiveRow> = sqlx::query_as(
        "WITH p AS (SELECT * FROM unnest($1::uuid[], $2::uuid[]) AS p(account_id, goal_id)),
         want AS (
             SELECT p.account_id, i.badge_id, i.paint_id, g.id AS goal_id, g.event_id,
                    'Gift goal: ' || g.gifts_needed || ' months gifted' AS reason
               FROM p
               JOIN event_gift_goals g ON g.id = p.goal_id
               JOIN event_gift_goal_items i ON i.goal_id = g.id
         ),
         nb AS (
             INSERT INTO badge_entitlements (account_id, badge_id, source, reason, event_id)
             SELECT account_id, badge_id, 'gift_goal', reason, event_id FROM want
              WHERE badge_id IS NOT NULL
             ON CONFLICT (account_id, badge_id) DO UPDATE
                SET source = 'gift_goal', reason = EXCLUDED.reason, event_id = EXCLUDED.event_id,
                    granted_by = NULL, order_id = NULL, code_id = NULL, granted_at = now()
              WHERE badge_entitlements.source = 'subscriber'
             RETURNING account_id, badge_id
         ),
         np AS (
             INSERT INTO paint_entitlements (account_id, paint_id, source, reason, event_id)
             SELECT account_id, paint_id, 'gift_goal', reason, event_id FROM want
              WHERE paint_id IS NOT NULL
             ON CONFLICT (account_id, paint_id) DO UPDATE
                SET source = 'gift_goal', reason = EXCLUDED.reason, event_id = EXCLUDED.event_id,
                    granted_by = NULL, order_id = NULL, code_id = NULL, granted_at = now()
              WHERE paint_entitlements.source = 'subscriber'
             RETURNING account_id, paint_id
         )
         SELECT w.account_id, w.badge_id, w.paint_id, w.goal_id, w.event_id
           FROM want w
           LEFT JOIN nb ON nb.account_id = w.account_id AND nb.badge_id = w.badge_id
           LEFT JOIN np ON np.account_id = w.account_id AND np.paint_id = w.paint_id
          WHERE nb.account_id IS NOT NULL OR np.account_id IS NOT NULL",
    )
    .bind(&accounts)
    .bind(&goals)
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|(account_id, badge, paint, goal_id, event_id)| {
            let (kind, cosmetic_id) = match (badge, paint) {
                (Some(id), _) => (CosmeticKind::Badge, id),
                (None, Some(id)) => (CosmeticKind::Paint, id),
                _ => return None,
            };
            Some(Given {
                account_id,
                goal_id,
                event_id,
                kind,
                cosmetic_id,
            })
        })
        .collect())
}

/// Takes back what a goal gave one account, and only that: a row whose source is `gift_goal`.
/// A row another source holds is left alone. A cosmetic a subscriber reward gave too goes back
/// to `subscriber` (see [`cosmetics::revoke`]).
async fn take_back(
    conn: &mut PgConnection,
    account: Uuid,
    goal: Uuid,
) -> DbResult<Vec<(Uuid, CosmeticKind, Uuid)>> {
    let mut out = Vec::new();
    for item in items(conn, Some(&[goal])).await? {
        let (table, column) = match item.kind {
            CosmeticKind::Badge => ("badge_entitlements", "badge_id"),
            CosmeticKind::Paint => ("paint_entitlements", "paint_id"),
        };
        let source: Option<String> = sqlx::query_scalar(&format!(
            "SELECT source FROM {table} WHERE account_id = $1 AND {column} = $2 FOR UPDATE"
        ))
        .bind(account)
        .bind(item.cosmetic_id)
        .fetch_optional(&mut *conn)
        .await?;
        if source.as_deref() != Some("gift_goal") {
            continue;
        }
        if cosmetics::revoke(conn, item.kind, account, item.cosmetic_id)
            .await?
            .is_some()
        {
            out.push((account, item.kind, item.cosmetic_id));
        }
    }
    Ok(out)
}

/// Notifies each account of each cosmetic it was given, and announces cosmetics held for the
/// first time on the public topic (clients add them to their catalog).
async fn tell(conn: &mut PgConnection, given: &[Given]) -> DbResult<()> {
    if given.is_empty() {
        return Ok(());
    }
    let mut names: HashMap<(CosmeticKind, Uuid), String> = HashMap::new();
    let mut fresh: HashMap<(CosmeticKind, Uuid), i64> = HashMap::new();
    for g in given {
        *fresh.entry((g.kind, g.cosmetic_id)).or_default() += 1;
    }
    for (kind, id) in fresh.keys() {
        let (parent, table, column) = match kind {
            CosmeticKind::Badge => ("badges", "badge_entitlements", "badge_id"),
            CosmeticKind::Paint => ("paints", "paint_entitlements", "paint_id"),
        };
        let (name, held): (String, i64) = sqlx::query_as(&format!(
            "SELECT c.name, (SELECT count(*) FROM {table} e WHERE e.{column} = c.id)
               FROM {parent} c WHERE c.id = $1"
        ))
        .bind(id)
        .fetch_optional(&mut *conn)
        .await?
        .unwrap_or_default();
        names.insert((*kind, *id), name);
        if held > 0 && held == fresh[&(*kind, *id)] {
            outbox::publish(
                conn,
                &outbox::NewEvent {
                    event_type: EventType::CosmeticUpdated,
                    topics: vec![outbox::COSMETICS_TOPIC.to_owned()],
                    set_id: None,
                    payload: json!({ "cosmetic_kind": kind.as_str(), "cosmetic_id": crate::ids::to_text(*id) }),
                },
            )
            .await?;
            crate::cosmetics::announce_first(conn, *kind, *id, &names[&(*kind, *id)], None).await?;
        }
    }
    for g in given {
        let payload = json!({
            "kind": g.kind.as_str(),
            "cosmetic_id": crate::ids::to_text(g.cosmetic_id),
            "name": names.get(&(g.kind, g.cosmetic_id)).cloned().unwrap_or_default(),
            "via": "gift_goal",
            "event_id": crate::ids::to_text(g.event_id),
        });
        notifications::create(conn, g.account_id, "cosmetic.granted", &payload).await?;
    }
    Ok(())
}

/// Whether the account holds the goal now (a grant that isn't revoked).
pub async fn holds(conn: &mut PgConnection, account: Uuid, goal: Uuid) -> DbResult<bool> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM event_gift_goal_grants
                         WHERE goal_id = $1 AND account_id = $2 AND revoked_at IS NULL)",
    )
    .bind(goal)
    .bind(account)
    .fetch_one(conn)
    .await?)
}
