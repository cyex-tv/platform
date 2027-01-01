//! Emote sets, their members and their editors.
//!
//! The rules that keep the data sound are checked here, under a lock on the set row:
//! - a set holds at most `capacity` emotes (D20, D21);
//! - names are unique within a set;
//! - a pending emote only goes in its owner's own sets (D10);
//! - a personal set takes approved emotes only (D21), and so does an event set (ADR 0044);
//! - rejected, taken-down and deleted emotes go nowhere.
//!
//! Who may edit a set is the api's check; `can_edit` answers the owner-or-editor part.

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Utc};
use cyex_tv_shared::model::{ApprovalState, EmoteState, Platform, SetKind, SetVisibility};
use sqlx::{Connection, FromRow, PgConnection};
use uuid::Uuid;

use crate::error::{DbError, DbResult, retrying, unique_violation};
use crate::ids::new_id;

/// Capacity of a channel set before any subscribed time (D20); a new channel set starts at its
/// owner's unlocked slots (`accounts.set_slots_unlocked`, ADR 0057).
pub const CHANNEL_CAPACITY: i32 = 1000;
/// Slots of a personal set without a role that gives more or a staff override (ADR 0038). The
/// migration's `personal_set_capacity` repeats this number.
pub const PERSONAL_CAPACITY: i32 = 3;
/// What a subscriber role gives (its `personal_set_slots` role limit), for the website's wording.
pub const SUBSCRIBER_PERSONAL_CAPACITY: i32 = 10;
/// Capacity of the global set when it's first made.
pub const GLOBAL_CAPACITY: i32 = 1000;
/// Default capacity of an event set (ADR 0044); staff pick 1 to [`EVENT_CAPACITY_MAX`].
pub const EVENT_CAPACITY: i32 = 20;
/// The most slots an event set may have: it shows for each holder in chat.
pub const EVENT_CAPACITY_MAX: i32 = 100;
/// The most channel sets an account may have. One that has more keeps them and makes no new one.
pub const CHANNEL_SETS_MAX: i64 = 100;
/// The most further personal sets an account may have (ADR 0120): each shows in chat wherever its
/// owner writes.
pub const EXTRA_PERSONAL_SETS_MAX: i64 = 10;
/// The most names one emote may have in a set (ADR 0071).
pub const MAX_NAMES_PER_EMOTE: i64 = crate::emotes::SLOTS_PER_SET;

#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct Set {
    pub id: Uuid,
    /// `None` only for global and event sets (ADR 0044): never read "no owner" as "global".
    pub owner_account_id: Option<Uuid>,
    pub name: String,
    pub kind: SetKind,
    /// The slots the set has. For a personal set this is the effective number (ADR 0038): the staff
    /// override, else its owner's `personal_set_slots` role limit, else 3. Read, never stored.
    pub capacity: i32,
    /// A personal set's capacity set by staff; `None` when the roles decide. Always `None` for
    /// other kinds.
    pub capacity_override: Option<i32>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub visibility: SetVisibility,
    /// Goes up with every change to what the set shows (ADR 0035; triggers keep it).
    pub version: i64,
    /// The newest version whose change rows were pruned: a delta from before it is a full resync.
    pub change_floor: i64,
    /// The account's default set, made at sign-up and named after it. It can't be deleted.
    pub is_default: bool,
    /// A further personal set staff made (ADR 0120). The account's own one is never extra.
    pub is_extra: bool,
    /// Its tags (ADR 0107), sorted.
    pub tags: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct Member {
    pub set_id: Uuid,
    pub emote_id: Uuid,
    /// The name in this set.
    pub name: String,
    pub added_by: Option<Uuid>,
    pub added_at: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct Editor {
    pub set_id: Uuid,
    pub account_id: Uuid,
    pub granted_by: Option<Uuid>,
    pub granted_at: DateTime<Utc>,
}

/// A personal set found for a chatter.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct PersonalSet {
    pub platform_user_id: String,
    #[sqlx(flatten)]
    pub set: Set,
}

/// What to add to a set. `None` takes the emote's own name. Zero-width is the emote's own flag,
/// never a slot's (ADR 0071, addendum).
#[derive(Clone, Copy, Debug)]
pub struct NewMember<'a> {
    pub emote_id: Uuid,
    pub name: Option<&'a str>,
    pub added_by: Option<Uuid>,
}

/// The columns of a [`Set`]. `capacity` of a personal set is read through `personal_set_capacity`
/// (ADR 0038): the staff override, else the owner's `personal_set_slots` role limit, else 3.
const SET: &str = "id, owner_account_id, name, kind,
                   CASE WHEN kind = 'personal'
                        THEN personal_set_capacity(owner_account_id, capacity_override)
                        ELSE capacity END AS capacity,
                   capacity_override, created_at, updated_at, visibility, version, change_floor, is_default, is_extra, tags";
const MEMBER: &str = "set_id, emote_id, name, added_by, added_at";
const EDITOR: &str = "set_id, account_id, granted_by, granted_at";

/// Makes a channel set, or the account's main personal set (one per account; staff make further
/// ones with [`create_extra_personal`]), with the default capacity and visibility.
pub async fn create(
    conn: &mut PgConnection,
    owner: Uuid,
    name: &str,
    kind: SetKind,
) -> DbResult<Set> {
    create_with(conn, owner, name, kind, None).await
}

/// The visibility a new set of `kind` gets when none is asked for: listed, for every kind (every
/// set is public, ADR 0017 amendment 2026/11/22; personal sets were unlisted before).
pub fn default_visibility(_kind: SetKind) -> SetVisibility {
    SetVisibility::Listed
}

