//! Emotes and their tags. New emotes start `pending` (D10).

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Utc};
use cyex_tv_shared::model::{ApprovalState, EmoteState, EventType, SetKind};
use cyex_tv_shared::review_hints::NameScript;
use serde_json::json;
use sqlx::{Connection, FromRow, PgConnection};
use uuid::Uuid;

use crate::error::{DbError, DbResult, retrying};
use crate::favorites::MergedKeys;
use crate::ids::{self, new_id};
use crate::sets::{self, Set};
use crate::{jobs, outbox, privacy};

#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct Emote {
    pub id: Uuid,
    pub owner_account_id: Option<Uuid>,
    pub file_id: Option<Uuid>,
    pub name: String,
    pub zero_width: bool,
    pub private: bool,
    /// Reachable by link, left out of listings (ADR 0020). Never with `private`.
    pub unlisted: bool,
    pub nsfw: bool,
    pub animated: bool,
    pub state: EmoteState,
    /// Public listing and personal use (ADR 0039). `unlisted` follows `listing_review` (a trigger).
    pub listing_review: ApprovalState,
    pub personal_review: ApprovalState,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, Default)]
pub struct NewEmote<'a> {
    pub owner_account_id: Uuid,
    pub file_id: Option<Uuid>,
    pub name: &'a str,
    pub animated: bool,
    pub zero_width: bool,
    pub private: bool,
    /// Never with `private` (a CHECK refuses both).
    pub unlisted: bool,
    pub nsfw: bool,
}

/// Fields to change. `None` leaves a field as it is. `unlisted` is derived by a trigger from
/// `private` and `listing_review` (ADR 0039): whatever is written to it is replaced.
#[derive(Clone, Debug, Default)]
pub struct EmotePatch<'a> {
    pub name: Option<&'a str>,
    pub zero_width: Option<bool>,
    pub private: Option<bool>,
    pub unlisted: Option<bool>,
    pub nsfw: Option<bool>,
    pub listing_review: Option<ApprovalState>,
}

const EMOTE: &str = "id, owner_account_id, file_id, name, zero_width, private, unlisted, nsfw, \
                     animated, state, listing_review, personal_review, created_at, \
                     updated_at, deleted_at";

pub async fn create(conn: &mut PgConnection, new: &NewEmote<'_>) -> DbResult<Emote> {
    Ok(sqlx::query_as(&format!(
        "INSERT INTO emotes (id, owner_account_id, file_id, name, animated, zero_width, private,
                             nsfw, unlisted, name_script)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
         RETURNING {EMOTE}"
    ))
    .bind(new_id())
    .bind(new.owner_account_id)
    .bind(new.file_id)
    .bind(new.name)
    .bind(new.animated)
    .bind(new.zero_width)
    .bind(new.private)
    .bind(new.nsfw)
    .bind(new.unlisted)
    // No tags yet: `set_tags` writes the script again with them (ADR 0046).
    .bind(NameScript::of::<&str>(new.name, &[]))
    .fetch_one(conn)
    .await?)
}

/// Writes the main script of an emote's name and tags (ADR 0046). [`update`] (with a new name)
/// and [`set_tags`] call it, so it follows every rename and retag.
pub async fn refresh_name_script(conn: &mut PgConnection, id: Uuid) -> DbResult<()> {
    let found: Option<(String, Vec<String>)> = sqlx::query_as(
        "SELECT e.name, coalesce(array_agg(t.tag) FILTER (WHERE t.tag IS NOT NULL), '{}')
         FROM emotes e LEFT JOIN emote_tags t ON t.emote_id = e.id
         WHERE e.id = $1
         GROUP BY e.id",
    )
    .bind(id)
    .fetch_optional(&mut *conn)
    .await?;
    let Some((name, tags)) = found else {
        return Ok(());
    };
    sqlx::query("UPDATE emotes SET name_script = $2 WHERE id = $1 AND name_script <> $2")
        .bind(id)
        .bind(NameScript::of(&name, &tags))
        .execute(conn)
        .await?;
    Ok(())
}

/// Records the country an upload came from (Cloudflare's, ADR 0046; never the IP). `None`
/// leaves it unknown.
pub async fn set_upload_country(
    conn: &mut PgConnection,
    id: Uuid,
    country: Option<&str>,
) -> DbResult<()> {
    sqlx::query("UPDATE emotes SET upload_country = $2 WHERE id = $1")
        .bind(id)
        .bind(country)
        .execute(conn)
        .await?;
    Ok(())
}

/// An emote that isn't deleted, in any state.
pub async fn get(conn: &mut PgConnection, id: Uuid) -> DbResult<Option<Emote>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {EMOTE} FROM emotes WHERE id = $1 AND deleted_at IS NULL"
    ))
    .bind(id)
    .fetch_optional(conn)
    .await?)
}

/// Like `get`, but locks the row until the transaction ends. Use it to read the "before" of an
/// audited change. `FOR NO KEY UPDATE`: other writers of the emote wait, but a member insert's
/// foreign key check (`KEY SHARE`) doesn't, so `sets::add_member` holding a set never waits here
/// while this transaction's version trigger waits for that set.
pub async fn lock(conn: &mut PgConnection, id: Uuid) -> DbResult<Option<Emote>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {EMOTE} FROM emotes WHERE id = $1 AND deleted_at IS NULL FOR NO KEY UPDATE"
    ))
    .bind(id)
    .fetch_optional(conn)
    .await?)
}

/// Like [`lock`], but an emote in any state, deleted and merged ones included.
pub async fn lock_any(conn: &mut PgConnection, id: Uuid) -> DbResult<Option<Emote>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {EMOTE} FROM emotes WHERE id = $1 FOR NO KEY UPDATE"
    ))
    .bind(id)
    .fetch_optional(conn)
    .await?)
}

/// Emotes in any state, deleted and merged ones included, by ID.
pub async fn get_any(conn: &mut PgConnection, ids: &[Uuid]) -> DbResult<Vec<Emote>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    Ok(sqlx::query_as(&format!(
        "SELECT {EMOTE} FROM emotes WHERE id = ANY($1) ORDER BY id"
    ))
    .bind(ids)
    .fetch_all(conn)
    .await?)
}

/// The file an emote was made from, whatever its state; `None` for no such emote.
pub async fn file_of(conn: &mut PgConnection, id: Uuid) -> DbResult<Option<Option<Uuid>>> {
    Ok(
        sqlx::query_scalar("SELECT file_id FROM emotes WHERE id = $1")
            .bind(id)
            .fetch_optional(conn)
            .await?,
    )
}

pub async fn update(conn: &mut PgConnection, id: Uuid, patch: &EmotePatch<'_>) -> DbResult<Emote> {
    let updated: Emote = sqlx::query_as(&format!(
        "UPDATE emotes
         SET name = coalesce($2, name),
             zero_width = coalesce($3, zero_width),
             private = coalesce($4, private),
             nsfw = coalesce($5, nsfw),
             unlisted = coalesce($6, unlisted),
             listing_review = coalesce($7, listing_review),
             updated_at = now()
         WHERE id = $1 AND deleted_at IS NULL
         RETURNING {EMOTE}"
    ))
    .bind(id)
    .bind(patch.name)
    .bind(patch.zero_width)
    .bind(patch.private)
    .bind(patch.nsfw)
    .bind(patch.unlisted)
    .bind(patch.listing_review)
    .fetch_optional(&mut *conn)
    .await?
    .ok_or(DbError::NotFound)?;
    if patch.name.is_some() {
        refresh_name_script(conn, id).await?;
    }
    Ok(updated)
}

/// Which of an emote's flags staff set last: only staff take those back (ADR 0024).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, FromRow)]
pub struct StaffFlags {
    /// Staff made it private.
    pub staff_private: bool,
    /// Staff decided whether it is zero-width.
    pub staff_zero_width: bool,
}

