//! Seasonal emotes (ADR 0063): seasons, families, links, their review and reports. See
//! `20270128000101_seasonal_links.sql`.
//!
//! A link is **served** (shown as the version anywhere) only while it is approved, not pulled by
//! a report, its version emote is listed (approved, public listing approved, not private or
//! unlisted, not deleted, its owner not pending deletion or blocked) and the version's file still
//! has the sha256 the link was locked to. [`SERVED`] is that rule in SQL; [`Link::served`] the
//! same in code.

use chrono::{DateTime, NaiveDate, Utc};
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::error::{DbResult, unique_violation};
use crate::ids::new_id;

// Seasons

#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct Season {
    pub id: Uuid,
    pub key: String,
    pub name: String,
    /// Month × 100 + day; `None` for a moving season.
    pub default_start: Option<i16>,
    pub default_end: Option<i16>,
    pub retired_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

const SEASON: &str =
    "id, key, name, default_start, default_end, retired_at, created_at, updated_at";

/// Every season (retired ones only when asked), by their default start, then name.
pub async fn seasons(conn: &mut PgConnection, include_retired: bool) -> DbResult<Vec<Season>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {SEASON} FROM seasons WHERE $1 OR retired_at IS NULL
         ORDER BY default_start NULLS LAST, lower(name), id"
    ))
    .bind(include_retired)
    .fetch_all(conn)
    .await?)
}

pub async fn season_by_key(conn: &mut PgConnection, key: &str) -> DbResult<Option<Season>> {
    Ok(
        sqlx::query_as(&format!("SELECT {SEASON} FROM seasons WHERE key = $1"))
            .bind(key)
            .fetch_optional(conn)
            .await?,
    )
}

pub async fn seasons_by_ids(conn: &mut PgConnection, ids: &[Uuid]) -> DbResult<Vec<Season>> {
    Ok(
        sqlx::query_as(&format!("SELECT {SEASON} FROM seasons WHERE id = ANY($1)"))
            .bind(ids)
            .fetch_all(conn)
            .await?,
    )
}

/// The season, locked for a change in the caller's transaction.
pub async fn season_for_update(conn: &mut PgConnection, id: Uuid) -> DbResult<Option<Season>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {SEASON} FROM seasons WHERE id = $1 FOR UPDATE"
    ))
    .bind(id)
    .fetch_optional(conn)
    .await?)
}

/// A season to add; its key, name and days already checked.
#[derive(Clone, Copy, Debug)]
pub struct NewSeason<'a> {
    pub key: &'a str,
    pub name: &'a str,
    pub default_start: Option<i16>,
    pub default_end: Option<i16>,
    pub created_by: Uuid,
}

/// Adds a season; `None` when another one has the key or the name.
pub async fn create_season(
    conn: &mut PgConnection,
    new: &NewSeason<'_>,
) -> DbResult<Option<Season>> {
    let mut savepoint = sqlx::Connection::begin(&mut *conn).await?;
    let done = sqlx::query_as(&format!(
        "INSERT INTO seasons (id, key, name, default_start, default_end, created_by)
         VALUES ($1, $2, $3, $4, $5, $6)
         RETURNING {SEASON}"
    ))
    .bind(new_id())
    .bind(new.key)
    .bind(new.name)
    .bind(new.default_start)
    .bind(new.default_end)
    .bind(new.created_by)
    .fetch_one(&mut *savepoint)
    .await;
    settle(savepoint, done).await
}

/// What a season becomes: every value, changed or not.
#[derive(Clone, Copy, Debug)]
pub struct SeasonChange<'a> {
    pub name: &'a str,
    pub default_start: Option<i16>,
    pub default_end: Option<i16>,
    pub retired: bool,
}

/// Writes `change`; `None` when another season has the name. `retired_at` keeps its first time
/// while the season stays retired.
pub async fn update_season(
    conn: &mut PgConnection,
    id: Uuid,
    change: &SeasonChange<'_>,
) -> DbResult<Option<Season>> {
    let mut savepoint = sqlx::Connection::begin(&mut *conn).await?;
    let done = sqlx::query_as(&format!(
        "UPDATE seasons
         SET name = $2, default_start = $3, default_end = $4, updated_at = now(),
             retired_at = CASE WHEN $5 THEN coalesce(retired_at, now()) END
         WHERE id = $1
         RETURNING {SEASON}"
    ))
    .bind(id)
    .bind(change.name)
    .bind(change.default_start)
    .bind(change.default_end)
    .bind(change.retired)
    .fetch_one(&mut *savepoint)
    .await;
    settle(savepoint, done).await
}

/// Ends the savepoint a write that may hit a unique index ran in: kept when it worked, rolled
/// back on a unique violation (a key or name taken, a live link there already), which is
/// `None`, so the caller's transaction goes on.
async fn settle<T>(
    savepoint: sqlx::Transaction<'_, sqlx::Postgres>,
    done: Result<T, sqlx::Error>,
) -> DbResult<Option<T>> {
    match done {
        Ok(row) => {
            savepoint.commit().await?;
            Ok(Some(row))
        }
        Err(err) if unique_violation(&err).is_some() => {
            savepoint.rollback().await?;
            Ok(None)
        }
        Err(err) => Err(err.into()),
    }
}

#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct SeasonYear {
    pub season_id: Uuid,
    pub year: i32,
    pub starts_on: NaiveDate,
    pub ends_on: NaiveDate,
}

