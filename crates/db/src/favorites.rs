//! An account's favorite emotes (ADR 0122): an ordered list of `provider:id` keys and a version
//! that grows with every change. See `20270405000101_emote_favorites.sql`. Every query but
//! those of [`MergedKeys`] takes the account it is about; nothing here reads another account's
//! list.
//!
//! A cyex.tv emote that was merged into another (ADR 0040) is read as the one it became. The
//! stored rows stay as they are until the account changes its list.

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::error::DbResult;
use crate::public_ids;

/// What a key of a cyex.tv emote starts with; its Snowflake follows.
pub const CYEXTV: &str = "cyextv:";

/// An account's list as it is shown, in the order added.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Favorites {
    pub version: i64,
    pub keys: Vec<String>,
}

/// What [`change`] did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Changed {
    /// The list as it is now, changed or not.
    Done(Favorites),
    /// It would hold more than the account may have; nothing was changed.
    Full,
}

/// One row, as stored.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct Stored {
    pub key: String,
    pub added_at: DateTime<Utc>,
}

/// The rows as stored, in the order added (for the account's own export).
pub async fn stored(conn: &mut PgConnection, account_id: Uuid) -> DbResult<Vec<Stored>> {
    Ok(sqlx::query_as(
        "SELECT key, added_at FROM emote_favorites WHERE account_id = $1 ORDER BY seq",
    )
    .bind(account_id)
    .fetch_all(conn)
    .await?)
}

/// The version alone.
pub async fn version(conn: &mut PgConnection, account_id: Uuid) -> DbResult<i64> {
    Ok(
        sqlx::query_scalar("SELECT version FROM emote_favorite_versions WHERE account_id = $1")
            .bind(account_id)
            .fetch_optional(conn)
            .await?
            .unwrap_or(0),
    )
}

/// The version and the stored keys, from one statement so they belong together.
async fn rows(conn: &mut PgConnection, account_id: Uuid) -> DbResult<(i64, Vec<String>)> {
    let rows: Vec<(i64, Option<String>)> = sqlx::query_as(
        "SELECT coalesce(v.version, 0), f.key
           FROM (SELECT $1::uuid AS id) a
           LEFT JOIN emote_favorite_versions v ON v.account_id = a.id
           LEFT JOIN emote_favorites f ON f.account_id = a.id
          ORDER BY f.seq",
    )
    .bind(account_id)
    .fetch_all(conn)
    .await?;
    let version = rows.first().map_or(0, |(version, _)| *version);
    Ok((
        version,
        rows.into_iter().filter_map(|(_, key)| key).collect(),
    ))
}

/// The keys of merged cyex.tv emotes among `keys`, with the key each became. `merged_into` always
/// names the last emote of a chain, so one lookup is enough.
async fn merged<'a>(
    conn: &mut PgConnection,
    keys: impl Iterator<Item = &'a String>,
) -> DbResult<HashMap<String, String>> {
    let ids: Vec<i64> = keys
        .filter_map(|key| public_ids::parse(key.strip_prefix(CYEXTV)?))
        .collect();
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let found: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT e.public_id, t.public_id FROM emotes e JOIN emotes t ON t.id = e.merged_into
          WHERE e.public_id = ANY($1)",
    )
    .bind(ids)
    .fetch_all(conn)
    .await?;
    Ok(found
        .into_iter()
        .map(|(from, to)| (format!("{CYEXTV}{from}"), format!("{CYEXTV}{to}")))
        .collect())
}

fn current<'a>(merged: &'a HashMap<String, String>, key: &'a str) -> &'a str {
    merged.get(key).map_or(key, String::as_str)
}

/// The account's favorites.
pub async fn get(conn: &mut PgConnection, account_id: Uuid) -> DbResult<Favorites> {
    let (version, stored) = rows(conn, account_id).await?;
    let merged = merged(conn, stored.iter()).await?;
    Ok(Favorites {
        version,
        keys: plan(&stored, &[], &[], &merged).keys,
    })
}

/// What a change comes to.
#[derive(Debug, Default, PartialEq, Eq)]
struct Plan {
    /// The list afterwards, as shown.
    keys: Vec<String>,
    /// Keys to store, in order.
    add: Vec<String>,
    /// Stored keys to delete: the removed ones, and those whose emote is listed already.
    delete: Vec<String>,
    /// Whether the shown list differs from before.
    changed: bool,
}

/// Works out a change: removals first, then additions at the end.
fn plan(
    stored: &[String],
    add: &[String],
    remove: &[String],
    merged: &HashMap<String, String>,
) -> Plan {
    let gone: HashSet<&str> = remove.iter().map(|key| current(merged, key)).collect();
    let mut listed = HashSet::new();
    let mut plan = Plan::default();
    for key in stored {
        let shown = current(merged, key);
        if gone.contains(shown) {
            plan.changed = true;
            plan.delete.push(key.clone());
        } else if listed.insert(shown) {
            plan.keys.push(shown.to_owned());
        } else {
            plan.delete.push(key.clone());
        }
    }
    for key in add {
        let key = current(merged, key);
        if listed.insert(key) {
            plan.changed = true;
            plan.keys.push(key.to_owned());
            plan.add.push(key.to_owned());
        }
    }
    plan
}

