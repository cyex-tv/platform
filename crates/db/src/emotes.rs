//! Emotes and their tags. New emotes start `pending` (D10).

use chrono::{DateTime, Utc};
use cyex_tv_shared::model::{ApprovalState, EmoteState};
use cyex_tv_shared::review_hints::NameScript;
use sqlx::{Connection, FromRow, PgConnection};
use uuid::Uuid;

use crate::error::{DbError, DbResult, retrying};
use crate::ids::new_id;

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

/// Sets an emote's state outright, with both approvals to match (ADR 0039): `approved` approves
/// the listing and personal use, `rejected` and `taken_down` deny both, `pending` makes both
/// pending. Takedowns use it; reviews go through [`review`], [`decide_listing`] and
/// [`decide_personal`]. Audit and events are the caller's part.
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
/// if it wasn't approved (or doesn't exist), or its owner kept it unlisted (nothing to review).
pub async fn resubmit(conn: &mut PgConnection, id: Uuid) -> DbResult<Option<Emote>> {
    Ok(sqlx::query_as(&format!(
        "UPDATE emotes
         SET state = 'pending', reviewed_by = NULL, reviewed_at = NULL, review_reason = NULL,
             listing_review = 'pending', updated_at = now()
         WHERE id = $1 AND deleted_at IS NULL AND state = 'approved' AND listing_requested
         RETURNING {EMOTE}"
    ))
    .bind(id)
    .fetch_optional(conn)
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
        // A slot whose normal emote it is goes, whatever it shows now.
        let gone: Vec<(Uuid, String)> = sqlx::query_as(
            "DELETE FROM emote_set_members m
             WHERE m.emote_id = $1
                OR (m.set_id, m.name) IN (SELECT set_id, name FROM set_theme_normals WHERE emote_id = $1)
             RETURNING m.set_id, m.name",
        )
        .bind(id)
        .fetch_all(&mut *tx)
        .await?;
        left.extend(gone);
        Ok(left)
    })
}

/// Keeps the emote's set memberships in `emote_deleted_members` before a deletion removes them,
/// so a restore can put them back. A second deletion replaces what was kept.
pub async fn keep_memberships(conn: &mut PgConnection, id: Uuid) -> DbResult<u64> {
    let mut tx = conn.begin().await?;
    sqlx::query("DELETE FROM emote_deleted_members WHERE emote_id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    let kept = sqlx::query(
        "INSERT INTO emote_deleted_members (emote_id, set_id, name, zero_width, added_by, added_at)
         SELECT $1, m.set_id, m.name, m.zero_width, m.added_by, m.added_at
         FROM emote_set_members m
         LEFT JOIN set_theme_normals n ON n.set_id = m.set_id AND n.name = m.name
         WHERE (m.emote_id = $1 AND n.emote_id IS NULL) OR n.emote_id = $1",
    )
    .bind(id)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    tx.commit().await?;
    Ok(kept)
}

/// A set membership kept from before a deletion ([`keep_memberships`]).
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct KeptMember {
    pub set_id: Uuid,
    pub name: String,
    pub added_by: Option<Uuid>,
}

/// The memberships kept for a deleted emote, oldest first. Rows of deleted sets are gone.
pub async fn kept_memberships(conn: &mut PgConnection, id: Uuid) -> DbResult<Vec<KeptMember>> {
    Ok(sqlx::query_as(
        "SELECT set_id, name, added_by FROM emote_deleted_members
         WHERE emote_id = $1 ORDER BY added_at, set_id, name",
    )
    .bind(id)
    .fetch_all(conn)
    .await?)
}

/// Forgets what was kept for the emote (after a restore read it).
pub async fn forget_memberships(conn: &mut PgConnection, id: Uuid) -> DbResult<()> {
    sqlx::query("DELETE FROM emote_deleted_members WHERE emote_id = $1")
        .bind(id)
        .execute(conn)
        .await?;
    Ok(())
}

/// A deleted emote as a restore sees it, its row locked: when it was deleted and whether it was
/// merged. `None` when there is no such emote.
#[derive(Clone, Copy, Debug, PartialEq, Eq, FromRow)]
pub struct Deletion {
    pub deleted_at: Option<DateTime<Utc>>,
    pub merged_into: Option<Uuid>,
}

pub async fn deletion_for_update(conn: &mut PgConnection, id: Uuid) -> DbResult<Option<Deletion>> {
    Ok(
        sqlx::query_as("SELECT deleted_at, merged_into FROM emotes WHERE id = $1 FOR UPDATE")
            .bind(id)
            .fetch_optional(conn)
            .await?,
    )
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
        "UPDATE emotes SET owner_account_id = $2, updated_at = now()
         WHERE id = $1 AND deleted_at IS NULL",
    )
    .bind(id)
    .bind(to)
    .execute(conn)
    .await?
    .rows_affected()
        == 1)
}

/// The emotes made from one file (the same image, uploaded by anyone).
pub async fn by_file(conn: &mut PgConnection, file_id: Uuid) -> DbResult<Vec<Emote>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {EMOTE} FROM emotes WHERE file_id = $1 AND deleted_at IS NULL ORDER BY id"
    ))
    .bind(file_id)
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
}

/// The slots `m` of the source `$1` that a merge drops because the set holds the target `$2`
/// (`t`) as well. A slot showing a theme's version (ADR 0063) neither goes nor stands in for one:
/// it shows its normal emote again later.
const COLLAPSES: &str = "m.emote_id = $1 AND t.set_id = m.set_id AND t.emote_id = $2
    AND NOT EXISTS (SELECT 1 FROM set_theme_normals n
                    WHERE n.set_id = m.set_id AND n.name IN (m.name, t.name))";

/// What [`merge`] would do, without doing it: the memberships it would move and the sets that
/// hold both (where the source's membership would be dropped).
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
    let moved: Vec<MovedMembership> = sqlx::query_as(&format!(
        "SELECT m.set_id, m.name FROM emote_set_members m
         WHERE m.emote_id = $1
           AND NOT EXISTS (SELECT 1 FROM emote_set_members t WHERE {COLLAPSES})
         ORDER BY m.set_id"
    ))
    .bind(source)
    .bind(target)
    .fetch_all(&mut *conn)
    .await?;
    Ok(MergeOutcome { moved, collapsed })
}

/// Merges `source` into `target` (ADR 0040). Call it in a transaction, after
/// [`lock_for_merge`] and the checks. In order:
///
/// 1. Locks every set holding the source, in ID order `FOR NO KEY UPDATE`: the set-version
///    triggers' order and lock (ADR 0035, `20261231000301_set_version_locks.sql`), taken up front so they find it
///    held. It doesn't wait for member inserts' `FOR KEY SHARE` on a set.
/// 2. Sets holding both drop the source's membership (the target's stays, with its name):
///    logged as `removed` for the source.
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
pub async fn merge(
    conn: &mut PgConnection,
    source: Uuid,
    target: Uuid,
    by: Option<Uuid>,
) -> DbResult<MergeOutcome> {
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
        Ok(MergeOutcome { moved, collapsed })
    })
}