/// The dates set for single years of `seasons`, oldest year first.
pub async fn years_of(conn: &mut PgConnection, seasons: &[Uuid]) -> DbResult<Vec<SeasonYear>> {
    Ok(sqlx::query_as(
        "SELECT season_id, year, starts_on, ends_on FROM season_years
         WHERE season_id = ANY($1) ORDER BY season_id, year",
    )
    .bind(seasons)
    .fetch_all(conn)
    .await?)
}

/// Sets (or replaces) one year's dates; returns the dates it had before, if any.
pub async fn set_year(
    conn: &mut PgConnection,
    year: &SeasonYear,
    by: Uuid,
) -> DbResult<Option<(NaiveDate, NaiveDate)>> {
    let before: Option<(NaiveDate, NaiveDate)> = sqlx::query_as(
        "SELECT starts_on, ends_on FROM season_years WHERE season_id = $1 AND year = $2 FOR UPDATE",
    )
    .bind(year.season_id)
    .bind(year.year)
    .fetch_optional(&mut *conn)
    .await?;
    sqlx::query(
        "INSERT INTO season_years (season_id, year, starts_on, ends_on, set_by)
         VALUES ($1, $2, $3, $4, $5)
         ON CONFLICT (season_id, year) DO UPDATE
            SET starts_on = EXCLUDED.starts_on, ends_on = EXCLUDED.ends_on,
                set_by = EXCLUDED.set_by, set_at = now()",
    )
    .bind(year.season_id)
    .bind(year.year)
    .bind(year.starts_on)
    .bind(year.ends_on)
    .bind(by)
    .execute(conn)
    .await?;
    Ok(before)
}

/// Removes one year's dates; returns them, or `None` when none were set.
pub async fn clear_year(
    conn: &mut PgConnection,
    season: Uuid,
    year: i32,
) -> DbResult<Option<(NaiveDate, NaiveDate)>> {
    Ok(sqlx::query_as(
        "DELETE FROM season_years WHERE season_id = $1 AND year = $2 RETURNING starts_on, ends_on",
    )
    .bind(season)
    .bind(year)
    .fetch_optional(conn)
    .await?)
}

/// Deletes a season with its links (their reports go with them) and its years; the emotes and
/// families stay. Returns how many links went, or `None` when there is no such season.
pub async fn delete_season(conn: &mut PgConnection, id: Uuid) -> DbResult<Option<i64>> {
    let links = sqlx::query("DELETE FROM seasonal_links WHERE season_id = $1")
        .bind(id)
        .execute(&mut *conn)
        .await?
        .rows_affected();
    let gone = sqlx::query("DELETE FROM seasons WHERE id = $1")
        .bind(id)
        .execute(conn)
        .await?
        .rows_affected();
    Ok((gone == 1).then_some(i64::try_from(links).unwrap_or(i64::MAX)))
}

// Families

/// The family `emote` is in, if any.
pub async fn family_of(conn: &mut PgConnection, emote: Uuid) -> DbResult<Option<Uuid>> {
    Ok(
        sqlx::query_scalar("SELECT family_id FROM emote_family_members WHERE emote_id = $1")
            .bind(emote)
            .fetch_optional(conn)
            .await?,
    )
}

/// Locks the family row, so member changes of one family run one at a time. `false` when it is
/// gone.
pub async fn lock_family(conn: &mut PgConnection, family: Uuid) -> DbResult<bool> {
    Ok(
        sqlx::query_scalar::<_, Uuid>("SELECT id FROM emote_families WHERE id = $1 FOR UPDATE")
            .bind(family)
            .fetch_optional(conn)
            .await?
            .is_some(),
    )
}

/// The family `emote` is in, made with `emote` as its one member when it has none. Two callers
/// at once end up with the same family.
pub async fn ensure_family(
    conn: &mut PgConnection,
    emote: Uuid,
    by: Option<Uuid>,
) -> DbResult<Uuid> {
    if let Some(family) = family_of(&mut *conn, emote).await? {
        return Ok(family);
    }
    let family = new_id();
    sqlx::query("INSERT INTO emote_families (id, created_by) VALUES ($1, $2)")
        .bind(family)
        .bind(by)
        .execute(&mut *conn)
        .await?;
    let added: Option<Uuid> = sqlx::query_scalar(
        "INSERT INTO emote_family_members (family_id, emote_id, added_by) VALUES ($1, $2, $3)
         ON CONFLICT (emote_id) DO NOTHING RETURNING family_id",
    )
    .bind(family)
    .bind(emote)
    .bind(by)
    .fetch_optional(&mut *conn)
    .await?;
    if added.is_some() {
        return Ok(family);
    }
    // Someone else made one meanwhile: use theirs.
    sqlx::query("DELETE FROM emote_families WHERE id = $1")
        .bind(family)
        .execute(&mut *conn)
        .await?;
    family_of(conn, emote)
        .await?
        .ok_or(crate::error::DbError::NotFound)
}

/// The members of `family` that aren't deleted, oldest first.
pub async fn members(conn: &mut PgConnection, family: Uuid) -> DbResult<Vec<Uuid>> {
    Ok(sqlx::query_scalar(
        "SELECT m.emote_id FROM emote_family_members m JOIN emotes e ON e.id = m.emote_id
         WHERE m.family_id = $1 AND e.deleted_at IS NULL
         ORDER BY m.added_at, m.emote_id",
    )
    .bind(family)
    .fetch_all(conn)
    .await?)
}

/// Every member row of `family`, deleted emotes included.
pub async fn member_count(conn: &mut PgConnection, family: Uuid) -> DbResult<i64> {
    Ok(
        sqlx::query_scalar("SELECT count(*) FROM emote_family_members WHERE family_id = $1")
            .bind(family)
            .fetch_one(conn)
            .await?,
    )
}