pub async fn staff_flags(conn: &mut PgConnection, id: Uuid) -> DbResult<StaffFlags> {
    Ok(
        sqlx::query_as("SELECT staff_private, staff_zero_width FROM emotes WHERE id = $1")
            .bind(id)
            .fetch_optional(conn)
            .await?
            .unwrap_or_default(),
    )
}

/// Notes what staff changed on someone else's emote: whether it is private, and that they set
/// zero-width. `None` and `false` leave the note as it is.
pub async fn note_staff_flags(
    conn: &mut PgConnection,
    id: Uuid,
    private: Option<bool>,
    zero_width: bool,
) -> DbResult<()> {
    sqlx::query(
        "UPDATE emotes SET staff_private = coalesce($2, staff_private),
                           staff_zero_width = staff_zero_width OR $3
         WHERE id = $1",
    )
    .bind(id)
    .bind(private)
    .bind(zero_width)
    .execute(conn)
    .await?;
    Ok(())
}

/// Sets an emote's state outright, with both approvals to match (ADR 0039): `approved` approves
/// the listing and personal use, `rejected` and `taken_down` deny both, `pending` makes both
/// pending. Reviews go through [`review`], [`decide_listing`] and [`decide_personal`], takedowns
/// through [`take_down`]. Audit and events are the caller's part.
pub async fn set_state(conn: &mut PgConnection, id: Uuid, state: EmoteState) -> DbResult<Emote> {
    sqlx::query_as(&format!(
        "UPDATE emotes SET state = $2, updated_at = now(),
             listing_review = CASE $2 WHEN 'approved' THEN 'approved' WHEN 'pending' THEN 'pending'
                                      ELSE 'denied' END,
             personal_review = CASE $2 WHEN 'approved' THEN 'approved' WHEN 'pending' THEN 'pending'
                                       ELSE 'denied' END
         WHERE id = $1 AND deleted_at IS NULL
         RETURNING {EMOTE}"
    ))
    .bind(id)
    .bind(state)
    .fetch_optional(conn)
    .await?
    .ok_or(DbError::NotFound)
}

/// Takes emotes down, deleted ones too: a deleted emote that is taken down can't be restored.
/// Audit and events are the caller's part.
pub async fn take_down(conn: &mut PgConnection, ids: &[Uuid]) -> DbResult<()> {
    sqlx::query(
        "UPDATE emotes SET state = 'taken_down', listing_review = 'denied',
                           personal_review = 'denied', updated_at = now()
         WHERE id = ANY($1) AND state <> 'taken_down'",
    )
    .bind(ids)
    .execute(conn)
    .await?;
    Ok(())
}

/// Deletes an emote softly. It disappears from reads; the row stays for the audit trail.
pub async fn delete(conn: &mut PgConnection, id: Uuid) -> DbResult<bool> {
    let done = sqlx::query(
        "UPDATE emotes SET deleted_at = now(), updated_at = now()
         WHERE id = $1 AND deleted_at IS NULL",
    )
    .bind(id)
    .execute(conn)
    .await?;
    Ok(done.rows_affected() > 0)
}

/// The emotes an account uploaded, newest first.
pub async fn list_by_owner(
    conn: &mut PgConnection,
    owner: Uuid,
    limit: i64,
    offset: i64,
) -> DbResult<Vec<Emote>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {EMOTE} FROM emotes
         WHERE owner_account_id = $1 AND deleted_at IS NULL
         ORDER BY id DESC
         LIMIT $2 OFFSET $3"
    ))
    .bind(owner)
    .bind(limit)
    .bind(offset)
    .fetch_all(conn)
    .await?)
}

/// The review queue: emotes in `state`, oldest first, and how many there are.
pub async fn list_by_state(
    conn: &mut PgConnection,
    state: EmoteState,
    limit: i64,
    offset: i64,
) -> DbResult<(Vec<Emote>, i64)> {
    let items = sqlx::query_as(&format!(
        "SELECT {EMOTE} FROM emotes
         WHERE state = $1 AND deleted_at IS NULL
         ORDER BY created_at, id
         LIMIT $2 OFFSET $3"
    ))
    .bind(state)
    .bind(limit)
    .bind(offset)
    .fetch_all(&mut *conn)
    .await?;
    let total =
        sqlx::query_scalar("SELECT count(*) FROM emotes WHERE state = $1 AND deleted_at IS NULL")
            .bind(state)
            .fetch_one(conn)
            .await?;
    Ok((items, total))
}

/// An emote's tags, sorted.
pub async fn tags(conn: &mut PgConnection, id: Uuid) -> DbResult<Vec<String>> {
    Ok(
        sqlx::query_scalar("SELECT tag FROM emote_tags WHERE emote_id = $1 ORDER BY tag")
            .bind(id)
            .fetch_all(conn)
            .await?,
    )
}

/// Replaces an emote's tags. Duplicates are dropped.
pub async fn set_tags(conn: &mut PgConnection, id: Uuid, tags: &[String]) -> DbResult<()> {
    let mut tx = conn.begin().await?;
    sqlx::query("DELETE FROM emote_tags WHERE emote_id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "INSERT INTO emote_tags (emote_id, tag)
         SELECT $1, tag FROM unnest($2::text[]) AS t (tag)
         ON CONFLICT DO NOTHING",
    )
    .bind(id)
    .bind(tags)
    .execute(&mut *tx)
    .await?;
    refresh_name_script(&mut tx, id).await?;
    tx.commit().await?;
    Ok(())
}

/// Approves or rejects a pending emote. `None` if it isn't pending (or doesn't exist), so two
/// moderators reviewing at once can't both win. Approving approves its public listing; rejecting
/// denies both approvals (ADR 0039).
pub async fn review(
    conn: &mut PgConnection,
    id: Uuid,
    state: EmoteState,
    reviewer: Uuid,
    reason: Option<&str>,
) -> DbResult<Option<Emote>> {
    Ok(sqlx::query_as(&format!(
        "UPDATE emotes
         SET state = $2, reviewed_by = $3, reviewed_at = now(), review_reason = $4,
             requeued_at = NULL, updated_at = now(),
             listing_review = CASE WHEN $2 = 'approved' THEN 'approved' ELSE 'denied' END,
             personal_review = CASE WHEN $2 = 'approved' THEN personal_review ELSE 'denied' END
         WHERE id = $1 AND deleted_at IS NULL AND state = 'pending'
         RETURNING {EMOTE}"
    ))
    .bind(id)
    .bind(state)
    .bind(reviewer)
    .bind(reason)
    .fetch_optional(conn)
    .await?)
}

/// Decides an emote's public listing (ADR 0039): approved lists it (unless private), denied
/// keeps it unlisted. Either way a pending emote becomes usable (`approved`): a denied listing
/// still goes in channel sets by link. With `only_pending`, only while its listing is pending.
/// `None` if nothing matched: rejected, taken down, deleted, or (with `only_pending`) decided.
pub async fn decide_listing(
    conn: &mut PgConnection,
    id: Uuid,
    to: ApprovalState,
    reviewer: Uuid,
    reason: Option<&str>,
    only_pending: bool,
) -> DbResult<Option<Emote>> {
    Ok(sqlx::query_as(&format!(
        "UPDATE emotes
         SET state = 'approved', listing_review = $2, reviewed_by = $3, reviewed_at = now(),
             review_reason = $4, requeued_at = NULL, updated_at = now()
         WHERE id = $1 AND deleted_at IS NULL
           AND state IN ('pending', 'approved')
           AND (NOT $5 OR state = 'pending')
         RETURNING {EMOTE}"
    ))
    .bind(id)
    .bind(to)
    .bind(reviewer)
    .bind(reason)
    .bind(only_pending)
    .fetch_optional(conn)
    .await?)
}