/// Whether a set of `kind` may have `visibility`: personal sets are shown in chat to everyone,
/// so never private; global and event sets are always listed.
pub fn visibility_allowed(kind: SetKind, visibility: SetVisibility) -> bool {
    match kind {
        SetKind::Channel => true,
        SetKind::Personal => visibility != SetVisibility::Private,
        SetKind::Global | SetKind::Event => visibility == SetVisibility::Listed,
    }
}

/// [`create`] with a visibility (`None`: the default for the kind).
pub async fn create_with(
    conn: &mut PgConnection,
    owner: Uuid,
    name: &str,
    kind: SetKind,
    visibility: Option<SetVisibility>,
) -> DbResult<Set> {
    let capacity = match kind {
        SetKind::Channel => CHANNEL_CAPACITY,
        SetKind::Personal => PERSONAL_CAPACITY,
        SetKind::Global | SetKind::Event => return Err(DbError::InvalidSetKind),
    };
    let visibility = visibility.unwrap_or_else(|| default_visibility(kind));
    if !visibility_allowed(kind, visibility) {
        return Err(DbError::InvalidVisibility);
    }
    sqlx::query_as(&format!(
        "INSERT INTO emote_sets (id, owner_account_id, name, kind, capacity, visibility)
         VALUES ($1, $2, $3, $4,
                 CASE WHEN $7
                      THEN coalesce((SELECT set_slots_unlocked FROM accounts WHERE id = $2), $5)
                      ELSE $5 END,
                 $6)
         RETURNING {SET}"
    ))
    .bind(new_id())
    .bind(owner)
    .bind(name)
    .bind(kind)
    .bind(capacity)
    .bind(visibility)
    .bind(kind == SetKind::Channel)
    .fetch_one(conn)
    .await
    .map_err(|err| match unique_violation(&err) {
        Some("emote_sets_one_main_personal") => DbError::PersonalSetExists,
        _ => err.into(),
    })
}

/// How many channel sets `owner` has. Locks the account row until the transaction ends, so two
/// new sets at once can't both pass [`CHANNEL_SETS_MAX`]: ask in the transaction that makes one.
pub async fn count_channel_sets(conn: &mut PgConnection, owner: Uuid) -> DbResult<i64> {
    sqlx::query("SELECT 1 FROM accounts WHERE id = $1 FOR NO KEY UPDATE")
        .bind(owner)
        .execute(&mut *conn)
        .await?;
    Ok(sqlx::query_scalar(
        "SELECT count(*) FROM emote_sets WHERE owner_account_id = $1 AND kind = 'channel'",
    )
    .bind(owner)
    .fetch_one(conn)
    .await?)
}

/// Makes a further personal set (ADR 0120), which shows in chat after the main one. At most
/// [`EXTRA_PERSONAL_SETS_MAX`] per account, counted with the account row locked, so two at once
/// can't both pass: ask in a transaction. `None` when the account has that many.
pub async fn create_extra_personal(
    conn: &mut PgConnection,
    owner: Uuid,
    name: &str,
    visibility: Option<SetVisibility>,
) -> DbResult<Option<Set>> {
    let visibility = visibility.unwrap_or_else(|| default_visibility(SetKind::Personal));
    if !visibility_allowed(SetKind::Personal, visibility) {
        return Err(DbError::InvalidVisibility);
    }
    sqlx::query("SELECT 1 FROM accounts WHERE id = $1 FOR NO KEY UPDATE")
        .bind(owner)
        .execute(&mut *conn)
        .await?;
    Ok(sqlx::query_as(&format!(
        "INSERT INTO emote_sets (id, owner_account_id, name, kind, capacity, visibility, is_extra)
         SELECT $1, $2, $3, 'personal', $4, $5, true
          WHERE (SELECT count(*) FROM emote_sets WHERE owner_account_id = $2 AND is_extra) < $6
         RETURNING {SET}"
    ))
    .bind(new_id())
    .bind(owner)
    .bind(name)
    .bind(PERSONAL_CAPACITY)
    .bind(visibility)
    .bind(EXTRA_PERSONAL_SETS_MAX)
    .fetch_optional(conn)
    .await?)
}

/// An account's personal set, made when it has none (new accounts at sign-up; the migration made
/// one for the rest). Returns the set either way.
pub async fn ensure_personal(conn: &mut PgConnection, owner: Uuid) -> DbResult<Set> {
    // No error to catch and no aborted transaction: the unique index decides.
    sqlx::query(
        "INSERT INTO emote_sets (id, owner_account_id, name, kind, capacity, visibility)
         VALUES ($1, $2, 'Personal', 'personal', $3, 'listed')
         ON CONFLICT DO NOTHING",
    )
    .bind(new_id())
    .bind(owner)
    .bind(PERSONAL_CAPACITY)
    .execute(&mut *conn)
    .await?;
    personal_for(conn, owner).await?.ok_or(DbError::NotFound)
}

/// A new account's default set: a listed channel set named after the account (ADR 0017). The
/// name is cut to the 100 characters a set name may have.
pub async fn create_default(conn: &mut PgConnection, owner: Uuid, name: &str) -> DbResult<Set> {
    let name: String = name.chars().take(100).collect();
    let name = if name.trim().is_empty() {
        "Emotes".to_owned()
    } else {
        name
    };
    let set = create_with(conn, owner, &name, SetKind::Channel, None).await?;
    Ok(sqlx::query_as(&format!(
        "UPDATE emote_sets SET is_default = true WHERE id = $1 RETURNING {SET}"
    ))
    .bind(set.id)
    .fetch_one(conn)
    .await?)
}