/// Adds `emote` to `family`; `false` when it is in a family already.
pub async fn add_member(
    conn: &mut PgConnection,
    family: Uuid,
    emote: Uuid,
    by: Uuid,
) -> DbResult<bool> {
    Ok(sqlx::query(
        "INSERT INTO emote_family_members (family_id, emote_id, added_by) VALUES ($1, $2, $3)
         ON CONFLICT (emote_id) DO NOTHING",
    )
    .bind(family)
    .bind(emote)
    .bind(by)
    .execute(conn)
    .await?
    .rows_affected()
        == 1)
}

/// Takes `emote` out of `family`; `false` when it wasn't in it.
pub async fn remove_member(conn: &mut PgConnection, family: Uuid, emote: Uuid) -> DbResult<bool> {
    Ok(
        sqlx::query("DELETE FROM emote_family_members WHERE family_id = $1 AND emote_id = $2")
            .bind(family)
            .bind(emote)
            .execute(conn)
            .await?
            .rows_affected()
            == 1,
    )
}

/// Moves every member and link of `from` into `into` and deletes `from`. Returns the members and
/// links moved.
pub async fn merge_families(
    conn: &mut PgConnection,
    into: Uuid,
    from: Uuid,
) -> DbResult<(u64, u64)> {
    let members =
        sqlx::query("UPDATE emote_family_members SET family_id = $1 WHERE family_id = $2")
            .bind(into)
            .bind(from)
            .execute(&mut *conn)
            .await?
            .rows_affected();
    let links = sqlx::query(
        "UPDATE seasonal_links SET family_id = $1, updated_at = now() WHERE family_id = $2",
    )
    .bind(into)
    .bind(from)
    .execute(&mut *conn)
    .await?
    .rows_affected();
    sqlx::query("DELETE FROM emote_families WHERE id = $1")
        .bind(from)
        .execute(conn)
        .await?;
    Ok((members, links))
}

/// Whether `emote` is the version of a live (pending or approved) link of `family`.
pub async fn is_version_of(conn: &mut PgConnection, family: Uuid, emote: Uuid) -> DbResult<bool> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM seasonal_links
                        WHERE family_id = $1 AND version_emote_id = $2 AND state <> 'rejected')",
    )
    .bind(family)
    .bind(emote)
    .fetch_one(conn)
    .await?)
}

/// An emote's file: its sha256 and its first frame's dHash.
pub async fn file_of(
    conn: &mut PgConnection,
    emote: Uuid,
) -> DbResult<Option<(Vec<u8>, Option<i64>)>> {
    Ok(sqlx::query_as(
        "SELECT f.sha256, f.dhash FROM emotes e JOIN files f ON f.id = e.file_id WHERE e.id = $1",
    )
    .bind(emote)
    .fetch_optional(conn)
    .await?)
}

/// How close a picture is to a family: whether a member or another version linked to it has the
/// same file, and the fewest dHash bits it differs from a member in (`None` without hashes to
/// compare).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, FromRow)]
pub struct Closeness {
    pub same_file: bool,
    pub distance: Option<i32>,
}

