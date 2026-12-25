//! Set themes (ADR 0063, phase 2): per theme, another emote for some slots of one set. A theme
//! that is on has its versions written into the slots, with the normal emotes kept in
//! `set_theme_normals`; [`apply`] is the one place that writes them. Every write here locks the
//! set first, like every other set write (`sets::add_member`).

use std::collections::HashMap;

use chrono::{DateTime, NaiveDate, Utc};
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::error::{DbError, DbResult, unique_violation};
use crate::ids::new_id;

#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct Theme {
    pub id: Uuid,
    pub set_id: Uuid,
    pub season_id: Option<Uuid>,
    pub name: String,
    pub automatic: bool,
    pub time_zone: String,
    pub skip_until: Option<NaiveDate>,
    pub created_at: DateTime<Utc>,
}

/// The theme a set shows now, and whether it ends with its season.
#[derive(Clone, Copy, Debug, PartialEq, Eq, FromRow)]
pub struct Active {
    pub theme_id: Uuid,
    pub scheduled: bool,
}

/// A slot of a set: its name, its normal emote, and the version a theme has for it.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct Slot {
    pub name: String,
    pub normal: Uuid,
    pub version: Option<Uuid>,
}

const THEME: &str =
    "t.id, t.set_id, t.season_id, t.name, t.automatic, t.time_zone, t.skip_until, t.created_at";

/// A set's themes, oldest first.
pub async fn list(conn: &mut PgConnection, set_id: Uuid) -> DbResult<Vec<Theme>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {THEME} FROM set_themes t WHERE t.set_id = $1 ORDER BY t.created_at, t.id"
    ))
    .bind(set_id)
    .fetch_all(conn)
    .await?)
}

pub async fn get(conn: &mut PgConnection, id: Uuid) -> DbResult<Option<Theme>> {
    Ok(
        sqlx::query_as(&format!("SELECT {THEME} FROM set_themes t WHERE t.id = $1"))
            .bind(id)
            .fetch_optional(conn)
            .await?,
    )
}

/// Locks the set for its other writers until the transaction ends.
pub async fn lock(conn: &mut PgConnection, set_id: Uuid) -> DbResult<()> {
    crate::sets::lock_set(conn, set_id).await.map(|_| ())
}

pub async fn active(conn: &mut PgConnection, set_id: Uuid) -> DbResult<Option<Active>> {
    Ok(
        sqlx::query_as("SELECT theme_id, scheduled FROM set_theme_state WHERE set_id = $1")
            .bind(set_id)
            .fetch_optional(conn)
            .await?,
    )
}

/// How many slots each of a set's themes changes.
pub async fn counts(conn: &mut PgConnection, set_id: Uuid) -> DbResult<Vec<(Uuid, i64)>> {
    Ok(sqlx::query_as(
        "SELECT theme_id, count(*) FROM set_theme_versions WHERE set_id = $1 GROUP BY theme_id",
    )
    .bind(set_id)
    .fetch_all(conn)
    .await?)
}

/// `NameTaken` when the set has a theme with that name or for that season.
pub async fn create(
    conn: &mut PgConnection,
    set_id: Uuid,
    season_id: Option<Uuid>,
    name: &str,
    by: Uuid,
) -> DbResult<Theme> {
    sqlx::query_as(&format!(
        "INSERT INTO set_themes AS t (id, set_id, season_id, name, created_by)
         VALUES ($1, $2, $3, $4, $5) RETURNING {THEME}"
    ))
    .bind(new_id())
    .bind(set_id)
    .bind(season_id)
    .bind(name)
    .bind(by)
    .fetch_one(conn)
    .await
    .map_err(taken)
}

fn taken(err: sqlx::Error) -> DbError {
    match unique_violation(&err) {
        Some("set_themes_season" | "set_themes_name") => DbError::NameTaken,
        _ => err.into(),
    }
}