/// The active global set (D12; ADR 0045: one of several global sets, picked by staff, or by a
/// schedule whose time has come), made on first use.
pub async fn ensure_global(conn: &mut PgConnection) -> DbResult<Set> {
    let select = format!(
        "SELECT {SET} FROM emote_sets
         WHERE id = (SELECT {} FROM global_set_state)",
        crate::global_sets::EFFECTIVE
    );
    if let Some(set) = sqlx::query_as(&select).fetch_optional(&mut *conn).await? {
        return Ok(set);
    }
    // First use: a set and the state row naming it. Two first uses at once: the state row's key
    // keeps one, and the other set is removed again.
    let mut tx = conn.begin().await?;
    let id = new_id();
    sqlx::query(
        "INSERT INTO emote_sets (id, name, kind, capacity)
         VALUES ($1, 'Global', 'global', $2)",
    )
    .bind(id)
    .bind(GLOBAL_CAPACITY)
    .execute(&mut *tx)
    .await?;
    let made = sqlx::query(
        "INSERT INTO global_set_state (active_set_id) VALUES ($1) ON CONFLICT DO NOTHING",
    )
    .bind(id)
    .execute(&mut *tx)
    .await?;
    if made.rows_affected() == 0 {
        sqlx::query("DELETE FROM emote_sets WHERE id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(sqlx::query_as(&select).fetch_one(conn).await?)
}

pub async fn get(conn: &mut PgConnection, id: Uuid) -> DbResult<Option<Set>> {
    Ok(
        sqlx::query_as(&format!("SELECT {SET} FROM emote_sets WHERE id = $1"))
            .bind(id)
            .fetch_optional(conn)
            .await?,
    )
}

/// Who sees the set now, held until the transaction ends: whoever changes it meanwhile waits, and
/// then finds what was done with the set.
pub async fn hold_visibility(conn: &mut PgConnection, id: Uuid) -> DbResult<Option<SetVisibility>> {
    Ok(
        sqlx::query_scalar("SELECT visibility FROM emote_sets WHERE id = $1 FOR SHARE")
            .bind(id)
            .fetch_optional(conn)
            .await?,
    )
}

/// Sets by ID, in no particular order. Unknown IDs are left out.
pub async fn get_many(conn: &mut PgConnection, ids: &[Uuid]) -> DbResult<Vec<Set>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    Ok(
        sqlx::query_as(&format!("SELECT {SET} FROM emote_sets WHERE id = ANY($1)"))
            .bind(ids)
            .fetch_all(conn)
            .await?,
    )
}

/// The sets an account owns, oldest first.
pub async fn list_for_owner(conn: &mut PgConnection, owner: Uuid) -> DbResult<Vec<Set>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {SET} FROM emote_sets WHERE owner_account_id = $1 ORDER BY id"
    ))
    .bind(owner)
    .fetch_all(conn)
    .await?)
}

/// The sets of every account in `owners`, by owner then ID: [`list_for_owner`] for many owners
/// in one query.
pub async fn list_for_owners(conn: &mut PgConnection, owners: &[Uuid]) -> DbResult<Vec<Set>> {
    if owners.is_empty() {
        return Ok(Vec::new());
    }
    Ok(sqlx::query_as(&format!(
        "SELECT {SET} FROM emote_sets WHERE owner_account_id = ANY($1) ORDER BY owner_account_id, id"
    ))
    .bind(owners)
    .fetch_all(conn)
    .await?)
}

/// Which of `ids` are sets `owner` owns (never a global or event set: they have no owner).
pub async fn owned_ids(conn: &mut PgConnection, owner: Uuid, ids: &[Uuid]) -> DbResult<Vec<Uuid>> {
    Ok(sqlx::query_scalar(
        "SELECT id FROM emote_sets WHERE owner_account_id = $1 AND id = ANY($2) ORDER BY id",
    )
    .bind(owner)
    .bind(ids)
    .fetch_all(conn)
    .await?)
}

/// The sets an account was made editor of.
pub async fn list_editable(conn: &mut PgConnection, account_id: Uuid) -> DbResult<Vec<Set>> {
    Ok(sqlx::query_as(
        "SELECT s.id, s.owner_account_id, s.name, s.kind,
                CASE WHEN s.kind = 'personal'
                     THEN personal_set_capacity(s.owner_account_id, s.capacity_override)
                     ELSE s.capacity END AS capacity,
                s.capacity_override, s.created_at, s.updated_at,
                s.visibility, s.version, s.change_floor, s.is_default, s.is_extra, s.tags
         FROM emote_sets s
         JOIN set_editors e ON e.set_id = s.id
         LEFT JOIN accounts o ON o.id = s.owner_account_id
         WHERE e.account_id = $1
           AND (o.id IS NULL OR (o.deleted_at IS NULL
                AND (o.blocked_at IS NULL OR o.blocked_until <= now())))
         ORDER BY s.id",
    )
    .bind(account_id)
    .fetch_all(conn)
    .await?)
}

/// An account's main personal set.
pub async fn personal_for(conn: &mut PgConnection, owner: Uuid) -> DbResult<Option<Set>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {SET} FROM emote_sets
         WHERE owner_account_id = $1 AND kind = 'personal' AND NOT is_extra"
    ))
    .bind(owner)
    .fetch_optional(conn)
    .await?)
}