/// The [`Closeness`] of the picture `sha256` / `dhash` to `family`, without deleted emotes and
/// `except` (the version itself).
pub async fn closeness(
    conn: &mut PgConnection,
    family: Uuid,
    sha256: &[u8],
    dhash: Option<i64>,
    except: Uuid,
) -> DbResult<Closeness> {
    Ok(sqlx::query_as(
        "SELECT coalesce(bool_or(f.sha256 = $2), false)
                OR EXISTS (SELECT 1 FROM seasonal_links l
                           JOIN emotes v ON v.id = l.version_emote_id AND v.deleted_at IS NULL
                           JOIN files vf ON vf.id = v.file_id
                           WHERE l.family_id = $1 AND l.state <> 'rejected' AND v.id <> $4
                             AND vf.sha256 = $2) AS same_file,
                min(bit_count((f.dhash # $3::bigint)::bit(64)))::int AS distance
         FROM emote_family_members m
         JOIN emotes e ON e.id = m.emote_id
         JOIN files f ON f.id = e.file_id
         WHERE m.family_id = $1 AND e.id <> $4 AND e.deleted_at IS NULL",
    )
    .bind(family)
    .bind(sha256)
    .bind(dhash)
    .bind(except)
    .fetch_one(conn)
    .await?)
}

/// An emote that may belong in a family.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct FamilySuggestion {
    pub emote_id: Uuid,
    pub same_file: bool,
    pub distance: Option<i32>,
}

/// Emotes that may be copies of `emote` and its family (ADR 0063): the same file, or a name
/// with a trigram similarity of at least `name_similarity` whose picture is within `max_bits`
/// dHash bits of a member. Never deleted emotes, members of any family, or versions linked to
/// the family. Same file first, then closest; at most `limit`.
pub async fn family_suggestions(
    conn: &mut PgConnection,
    emote: Uuid,
    name_similarity: f32,
    max_bits: i32,
    limit: i64,
) -> DbResult<Vec<FamilySuggestion>> {
    Ok(sqlx::query_as(
        "WITH fam AS (
             SELECT m.emote_id, m.family_id FROM emote_family_members m
             WHERE m.family_id = (SELECT family_id FROM emote_family_members WHERE emote_id = $1)
             UNION
             SELECT $1::uuid, NULL::uuid
         ),
         mf AS (
             SELECT e.name, f.sha256, f.dhash
             FROM fam
             JOIN emotes e ON e.id = fam.emote_id AND e.deleted_at IS NULL
             JOIN files f ON f.id = e.file_id
         ),
         cands AS (
             SELECT e.id FROM emotes e JOIN files f ON f.id = e.file_id
             WHERE f.sha256 IN (SELECT sha256 FROM mf)
             UNION
             SELECT e.id FROM emotes e, mf
             WHERE e.name % mf.name AND similarity(e.name, mf.name) >= $2
         )
         SELECT c.id AS emote_id,
                bool_or(f.sha256 = mf.sha256) AS same_file,
                min(bit_count((f.dhash # mf.dhash)::bit(64)))::int AS distance
         FROM cands c
         JOIN emotes e ON e.id = c.id
         JOIN files f ON f.id = e.file_id
         CROSS JOIN mf
         WHERE e.deleted_at IS NULL
           AND e.id NOT IN (SELECT emote_id FROM fam)
           AND NOT EXISTS (SELECT 1 FROM emote_family_members x WHERE x.emote_id = e.id)
           AND NOT EXISTS (SELECT 1 FROM seasonal_links l
                           WHERE l.family_id IN (SELECT family_id FROM fam WHERE family_id IS NOT NULL)
                             AND l.version_emote_id = e.id AND l.state <> 'rejected')
         GROUP BY c.id
         HAVING bool_or(f.sha256 = mf.sha256)
             OR min(bit_count((f.dhash # mf.dhash)::bit(64))) <= $3
         ORDER BY 2 DESC, 3 NULLS LAST, c.id
         LIMIT $4",
    )
    .bind(emote)
    .bind(name_similarity)
    .bind(i64::from(max_bits))
    .bind(limit)
    .fetch_all(conn)
    .await?)
}

// Links

/// A link, with what its served state needs: the version's current file and whether the version
/// is listed, and its open reports.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct Link {
    pub id: Uuid,
    pub version_emote_id: Uuid,
    pub family_id: Uuid,
    pub original_emote_id: Uuid,
    pub season_id: Uuid,
    /// `pending`, `approved` or `rejected`.
    pub state: String,
    pub file_sha256: Vec<u8>,
    pub similarity: Option<i16>,
    /// `upload` or `suggestion`.
    pub source: String,
    pub created_by: Option<Uuid>,
    pub first_reviewer_id: Option<Uuid>,
    pub first_reviewed_at: Option<DateTime<Utc>>,
    pub second_reviewer_id: Option<Uuid>,
    pub decided_by: Option<Uuid>,
    pub decided_at: Option<DateTime<Utc>>,
    pub reason: Option<String>,
    pub pulled_at: Option<DateTime<Utc>>,
    pub queued_at: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
    /// The version's owner.
    pub version_owner: Option<Uuid>,
    /// The version's file now (`None` when it has none).
    pub version_sha256: Option<Vec<u8>>,
    /// The version is listed: see [`LISTED`].
    pub version_listed: bool,
    pub open_reports: i64,
}

impl Link {
    /// Shown as the version anywhere: the module's rule.
    pub fn served(&self) -> bool {
        self.state == "approved"
            && self.pulled_at.is_none()
            && self.version_listed
            && !self.file_changed()
    }

    /// The version's file isn't the one the link is locked to.
    pub fn file_changed(&self) -> bool {
        self.version_sha256.as_deref() != Some(self.file_sha256.as_slice())
    }
}

/// An emote (alias `e`) anyone may see listed: approved, its public listing approved, neither
/// private nor unlisted, not deleted, and its owner not pending deletion or blocked.
fn listed(e: &str) -> String {
    format!(
        "({e}.deleted_at IS NULL AND {e}.state = 'approved' AND {e}.listing_review = 'approved'
          AND NOT {e}.private AND NOT {e}.unlisted
          AND NOT EXISTS (SELECT 1 FROM accounts oa
                          WHERE oa.id = {e}.owner_account_id
                            AND (oa.deleted_at IS NOT NULL
                                 OR (oa.blocked_at IS NOT NULL
                                     AND (oa.blocked_until IS NULL OR oa.blocked_until > now())))))"
    )
}

/// A link `l` whose version `v` has the file `vf` is served (the module's rule).
fn served(l: &str, v: &str, vf: &str) -> String {
    format!(
        "({l}.state = 'approved' AND {l}.pulled_at IS NULL AND {vf}.sha256 = {l}.file_sha256 AND {})",
        listed(v)
    )
}

fn link_select() -> String {
    format!(
        "SELECT l.id, l.version_emote_id, l.family_id, l.original_emote_id, l.season_id, l.state,
                l.file_sha256, l.similarity, l.source, l.created_by, l.first_reviewer_id,
                l.first_reviewed_at, l.second_reviewer_id, l.decided_by, l.decided_at, l.reason,
                l.pulled_at, l.queued_at, l.created_at,
                v.owner_account_id AS version_owner,
                vf.sha256 AS version_sha256,
                {} AS version_listed,
                (SELECT count(*) FROM seasonal_link_reports r
                  WHERE r.link_id = l.id AND r.state = 'open') AS open_reports
         FROM seasonal_links l
         JOIN emotes v ON v.id = l.version_emote_id
         LEFT JOIN files vf ON vf.id = v.file_id",
        listed("v")
    )
}

pub async fn link(conn: &mut PgConnection, id: Uuid) -> DbResult<Option<Link>> {
    Ok(
        sqlx::query_as(&format!("{} WHERE l.id = $1", link_select()))
            .bind(id)
            .fetch_optional(conn)
            .await?,
    )
}

/// Locks the link row for a change in the caller's transaction; `false` when there is none.
/// Read it with [`link`] afterwards.
pub async fn lock_link(conn: &mut PgConnection, id: Uuid) -> DbResult<bool> {
    Ok(
        sqlx::query_scalar::<_, Uuid>("SELECT id FROM seasonal_links WHERE id = $1 FOR UPDATE")
            .bind(id)
            .fetch_optional(conn)
            .await?
            .is_some(),
    )
}

/// The other live links of `version`, oldest first.
pub async fn live_links_of_version(
    conn: &mut PgConnection,
    version: Uuid,
    except: Uuid,
) -> DbResult<Vec<Link>> {
    Ok(sqlx::query_as(&format!(
        "{} WHERE l.version_emote_id = $1 AND l.id <> $2 AND l.state <> 'rejected'
         ORDER BY l.created_at, l.id",
        link_select()
    ))
    .bind(version)
    .bind(except)
    .fetch_all(conn)
    .await?)
}

/// A link to make; everything already checked.
#[derive(Clone, Copy, Debug)]
pub struct NewLink<'a> {
    pub version: Uuid,
    pub family: Uuid,
    pub original: Uuid,
    pub season: Uuid,
    pub file_sha256: &'a [u8],
    pub similarity: Option<i16>,
    /// `upload` or `suggestion`.
    pub source: &'a str,
    pub created_by: Uuid,
}

/// Makes a pending link; `None` when the version has a live link for that season already.
pub async fn create_link(conn: &mut PgConnection, new: &NewLink<'_>) -> DbResult<Option<Uuid>> {
    Ok(sqlx::query_scalar(
        "INSERT INTO seasonal_links (id, version_emote_id, family_id, original_emote_id, season_id,
                                     file_sha256, similarity, source, created_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
         ON CONFLICT (version_emote_id, season_id) WHERE state <> 'rejected' DO NOTHING
         RETURNING id",
    )
    .bind(new_id())
    .bind(new.version)
    .bind(new.family)
    .bind(new.original)
    .bind(new.season)
    .bind(new.file_sha256)
    .bind(new.similarity)
    .bind(new.source)
    .bind(new.created_by)
    .fetch_optional(conn)
    .await?)
}

/// The first of two approvals of a pending link. `false` when it isn't pending or has one.
pub async fn first_approve(conn: &mut PgConnection, id: Uuid, by: Uuid) -> DbResult<bool> {
    Ok(sqlx::query(
        "UPDATE seasonal_links
         SET first_reviewer_id = $2, first_reviewed_at = now(), updated_at = now()
         WHERE id = $1 AND state = 'pending' AND first_reviewer_id IS NULL",
    )
    .bind(id)
    .bind(by)
    .execute(conn)
    .await?
    .rows_affected()
        == 1)
}

/// Approves a pending link: as its one approval, or (`second`) as the second one, by someone
/// other than the first. `false` when nothing matched.
pub async fn approve(conn: &mut PgConnection, id: Uuid, by: Uuid, second: bool) -> DbResult<bool> {
    let sql = if second {
        "UPDATE seasonal_links
         SET state = 'approved', second_reviewer_id = $2, decided_by = $2, decided_at = now(),
             updated_at = now()
         WHERE id = $1 AND state = 'pending' AND first_reviewer_id IS NOT NULL
           AND first_reviewer_id <> $2"
    } else {
        "UPDATE seasonal_links
         SET state = 'approved', first_reviewer_id = $2, first_reviewed_at = now(),
             decided_by = $2, decided_at = now(), updated_at = now()
         WHERE id = $1 AND state = 'pending'"
    };
    Ok(sqlx::query(sql)
        .bind(id)
        .bind(by)
        .execute(conn)
        .await?
        .rows_affected()
        == 1)
}

/// Rejects a link that isn't rejected yet. `false` when nothing matched.
pub async fn reject(
    conn: &mut PgConnection,
    id: Uuid,
    by: Uuid,
    reason: Option<&str>,
) -> DbResult<bool> {
    Ok(sqlx::query(
        "UPDATE seasonal_links
         SET state = 'rejected', decided_by = $2, decided_at = now(), reason = $3,
             updated_at = now()
         WHERE id = $1 AND state <> 'rejected'",
    )
    .bind(id)
    .bind(by)
    .bind(reason)
    .execute(conn)
    .await?
    .rows_affected()
        == 1)
}

/// What a changed link points at; the similarity recomputed for it.
#[derive(Clone, Copy, Debug)]
pub struct LinkChange {
    pub season: Uuid,
    pub original: Uuid,
    pub family: Uuid,
    pub similarity: Option<i16>,
}

/// Points a live link at another season or original and sends it back to review: every approval
/// goes, and it joins the queue again. `None` when the version has a live link for that season.
pub async fn change(
    conn: &mut PgConnection,
    id: Uuid,
    change: &LinkChange,
) -> DbResult<Option<()>> {
    let mut savepoint = sqlx::Connection::begin(&mut *conn).await?;
    let done = sqlx::query(
        "UPDATE seasonal_links
         SET season_id = $2, original_emote_id = $3, family_id = $4, similarity = $5,
             state = 'pending', first_reviewer_id = NULL, first_reviewed_at = NULL,
             second_reviewer_id = NULL, decided_by = NULL, decided_at = NULL, reason = NULL,
             queued_at = now(), updated_at = now()
         WHERE id = $1 AND state <> 'rejected'",
    )
    .bind(id)
    .bind(change.season)
    .bind(change.original)
    .bind(change.family)
    .bind(change.similarity)
    .execute(&mut *savepoint)
    .await;
    settle(savepoint, done.map(|_| ())).await
}

/// A report pulls the link (the first report's time stays).
pub async fn pull(conn: &mut PgConnection, id: Uuid) -> DbResult<()> {
    sqlx::query(
        "UPDATE seasonal_links SET pulled_at = coalesce(pulled_at, now()), updated_at = now()
         WHERE id = $1",
    )
    .bind(id)
    .execute(conn)
    .await?;
    Ok(())
}

/// How long after a moderator kept a link a new report leaves it served.
pub const KEPT_DAYS: i32 = 30;

/// Whether a moderator settled this already: they kept the link after a report by `reporter`, or
/// after anyone's in the last [`KEPT_DAYS`] days.
pub async fn kept_before(conn: &mut PgConnection, id: Uuid, reporter: Uuid) -> DbResult<bool> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM seasonal_link_reports
                        WHERE link_id = $1 AND state = 'kept'
                          AND (reporter_id = $2
                               OR resolved_at > now() - make_interval(days => $3)))",
    )
    .bind(id)
    .bind(reporter)
    .bind(KEPT_DAYS)
    .fetch_one(conn)
    .await?)
}