/// Changes what is given. Turning `automatic` on forgets an earlier "not this season".
pub async fn update(
    conn: &mut PgConnection,
    id: Uuid,
    name: Option<&str>,
    automatic: Option<bool>,
    time_zone: Option<&str>,
) -> DbResult<Theme> {
    sqlx::query_as(&format!(
        "UPDATE set_themes t SET name = coalesce($2, t.name),
                automatic = coalesce($3, t.automatic),
                time_zone = coalesce($4, t.time_zone),
                skip_until = CASE WHEN $3 THEN NULL ELSE t.skip_until END
         WHERE t.id = $1 RETURNING {THEME}"
    ))
    .bind(id)
    .bind(name)
    .bind(automatic)
    .bind(time_zone)
    .fetch_optional(conn)
    .await
    .map_err(taken)?
    .ok_or(DbError::NotFound)
}

/// Deletes a theme. Turn it off first ([`apply`] with `None`).
pub async fn delete(conn: &mut PgConnection, id: Uuid) -> DbResult<bool> {
    Ok(sqlx::query("DELETE FROM set_themes WHERE id = $1")
        .bind(id)
        .execute(conn)
        .await?
        .rows_affected()
        > 0)
}

pub async fn skip_until(
    conn: &mut PgConnection,
    id: Uuid,
    until: Option<NaiveDate>,
) -> DbResult<()> {
    sqlx::query("UPDATE set_themes SET skip_until = $2 WHERE id = $1")
        .bind(id)
        .bind(until)
        .execute(conn)
        .await?;
    Ok(())
}

/// The set's slots with their normal emotes and what `theme` has for them, by name. With
/// `emote`, only the slots whose normal emote that is.
pub async fn slots(
    conn: &mut PgConnection,
    set_id: Uuid,
    theme: Uuid,
    emote: Option<Uuid>,
) -> DbResult<Vec<Slot>> {
    Ok(sqlx::query_as(
        "SELECT m.name, coalesce(n.emote_id, m.emote_id) AS normal, v.emote_id AS version
         FROM emote_set_members m
         LEFT JOIN set_theme_normals n ON n.set_id = m.set_id AND n.name = m.name
         LEFT JOIN set_theme_versions v ON v.theme_id = $2 AND v.name = m.name
         WHERE m.set_id = $1 AND ($3::uuid IS NULL OR coalesce(n.emote_id, m.emote_id) = $3)
         ORDER BY lower(m.name), m.name",
    )
    .bind(set_id)
    .bind(theme)
    .bind(emote)
    .fetch_all(conn)
    .await?)
}

/// The normal emotes of the slots that show a version now, by slot name.
pub async fn normals(conn: &mut PgConnection, set_id: Uuid) -> DbResult<HashMap<String, Uuid>> {
    let rows: Vec<(String, Uuid)> =
        sqlx::query_as("SELECT name, emote_id FROM set_theme_normals WHERE set_id = $1")
            .bind(set_id)
            .fetch_all(conn)
            .await?;
    Ok(rows.into_iter().collect())
}

/// The first of `emotes` that is a normal emote of the set, in the order they were added.
pub async fn first_held(
    conn: &mut PgConnection,
    set_id: Uuid,
    emotes: &[Uuid],
) -> DbResult<Option<Uuid>> {
    Ok(sqlx::query_scalar(
        "SELECT coalesce(n.emote_id, m.emote_id) FROM emote_set_members m
         LEFT JOIN set_theme_normals n ON n.set_id = m.set_id AND n.name = m.name
         WHERE m.set_id = $1 AND coalesce(n.emote_id, m.emote_id) = ANY($2)
         ORDER BY m.added_at, m.name LIMIT 1",
    )
    .bind(set_id)
    .bind(emotes)
    .fetch_optional(conn)
    .await?)
}