/// The non-empty main personal sets of chatters, by their platform user IDs. Deleted and blocked
/// accounts have none.
pub async fn personal_for_users(
    conn: &mut PgConnection,
    platform: Platform,
    platform_user_ids: &[String],
) -> DbResult<Vec<PersonalSet>> {
    Ok(sqlx::query_as(
        "SELECT i.platform_user_id,
                s.id, s.owner_account_id, s.name, s.kind,
                CASE WHEN s.kind = 'personal'
                     THEN personal_set_capacity(s.owner_account_id, s.capacity_override)
                     ELSE s.capacity END AS capacity,
                s.capacity_override, s.created_at, s.updated_at,
                s.visibility, s.version, s.change_floor, s.is_default, s.is_extra, s.tags
         FROM identities i
         JOIN accounts a ON a.id = i.account_id AND a.deleted_at IS NULL AND (a.blocked_at IS NULL OR a.blocked_until <= now())
         JOIN emote_sets s ON s.owner_account_id = i.account_id AND s.kind = 'personal' AND NOT s.is_extra
         WHERE i.platform = $1
           AND i.platform_user_id = ANY($2)
           AND EXISTS (SELECT 1 FROM emote_set_members m WHERE m.set_id = s.id)
         ORDER BY i.platform_user_id",
    )
    .bind(platform)
    .bind(platform_user_ids)
    .fetch_all(conn)
    .await?)
}

/// Renames a set. Tried again on a deadlock (see `retrying!`).
pub async fn rename(conn: &mut PgConnection, id: Uuid, name: &str) -> DbResult<Set> {
    retrying!(conn, |tx| {
        sqlx::query_as(&format!(
            "UPDATE emote_sets SET name = $2, updated_at = now() WHERE id = $1 RETURNING {SET}"
        ))
        .bind(id)
        .bind(name)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(DbError::NotFound)
    })
}

/// Replaces a set's tags (cleaned by the caller).
pub async fn set_tags(conn: &mut PgConnection, id: Uuid, tags: &[String]) -> DbResult<Set> {
    retrying!(conn, |tx| {
        sqlx::query_as(&format!(
            "UPDATE emote_sets SET tags = $2, updated_at = now() WHERE id = $1 RETURNING {SET}"
        ))
        .bind(id)
        .bind(tags)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(DbError::NotFound)
    })
}

/// Changes who can find and open a set.
pub async fn set_visibility(
    conn: &mut PgConnection,
    id: Uuid,
    visibility: SetVisibility,
) -> DbResult<Set> {
    let mut tx = conn.begin().await?;
    let set = lock_set(&mut tx, id).await?;
    if !visibility_allowed(set.kind, visibility) {
        return Err(DbError::InvalidVisibility);
    }
    let set = sqlx::query_as(&format!(
        "UPDATE emote_sets SET visibility = $2, updated_at = now() WHERE id = $1 RETURNING {SET}"
    ))
    .bind(id)
    .bind(visibility)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(set)
}

/// An account's listed sets (never a global or event set), oldest first, at most `limit`.
pub async fn list_listed(conn: &mut PgConnection, owner: Uuid, limit: i64) -> DbResult<Vec<Set>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {SET} FROM emote_sets
         WHERE owner_account_id = $1 AND visibility = 'listed'
         ORDER BY id LIMIT $2"
    ))
    .bind(owner)
    .bind(limit)
    .fetch_all(conn)
    .await?)
}

/// How many emotes each set holds (every member, whatever its state). Sets with none are missing.
pub async fn counts(conn: &mut PgConnection, set_ids: &[Uuid]) -> DbResult<HashMap<Uuid, i64>> {
    let rows: Vec<(Uuid, i64)> = sqlx::query_as(
        "SELECT set_id, count(*) FROM emote_set_members WHERE set_id = ANY($1) GROUP BY set_id",
    )
    .bind(set_ids)
    .fetch_all(conn)
    .await?;
    Ok(rows.into_iter().collect())
}

/// Which of `set_ids` a channel shows now.
pub async fn active(conn: &mut PgConnection, set_ids: &[Uuid]) -> DbResult<HashSet<Uuid>> {
    let rows: Vec<Uuid> = sqlx::query_scalar(
        "SELECT DISTINCT active_set_id FROM channels WHERE active_set_id = ANY($1)",
    )
    .bind(set_ids)
    .fetch_all(conn)
    .await?;
    Ok(rows.into_iter().collect())
}

/// Which of `set_ids` a channel of a live, unblocked account shows now.
pub async fn active_on_live(conn: &mut PgConnection, set_ids: &[Uuid]) -> DbResult<HashSet<Uuid>> {
    if set_ids.is_empty() {
        return Ok(HashSet::new());
    }
    let rows: Vec<Uuid> = sqlx::query_scalar(
        "SELECT DISTINCT c.active_set_id FROM channels c
         JOIN accounts a ON a.id = c.account_id AND a.deleted_at IS NULL AND (a.blocked_at IS NULL OR a.blocked_until <= now())
         WHERE c.active_set_id = ANY($1)",
    )
    .bind(set_ids)
    .fetch_all(conn)
    .await?;
    Ok(rows.into_iter().collect())
}

/// Changes a set's capacity (raising it needs `sets.edit_any`; that's the api's check). It can't go
/// below the number of emotes already in the set. On a personal set this is the staff override
/// (ADR 0038); `None` there takes the override away, so the owner's roles decide again.
pub async fn set_capacity(conn: &mut PgConnection, id: Uuid, capacity: i32) -> DbResult<Set> {
    set_capacity_or_reset(conn, id, Some(capacity)).await
}