/// A moderator kept a reported link: it is served again.
pub async fn keep(conn: &mut PgConnection, id: Uuid) -> DbResult<()> {
    sqlx::query("UPDATE seasonal_links SET pulled_at = NULL, updated_at = now() WHERE id = $1")
        .bind(id)
        .execute(conn)
        .await?;
    Ok(())
}

/// The links a moderator should look at after a report: pulled by one, or still served with one
/// open ([`kept_before`]).
const REPORTED: &str =
    "(l.pulled_at IS NOT NULL OR l.id IN (SELECT r.link_id FROM seasonal_link_reports r
                                               WHERE r.state = 'open'))
                        AND l.state <> 'rejected'";

/// A part of the review tab, as a filter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Pending,
    SecondApproval,
    Reported,
    Decided,
}

impl Section {
    fn sql(self) -> (&'static str, &'static str) {
        match self {
            Self::Pending => ("l.state = 'pending'", "l.queued_at, l.id"),
            Self::SecondApproval => (
                "l.state = 'pending' AND l.first_reviewer_id IS NOT NULL",
                "l.queued_at, l.id",
            ),
            Self::Reported => (
                REPORTED,
                "coalesce(l.pulled_at, (SELECT min(r.created_at) FROM seasonal_link_reports r
                                        WHERE r.link_id = l.id AND r.state = 'open')), l.id",
            ),
            Self::Decided => ("l.decided_at IS NOT NULL", "l.decided_at DESC, l.id DESC"),
        }
    }
}