/// Picks (or with `None` drops) the version a theme shows in a slot. `NotFound` when the set has
/// no such slot. [`apply`] shows it when the theme is on.
pub async fn pick(
    conn: &mut PgConnection,
    theme: &Theme,
    slot: &str,
    version: Option<Uuid>,
    by: Uuid,
) -> DbResult<()> {
    let Some(version) = version else {
        let known: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM emote_set_members WHERE set_id = $1 AND name = $2)",
        )
        .bind(theme.set_id)
        .bind(slot)
        .fetch_one(&mut *conn)
        .await?;
        if !known {
            return Err(DbError::NotFound);
        }
        sqlx::query("DELETE FROM set_theme_versions WHERE theme_id = $1 AND name = $2")
            .bind(theme.id)
            .bind(slot)
            .execute(conn)
            .await?;
        return Ok(());
    };
    let done = sqlx::query(
        "INSERT INTO set_theme_versions (theme_id, set_id, name, emote_id, picked_by)
         SELECT $1, m.set_id, m.name, $4, $5 FROM emote_set_members m
         WHERE m.set_id = $2 AND m.name = $3
         ON CONFLICT (theme_id, name) DO UPDATE
         SET emote_id = excluded.emote_id, picked_by = excluded.picked_by, picked_at = now()",
    )
    .bind(theme.id)
    .bind(theme.set_id)
    .bind(slot)
    .bind(version)
    .bind(by)
    .execute(conn)
    .await?;
    if done.rows_affected() == 0 {
        return Err(DbError::NotFound);
    }
    Ok(())
}

/// Picks `versions[i]` for the slot `names[i]` (each name once), where the theme has no pick yet.
pub async fn pick_missing(
    conn: &mut PgConnection,
    theme: &Theme,
    names: &[String],
    versions: &[Uuid],
    by: Uuid,
) -> DbResult<()> {
    sqlx::query(
        "INSERT INTO set_theme_versions (theme_id, set_id, name, emote_id, picked_by)
         SELECT $1, m.set_id, m.name, p.emote_id, $5
         FROM unnest($3::text[], $4::uuid[]) AS p(name, emote_id)
         JOIN emote_set_members m ON m.set_id = $2 AND m.name = p.name
         ON CONFLICT (theme_id, name) DO NOTHING",
    )
    .bind(theme.id)
    .bind(theme.set_id)
    .bind(names)
    .bind(versions)
    .bind(by)
    .execute(conn)
    .await?;
    Ok(())
}

/// Makes the set show `theme` (`None`: its normal emotes): also run after a pick of the theme
/// that is on. A version that can't be shown (deleted, taken down, someone's private emote) is
/// passed over. How many slots changed. The caller holds the set's lock ([`lock`]).
pub async fn apply(
    conn: &mut PgConnection,
    set_id: Uuid,
    theme: Option<Uuid>,
    scheduled: bool,
) -> DbResult<u64> {
    // Kept before the slots change, so nothing is lost and a day's snapshot sees the normal ones.
    sqlx::query(
        "INSERT INTO set_theme_normals (set_id, name, emote_id)
         SELECT m.set_id, m.name, m.emote_id
         FROM emote_set_members m
         JOIN set_theme_versions v ON v.theme_id = $2 AND v.name = m.name AND v.emote_id <> m.emote_id
         WHERE m.set_id = $1
         ON CONFLICT DO NOTHING",
    )
    .bind(set_id)
    .bind(theme)
    .execute(&mut *conn)
    .await?;
    let changed = sqlx::query(
        "UPDATE emote_set_members m SET emote_id = want.emote_id
         FROM (SELECT n.name, coalesce(e.id, n.emote_id) AS emote_id
               FROM set_theme_normals n
               JOIN emote_sets s ON s.id = n.set_id
               LEFT JOIN set_theme_versions v ON v.theme_id = $2 AND v.name = n.name
               LEFT JOIN emotes e ON e.id = v.emote_id AND e.deleted_at IS NULL
                    AND e.state IN ('approved', 'pending')
                    AND (NOT e.private OR e.owner_account_id = s.owner_account_id)
               WHERE n.set_id = $1) want
         WHERE m.set_id = $1 AND m.name = want.name AND m.emote_id <> want.emote_id",
    )
    .bind(set_id)
    .bind(theme)
    .execute(&mut *conn)
    .await?
    .rows_affected();
    sqlx::query(
        "DELETE FROM set_theme_normals n USING emote_set_members m
         WHERE n.set_id = $1 AND m.set_id = n.set_id AND m.name = n.name AND m.emote_id = n.emote_id",
    )
    .bind(set_id)
    .execute(&mut *conn)
    .await?;
    match theme {
        Some(theme) => {
            sqlx::query(
                "INSERT INTO set_theme_state (set_id, theme_id, scheduled) VALUES ($1, $2, $3)
                 ON CONFLICT (set_id) DO UPDATE SET theme_id = excluded.theme_id,
                     scheduled = excluded.scheduled,
                     switched_at = CASE WHEN set_theme_state.theme_id = excluded.theme_id
                                        THEN set_theme_state.switched_at ELSE now() END",
            )
            .bind(set_id)
            .bind(theme)
            .bind(scheduled)
            .execute(conn)
            .await?;
        }
        None => {
            sqlx::query("DELETE FROM set_theme_state WHERE set_id = $1")
                .bind(set_id)
                .execute(conn)
                .await?;
        }
    }
    Ok(changed)
}