/// [`set_capacity`], and with `None` on a personal set, drops its override.
pub async fn set_capacity_or_reset(
    conn: &mut PgConnection,
    id: Uuid,
    capacity: Option<i32>,
) -> DbResult<Set> {
    let mut tx = conn.begin().await?;
    let set = lock_set(&mut tx, id).await?;
    let personal = set.kind == SetKind::Personal;
    let capacity = match capacity {
        Some(n) => {
            if count(&mut tx, id).await? > i64::from(n) {
                return Err(DbError::CapacityTooLow);
            }
            n
        }
        None if personal => 0,
        None => return Err(DbError::InvalidSetKind),
    };
    let sql = if personal {
        // `capacity` stays as it was: a personal set's number is read, not stored.
        "UPDATE emote_sets SET capacity_override = NULLIF($2, 0), updated_at = now()
         WHERE id = $1 RETURNING "
    } else {
        "UPDATE emote_sets SET capacity = $2, updated_at = now() WHERE id = $1 RETURNING "
    };
    let set = sqlx::query_as(&format!("{sql}{SET}"))
        .bind(id)
        .bind(capacity)
        .fetch_one(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(set)
}

/// Deletes a set with its members and editors. Channels using it fall back to no active set.
/// Never a global set (`global_sets::delete`) or an event set (deleting its event does).
pub async fn delete(conn: &mut PgConnection, id: Uuid) -> DbResult<bool> {
    let done =
        sqlx::query("DELETE FROM emote_sets WHERE id = $1 AND kind NOT IN ('global', 'event')")
            .bind(id)
            .execute(conn)
            .await?;
    Ok(done.rows_affected() > 0)
}

/// Locks the set row until the transaction ends. `FOR NO KEY UPDATE`: it keeps out every other
/// writer of the set (they take the same lock, as do the version triggers), but not the
/// `KEY SHARE` lock a member insert's foreign key check takes.
pub(crate) async fn lock_set(conn: &mut PgConnection, id: Uuid) -> DbResult<Set> {
    sqlx::query_as(&format!(
        "SELECT {SET} FROM emote_sets WHERE id = $1 FOR NO KEY UPDATE"
    ))
    .bind(id)
    .fetch_optional(conn)
    .await?
    .ok_or(DbError::NotFound)
}

pub async fn count(conn: &mut PgConnection, set_id: Uuid) -> DbResult<i64> {
    Ok(
        sqlx::query_scalar("SELECT count(*) FROM emote_set_members WHERE set_id = $1")
            .bind(set_id)
            .fetch_one(conn)
            .await?,
    )
}

#[derive(FromRow)]
struct EmoteForSet {
    owner_account_id: Option<Uuid>,
    name: String,
    zero_width: bool,
    private: bool,
    state: EmoteState,
    personal_review: ApprovalState,
}

/// Adds an emote to a set, checking capacity, unique names, the emote's state and, for a personal
/// set, its personal-use approval. Tried again on a deadlock (see `retrying!`).
pub async fn add_member(
    conn: &mut PgConnection,
    set_id: Uuid,
    new: NewMember<'_>,
) -> DbResult<Member> {
    add_member_within(conn, set_id, new, None).await
}

/// [`add_member`] against `capacity` instead of the set's own, when the api holds a stricter or
/// fresher number. A set over its capacity (a personal set whose owner lost a role) takes no
/// new member until it is under: the check is "holds at least capacity", not "equals". Tried
/// again on a deadlock (see `retrying!`).
pub async fn add_member_within(
    conn: &mut PgConnection,
    set_id: Uuid,
    new: NewMember<'_>,
    capacity: Option<i32>,
) -> DbResult<Member> {
    retrying!(conn, |tx| {
        add_member_once(tx, set_id, new, capacity).await
    })
}

async fn add_member_once(
    tx: &mut PgConnection,
    set_id: Uuid,
    new: NewMember<'_>,
    capacity: Option<i32>,
) -> DbResult<Member> {
    let set = lock_set(&mut *tx, set_id).await?;

    let emote: EmoteForSet = sqlx::query_as(
        "SELECT owner_account_id, name, zero_width, private, state, personal_review
         FROM emotes WHERE id = $1 AND deleted_at IS NULL",
    )
    .bind(new.emote_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(DbError::EmoteUnavailable)?;
    match emote.state {
        EmoteState::Approved => {}
        // Not reviewed yet: any channel set takes it, a private one only its owner's (ADR 0092).
        EmoteState::Pending => {
            let own_set =
                set.owner_account_id.is_some() && set.owner_account_id == emote.owner_account_id;
            if set.kind != SetKind::Channel || (emote.private && !own_set) {
                return Err(DbError::NotApproved);
            }
        }
        EmoteState::Rejected | EmoteState::TakenDown => return Err(DbError::EmoteUnavailable),
    }
    // A personal set shows in chat everywhere its owner chats: it takes only emotes approved for
    // personal use (ADR 0039). Members added before that rule stay. An event set shows wherever
    // its holders chat, so the same rule holds (ADR 0044).
    if matches!(set.kind, SetKind::Personal | SetKind::Event)
        && emote.personal_review != ApprovalState::Approved
    {
        return Err(DbError::PersonalUseNotApproved(emote.personal_review));
    }

    // A slot is named by (set, name) (ADR 0071): the same emote may be in the set again under
    // another name. The same emote under the same name is "already in the set".
    let name = new.name.unwrap_or(&emote.name);
    let holder: Option<Uuid> = sqlx::query_scalar(
        "SELECT emote_id FROM emote_set_members WHERE set_id = $1 AND name = $2",
    )
    .bind(set_id)
    .bind(name)
    .fetch_optional(&mut *tx)
    .await?;
    match holder {
        Some(holder) if holder == new.emote_id => return Err(DbError::AlreadyInSet),
        Some(_) => return Err(DbError::NameTaken),
        None => {}
    }
    if crate::emotes::slots_in(&mut *tx, set_id, new.emote_id).await?
        >= crate::emotes::SLOTS_PER_SET
    {
        return Err(DbError::TooManyNames);
    }

    // A name collision can be resolved without taking another slot even in a full set.
    if count(&mut *tx, set_id).await? >= i64::from(capacity.unwrap_or(set.capacity)) {
        return Err(DbError::SetFull);
    }

    let member = sqlx::query_as(&format!(
        "INSERT INTO emote_set_members (set_id, emote_id, name, zero_width, added_by)
         VALUES ($1, $2, $3, $4, $5)
         RETURNING {MEMBER}"
    ))
    .bind(set_id)
    .bind(new.emote_id)
    .bind(name)
    // The column is still written (the emote's flag at the time) but never read: every answer
    // shows the emote's own flag (ADR 0071, addendum).
    .bind(emote.zero_width)
    .bind(new.added_by)
    .fetch_one(&mut *tx)
    .await
    .map_err(member_conflict)?;
    Ok(member)
}

/// The emotes `e` that may go into a set, in SQL: the rule of [`add_member`], and of who may use
/// them. `kind` and `owner` are the set's; `users` are the accounts whose private emotes may go
/// in (an account whose deletion is pending hides its emotes from everyone else, ADR 0019).
fn addable(kind: &str, owner: &str, users: &str) -> String {
    format!(
        "e.deleted_at IS NULL
         AND (e.state = 'approved'
              OR (e.state = 'pending' AND {kind} = 'channel'
                  AND (NOT e.private OR e.owner_account_id = {owner})))
         AND ({kind} NOT IN ('personal', 'event') OR e.personal_review = 'approved')
         AND (NOT e.private OR e.owner_account_id = ANY({users}))
         AND (e.owner_account_id = ANY({users})
              OR NOT EXISTS (SELECT 1 FROM accounts oa
                             WHERE oa.id = e.owner_account_id AND oa.deleted_at IS NOT NULL))"
    )
}

/// Which of `emotes` may go into `set` now, when `users` are the accounts whose private emotes
/// may: [`add_member`]'s rule for many at once, but for capacity and names.
pub async fn addable_among(
    conn: &mut PgConnection,
    set: &Set,
    users: &[Uuid],
    emotes: &[Uuid],
) -> DbResult<HashSet<Uuid>> {
    let rows: Vec<Uuid> = sqlx::query_scalar(&format!(
        "SELECT e.id FROM emotes e WHERE e.id = ANY($1) AND {}",
        addable("$2", "$3", "$4")
    ))
    .bind(emotes)
    .bind(set.kind.as_str())
    .bind(set.owner_account_id)
    .bind(users)
    .fetch_all(conn)
    .await?;
    Ok(rows.into_iter().collect())
}

/// Takes the slots `gone` out of a set and puts the slots `added` (name and emote) in, each in
/// one statement, so the set's version goes up twice at most. The caller holds the set's lock
/// and has checked the emotes ([`addable_among`]), the names and the capacity.
pub async fn replace_slots(
    conn: &mut PgConnection,
    set_id: Uuid,
    gone: &[&str],
    added: &[(&str, Uuid)],
    by: Uuid,
) -> DbResult<()> {
    if !gone.is_empty() {
        sqlx::query("DELETE FROM emote_set_members WHERE set_id = $1 AND name = ANY($2)")
            .bind(set_id)
            .bind(gone)
            .execute(&mut *conn)
            .await?;
    }
    if !added.is_empty() {
        let (names, emotes): (Vec<&str>, Vec<Uuid>) = added.iter().copied().unzip();
        sqlx::query(
            "INSERT INTO emote_set_members (set_id, emote_id, name, zero_width, added_by)
             SELECT $1, e.id, slot.name, e.zero_width, $4
             FROM unnest($2::text[], $3::uuid[]) AS slot(name, emote_id)
             JOIN emotes e ON e.id = slot.emote_id",
        )
        .bind(set_id)
        .bind(names)
        .bind(emotes)
        .bind(by)
        .execute(conn)
        .await
        .map_err(member_conflict)?;
    }
    Ok(())
}

/// Copies the slots of `source` into the empty set `copy`, in the source's order and under its
/// names, up to the copy's capacity: the normal emotes, not the versions a theme shows now
/// (ADR 0063), unless only the version may go in. `users` as in [`addable_among`]. Returns how
/// many went in.
pub async fn copy_members(
    conn: &mut PgConnection,
    source: Uuid,
    copy: &Set,
    users: &[Uuid],
    by: Uuid,
) -> DbResult<u64> {
    Ok(sqlx::query(&format!(
        "INSERT INTO emote_set_members (set_id, emote_id, name, zero_width, added_by)
         SELECT $1, slot.emote_id, slot.name, slot.zero_width, $5
         FROM (SELECT pick.id AS emote_id, m.name, pick.zero_width, m.added_at,
                      m.emote_id AS shown,
                      row_number() OVER (PARTITION BY pick.id
                                         ORDER BY m.added_at, m.emote_id, m.name) AS nth
               FROM emote_set_members m
               LEFT JOIN set_theme_normals n ON n.set_id = m.set_id AND n.name = m.name
               JOIN LATERAL (SELECT e.id, e.zero_width FROM emotes e
                             WHERE e.id IN (m.emote_id, n.emote_id) AND {}
                             ORDER BY (e.id IS NOT DISTINCT FROM n.emote_id) DESC
                             LIMIT 1) pick ON true
               WHERE m.set_id = $6) slot
         WHERE slot.nth <= $7
         ORDER BY slot.added_at, slot.shown, slot.name
         LIMIT $8",
        addable("$2", "$3", "$4")
    ))
    .bind(copy.id)
    .bind(copy.kind.as_str())
    .bind(copy.owner_account_id)
    .bind(users)
    .bind(by)
    .bind(source)
    .bind(MAX_NAMES_PER_EMOTE)
    .bind(i64::from(copy.capacity))
    .execute(conn)
    .await?
    .rows_affected())
}

fn member_conflict(err: sqlx::Error) -> DbError {
    match unique_violation(&err) {
        // The key is (set_id, name) since ADR 0071.
        Some("emote_set_members_pkey") => DbError::NameTaken,
        _ => err.into(),
    }
}

/// The name of the emote's slot in a set (ADR 0071), a slot showing a theme's version answering to
/// its normal emote too (ADR 0063): `slot` when given and it is a slot of this
/// emote, else the emote's only slot there. `NotFound` when there is none, `MemberAmbiguous` when
/// `slot` is missing and the emote is in the set more than once.
pub async fn slot_name(
    conn: &mut PgConnection,
    set_id: Uuid,
    emote_id: Uuid,
    slot: Option<&str>,
) -> DbResult<String> {
    let names: Vec<String> = sqlx::query_scalar(
        "SELECT m.name FROM emote_set_members m
         LEFT JOIN set_theme_normals n ON n.set_id = m.set_id AND n.name = m.name
         WHERE m.set_id = $1 AND $2 IN (m.emote_id, n.emote_id)
           AND ($3::text IS NULL OR m.name = $3)
         ORDER BY m.added_at, m.name",
    )
    .bind(set_id)
    .bind(emote_id)
    .bind(slot)
    .fetch_all(conn)
    .await?;
    match names.as_slice() {
        [] => Err(DbError::NotFound),
        [one] => Ok(one.clone()),
        _ => Err(DbError::MemberAmbiguous),
    }
}

/// Renames one slot of an emote in a set (`slot` names it; see [`slot_name`]). Like every member write, it locks the set first and then the member row
/// (`add_member`'s order), so two writes of one set never wait on each other in a circle; tried
/// again on a deadlock (see `retrying!`).
pub async fn update_member(
    conn: &mut PgConnection,
    set_id: Uuid,
    emote_id: Uuid,
    slot: Option<&str>,
    name: &str,
) -> DbResult<Member> {
    retrying!(conn, |tx| {
        lock_set(&mut *tx, set_id).await?;
        let current = slot_name(&mut *tx, set_id, emote_id, slot).await?;
        sqlx::query_as(&format!(
            "UPDATE emote_set_members
             SET name = $3
             WHERE set_id = $1 AND name = $2
             RETURNING {MEMBER}"
        ))
        .bind(set_id)
        .bind(&current)
        .bind(name)
        .fetch_optional(&mut *tx)
        .await
        .map_err(member_conflict)?
        .ok_or(DbError::NotFound)
    })
}

/// Takes one slot of an emote out of a set (`slot` names it; see [`slot_name`]): the set locked
/// first, then the member row (see `update_member`).
pub async fn remove_member(
    conn: &mut PgConnection,
    set_id: Uuid,
    emote_id: Uuid,
    slot: Option<&str>,
) -> DbResult<Member> {
    retrying!(conn, |tx| {
        lock_set(&mut *tx, set_id).await?;
        let current = slot_name(&mut *tx, set_id, emote_id, slot).await?;
        sqlx::query_as(&format!(
            "DELETE FROM emote_set_members WHERE set_id = $1 AND name = $2 RETURNING {MEMBER}"
        ))
        .bind(set_id)
        .bind(&current)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(DbError::NotFound)
    })
}

/// A set's emotes in the order they were added.
pub async fn members(conn: &mut PgConnection, set_id: Uuid) -> DbResult<Vec<Member>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {MEMBER} FROM emote_set_members WHERE set_id = $1 ORDER BY added_at, emote_id, name"
    ))
    .bind(set_id)
    .fetch_all(conn)
    .await?)
}