/// A page of `section` and how many links it holds.
pub async fn queue(
    conn: &mut PgConnection,
    section: Section,
    limit: i64,
    offset: i64,
) -> DbResult<(Vec<Link>, i64)> {
    let (filter, order) = section.sql();
    let total: i64 = sqlx::query_scalar(&format!(
        "SELECT count(*) FROM seasonal_links l WHERE {filter}"
    ))
    .fetch_one(&mut *conn)
    .await?;
    if limit == 0 {
        return Ok((Vec::new(), total));
    }
    let rows = sqlx::query_as(&format!(
        "{} WHERE {filter} ORDER BY {order} LIMIT $1 OFFSET $2",
        link_select()
    ))
    .bind(limit)
    .bind(offset)
    .fetch_all(conn)
    .await?;
    Ok((rows, total))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, FromRow)]
pub struct Counts {
    pub pending: i64,
    pub second_approval: i64,
    pub reported: i64,
}

pub async fn counts(conn: &mut PgConnection) -> DbResult<Counts> {
    Ok(sqlx::query_as(&format!(
        "SELECT count(*) FILTER (WHERE l.state = 'pending') AS pending,
                count(*) FILTER (WHERE l.state = 'pending' AND l.first_reviewer_id IS NOT NULL)
                    AS second_approval,
                count(*) FILTER (WHERE {REPORTED}) AS reported
         FROM seasonal_links l
         WHERE l.state = 'pending' OR ({REPORTED})"
    ))
    .fetch_one(conn)
    .await?)
}

/// A served link seen from one emote: the link, its season and the emote on the other side.
#[derive(Clone, Copy, Debug, PartialEq, Eq, FromRow)]
pub struct ServedLink {
    pub link_id: Uuid,
    pub season_id: Uuid,
    pub emote_id: Uuid,
}

/// How many served links one emote page shows at most, each way.
pub const SERVED_MAX: i64 = 100;

/// The served versions of `emote`'s family (none when it has no family), by season, then oldest
/// link first.
pub async fn served_versions(conn: &mut PgConnection, emote: Uuid) -> DbResult<Vec<ServedLink>> {
    Ok(sqlx::query_as(&format!(
        "SELECT l.id AS link_id, l.season_id, l.version_emote_id AS emote_id
         FROM emote_family_members m
         JOIN seasonal_links l ON l.family_id = m.family_id
         JOIN emotes v ON v.id = l.version_emote_id
         JOIN files vf ON vf.id = v.file_id
         JOIN seasons s ON s.id = l.season_id
         WHERE m.emote_id = $1 AND l.version_emote_id <> $1 AND {}
         ORDER BY s.default_start NULLS LAST, lower(s.name), l.created_at, l.id
         LIMIT $2",
        served("l", "v", "vf")
    ))
    .bind(emote)
    .bind(SERVED_MAX)
    .fetch_all(conn)
    .await?)
}