/// Drops `emote` from every theme and puts the slots showing it as a version back to their normal
/// emote, before it leaves its sets (deleted or taken down). The slots that changed: (set, name).
/// The caller holds the sets' locks.
pub async fn forget_version(conn: &mut PgConnection, emote: Uuid) -> DbResult<Vec<(Uuid, String)>> {
    sqlx::query("DELETE FROM set_theme_versions WHERE emote_id = $1")
        .bind(emote)
        .execute(&mut *conn)
        .await?;
    let back = sqlx::query_as(
        "UPDATE emote_set_members m SET emote_id = n.emote_id FROM set_theme_normals n
         WHERE m.emote_id = $1 AND n.emote_id <> $1 AND n.set_id = m.set_id AND n.name = m.name
         RETURNING m.set_id, m.name",
    )
    .bind(emote)
    .fetch_all(&mut *conn)
    .await?;
    drop_equal(conn, &back).await?;
    Ok(back)
}

/// A normal emote is only kept while its slot shows another one.
async fn drop_equal(conn: &mut PgConnection, slots: &[(Uuid, String)]) -> DbResult<()> {
    let (sets, names): (Vec<Uuid>, Vec<&str>) = slots
        .iter()
        .map(|(set, name)| (*set, name.as_str()))
        .unzip();
    sqlx::query(
        "DELETE FROM set_theme_normals n
         USING emote_set_members m, unnest($1::uuid[], $2::text[]) AS s(set_id, name)
         WHERE n.set_id = s.set_id AND n.name = s.name
           AND m.set_id = n.set_id AND m.name = n.name AND m.emote_id = n.emote_id",
    )
    .bind(sets)
    .bind(names)
    .execute(conn)
    .await?;
    Ok(())
}

/// A merge of `source` into `target` (ADR 0040), after the memberships moved: themes and normal
/// emotes name the target.
pub async fn merge(conn: &mut PgConnection, source: Uuid, target: Uuid) -> DbResult<()> {
    sqlx::query("UPDATE set_theme_versions SET emote_id = $2 WHERE emote_id = $1")
        .bind(source)
        .bind(target)
        .execute(&mut *conn)
        .await?;
    sqlx::query("UPDATE set_theme_normals SET emote_id = $2 WHERE emote_id = $1")
        .bind(source)
        .bind(target)
        .execute(&mut *conn)
        .await?;
    let slots: Vec<(Uuid, String)> =
        sqlx::query_as("SELECT set_id, name FROM set_theme_normals WHERE emote_id = $1")
            .bind(target)
            .fetch_all(&mut *conn)
            .await?;
    drop_equal(conn, &slots).await
}

/// An automatic theme, or one that is on by its schedule, with its season's default dates.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct Due {
    #[sqlx(flatten)]
    pub theme: Theme,
    /// The theme the set shows now, and whether that one ends with its season.
    pub active_id: Option<Uuid>,
    pub scheduled: bool,
}

/// What the minute loop looks at, oldest theme first.
pub async fn due(conn: &mut PgConnection) -> DbResult<Vec<Due>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {THEME}, a.theme_id AS active_id, coalesce(a.scheduled, false) AS scheduled
         FROM set_themes t LEFT JOIN set_theme_state a ON a.set_id = t.set_id
         WHERE t.automatic OR (a.theme_id = t.id AND a.scheduled)
         ORDER BY t.created_at, t.id"
    ))
    .fetch_all(conn)
    .await?)
}