/// Approves a pending emote's public listing with no reviewer: its owner has instant approval
/// (ADR 0041). Personal use stays pending. It counts as done for karma (`karma_counted`), so it
/// never earns points. `None` if it isn't pending (or doesn't exist).
pub async fn auto_approve_listing(conn: &mut PgConnection, id: Uuid) -> DbResult<Option<Emote>> {
    Ok(sqlx::query_as(&format!(
        "UPDATE emotes
         SET state = 'approved', listing_review = 'approved', reviewed_by = NULL,
             reviewed_at = now(), review_reason = NULL, requeued_at = NULL,
             karma_counted = true, updated_at = now()
         WHERE id = $1 AND deleted_at IS NULL AND state = 'pending'
         RETURNING {EMOTE}"
    ))
    .bind(id)
    .fetch_optional(conn)
    .await?)
}

/// Keeps a pending upload unlisted by its owner's choice (ADR 0041, amendment 2): it becomes
/// usable (`approved`) with its listing still pending and not requested, so it is not in the
/// public-listing queue and moves no karma. Personal use stays pending. `None` if it isn't
/// pending (or doesn't exist).
pub async fn keep_unlisted(conn: &mut PgConnection, id: Uuid) -> DbResult<Option<Emote>> {
    Ok(sqlx::query_as(&format!(
        "UPDATE emotes
         SET state = 'approved', listing_review = 'pending', listing_requested = false,
             reviewed_by = NULL, reviewed_at = now(), review_reason = NULL, requeued_at = NULL,
             updated_at = now()
         WHERE id = $1 AND deleted_at IS NULL AND state = 'pending'
         RETURNING {EMOTE}"
    ))
    .bind(id)
    .fetch_optional(conn)
    .await?)
}

/// The owner asks for the public listing of an emote they kept unlisted: it goes to the review
/// queue (`pending`) like a new upload. `None` if it was not kept unlisted (asked already, or
/// decided by staff since), or doesn't exist.
pub async fn request_listing(conn: &mut PgConnection, id: Uuid) -> DbResult<Option<Emote>> {
    Ok(sqlx::query_as(&format!(
        "UPDATE emotes
         SET state = 'pending', listing_requested = true, reviewed_by = NULL, reviewed_at = NULL,
             review_reason = NULL, updated_at = now()
         WHERE id = $1 AND deleted_at IS NULL AND state = 'approved'
           AND NOT listing_requested AND listing_review = 'pending'
         RETURNING {EMOTE}"
    ))
    .bind(id)
    .fetch_optional(conn)
    .await?)
}

/// Decides an emote's personal use (ADR 0039). Its state stays as it is. With `only_pending`,
/// only while its personal use is pending. `None` if nothing matched.
pub async fn decide_personal(
    conn: &mut PgConnection,
    id: Uuid,
    to: ApprovalState,
    reviewer: Uuid,
    reason: Option<&str>,
    only_pending: bool,
) -> DbResult<Option<Emote>> {
    Ok(sqlx::query_as(&format!(
        "UPDATE emotes
         SET personal_review = $2, personal_reviewed_by = $3, personal_reviewed_at = now(),
             personal_review_reason = $4, updated_at = now()
         WHERE id = $1 AND deleted_at IS NULL
           AND state IN ('pending', 'approved')
           AND (NOT $5 OR personal_review = 'pending')
         RETURNING {EMOTE}"
    ))
    .bind(id)
    .bind(to)
    .bind(reviewer)
    .bind(reason)
    .bind(only_pending)
    .fetch_optional(conn)
    .await?)
}

/// Personal emotes can't be wider than this many times their height (ADR 0043).
pub const PERSONAL_MAX_ASPECT: u32 = 3;
/// What the owner reads when personal use was denied for the shape.
pub const TOO_WIDE_FOR_PERSONAL: &str = "Personal emotes can't be wider than 3:1.";
/// An emote enters the personal review queue once this many channels show it (ADR 0043). One
/// place to raise it later.
pub const PERSONAL_REVIEW_MIN_CHANNELS: i32 = crate::personal_review_min_channels!();

/// [`PERSONAL_REVIEW_MIN_CHANNELS`] as a literal, for the queue's SQL (`concat!`).
#[macro_export]
#[doc(hidden)]
macro_rules! personal_review_min_channels {
    () => {
        5
    };
}

/// Wider than 3:1, so never a personal emote.
pub fn too_wide_for_personal(width: u32, height: u32) -> bool {
    u64::from(width) > u64::from(PERSONAL_MAX_ASPECT) * u64::from(height)
}

/// The size of an emote's picture (the stored file), `None` while it has none.
pub async fn picture_size(conn: &mut PgConnection, id: Uuid) -> DbResult<Option<(u32, u32)>> {
    let row: Option<(i32, i32)> = sqlx::query_as(
        "SELECT f.width, f.height FROM emotes e JOIN files f ON f.id = e.file_id WHERE e.id = $1",
    )
    .bind(id)
    .fetch_optional(conn)
    .await?;
    Ok(row.map(|(w, h)| (w.max(0).unsigned_abs(), h.max(0).unsigned_abs())))
}

/// Denies personal use of an emote whose personal use is pending, with no reviewer and `reason`
/// (the 3:1 rule, ADR 0043). `None` if its personal use wasn't pending.
pub async fn deny_personal_automatically(
    conn: &mut PgConnection,
    id: Uuid,
    reason: &str,
) -> DbResult<Option<Emote>> {
    Ok(sqlx::query_as(&format!(
        "UPDATE emotes
         SET personal_review = 'denied', personal_reviewed_by = NULL,
             personal_reviewed_at = now(), personal_review_reason = $2, updated_at = now()
         WHERE id = $1 AND deleted_at IS NULL AND personal_review = 'pending'
         RETURNING {EMOTE}"
    ))
    .bind(id)
    .bind(reason)
    .fetch_optional(conn)
    .await?)
}

/// Sends pending emotes to the end of the review queue (a reviewer took back an approval in its
/// undo time, ADR 0024). Returns the ones moved: emotes that aren't pending are left alone.
pub async fn requeue(conn: &mut PgConnection, ids: &[Uuid]) -> DbResult<Vec<Uuid>> {
    Ok(sqlx::query_scalar(
        "UPDATE emotes SET requeued_at = clock_timestamp()
         WHERE id = ANY($1) AND deleted_at IS NULL AND state = 'pending'
         RETURNING id",
    )
    .bind(ids)
    .fetch_all(conn)
    .await?)
}

/// Sends an approved emote back to review: `pending` again, with the last review cleared. `None`
/// if it wasn't approved (or doesn't exist), or its owner kept it unlisted (nothing to review) and
/// staff didn't list it since. From then on it is reviewed like any other.
pub async fn resubmit(conn: &mut PgConnection, id: Uuid) -> DbResult<Option<Emote>> {
    Ok(sqlx::query_as(&format!(
        "UPDATE emotes
         SET state = 'pending', reviewed_by = NULL, reviewed_at = NULL, review_reason = NULL,
             listing_review = 'pending', listing_requested = true, updated_at = now()
         WHERE id = $1 AND deleted_at IS NULL AND state = 'approved'
           AND (listing_requested OR listing_review = 'approved')
         RETURNING {EMOTE}"
    ))
    .bind(id)
    .fetch_optional(conn)
    .await?)
}

/// The most names one emote can have in one set (ADR 0071).
pub const SLOTS_PER_SET: i64 = 25;

/// How many slots of a set show the emote.
pub async fn slots_in(conn: &mut PgConnection, set_id: Uuid, id: Uuid) -> DbResult<i64> {
    Ok(sqlx::query_scalar(
        "SELECT count(*) FROM emote_set_members WHERE set_id = $1 AND emote_id = $2",
    )
    .bind(set_id)
    .bind(id)
    .fetch_one(conn)
    .await?)
}

/// The sets an emote is in, each once (it may be in one under several names, ADR 0071).
pub async fn sets_containing(conn: &mut PgConnection, id: Uuid) -> DbResult<Vec<Uuid>> {
    Ok(sqlx::query_scalar(
        "SELECT DISTINCT set_id FROM emote_set_members WHERE emote_id = $1 ORDER BY set_id",
    )
    .bind(id)
    .fetch_all(conn)
    .await?)
}