/// The served versions of the normal emotes in a set, by slot name, then oldest link first: for
/// one season, or for every season.
pub async fn served_in_set(
    conn: &mut PgConnection,
    set: Uuid,
    season: Option<Uuid>,
) -> DbResult<Vec<(String, Uuid)>> {
    Ok(sqlx::query_as(&format!(
        "SELECT m.name, l.version_emote_id
         FROM emote_set_members m
         LEFT JOIN set_theme_normals n ON n.set_id = m.set_id AND n.name = m.name
         JOIN emote_family_members f ON f.emote_id = coalesce(n.emote_id, m.emote_id)
         JOIN seasonal_links l ON l.family_id = f.family_id
         JOIN emotes v ON v.id = l.version_emote_id
         JOIN files vf ON vf.id = v.file_id
         WHERE m.set_id = $1 AND ($2::uuid IS NULL OR l.season_id = $2)
           AND l.version_emote_id <> f.emote_id AND {}
         ORDER BY m.name, l.created_at, l.id",
        served("l", "v", "vf")
    ))
    .bind(set)
    .bind(season)
    .fetch_all(conn)
    .await?)
}

/// What `emote` is a served version of: the original each link names, when that one is listed.
pub async fn served_originals(conn: &mut PgConnection, emote: Uuid) -> DbResult<Vec<ServedLink>> {
    Ok(sqlx::query_as(&format!(
        "SELECT l.id AS link_id, l.season_id, l.original_emote_id AS emote_id
         FROM seasonal_links l
         JOIN emotes v ON v.id = l.version_emote_id
         JOIN files vf ON vf.id = v.file_id
         JOIN emotes o ON o.id = l.original_emote_id
         JOIN seasons s ON s.id = l.season_id
         WHERE l.version_emote_id = $1 AND {} AND {}
         ORDER BY s.default_start NULLS LAST, lower(s.name), l.created_at, l.id
         LIMIT $2",
        served("l", "v", "vf"),
        listed("o")
    ))
    .bind(emote)
    .bind(SERVED_MAX)
    .fetch_all(conn)
    .await?)
}

/// Whether the link is served now (for reports: only what anyone can see can be reported).
pub async fn is_served(conn: &mut PgConnection, id: Uuid) -> DbResult<bool> {
    Ok(sqlx::query_scalar(&format!(
        "SELECT EXISTS (SELECT 1 FROM seasonal_links l
                        JOIN emotes v ON v.id = l.version_emote_id
                        JOIN files vf ON vf.id = v.file_id
                        WHERE l.id = $1 AND {})",
        served("l", "v", "vf")
    ))
    .bind(id)
    .fetch_one(conn)
    .await?)
}

// Caps

/// Takes the per-creator lock, so two suggestions at once can't both pass the caps.
pub async fn lock_creator(conn: &mut PgConnection, creator: Uuid) -> DbResult<()> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('seasonal_links:' || $1::text, 0))")
        .bind(creator)
        .execute(conn)
        .await?;
    Ok(())
}

/// The creator's pending links, and the links it made in the last 24 hours.
pub async fn creator_counts(conn: &mut PgConnection, creator: Uuid) -> DbResult<(i64, i64)> {
    Ok(sqlx::query_as(
        "SELECT count(*) FILTER (WHERE state = 'pending'),
                count(*) FILTER (WHERE created_at > now() - interval '24 hours')
         FROM seasonal_links WHERE created_by = $1",
    )
    .bind(creator)
    .fetch_one(conn)
    .await?)
}

// Reports

#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct Report {
    pub id: Uuid,
    pub link_id: Uuid,
    pub reporter_id: Option<Uuid>,
    pub reason: String,
    /// `open`, `kept` or `rejected`.
    pub state: String,
    pub resolved_by: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub resolved_at: Option<DateTime<Utc>>,
}

/// Files a report; `None` when the reporter has an open one on the link already.
pub async fn create_report(
    conn: &mut PgConnection,
    link: Uuid,
    reporter: Uuid,
    reason: &str,
) -> DbResult<Option<Uuid>> {
    Ok(sqlx::query_scalar(
        "INSERT INTO seasonal_link_reports (id, link_id, reporter_id, reason)
         VALUES ($1, $2, $3, $4)
         ON CONFLICT (link_id, reporter_id) WHERE state = 'open' DO NOTHING
         RETURNING id",
    )
    .bind(new_id())
    .bind(link)
    .bind(reporter)
    .bind(reason)
    .fetch_optional(conn)
    .await?)
}

/// Closes every open report on the link as `kept` or `rejected`; returns how many.
pub async fn resolve_reports(
    conn: &mut PgConnection,
    link: Uuid,
    state: &str,
    by: Uuid,
) -> DbResult<u64> {
    Ok(sqlx::query(
        "UPDATE seasonal_link_reports SET state = $2, resolved_by = $3, resolved_at = now()
         WHERE link_id = $1 AND state = 'open'",
    )
    .bind(link)
    .bind(state)
    .bind(by)
    .execute(conn)
    .await?
    .rows_affected())
}

/// The reports on a link, newest first (at most 100).
pub async fn reports_of(conn: &mut PgConnection, link: Uuid) -> DbResult<Vec<Report>> {
    Ok(sqlx::query_as(
        "SELECT id, link_id, reporter_id, reason, state, resolved_by, created_at, resolved_at
         FROM seasonal_link_reports WHERE link_id = $1
         ORDER BY created_at DESC, id DESC LIMIT 100",
    )
    .bind(link)
    .fetch_all(conn)
    .await?)
}

// Merges (ADR 0040)