/// The slots `emotes` have in a set, whatever became of the emotes: each with its name there.
pub async fn slots_of(
    conn: &mut PgConnection,
    set_id: Uuid,
    emotes: &[Uuid],
) -> DbResult<Vec<(Uuid, String)>> {
    if emotes.is_empty() {
        return Ok(Vec::new());
    }
    Ok(sqlx::query_as(
        "SELECT emote_id, name FROM emote_set_members WHERE set_id = $1 AND emote_id = ANY($2)
         ORDER BY added_at, emote_id, name",
    )
    .bind(set_id)
    .bind(emotes)
    .fetch_all(conn)
    .await?)
}

/// Makes an account an editor of a set. False if it already was.
pub async fn add_editor(
    conn: &mut PgConnection,
    set_id: Uuid,
    account_id: Uuid,
    granted_by: Option<Uuid>,
) -> DbResult<bool> {
    let done = sqlx::query(
        "INSERT INTO set_editors (set_id, account_id, granted_by) VALUES ($1, $2, $3)
         ON CONFLICT DO NOTHING",
    )
    .bind(set_id)
    .bind(account_id)
    .bind(granted_by)
    .execute(conn)
    .await?;
    Ok(done.rows_affected() > 0)
}

pub async fn remove_editor(
    conn: &mut PgConnection,
    set_id: Uuid,
    account_id: Uuid,
) -> DbResult<bool> {
    let done = sqlx::query("DELETE FROM set_editors WHERE set_id = $1 AND account_id = $2")
        .bind(set_id)
        .bind(account_id)
        .execute(conn)
        .await?;
    Ok(done.rows_affected() > 0)
}