/// Takes an emote out of every set (when it is deleted). Returns the sets it was in, with the
/// name it had there: a slot that showed it as a theme's version is among them, and shows its
/// normal emote again (ADR 0063).
///
/// The sets are locked first, ordered by ID, and only then the member rows: the order every set
/// write uses (`sets::add_member` locks the set, then inserts). Deleting first and letting the
/// version trigger lock the sets afterwards could deadlock with an `add_member` of the same emote
/// to one of them. Tried again on a deadlock (see `retrying!`).
pub async fn remove_from_all_sets(
    conn: &mut PgConnection,
    id: Uuid,
) -> DbResult<Vec<(Uuid, String)>> {
    retrying!(conn, |tx| {
        sqlx::query(
            "SELECT s.id FROM emote_sets s
             WHERE s.id IN (SELECT set_id FROM emote_set_members WHERE emote_id = $1
                            UNION SELECT set_id FROM set_theme_normals WHERE emote_id = $1
                            UNION SELECT set_id FROM set_theme_versions WHERE emote_id = $1)
             ORDER BY s.id
             FOR NO KEY UPDATE",
        )
        .bind(id)
        .execute(&mut *tx)
        .await?;
        let mut left = crate::set_themes::forget_version(&mut *tx, id).await?;
        for sql in LEAVE {
            let gone: Vec<(Uuid, String)> =
                sqlx::query_as(sql).bind(id).fetch_all(&mut *tx).await?;
            left.extend(gone);
        }
        Ok(left)
    })
}

/// Takes the emote `$1` out of its slots, then out of the ones it is the normal emote of, whatever
/// they show now. Two statements, so each finds its rows by index.
const LEAVE: [&str; 2] = [
    "DELETE FROM emote_set_members m WHERE m.emote_id = $1 RETURNING m.set_id, m.name",
    "DELETE FROM emote_set_members m USING set_theme_normals n
     WHERE n.emote_id = $1 AND m.set_id = n.set_id AND m.name = n.name
     RETURNING m.set_id, m.name",
];

/// What a deletion runs over the emote's slots: [`keep_memberships`] (`$1` a list of one emote),
/// then [`remove_from_all_sets`]. Public so the scale test can ask Postgres for the plans.
#[doc(hidden)]
pub fn deletion_sql() -> (String, [&'static str; 2]) {
    (keep_sql(""), LEAVE)
}

/// Writes the slots of the emotes `$1` to `emote_deleted_members`: the ones that show them, and
/// the ones they come back to when a theme ends. `scope` narrows the slots `m`.
fn keep_sql(scope: &str) -> String {
    format!(
        "INSERT INTO emote_deleted_members (emote_id, set_id, name, zero_width, added_by, added_at)
         SELECT m.emote_id, m.set_id, m.name, m.zero_width, m.added_by, m.added_at
         FROM emote_set_members m
         WHERE m.emote_id = ANY($1) {scope}
           AND NOT EXISTS (SELECT 1 FROM set_theme_normals n
                           WHERE n.set_id = m.set_id AND n.name = m.name)
         UNION ALL
         SELECT n.emote_id, m.set_id, m.name, m.zero_width, m.added_by, m.added_at
         FROM set_theme_normals n
         JOIN emote_set_members m ON m.set_id = n.set_id AND m.name = n.name
         WHERE n.emote_id = ANY($1) {scope}
         ON CONFLICT DO NOTHING"
    )
}

/// Keeps the emote's set memberships in `emote_deleted_members` before a deletion removes them,
/// so a restore can put them back. What an earlier deletion kept stays with them: a restore uses
/// it up ([`restore_next_sets`]), so what is left is still to be put back.
pub async fn keep_memberships(conn: &mut PgConnection, id: Uuid) -> DbResult<u64> {
    Ok(sqlx::query(&keep_sql(""))
        .bind([id].as_slice())
        .execute(conn)
        .await?
        .rows_affected())
}

// Emotes in very many sets

/// The most set slots a request changes, or tells clients about, itself (a batch shares them out).
/// An emote in more is left to the worker: [`CLEAR_JOB`], [`ANNOUNCE_JOB`] and [`RESTORE_JOB`] go
/// through the sets a few at a time, so the number of sets holding an emote never decides whether
/// an action on it succeeds.
pub const INLINE_SLOTS: i64 = 500;
/// The worker job that takes deleted and taken-down emotes out of their sets
/// ([`clear_next_sets`]).
pub const CLEAR_JOB: &str = "emote.clear_sets";
/// The worker job that tells the sets holding an emote that it changed ([`announce_to`]).
pub const ANNOUNCE_JOB: &str = "emote.announce";
/// The worker job that puts a restored emote back in its sets ([`restore_next_sets`]).
pub const RESTORE_JOB: &str = "emote.restore_sets";
/// Attempts those jobs get; each goes on where the last one stopped.
const SETS_JOB_ATTEMPTS: i32 = 20;

/// Up to `$2` slots holding any of the emotes `$1`, by their set: the slots that show it, the ones
/// it is the normal emote of, and its places as a theme's version.
const HOLDING: &str = "(SELECT set_id FROM emote_set_members WHERE emote_id = ANY($1) LIMIT $2)
    UNION ALL (SELECT set_id FROM set_theme_normals WHERE emote_id = ANY($1) LIMIT $2)
    UNION ALL (SELECT set_id FROM set_theme_versions WHERE emote_id = ANY($1) LIMIT $2)";

/// Whether more than `most` slots hold `ids`.
pub async fn in_many_sets(conn: &mut PgConnection, ids: &[Uuid], most: i64) -> DbResult<bool> {
    let held: i64 = sqlx::query_scalar(&format!("SELECT count(*) FROM ({HOLDING}) held"))
        .bind(ids)
        .bind(most + 1)
        .fetch_one(conn)
        .await?;
    Ok(held > most)
}

/// The ones of `ids` that a set holds.
pub async fn in_sets(conn: &mut PgConnection, ids: &[Uuid]) -> DbResult<Vec<Uuid>> {
    Ok(sqlx::query_scalar(
        "SELECT emote_id FROM emote_set_members WHERE emote_id = ANY($1)
         UNION SELECT emote_id FROM set_theme_normals WHERE emote_id = ANY($1)
         UNION SELECT emote_id FROM set_theme_versions WHERE emote_id = ANY($1)
         ORDER BY 1",
    )
    .bind(ids)
    .fetch_all(conn)
    .await?)
}

/// While `on`, and at most to the end of the transaction, a change to an emote leaves the versions
/// of the sets holding it alone (`20270321000101_set_change_rows.sql`): the job the transaction
/// queues bumps each set when it gets there.
pub async fn defer_set_versions(conn: &mut PgConnection, on: bool) -> DbResult<()> {
    sqlx::query("SELECT set_config('cyex_tv.defer_set_versions', $1, true)")
        .bind(if on { "on" } else { "off" })
        .execute(conn)
        .await?;
    Ok(())
}

/// Leaves taking `ids` (deleted or taken down in this transaction) out of their sets to the
/// worker.
pub async fn clear_later(conn: &mut PgConnection, ids: &[Uuid]) -> DbResult<()> {
    let ids: Vec<String> = ids.iter().map(|id| ids::to_text(*id)).collect();
    jobs::enqueue(
        conn,
        CLEAR_JOB,
        &json!({ "emote_ids": ids }),
        SETS_JOB_ATTEMPTS,
    )
    .await?;
    Ok(())
}

/// Leaves telling the sets that hold `id` about a change to the worker. Call it before the change:
/// the job notes whether the emote showed until then. One that waits to start from the first set
/// covers this change too.
pub async fn announce_later(conn: &mut PgConnection, id: Uuid) -> DbResult<()> {
    let before: Option<(EmoteState, bool)> =
        sqlx::query_as("SELECT state, private FROM emotes WHERE id = $1")
            .bind(id)
            .fetch_optional(&mut *conn)
            .await?;
    let was_open = before.is_some_and(|(state, private)| state.open(private));
    // Its row stays locked until this commits, so the worker doesn't start it before.
    let waiting: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM jobs
         WHERE kind = $1 AND state = 'queued' AND payload->>'emote_id' = $2
           AND payload->>'after' IS NULL
         LIMIT 1 FOR UPDATE SKIP LOCKED",
    )
    .bind(ANNOUNCE_JOB)
    .bind(ids::to_text(id))
    .fetch_optional(&mut *conn)
    .await?;
    let Some(waiting) = waiting else {
        return announce_from(conn, id, None, was_open).await;
    };
    if was_open {
        sqlx::query("UPDATE jobs SET payload = payload || $2 WHERE id = $1")
            .bind(waiting)
            .bind(json!({ "was_open": true }))
            .execute(conn)
            .await?;
    }
    Ok(())
}