/// What an emote merge did to seasonal links, for the audit.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MergeMoves {
    /// Links that now name the target as their original.
    pub originals: Vec<Uuid>,
    /// Links whose version is now the target, still locked to the same file.
    pub versions: Vec<Uuid>,
    /// Links whose version is now the target with another file: back in review, the lock on the
    /// target's file and no score (two moderators).
    pub requeued: Vec<Uuid>,
    /// Links that can't stand after the merge: rejected.
    pub rejected: Vec<Uuid>,
    /// The families merged, as (kept, dropped).
    pub families: Option<(Uuid, Uuid)>,
}

/// The reason a merge gives the links it rejects.
pub const MERGE_REASON: &str = "The version or the original was merged into another emote.";

/// Moves `source`'s seasonal part to `target` in the merge's transaction (`source` is being
/// retired into `target`): its family membership (families merge when both have one), the links
/// naming it as original, and the links it is the version of. A link that can't stand (its
/// version and original become one emote, or a version would sit in its own family, or the target
/// has a live link for that season) is rejected, never left half-moved.
pub async fn emote_merged(
    conn: &mut PgConnection,
    source: Uuid,
    target: Uuid,
    by: Uuid,
) -> DbResult<MergeMoves> {
    let mut moves = MergeMoves::default();
    // Every link either emote is part of, locked in ID order.
    sqlx::query(
        "SELECT id FROM seasonal_links
         WHERE version_emote_id IN ($1, $2) OR original_emote_id IN ($1, $2)
         ORDER BY id FOR UPDATE",
    )
    .bind(source)
    .bind(target)
    .execute(&mut *conn)
    .await?;

    // Families.
    let from = family_of(&mut *conn, source).await?;
    let into = family_of(&mut *conn, target).await?;
    match (from, into) {
        (Some(_), None) => {
            sqlx::query("UPDATE emote_family_members SET emote_id = $2 WHERE emote_id = $1")
                .bind(source)
                .bind(target)
                .execute(&mut *conn)
                .await?;
        }
        (Some(from), Some(into)) => {
            if from != into {
                let (first, second) = if from < into {
                    (from, into)
                } else {
                    (into, from)
                };
                lock_family(&mut *conn, first).await?;
                lock_family(&mut *conn, second).await?;
                merge_families(&mut *conn, into, from).await?;
                moves.families = Some((into, from));
            }
            sqlx::query("DELETE FROM emote_family_members WHERE emote_id = $1")
                .bind(source)
                .execute(&mut *conn)
                .await?;
        }
        _ => {}
    }

    // Links that can't stand: the version and the original become one emote, or the version is
    // (or becomes) a member of its own family.
    let reject_sql = "UPDATE seasonal_links l
         SET state = 'rejected', decided_by = $3, decided_at = now(), reason = $4,
             updated_at = now()
         WHERE l.state <> 'rejected' AND (
               (l.version_emote_id = $1 AND l.original_emote_id = $2)
            OR (l.version_emote_id = $2 AND l.original_emote_id = $1)
            OR (l.version_emote_id IN ($1, $2) AND EXISTS (
                    SELECT 1 FROM emote_family_members m
                    WHERE m.family_id = l.family_id AND m.emote_id IN ($1, $2)))
            OR (l.version_emote_id = $1 AND EXISTS (
                    SELECT 1 FROM seasonal_links t
                    WHERE t.version_emote_id = $2 AND t.season_id = l.season_id
                      AND t.state <> 'rejected' AND t.id <> l.id)))
         RETURNING l.id";
    moves.rejected = sqlx::query_scalar(reject_sql)
        .bind(source)
        .bind(target)
        .bind(by)
        .bind(MERGE_REASON)
        .fetch_all(&mut *conn)
        .await?;

    // Links naming the source as their original name the target. Rejected ones keep theirs
    // unless that would make them point at themselves.
    moves.originals = sqlx::query_scalar(
        "UPDATE seasonal_links SET original_emote_id = $2, updated_at = now()
         WHERE original_emote_id = $1 AND version_emote_id <> $2 AND state <> 'rejected'
         RETURNING id",
    )
    .bind(source)
    .bind(target)
    .fetch_all(&mut *conn)
    .await?;

    // Live links of the source as the version move to the target. With the same file they stand
    // as they are; with another one they go back to review, locked to the target's file.
    let target_sha: Option<Vec<u8>> = file_of(&mut *conn, target).await?.map(|(sha, _)| sha);
    let moved: Vec<(Uuid, bool)> = sqlx::query_as(
        "UPDATE seasonal_links
         SET version_emote_id = $2, updated_at = now()
         WHERE version_emote_id = $1 AND state <> 'rejected'
         RETURNING id, file_sha256 IS NOT DISTINCT FROM $3",
    )
    .bind(source)
    .bind(target)
    .bind(target_sha.as_deref())
    .fetch_all(&mut *conn)
    .await?;
    for (id, same) in moved {
        if same {
            moves.versions.push(id);
            continue;
        }
        match target_sha.as_deref() {
            Some(sha) => {
                sqlx::query(
                    "UPDATE seasonal_links
                     SET file_sha256 = $2, similarity = NULL, state = 'pending',
                         first_reviewer_id = NULL, first_reviewed_at = NULL,
                         second_reviewer_id = NULL, decided_by = NULL, decided_at = NULL,
                         reason = NULL, queued_at = now()
                     WHERE id = $1",
                )
                .bind(id)
                .bind(sha)
                .execute(&mut *conn)
                .await?;
                moves.requeued.push(id);
            }
            None => {
                reject(&mut *conn, id, by, Some(MERGE_REASON)).await?;
                moves.rejected.push(id);
            }
        }
    }
    Ok(moves)
}