pub async fn editors(conn: &mut PgConnection, set_id: Uuid) -> DbResult<Vec<Editor>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {EDITOR} FROM set_editors WHERE set_id = $1 ORDER BY granted_at"
    ))
    .bind(set_id)
    .fetch_all(conn)
    .await?)
}

/// True if the account owns the set or is one of its editors. Permissions (`sets.edit_any`,
/// `global_set.edit`) are checked by the api on top.
pub async fn can_edit(conn: &mut PgConnection, account_id: Uuid, set_id: Uuid) -> DbResult<bool> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM emote_sets WHERE id = $2 AND owner_account_id = $1)
             OR EXISTS (SELECT 1 FROM set_editors WHERE set_id = $2 AND account_id = $1)",
    )
    .bind(account_id)
    .bind(set_id)
    .fetch_one(conn)
    .await?)
}

// Versions and changes (ADR 0035)

/// One change row: the member (or, for `set`, the set itself) touched at `version`.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct Change {
    pub version: i64,
    pub emote_id: Option<Uuid>,
    /// The slot's name in the set (for `renamed`, the new one). Null on rows from before
    /// ADR 0071 and for `set`.
    pub name: Option<String>,
    /// For `renamed`: the slot's name before.
    pub old_name: Option<String>,
    /// `added`, `removed`, `renamed` (the member's name or zero-width flag in the set), `emote`
    /// (the emote itself, or its file) or `set` (the set's name).
    pub kind: String,
}