/// Queues [`ANNOUNCE_JOB`] for the sets after `after`; `was_open`: the emote showed before the
/// change.
pub async fn announce_from(
    conn: &mut PgConnection,
    id: Uuid,
    after: Option<Uuid>,
    was_open: bool,
) -> DbResult<()> {
    jobs::enqueue(
        conn,
        ANNOUNCE_JOB,
        &json!({
            "emote_id": ids::to_text(id),
            "after": after.map(ids::to_text),
            "was_open": was_open,
        }),
        SETS_JOB_ATTEMPTS,
    )
    .await?;
    Ok(())
}

/// Leaves putting the restored emote `id` back in the sets it was in to the worker.
pub async fn restore_later(conn: &mut PgConnection, id: Uuid) -> DbResult<()> {
    jobs::enqueue(
        conn,
        RESTORE_JOB,
        &json!({ "emote_id": ids::to_text(id) }),
        SETS_JOB_ATTEMPTS,
    )
    .await?;
    Ok(())
}

/// One round of [`CLEAR_JOB`]: takes those of `ids` that are deleted or taken down out of up to
/// `limit` sets, with one event per set. What a deleted emote held is kept for a restore
/// ([`keep_memberships`]); a restore waits for the round and ends the job, since the emote isn't
/// deleted any more. The number of sets done, 0 when none is left.
pub async fn clear_next_sets(conn: &mut PgConnection, ids: &[Uuid], limit: i64) -> DbResult<usize> {
    retrying!(conn, |tx| {
        let gone: Vec<(Uuid, bool, bool)> = sqlx::query_as(
            "SELECT id, state = 'taken_down', private FROM emotes
             WHERE id = ANY($1) AND (deleted_at IS NOT NULL OR state = 'taken_down')
             ORDER BY id FOR SHARE",
        )
        .bind(ids)
        .fetch_all(&mut *tx)
        .await?;
        let out: Vec<Uuid> = gone.iter().map(|(id, ..)| *id).collect();
        let deleted: Vec<Uuid> = gone
            .iter()
            .filter(|(_, taken_down, _)| !taken_down)
            .map(|(id, ..)| *id)
            .collect();
        // Every topic is public: an event never names an emote nobody but its owner could see.
        let private: HashSet<Uuid> = gone
            .iter()
            .filter(|(.., private)| *private)
            .map(|(id, ..)| *id)
            .collect();
        // Any of them: the ones done are gone from the next round's.
        let held: Vec<Uuid> = sqlx::query_scalar(&format!(
            "SELECT DISTINCT set_id FROM ({HOLDING}) held ORDER BY set_id LIMIT $3"
        ))
        .bind(&out)
        .bind(limit * SLOTS_PER_SET)
        .bind(limit)
        .fetch_all(&mut *tx)
        .await?;
        if held.is_empty() {
            return Ok(0);
        }
        sqlx::query("SELECT 1 FROM emote_sets WHERE id = ANY($1) ORDER BY id FOR NO KEY UPDATE")
            .bind(&held)
            .execute(&mut *tx)
            .await?;
        sqlx::query(&keep_sql("AND m.set_id = ANY($2)"))
            .bind(&deleted)
            .bind(&held)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM set_theme_versions WHERE set_id = ANY($2) AND emote_id = ANY($1)")
            .bind(&out)
            .bind(&held)
            .execute(&mut *tx)
            .await?;
        // As `set_themes::forget_version`: a slot that shows one as a theme's version shows its
        // normal emote again.
        let back: Vec<Uuid> = sqlx::query_scalar(
            "UPDATE emote_set_members m SET emote_id = n.emote_id FROM set_theme_normals n
             WHERE m.set_id = ANY($2) AND m.emote_id = ANY($1)
               AND n.set_id = m.set_id AND n.name = m.name AND n.emote_id <> ALL($1)
             RETURNING m.set_id",
        )
        .bind(&out)
        .bind(&held)
        .fetch_all(&mut *tx)
        .await?;
        let back: HashSet<Uuid> = back.into_iter().collect();
        sqlx::query(
            "DELETE FROM set_theme_normals n USING emote_set_members m
             WHERE n.set_id = ANY($1) AND m.set_id = n.set_id AND m.name = n.name
               AND m.emote_id = n.emote_id",
        )
        .bind(&held)
        .execute(&mut *tx)
        .await?;
        let mut left: HashMap<Uuid, HashSet<Uuid>> = HashMap::new();
        for sql in [
            "DELETE FROM emote_set_members m
             WHERE m.set_id = ANY($2) AND m.emote_id = ANY($1)
             RETURNING m.set_id, m.emote_id",
            "DELETE FROM emote_set_members m USING set_theme_normals n
             WHERE n.set_id = ANY($2) AND n.emote_id = ANY($1)
               AND m.set_id = n.set_id AND m.name = n.name
             RETURNING m.set_id, n.emote_id",
        ] {
            let slots: Vec<(Uuid, Uuid)> = sqlx::query_as(sql)
                .bind(&out)
                .bind(&held)
                .fetch_all(&mut *tx)
                .await?;
            for (set, emote) in slots {
                left.entry(set).or_default().insert(emote);
            }
        }
        for set in sets::get_many(&mut *tx, &held).await? {
            let mut gone = left.get(&set.id).into_iter().flatten();
            match (gone.next(), gone.next()) {
                // One emote left it and nothing else changed there: by its ID.
                (Some(one), None) if !back.contains(&set.id) && !private.contains(one) => {
                    let event = EventType::SetEmoteRemoved;
                    publish_to_set(&mut *tx, &set, event, Some((*one, None))).await?;
                }
                (None, _) if !back.contains(&set.id) => {}
                _ => {
                    let event = EventType::ChannelActiveSetChanged;
                    publish_to_set(&mut *tx, &set, event, None).await?;
                }
            }
        }
        Ok(held.len())
    })
}

/// The next `limit` sets showing `id`, in ID order, from the one after `after` on.
pub async fn next_sets(
    conn: &mut PgConnection,
    id: Uuid,
    after: Option<Uuid>,
    limit: i64,
) -> DbResult<Vec<Uuid>> {
    Ok(sqlx::query_scalar(
        "SELECT DISTINCT set_id FROM emote_set_members
         WHERE emote_id = $1 AND ($2::uuid IS NULL OR set_id > $2)
         ORDER BY set_id LIMIT $3",
    )
    .bind(id)
    .bind(after)
    .bind(limit)
    .fetch_all(conn)
    .await?)
}