/// Adds and removes keys, all or nothing. Call it in a transaction that holds the account's lock
/// (`sessions::lock_live`), so changes at once take turns and can't pass `max` together.
pub async fn change(
    conn: &mut PgConnection,
    account_id: Uuid,
    add: &[String],
    remove: &[String],
    max: usize,
) -> DbResult<Changed> {
    let (mut version, stored) = rows(conn, account_id).await?;
    let merged = merged(conn, stored.iter().chain(add).chain(remove)).await?;
    let plan = plan(&stored, add, remove, &merged);
    if !plan.add.is_empty() && plan.keys.len() > max {
        return Ok(Changed::Full);
    }
    if !plan.delete.is_empty() {
        sqlx::query("DELETE FROM emote_favorites WHERE account_id = $1 AND key = ANY($2)")
            .bind(account_id)
            .bind(&plan.delete)
            .execute(&mut *conn)
            .await?;
    }
    if !plan.add.is_empty() {
        sqlx::query(
            "INSERT INTO emote_favorites (account_id, key)
             SELECT $1, u.key FROM unnest($2::text[]) WITH ORDINALITY AS u (key, place)
              ORDER BY u.place",
        )
        .bind(account_id)
        .bind(&plan.add)
        .execute(&mut *conn)
        .await?;
    }
    if plan.changed {
        version = sqlx::query_scalar(
            "INSERT INTO emote_favorite_versions AS v (account_id, version) VALUES ($1, 1)
             ON CONFLICT (account_id) DO UPDATE SET version = v.version + 1
             RETURNING version",
        )
        .bind(account_id)
        .fetch_one(conn)
        .await?;
    }
    Ok(Changed::Done(Favorites {
        version,
        keys: plan.keys,
    }))
}

/// The favorite keys a merge changed: the source's, and those of emotes merged into it earlier.
/// Lists that hold one show something else now, so their versions are due with [`raise`](Self::raise).
#[must_use = "raise the versions once the merge is committed"]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MergedKeys(Vec<String>);

impl MergedKeys {
    /// Read in the merge's transaction, while `merged_into` still names `source`.
    pub(crate) async fn of(conn: &mut PgConnection, source: Uuid) -> DbResult<Self> {
        Ok(Self(
            sqlx::query_scalar(
                "SELECT 'cyextv:' || public_id FROM emotes WHERE id = $1 OR merged_into = $1",
            )
            .bind(source)
            .fetch_all(conn)
            .await?,
        ))
    }

    /// Raises the version of every list that holds one of the keys. Call it after the merge's
    /// commit and outside a transaction: it locks a row for each of those accounts, which changes
    /// to their lists wait for. The rows are locked in account order, so two at once take turns.
    pub async fn raise(&self, conn: &mut PgConnection) -> DbResult<()> {
        sqlx::query(
            "WITH held AS MATERIALIZED (
                 SELECT account_id FROM emote_favorite_versions
                  WHERE account_id IN (SELECT account_id FROM emote_favorites
                                        WHERE key LIKE 'cyextv:%' AND key = ANY($1))
                  ORDER BY account_id FOR NO KEY UPDATE)
             UPDATE emote_favorite_versions v SET version = v.version + 1
               FROM held WHERE v.account_id = held.account_id",
        )
        .bind(&self.0)
        .execute(conn)
        .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(list: &[&str]) -> Vec<String> {
        list.iter().map(|k| (*k).to_owned()).collect()
    }

    fn plain(stored: &[&str], add: &[&str], remove: &[&str]) -> Plan {
        plan(&s(stored), &s(add), &s(remove), &HashMap::new())
    }

    #[test]
    fn additions_go_last_in_the_order_given() {
        let p = plain(
            &["7tv:a", "7tv:b"],
            &["ffz:9", "7tv:a", "kick:1", "ffz:9"],
            &["7tv:b"],
        );
        assert_eq!(p.keys, s(&["7tv:a", "ffz:9", "kick:1"]));
        assert_eq!(p.add, s(&["ffz:9", "kick:1"]));
        assert_eq!(p.delete, s(&["7tv:b"]));
        assert!(p.changed);
    }

    #[test]
    fn what_is_there_already_or_missing_changes_nothing() {
        let p = plain(&["7tv:a"], &["7tv:a"], &["7tv:b"]);
        assert_eq!(p.keys, s(&["7tv:a"]));
        assert!(!p.changed && p.add.is_empty() && p.delete.is_empty());
    }

    #[test]
    fn a_merged_emote_is_the_one_it_became() {
        let merged = HashMap::from([("cyextv:1".to_owned(), "cyextv:2".to_owned())]);
        let p = |stored: &[&str], add: &[&str], remove: &[&str]| {
            plan(&s(stored), &s(add), &s(remove), &merged)
        };
        // Read as the kept emote, once, at the place of the oldest.
        let read = p(&["cyextv:1", "7tv:a", "cyextv:2"], &[], &[]);
        assert_eq!(read.keys, s(&["cyextv:2", "7tv:a"]));
        assert!(!read.changed);
        // Adding either finds it there; removing either takes every row of it.
        assert!(!p(&["cyextv:1"], &["cyextv:2", "cyextv:1"], &[]).changed);
        for key in ["cyextv:1", "cyextv:2"] {
            let removed = p(&["cyextv:1", "cyextv:2"], &[], &[key]);
            assert!(removed.keys.is_empty() && removed.changed, "{key}");
            assert_eq!(removed.delete, s(&["cyextv:1", "cyextv:2"]), "{key}");
        }
        // A new one is stored as the kept emote.
        assert_eq!(p(&[], &["cyextv:1"], &[]).add, s(&["cyextv:2"]));
    }
}