/// How long change rows are kept.
pub const CHANGES_KEEP_DAYS: i64 = 7;
/// How many of a set's newest versions keep their change rows.
pub const CHANGES_KEEP_VERSIONS: i64 = 1000;

/// The changes of a set after `since` up to `upto`, oldest first, at most `limit`.
pub async fn changes_since(
    conn: &mut PgConnection,
    set_id: Uuid,
    since: i64,
    upto: i64,
    limit: i64,
) -> DbResult<Vec<Change>> {
    Ok(sqlx::query_as(
        "SELECT version, emote_id, name, old_name, kind FROM emote_set_changes
         WHERE set_id = $1 AND version > $2 AND version <= $3
         ORDER BY version, id
         LIMIT $4",
    )
    .bind(set_id)
    .bind(since)
    .bind(upto)
    .bind(limit)
    .fetch_all(conn)
    .await?)
}

/// How many slots the emotes have that the changes of a set after `since` are about, one that is
/// gone counting as one, looking at `limit` changes; 0 when the log doesn't reach back to `since`.
pub async fn changed_slots(
    conn: &mut PgConnection,
    set_id: Uuid,
    since: i64,
    limit: i64,
) -> DbResult<i64> {
    Ok(sqlx::query_scalar(
        "SELECT count(*)
         FROM (SELECT DISTINCT l.emote_id
               FROM emote_sets s
               CROSS JOIN LATERAL (SELECT emote_id FROM emote_set_changes
                                   WHERE set_id = s.id AND version > $2 AND version <= s.version
                                   LIMIT $3) l
               WHERE s.id = $1 AND $2 BETWEEN s.change_floor AND s.version
                 AND l.emote_id IS NOT NULL) c
         LEFT JOIN emote_set_members m ON m.set_id = $1 AND m.emote_id = c.emote_id",
    )
    .bind(set_id)
    .bind(since)
    .bind(limit)
    .fetch_one(conn)
    .await?)
}

/// Removes change rows older than `cutoff` or more than `keep_versions` versions behind their
/// set, and raises each set's `change_floor` to the newest version it lost. In batches, like the
/// outbox. Returns how many rows went.
///
/// The two conditions run as two statements, each able to use its own index (`changed_at`; the
/// set and version), instead of one `OR` across the join. A row that matches both goes with the
/// first, so the rows removed and the floors are the same as with one statement.
pub async fn prune_changes(
    conn: &mut PgConnection,
    cutoff: DateTime<Utc>,
    keep_versions: i64,
) -> DbResult<u64> {
    sqlx::query("DELETE FROM set_midnights WHERE midnight < set_midnight() - interval '144 hours'")
        .execute(&mut *conn)
        .await?;
    let by_age = prune_changes_where(
        conn,
        "FROM emote_set_changes c WHERE c.changed_at < $1",
        cutoff,
    )
    .await?;
    let by_versions = prune_changes_where(
        conn,
        "FROM emote_set_changes c JOIN emote_sets s ON s.id = c.set_id
         WHERE c.version <= s.version - $1",
        keep_versions,
    )
    .await?;
    Ok(by_age + by_versions)
}

/// One of [`prune_changes`]' conditions, in batches: `from_where` selects `c.id` rows with its
/// one parameter `$1` bound to `value`.
async fn prune_changes_where<V>(
    conn: &mut PgConnection,
    from_where: &str,
    value: V,
) -> DbResult<u64>
where
    V: for<'q> sqlx::Encode<'q, sqlx::Postgres> + sqlx::Type<sqlx::Postgres> + Send + Copy,
{
    const BATCH: i64 = 10_000;
    let sql = format!(
        "WITH gone AS (
             DELETE FROM emote_set_changes WHERE id IN (
                 SELECT c.id {from_where}
                 ORDER BY c.id LIMIT $2)
             RETURNING set_id, version
         ), locked AS (
             SELECT s.id FROM emote_sets s
             WHERE s.id IN (SELECT set_id FROM gone)
             ORDER BY s.id
             FOR NO KEY UPDATE
         ), floors AS (
             UPDATE emote_sets s SET change_floor = GREATEST(s.change_floor, g.v)
             FROM (SELECT set_id, max(version) AS v FROM gone GROUP BY set_id) g
             JOIN locked l ON l.id = g.set_id
             WHERE s.id = g.set_id
             RETURNING 1
         )
         SELECT count(*) FROM gone"
    );
    let mut removed = 0;
    loop {
        let gone: i64 = sqlx::query_scalar(&sql)
            .bind(value)
            .bind(BATCH)
            .fetch_one(&mut *conn)
            .await?;
        removed += u64::try_from(gone).unwrap_or(0);
        if gone < BATCH {
            return Ok(removed);
        }
    }
}