/// One round of [`ANNOUNCE_JOB`]: these sets showing `id` get a new version (which
/// [`defer_set_versions`] put off) and, when it shows now or `was_open` before, one event each.
pub async fn announce_to(
    conn: &mut PgConnection,
    id: Uuid,
    set_ids: &[Uuid],
    was_open: bool,
) -> DbResult<()> {
    retrying!(conn, |tx| {
        let found: Option<(EmoteState, bool)> =
            sqlx::query_as("SELECT state, private FROM emotes WHERE id = $1")
                .bind(id)
                .fetch_optional(&mut *tx)
                .await?;
        let Some((state, private)) = found else {
            return Ok(());
        };
        sqlx::query(
            "WITH locked AS (
                 SELECT id FROM emote_sets WHERE id = ANY($1) ORDER BY id FOR NO KEY UPDATE
             ), bumped AS (
                 UPDATE emote_sets s SET version = s.version + 1
                 FROM locked l WHERE s.id = l.id
                 RETURNING s.id, s.version
             )
             INSERT INTO emote_set_changes (set_id, version, emote_id, kind)
             SELECT id, version, $2, 'emote' FROM bumped",
        )
        .bind(set_ids)
        .bind(id)
        .execute(&mut *tx)
        .await?;
        // Every topic is public: one nobody but its owner could ever see isn't told of.
        if was_open || state.open(private) {
            for set in sets::get_many(&mut *tx, set_ids).await? {
                publish_to_set(&mut *tx, &set, EventType::EmoteUpdated, Some((id, None))).await?;
            }
        }
        Ok(())
    })
}

/// What [`restore_next_sets`] did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Restored {
    pub back: u32,
    pub skipped: u32,
    /// More slots are kept than this round took.
    pub more: bool,
}

/// Puts a restored emote back in the next `limit` slots kept for it ([`keep_memberships`]), with
/// their events, where the set still takes it: the name is free there, the set has room, and the
/// emote still fits the set's rules. The others are skipped; neither is kept any longer. Does
/// nothing for an emote that is deleted again: what is kept then waits for the next restore.
pub async fn restore_next_sets(
    conn: &mut PgConnection,
    id: Uuid,
    limit: i64,
) -> DbResult<Restored> {
    let mut done = Restored::default();
    let mut tx = conn.begin().await?;
    let live: Option<(EmoteState, bool)> = sqlx::query_as(
        "SELECT state, private FROM emotes WHERE id = $1 AND deleted_at IS NULL FOR SHARE",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((state, private)) = live else {
        return Ok(done);
    };
    let kept: Vec<(Uuid, String, Option<Uuid>)> = sqlx::query_as(
        "WITH next AS (
             SELECT emote_id, set_id, name FROM emote_deleted_members
             WHERE emote_id = $1 ORDER BY set_id, name LIMIT $2
         )
         DELETE FROM emote_deleted_members d USING next n
         WHERE d.emote_id = n.emote_id AND d.set_id = n.set_id AND d.name = n.name
         RETURNING d.set_id, d.name, d.added_by",
    )
    .bind(id)
    .bind(limit)
    .fetch_all(&mut *tx)
    .await?;
    for (set_id, name, added_by) in &kept {
        // In a savepoint of its own (`add_member`), so a set that refuses leaves the others.
        let added = sets::add_member(
            &mut tx,
            *set_id,
            sets::NewMember {
                emote_id: id,
                name: Some(name),
                added_by: *added_by,
            },
        )
        .await;
        match added {
            Ok(_) => done.back += 1,
            Err(DbError::Sqlx(err)) => return Err(err.into()),
            Err(_) => {
                done.skipped += 1;
                continue;
            }
        }
        // Every topic is public: an event never names an emote public reads hide (ADR 0092).
        if state.open(private)
            && let Some(set) = sets::get(&mut tx, *set_id).await?
        {
            publish_to_set(
                &mut tx,
                &set,
                EventType::SetEmoteAdded,
                Some((id, Some(name.as_str()))),
            )
            .await?;
        }
    }
    done.more = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM emote_deleted_members WHERE emote_id = $1)",
    )
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(done)
}

/// One event about a set: about one emote (in the slot named, or wherever the set had it), or
/// without one to fetch the set again. Personal sets are followed through `personal.updated`
/// (ADR 0005).
async fn publish_to_set(
    conn: &mut PgConnection,
    set: &Set,
    event_type: EventType,
    emote: Option<(Uuid, Option<&str>)>,
) -> DbResult<()> {
    let topics = privacy::set_topics(conn, set).await?;
    if topics.is_empty() {
        return Ok(());
    }
    let mut payload = json!({ "set_id": ids::to_text(set.id) });
    if let Some((emote, name)) = emote {
        payload["emote_id"] = json!(ids::to_text(emote));
        payload["name"] = json!(name);
    }
    outbox::publish(
        conn,
        &outbox::NewEvent {
            event_type: match set.kind {
                SetKind::Personal => EventType::PersonalUpdated,
                _ => event_type,
            },
            topics,
            set_id: Some(set.id),
            payload,
        },
    )
    .await?;
    Ok(())
}

/// A deleted emote as a restore sees it, its row locked: when it was deleted, whether it was
/// merged, its state, and whether its picture is gone from storage or on the block list. `None`
/// when there is no such emote.
#[derive(Clone, Copy, Debug, PartialEq, Eq, FromRow)]
pub struct Deletion {
    pub owner: Option<Uuid>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub merged_into: Option<Uuid>,
    pub state: EmoteState,
    pub purged: bool,
    pub blocked: bool,
}

pub async fn deletion_for_update(conn: &mut PgConnection, id: Uuid) -> DbResult<Option<Deletion>> {
    Ok(sqlx::query_as(
        "SELECT e.owner_account_id AS owner, e.deleted_at, e.merged_into, e.state,
                coalesce(f.purged_at IS NOT NULL, false) AS purged,
                EXISTS (SELECT 1 FROM blocked_images b WHERE b.sha256 = f.sha256) AS blocked
         FROM emotes e LEFT JOIN files f ON f.id = e.file_id
         WHERE e.id = $1 FOR UPDATE OF e",
    )
    .bind(id)
    .fetch_optional(conn)
    .await?)
}

/// Brings a deleted (not merged) emote back: its state, approvals, name and tags were never
/// touched by the deletion. False when it wasn't deleted.
pub async fn undelete(conn: &mut PgConnection, id: Uuid) -> DbResult<bool> {
    let done = sqlx::query(
        "UPDATE emotes SET deleted_at = NULL, updated_at = now()
         WHERE id = $1 AND deleted_at IS NOT NULL AND merged_into IS NULL",
    )
    .bind(id)
    .execute(conn)
    .await?;
    Ok(done.rows_affected() > 0)
}

/// How many emotes an account has made since `since`, deleted ones included (for the upload rate
/// limit, so deleting doesn't refill it). Imported emotes don't count (ADR 0043).
pub async fn count_since(
    conn: &mut PgConnection,
    owner: Uuid,
    since: DateTime<Utc>,
) -> DbResult<i64> {
    Ok(sqlx::query_scalar(
        "SELECT count(*) FROM emotes
         WHERE owner_account_id = $1 AND created_at >= $2 AND imported_from IS NULL",
    )
    .bind(owner)
    .bind(since)
    .fetch_one(conn)
    .await?)
}

/// The live emotes made from a file, with their owners: who to tell when its transcode failed.
pub async fn live_for_file(
    conn: &mut PgConnection,
    file_id: Uuid,
) -> DbResult<Vec<(Uuid, Option<Uuid>, String)>> {
    Ok(sqlx::query_as(
        "SELECT id, owner_account_id, name FROM emotes
         WHERE file_id = $1 AND deleted_at IS NULL ORDER BY id",
    )
    .bind(file_id)
    .fetch_all(conn)
    .await?)
}

/// How many of an account's emotes wait for review: what the review queue lists as pending
/// (`state = 'pending'`, not deleted), ones still transcoding included. Imported emotes don't
/// count (ADR 0043).
pub async fn count_pending(conn: &mut PgConnection, owner: Uuid) -> DbResult<i64> {
    Ok(sqlx::query_scalar(
        "SELECT count(*) FROM emotes
         WHERE owner_account_id = $1 AND state = 'pending' AND deleted_at IS NULL
           AND imported_from IS NULL",
    )
    .bind(owner)
    .fetch_one(conn)
    .await?)
}

/// Serialises uploads that count against the same accounts' hourly limit, until the transaction
/// ends: a check made after this sees every upload that got in before. A transaction-scoped
/// advisory lock per account (in ID order, so two uploads can't wait on each other), so nothing
/// else on the account row waits.
pub async fn lock_upload_quota(conn: &mut PgConnection, accounts: &[Uuid]) -> DbResult<()> {
    let mut ids = accounts.to_vec();
    ids.sort_unstable();
    ids.dedup();
    for id in ids {
        sqlx::query(
            "SELECT pg_advisory_xact_lock(hashtextextended('emote_upload:' || $1::text, 0))",
        )
        .bind(id)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

/// How many emotes an account has uploaded since `since`, for itself or as an account editor for
/// someone else, deleted ones included (the uploader's side of the hourly limit).
pub async fn count_uploaded_since(
    conn: &mut PgConnection,
    uploader: Uuid,
    since: DateTime<Utc>,
) -> DbResult<i64> {
    Ok(sqlx::query_scalar(
        "SELECT count(*) FROM emotes
         WHERE ((owner_account_id = $1 AND uploaded_by IS NULL) OR uploaded_by = $1)
           AND created_at >= $2 AND imported_from IS NULL",
    )
    .bind(uploader)
    .bind(since)
    .fetch_one(conn)
    .await?)
}

/// Marks an emote as uploaded by an account editor of its owner (ADR 0014).
pub async fn set_uploader(conn: &mut PgConnection, id: Uuid, uploader: Uuid) -> DbResult<()> {
    sqlx::query("UPDATE emotes SET uploaded_by = $2 WHERE id = $1")
        .bind(id)
        .bind(uploader)
        .execute(conn)
        .await?;
    Ok(())
}

/// Who uploaded each emote for its owner, for the emotes an account editor uploaded; the owner's
/// own uploads aren't in the map.
pub async fn uploaders(
    conn: &mut PgConnection,
    ids: &[Uuid],
) -> DbResult<std::collections::HashMap<Uuid, Uuid>> {
    let rows: Vec<(Uuid, Uuid)> = sqlx::query_as(
        "SELECT id, uploaded_by FROM emotes WHERE id = ANY($1) AND uploaded_by IS NOT NULL",
    )
    .bind(ids)
    .fetch_all(conn)
    .await?;
    Ok(rows.into_iter().collect())
}

/// Gives a live emote to another account. False when there was none.
pub async fn transfer(conn: &mut PgConnection, id: Uuid, to: Uuid) -> DbResult<bool> {
    Ok(sqlx::query(
        "UPDATE emotes SET owner_account_id = $2, transferred_at = now(), updated_at = now()
         WHERE id = $1 AND deleted_at IS NULL",
    )
    .bind(id)
    .bind(to)
    .execute(conn)
    .await?
    .rows_affected()
        == 1)
}

/// The emotes made from one file (the same image, uploaded by anyone), deleted ones included,
/// locked as [`lock`] does.
pub async fn lock_by_file(conn: &mut PgConnection, file_id: Uuid) -> DbResult<Vec<Emote>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {EMOTE} FROM emotes WHERE file_id = $1 ORDER BY id FOR NO KEY UPDATE"
    ))
    .bind(file_id)
    .fetch_all(conn)
    .await?)
}

/// The emotes made from the file with this sha256, in any state, deleted ones included, newest
/// first.
pub async fn with_sha256(
    conn: &mut PgConnection,
    sha256: &[u8; 32],
    limit: i64,
) -> DbResult<Vec<Uuid>> {
    Ok(sqlx::query_scalar(
        "SELECT e.id FROM emotes e
         WHERE e.file_id = (SELECT id FROM files WHERE sha256 = $1)
         ORDER BY e.id DESC LIMIT $2",
    )
    .bind(&sha256[..])
    .bind(limit)
    .fetch_all(conn)
    .await?)
}

/// For each of `ids`, up to `limit` emotes of other accounts made from the same file that aren't
/// deleted, oldest first: (the emote asked about, the other one).
pub async fn others_with_file(
    conn: &mut PgConnection,
    ids: &[Uuid],
    limit: i64,
) -> DbResult<Vec<(Uuid, Uuid)>> {
    Ok(sqlx::query_as(
        "SELECT e.id, o.id
         FROM emotes e
         CROSS JOIN LATERAL (
             SELECT x.id FROM emotes x
             WHERE x.file_id = e.file_id AND x.deleted_at IS NULL
               AND x.owner_account_id IS DISTINCT FROM e.owner_account_id
             ORDER BY x.id LIMIT $2) o
         WHERE e.id = ANY($1)
         ORDER BY e.id, o.id",
    )
    .bind(ids)
    .bind(limit)
    .fetch_all(conn)
    .await?)
}

// Merging (ADR 0040)

/// The most steps [`final_target`] follows. Merges keep every chain one step long (the emotes
/// merged into a source are pointed at its target), so this only guards against bad data.
pub const MERGE_CHAIN_MAX: usize = 8;

/// The emote a merged emote was merged into (one step), or `None` when `id` wasn't merged.
pub async fn merged_into(conn: &mut PgConnection, id: Uuid) -> DbResult<Option<Uuid>> {
    Ok(
        sqlx::query_scalar::<_, Option<Uuid>>("SELECT merged_into FROM emotes WHERE id = $1")
            .bind(id)
            .fetch_optional(conn)
            .await?
            .flatten(),
    )
}

/// The final emote `id` was merged into, following the chain (at most [`MERGE_CHAIN_MAX`]
/// steps), or `None` when `id` wasn't merged.
pub async fn final_target(conn: &mut PgConnection, id: Uuid) -> DbResult<Option<Uuid>> {
    let mut at = id;
    let mut found = None;
    for _ in 0..MERGE_CHAIN_MAX {
        match merged_into(&mut *conn, at).await? {
            Some(next) if next != id => {
                found = Some(next);
                at = next;
            }
            _ => break,
        }
    }
    Ok(found)
}

/// For each of `ids` that was merged, the final emote it was merged into.
pub async fn final_targets(
    conn: &mut PgConnection,
    ids: &[Uuid],
) -> DbResult<std::collections::HashMap<Uuid, Uuid>> {
    let mut out = std::collections::HashMap::new();
    let merged: Vec<Uuid> =
        sqlx::query_scalar("SELECT id FROM emotes WHERE id = ANY($1) AND merged_into IS NOT NULL")
            .bind(ids)
            .fetch_all(&mut *conn)
            .await?;
    for id in merged {
        if let Some(to) = final_target(&mut *conn, id).await? {
            out.insert(id, to);
        }
    }
    Ok(out)
}

#[derive(FromRow)]
struct MergeLockRow {
    #[sqlx(flatten)]
    emote: Emote,
    merged_into: Option<Uuid>,
}

/// Locks two emotes, deleted or not, in ID order with `FOR NO KEY UPDATE` (ADR 0040): a merge
/// waits for another change of either emote, but not for set writes that only reference them
/// (a member insert takes `FOR KEY SHARE` on its emote and would otherwise wait on the merge
/// while holding the set lock the merge needs next). Returns each row found, deleted ones
/// included, with where it was merged.
pub async fn lock_for_merge(
    conn: &mut PgConnection,
    a: Uuid,
    b: Uuid,
) -> DbResult<Vec<(Emote, Option<Uuid>)>> {
    let rows: Vec<MergeLockRow> = sqlx::query_as(&format!(
        "SELECT {EMOTE}, merged_into FROM emotes WHERE id = ANY($1)
         ORDER BY id FOR NO KEY UPDATE"
    ))
    .bind([a, b].as_slice())
    .fetch_all(conn)
    .await?;
    Ok(rows.into_iter().map(|r| (r.emote, r.merged_into)).collect())
}

/// A set that held both emotes: the source's membership was dropped, the target's kept.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct CollapsedMembership {
    pub set_id: Uuid,
    /// The name the source had in the set (gone now).
    pub dropped_name: String,
    /// The target's name in the set (kept).
    pub kept_name: String,
}

/// A source membership that now names the target, with its name in the set kept.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct MovedMembership {
    pub set_id: Uuid,
    pub name: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MergeOutcome {
    pub moved: Vec<MovedMembership>,
    pub collapsed: Vec<CollapsedMembership>,
    /// The source's memberships in personal and event sets, which don't take a target that isn't
    /// approved for personal use.
    pub dropped: Vec<MovedMembership>,
}

/// The slots `m` of the source `$1` that a merge drops because the set holds the target `$2`
/// (`t`) as well. A slot showing a theme's version (ADR 0063) neither goes nor stands in for one:
/// it shows its normal emote again later.
const COLLAPSES: &str = "m.emote_id = $1 AND t.set_id = m.set_id AND t.emote_id = $2
    AND NOT EXISTS (SELECT 1 FROM set_theme_normals n
                    WHERE n.set_id = m.set_id AND n.name IN (m.name, t.name))";

/// The slots `m` of the source `$1` that a merge drops because their set takes only emotes
/// approved for personal use (`sets::add_member`) and the target `$2` isn't.
const NOT_FOR_PERSONAL_USE: &str = "m.emote_id = $1
    AND EXISTS (SELECT 1 FROM emote_sets s
                WHERE s.id = m.set_id AND s.kind IN ('personal', 'event'))
    AND EXISTS (SELECT 1 FROM emotes e WHERE e.id = $2 AND e.personal_review <> 'approved')";

/// What [`merge`] would do, without doing it: the memberships it would move, the sets that hold
/// both (where the source's membership would be dropped), and the ones the target isn't approved
/// for.
pub async fn merge_plan(
    conn: &mut PgConnection,
    source: Uuid,
    target: Uuid,
) -> DbResult<MergeOutcome> {
    let collapsed: Vec<CollapsedMembership> = sqlx::query_as(&format!(
        "SELECT DISTINCT ON (m.set_id, m.name) m.set_id, m.name AS dropped_name,
                t.name AS kept_name
         FROM emote_set_members m, emote_set_members t
         WHERE {COLLAPSES} ORDER BY m.set_id, m.name, t.added_at, t.name"
    ))
    .bind(source)
    .bind(target)
    .fetch_all(&mut *conn)
    .await?;
    let rest: Vec<(Uuid, String, bool)> = sqlx::query_as(&format!(
        "SELECT m.set_id, m.name, ({NOT_FOR_PERSONAL_USE}) FROM emote_set_members m
         WHERE m.emote_id = $1
           AND NOT EXISTS (SELECT 1 FROM emote_set_members t WHERE {COLLAPSES})
         ORDER BY m.set_id"
    ))
    .bind(source)
    .bind(target)
    .fetch_all(&mut *conn)
    .await?;
    let (dropped, moved): (Vec<_>, Vec<_>) = rest.into_iter().partition(|(.., drops)| *drops);
    let slots = |rows: Vec<(Uuid, String, bool)>| {
        rows.into_iter()
            .map(|(set_id, name, _)| MovedMembership { set_id, name })
            .collect()
    };
    Ok(MergeOutcome {
        moved: slots(moved),
        collapsed,
        dropped: slots(dropped),
    })
}

/// Merges `source` into `target` (ADR 0040). Call it in a transaction, after
/// [`lock_for_merge`] and the checks. In order:
///
/// 1. Locks every set holding the source, in ID order `FOR NO KEY UPDATE`: the set-version
///    triggers' order and lock (ADR 0035, `20261231000301_set_version_locks.sql`), taken up front so they find it
///    held. It doesn't wait for member inserts' `FOR KEY SHARE` on a set.
/// 2. Sets holding both drop the source's membership (the target's stays, with its name), and so
///    do personal and event sets when the target isn't approved for personal use: logged as
///    `removed` for the source.
/// 3. Every other membership of the source names the target instead, keeping its name and
///    zero-width flag: one statement, logged by the trigger as the source `removed` and the
///    target `added` in each set, one version per set.
/// 4. "Hide for me" of the source moves to the target (once per account).
/// 5. Emotes merged into the source earlier now point at the target (chains stay one step).
/// 6. The source is retired: deleted, `merged_into` the target.
/// 7. Both emotes' channel counts are recounted.
///
/// Steps 1 to 7 run in a savepoint and are tried again on a deadlock or serialization failure
/// (see `retrying!`), as every set write is; the emote locks taken before stay held.
///
/// Favorites that list the source (ADR 0122) aren't touched here: the keys come back, and the
/// caller raises the lists' versions once the merge is committed.
pub async fn merge(
    conn: &mut PgConnection,
    source: Uuid,
    target: Uuid,
    by: Option<Uuid>,
) -> DbResult<(MergeOutcome, MergedKeys)> {
    retrying!(conn, |tx| {
        sqlx::query(
            "SELECT s.id FROM emote_sets s
             WHERE s.id IN (SELECT m.set_id FROM emote_set_members m WHERE m.emote_id = $1
                            UNION SELECT set_id FROM set_theme_normals WHERE emote_id = $1
                            UNION SELECT set_id FROM set_theme_versions WHERE emote_id = $1)
             ORDER BY s.id FOR NO KEY UPDATE",
        )
        .bind(source)
        .execute(&mut *tx)
        .await?;
        let mut collapsed: Vec<CollapsedMembership> = sqlx::query_as(&format!(
            "DELETE FROM emote_set_members m
             USING emote_set_members t
             WHERE {COLLAPSES}
             RETURNING m.set_id, m.name AS dropped_name, t.name AS kept_name"
        ))
        .bind(source)
        .bind(target)
        .fetch_all(&mut *tx)
        .await?;
        collapsed.sort_by_key(|c| c.set_id);
        let mut dropped: Vec<MovedMembership> = sqlx::query_as(&format!(
            "DELETE FROM emote_set_members m WHERE {NOT_FOR_PERSONAL_USE}
             RETURNING m.set_id, m.name"
        ))
        .bind(source)
        .bind(target)
        .fetch_all(&mut *tx)
        .await?;
        dropped.sort_by_key(|m| m.set_id);
        let mut moved: Vec<MovedMembership> = sqlx::query_as(
            "UPDATE emote_set_members SET emote_id = $2 WHERE emote_id = $1 RETURNING set_id, name",
        )
        .bind(source)
        .bind(target)
        .fetch_all(&mut *tx)
        .await?;
        moved.sort_by_key(|m| m.set_id);
        crate::set_themes::merge(&mut *tx, source, target).await?;
        sqlx::query(
            "INSERT INTO hidden_emotes (account_id, emote_id, created_at)
             SELECT account_id, $2, created_at FROM hidden_emotes WHERE emote_id = $1
             ON CONFLICT DO NOTHING",
        )
        .bind(source)
        .bind(target)
        .execute(&mut *tx)
        .await?;
        sqlx::query("DELETE FROM hidden_emotes WHERE emote_id = $1")
            .bind(source)
            .execute(&mut *tx)
            .await?;
        let favorites = MergedKeys::of(&mut *tx, source).await?;
        sqlx::query("UPDATE emotes SET merged_into = $2 WHERE merged_into = $1")
            .bind(source)
            .bind(target)
            .execute(&mut *tx)
            .await?;
        let retired = sqlx::query(
            "UPDATE emotes SET deleted_at = now(), updated_at = now(), merged_into = $2,
                               merged_at = now(), merged_by = $3
             WHERE id = $1 AND deleted_at IS NULL",
        )
        .bind(source)
        .bind(target)
        .bind(by)
        .execute(&mut *tx)
        .await?;
        if retired.rows_affected() != 1 {
            return Err(DbError::NotFound);
        }
        crate::channel_counts::recount(&mut *tx, &[source, target]).await?;
        let outcome = MergeOutcome {
            moved,
            collapsed,
            dropped,
        };
        Ok((outcome, favorites))
    })
}
