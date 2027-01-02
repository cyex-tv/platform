//! Batch reads for building API answers: a whole set with its emotes, files, tags and owners in a
//! few queries instead of a few per emote.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use cyex_tv_shared::model::{AccountSummary, ApprovalState, EmoteState};
use cyex_tv_shared::review_hints::NameScript;
use serde_json::Value;
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::error::DbResult;
use crate::keyset::{self, Key, KeyType};

/// A set member joined with its emote and the emote's file. Deleted emotes are left out.
#[derive(Clone, Debug, PartialEq, FromRow)]
pub struct MemberRow {
    pub set_id: Uuid,
    pub emote_id: Uuid,
    /// The name in the set.
    pub name: String,
    pub added_by: Option<Uuid>,
    pub added_at: DateTime<Utc>,
    pub emote_owner: Option<Uuid>,
    pub emote_name: String,
    /// The emote's own zero-width flag, which every slot of it follows (ADR 0071, addendum).
    pub emote_zero_width: bool,
    pub private: bool,
    pub unlisted: bool,
    pub nsfw: bool,
    pub animated: bool,
    pub state: EmoteState,
    pub listing_review: ApprovalState,
    pub personal_review: ApprovalState,
    pub listing_requested: bool,
    pub emote_created_at: DateTime<Utc>,
    pub sha256: Option<Vec<u8>>,
    pub variants: Option<Value>,
    /// The file's transcode failed for good.
    pub processing_failed: bool,
}

/// An emote with its file, as the API shows it.
#[derive(Clone, Debug, PartialEq, FromRow)]
pub struct EmoteRow {
    pub id: Uuid,
    pub owner: Option<Uuid>,
    pub name: String,
    pub zero_width: bool,
    pub private: bool,
    pub unlisted: bool,
    pub nsfw: bool,
    pub animated: bool,
    pub state: EmoteState,
    /// The two approvals (ADR 0039).
    pub listing_review: ApprovalState,
    pub personal_review: ApprovalState,
    /// Its owner asked for the public listing (false: kept unlisted, ADR 0041 amendment 2).
    pub listing_requested: bool,
    pub created_at: DateTime<Utc>,
    pub sha256: Option<Vec<u8>>,
    pub variants: Option<Value>,
    /// The file's transcode failed for good.
    pub processing_failed: bool,
    /// Set only when the emote is deleted (only [`emotes_with_deleted`] reads such rows).
    #[sqlx(default)]
    pub deleted_at: Option<DateTime<Utc>>,
    /// Staff-only review hints (ADR 0046): only review queue reads fill them in.
    #[sqlx(default)]
    pub upload_country: Option<String>,
    #[sqlx(default)]
    pub name_script: Option<NameScript>,
    #[sqlx(default)]
    pub frame_count: Option<i32>,
}

impl MemberRow {
    /// The emote part of the row.
    pub fn emote(&self) -> EmoteRow {
        EmoteRow {
            id: self.emote_id,
            owner: self.emote_owner,
            name: self.emote_name.clone(),
            zero_width: self.emote_zero_width,
            private: self.private,
            unlisted: self.unlisted,
            nsfw: self.nsfw,
            animated: self.animated,
            state: self.state,
            listing_review: self.listing_review,
            personal_review: self.personal_review,
            listing_requested: self.listing_requested,
            created_at: self.emote_created_at,
            sha256: self.sha256.clone(),
            variants: self.variants.clone(),
            processing_failed: self.processing_failed,
            deleted_at: None,
            upload_country: None,
            name_script: None,
            frame_count: None,
        }
    }
}

const EMOTE_ROW: &str = "SELECT e.id, e.owner_account_id AS owner, e.name, e.zero_width, e.private,
            e.unlisted, e.nsfw, e.animated, e.state, e.listing_review, e.personal_review,
            e.listing_requested, e.created_at, f.sha256, f.variants,
            (f.processing_failed_at IS NOT NULL) AS processing_failed
     FROM emotes e
     LEFT JOIN files f ON f.id = e.file_id";

/// Emotes by ID, in no particular order. Deleted ones are left out.
pub async fn emotes(conn: &mut PgConnection, ids: &[Uuid]) -> DbResult<Vec<EmoteRow>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    Ok(sqlx::query_as(&format!(
        "{EMOTE_ROW} WHERE e.id = ANY($1) AND e.deleted_at IS NULL"
    ))
    .bind(ids)
    .fetch_all(conn)
    .await?)
}

/// Emotes by ID, in no particular order, deleted ones included (with `deleted_at`). Merged
/// emotes are left out: their ID answers the emote they were merged into. Only for readers with
/// `emotes.view_deleted`.
pub async fn emotes_with_deleted(conn: &mut PgConnection, ids: &[Uuid]) -> DbResult<Vec<EmoteRow>> {
    Ok(sqlx::query_as(&format!(
        "{} WHERE e.id = ANY($1) AND e.merged_into IS NULL",
        emote_row_with(", e.deleted_at")
    ))
    .bind(ids)
    .fetch_all(conn)
    .await?)
}

/// Who deleted each emote: the actor of its newest `emote.deleted` audit row (`$1` the emote
/// IDs as ULID text). Emotes without one (or whose actor is gone) are missing.
pub async fn deleted_by(
    conn: &mut PgConnection,
    emote_ids: &[String],
) -> DbResult<HashMap<String, Uuid>> {
    let rows: Vec<(String, Uuid)> = sqlx::query_as(
        "SELECT DISTINCT ON (a.target_id) a.target_id, a.actor_account_id
         FROM audit_log a
         WHERE a.action = 'emote.deleted' AND a.target_kind = 'emote'
           AND a.target_id = ANY($1) AND a.actor_account_id IS NOT NULL
         ORDER BY a.target_id, a.id DESC",
    )
    .bind(emote_ids)
    .fetch_all(conn)
    .await?;
    Ok(rows.into_iter().collect())
}

/// Which part of the review queue a read lists.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum QueueTab {
    /// Every pending emote.
    #[default]
    Pending,
    /// Pending and not private: it would show in search once its listing is approved.
    Public,
    /// Pending and private: for its owner's own sets.
    Limited,
    /// Approved or rejected by a reviewer.
    Resolved,
    /// The personal queue (ADR 0039): approved, personal use pending, and in at least
    /// `emotes::PERSONAL_REVIEW_MIN_CHANNELS` channels (ADR 0043).
    Personal,
}

/// How a review queue read is ordered. Ties go by upload time, then ID.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum QueueSort {
    #[default]
    Uploaded,
    Reviewed,
    Uploader,
    Name,
}

/// A review queue read: a part, an optional search over the emote's name and its uploader's
/// login and display name, an order.
#[derive(Clone, Copy, Debug, Default)]
pub struct QueueQuery<'a> {
    pub tab: QueueTab,
    pub search: Option<&'a str>,
    /// Only this uploader's emotes.
    pub uploader: Option<Uuid>,
    /// Only emotes whose personal use is in this state.
    pub personal_use: Option<ApprovalState>,
    /// Only emotes uploaded from one of these countries; `""` stands for "none recorded"
    /// (ADR 0046).
    pub countries: Option<&'a [String]>,
    /// `countries` lists the ones to leave out instead (the `OTHER` region: none of the table's).
    pub countries_excluded: bool,
    /// Only emotes whose name and tags are mainly in this script (ADR 0046).
    pub script: Option<NameScript>,
    pub sort: QueueSort,
    pub descending: bool,
}

/// How many emotes wait in each pending part of the queue.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, FromRow)]
pub struct QueueCounts {
    pub pending: i64,
    pub public: i64,
    pub limited: i64,
    pub personal: i64,
}

/// The uploader's name the queue sorts and searches by: the Twitch identity first, as the API
/// shows it.
const UPLOADER: &str =
    "(SELECT i.display_name FROM identities i WHERE i.account_id = e.owner_account_id
       ORDER BY i.platform DESC LIMIT 1)";

/// Whether the emote's uploader is a subscriber (ADR 0042): never NULL.
const SUBSCRIBER: &str = "account_is_subscriber(e.owner_account_id)";

/// The keys a review queue read is ordered by, for cursor paging and numbered pages alike:
/// subscribers' uploads first (ADR 0042), then the order asked for, with `NULLS LAST` spelled as
/// an "is missing" flag first so no key is ever NULL. Newest first by upload time keeps the
/// uploads sent back to the queue (`requeued_at`, ADR 0024) below the others, so they still come
/// back last.
pub fn queue_keys(q: &QueueQuery<'_>) -> Vec<Key> {
    let way = |expr: String, ty: KeyType| {
        if q.descending {
            Key::desc(expr, ty)
        } else {
            Key::asc(expr, ty)
        }
    };
    let mut keys = vec![Key::desc(SUBSCRIBER, KeyType::Bool)];
    keys.extend(match q.sort {
        QueueSort::Uploaded if q.descending => vec![
            Key::asc("(e.requeued_at IS NOT NULL)", KeyType::Bool),
            Key::desc("coalesce(e.requeued_at, e.created_at)", KeyType::Time),
            Key::desc("e.id", KeyType::Uuid),
        ],
        QueueSort::Uploaded => vec![
            Key::asc("coalesce(e.requeued_at, e.created_at)", KeyType::Time),
            Key::asc("e.id", KeyType::Uuid),
        ],
        QueueSort::Reviewed => vec![
            Key::asc("(e.reviewed_at IS NULL)", KeyType::Bool),
            way(
                "coalesce(e.reviewed_at, 'epoch'::timestamptz)".into(),
                KeyType::Time,
            ),
            way("e.created_at".into(), KeyType::Time),
            way("e.id".into(), KeyType::Uuid),
        ],
        QueueSort::Uploader => vec![
            Key::asc(format!("(lower({UPLOADER}) IS NULL)"), KeyType::Bool),
            way(format!("coalesce(lower({UPLOADER}), '')"), KeyType::Text),
            Key::asc("e.created_at", KeyType::Time),
            Key::asc("e.id", KeyType::Uuid),
        ],
        QueueSort::Name => vec![
            way("lower(e.name)".into(), KeyType::Text),
            Key::asc("e.created_at", KeyType::Time),
            Key::asc("e.id", KeyType::Uuid),
        ],
    });
    keys
}

/// Which of `accounts` are subscribers (`account_is_subscriber`, ADR 0042).
pub async fn subscribers(conn: &mut PgConnection, accounts: &[Uuid]) -> DbResult<Vec<Uuid>> {
    Ok(
        sqlx::query_scalar("SELECT a FROM unnest($1::uuid[]) AS a WHERE account_is_subscriber(a)")
            .bind(accounts)
            .fetch_all(conn)
            .await?,
    )
}

/// [`EMOTE_ROW`] with `cols` added to its select list.
fn emote_row_with(cols: &str) -> String {
    EMOTE_ROW.replacen(
        "
     FROM emotes e",
        &format!(
            "{cols}
     FROM emotes e"
        ),
        1,
    )
}

/// A page of the review queue and how many match in all: from `offset`, or after the position
/// `after` ([`queue_keys`]) when set; the page says where the next one starts.
pub async fn review_queue_page(
    conn: &mut PgConnection,
    q: &QueueQuery<'_>,
    limit: i64,
    offset: i64,
    after: Option<&[keyset::Value]>,
) -> DbResult<(keyset::Page<EmoteRow>, i64)> {
    let keys = queue_keys(q);
    if after.is_some_and(|a| !keyset::fits(&keys, a)) {
        return Err(crate::error::DbError::NotFound);
    }
    let tab = queue_tab(q.tab);
    let pattern = q
        .search
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("%{}%", crate::search::like_escape(s)));
    let (position, fetch, order) = match after {
        Some(_) => (keyset::after(&keys, 9), limit + 1, keyset::order(&keys)),
        None => ("TRUE".to_owned(), limit, keyset::order(&keys)),
    };
    let sql = format!(
        "{} WHERE {tab} AND e.deleted_at IS NULL AND {QUEUE_MATCHES} AND {position}
         ORDER BY {order} LIMIT $2 OFFSET $3",
        emote_row_with(&format!(
            ", e.upload_country, e.name_script, f.frame_count{}",
            keyset::columns(&keys)
        ))
    );
    let query = sqlx::query(&sql)
        .bind(pattern.as_deref())
        .bind(fetch)
        .bind(if after.is_some() { 0 } else { offset })
        .bind(q.uploader)
        .bind(q.personal_use)
        .bind(q.countries)
        .bind(q.script)
        .bind(q.countries_excluded);
    let rows = keyset::bind(query, after.unwrap_or_default())
        .fetch_all(&mut *conn)
        .await?;
    let rows = keyset::decode::<EmoteRow>(&rows, &keys)?;
    let total: i64 = sqlx::query_scalar(&format!(
        "SELECT count(*) FROM emotes e WHERE {tab} AND e.deleted_at IS NULL AND {QUEUE_MATCHES}"
    ))
    .bind(pattern.as_deref())
    .bind(None::<i64>)
    .bind(None::<i64>)
    .bind(q.uploader)
    .bind(q.personal_use)
    .bind(q.countries)
    .bind(q.script)
    .bind(q.countries_excluded)
    .fetch_one(conn)
    .await?;
    let page = match after {
        Some(_) => keyset::split(rows, limit),
        None => {
            let more = offset + (rows.len() as i64) < total;
            keyset::finish(rows, more)
        }
    };
    Ok((page, total))
}

/// The review queue's search (`$1`, a LIKE pattern), uploader (`$4`), personal-use state (`$5`),
/// upload countries (`$6`, `''` for none recorded; left out instead when `$8`) and name script
/// (`$7`, ADR 0046).
const QUEUE_MATCHES: &str = "($1::text IS NULL OR e.name ILIKE $1 OR EXISTS (
            SELECT 1 FROM identities i WHERE i.account_id = e.owner_account_id
              AND (i.login ILIKE $1 OR i.display_name ILIKE $1)))
         AND ($4::uuid IS NULL OR e.owner_account_id = $4)
         AND ($5::text IS NULL OR e.personal_review = $5)
         AND ($6::text[] IS NULL
              OR (coalesce(e.upload_country, '') = ANY($6)) <> coalesce($8::bool, false))
         AND ($7::text IS NULL OR e.name_script = $7)";

fn queue_tab(tab: QueueTab) -> &'static str {
    match tab {
        QueueTab::Pending => "e.state = 'pending'",
        QueueTab::Public => "e.state = 'pending' AND NOT e.private",
        QueueTab::Limited => "e.state = 'pending' AND e.private",
        QueueTab::Resolved => "e.state IN ('approved', 'rejected') AND e.reviewed_at IS NOT NULL",
        // Only once enough channels show it (ADR 0043, `PERSONAL_REVIEW_MIN_CHANNELS`).
        QueueTab::Personal => {
            concat!(
                "e.state = 'approved' AND e.personal_review = 'pending' AND e.channel_count >= ",
                crate::personal_review_min_channels!()
            )
        }
    }
}

/// The uploaders with the most emotes in one tab of the review queue (its search applies, the
/// uploader filter doesn't), most first, then the newest upload.
pub async fn queue_top_uploaders(
    conn: &mut PgConnection,
    tab: QueueTab,
    search: Option<&str>,
    limit: i64,
) -> DbResult<Vec<crate::audit::PersonCount>> {
    let tab = queue_tab(tab);
    let pattern = search
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("%{}%", crate::search::like_escape(s)));
    Ok(sqlx::query_as(&format!(
        "SELECT e.owner_account_id AS account_id, count(*) AS count
         FROM emotes e
         JOIN accounts x ON x.id = e.owner_account_id AND x.deleted_at IS NULL
         WHERE {tab} AND e.deleted_at IS NULL AND {QUEUE_MATCHES}
         GROUP BY e.owner_account_id
         ORDER BY count(*) DESC, max(e.created_at) DESC
         LIMIT $2"
    ))
    .bind(pattern.as_deref())
    .bind(limit)
    .bind(None::<i64>)
    .bind(None::<Uuid>)
    .bind(None::<ApprovalState>)
    .bind(None::<Vec<String>>)
    .bind(None::<NameScript>)
    .bind(None::<bool>)
    .fetch_all(conn)
    .await?)
}

/// How the emotes of a review queue read split by upload country (`None`: none recorded) and by
/// name script (ADR 0046). The countries ignore the read's country filter and the scripts its
/// script filter, so each list shows what picking another value would give.
pub async fn queue_facets(
    conn: &mut PgConnection,
    q: &QueueQuery<'_>,
) -> DbResult<(Vec<(Option<String>, i64)>, Vec<(NameScript, i64)>)> {
    let tab = queue_tab(q.tab);
    let pattern = q
        .search
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("%{}%", crate::search::like_escape(s)));
    let countries: Vec<(Option<String>, i64)> = sqlx::query_as(&format!(
        "SELECT e.upload_country, count(*) FROM emotes e
         WHERE {tab} AND e.deleted_at IS NULL AND {QUEUE_MATCHES}
         GROUP BY e.upload_country"
    ))
    .bind(pattern.as_deref())
    .bind(None::<i64>)
    .bind(None::<i64>)
    .bind(q.uploader)
    .bind(q.personal_use)
    .bind(None::<Vec<String>>)
    .bind(q.script)
    .bind(None::<bool>)
    .fetch_all(&mut *conn)
    .await?;
    let scripts: Vec<(NameScript, i64)> = sqlx::query_as(&format!(
        "SELECT e.name_script, count(*) FROM emotes e
         WHERE {tab} AND e.deleted_at IS NULL AND {QUEUE_MATCHES}
         GROUP BY e.name_script"
    ))
    .bind(pattern.as_deref())
    .bind(None::<i64>)
    .bind(None::<i64>)
    .bind(q.uploader)
    .bind(q.personal_use)
    .bind(q.countries)
    .bind(None::<NameScript>)
    .bind(q.countries_excluded)
    .fetch_all(conn)
    .await?;
    Ok((countries, scripts))
}

/// How many emotes are pending (and of those, how many are not private and how many private),
/// and how many wait in the personal queue (ADR 0039).
pub async fn queue_counts(conn: &mut PgConnection) -> DbResult<QueueCounts> {
    Ok(sqlx::query_as(concat!(
        "SELECT count(*) FILTER (WHERE state = 'pending') AS pending,
                count(*) FILTER (WHERE state = 'pending' AND NOT private) AS public,
                count(*) FILTER (WHERE state = 'pending' AND private) AS limited,
                count(*) FILTER (WHERE state = 'approved' AND personal_review = 'pending'
                                   AND channel_count >= ",
        crate::personal_review_min_channels!(),
        ") AS personal
         FROM emotes
         WHERE deleted_at IS NULL
           AND (state = 'pending' OR (state = 'approved' AND personal_review = 'pending'))",
    ))
    .fetch_one(conn)
    .await?)
}

/// The keys an account's own emotes are ordered by: newest first, then ID.
pub fn owner_keys() -> Vec<Key> {
    vec![
        Key::desc("e.created_at", KeyType::Time),
        Key::desc("e.id", KeyType::Uuid),
    ]
}

/// An account's own emotes in every state, newest first, and how many there are.
pub async fn emotes_by_owner(
    conn: &mut PgConnection,
    owner: Uuid,
    limit: i64,
    offset: i64,
) -> DbResult<(Vec<EmoteRow>, i64)> {
    let (page, total) = emotes_by_owner_page(conn, owner, limit, offset, None).await?;
    Ok((page.rows, total))
}

/// `emotes_by_owner` from `offset`, or after the position `after` ([`owner_keys`]) when set.
pub async fn emotes_by_owner_page(
    conn: &mut PgConnection,
    owner: Uuid,
    limit: i64,
    offset: i64,
    after: Option<&[keyset::Value]>,
) -> DbResult<(keyset::Page<EmoteRow>, i64)> {
    let keys = owner_keys();
    if after.is_some_and(|a| !keyset::fits(&keys, a)) {
        return Err(crate::error::DbError::NotFound);
    }
    let (position, fetch) = match after {
        Some(_) => (keyset::after(&keys, 4), limit + 1),
        None => ("TRUE".to_owned(), limit),
    };
    let sql = format!(
        "{} WHERE e.owner_account_id = $1 AND e.deleted_at IS NULL AND {position}
         ORDER BY e.created_at DESC, e.id DESC LIMIT $2 OFFSET $3",
        emote_row_with(&keyset::columns(&keys))
    );
    let query = sqlx::query(&sql)
        .bind(owner)
        .bind(fetch)
        .bind(if after.is_some() { 0 } else { offset });
    let rows = keyset::bind(query, after.unwrap_or_default())
        .fetch_all(&mut *conn)
        .await?;
    let rows = keyset::decode::<EmoteRow>(&rows, &keys)?;
    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM emotes WHERE owner_account_id = $1 AND deleted_at IS NULL",
    )
    .bind(owner)
    .fetch_one(conn)
    .await?;
    let page = match after {
        Some(_) => keyset::split(rows, limit),
        None => {
            let more = offset + (rows.len() as i64) < total;
            keyset::finish(rows, more)
        }
    };
    Ok((page, total))
}

macro_rules! member_columns {
    () => {
        "m.set_id, m.emote_id, m.name, m.added_by, m.added_at,
                e.owner_account_id AS emote_owner, e.name AS emote_name,
                e.zero_width AS emote_zero_width, e.private, e.unlisted, e.nsfw,
                e.animated, e.state, e.listing_review, e.personal_review,
                e.listing_requested, e.created_at AS emote_created_at,
                f.sha256, f.variants, (f.processing_failed_at IS NOT NULL) AS processing_failed"
    };
}

const MEMBER_ROW: &str = concat!(
    "SELECT ",
    member_columns!(),
    "
         FROM emote_set_members m
         JOIN emotes e ON e.id = m.emote_id AND e.deleted_at IS NULL
         LEFT JOIN files f ON f.id = e.file_id
"
);

/// Who may see which members: approved ones and pending ones that aren't private always (ADR 0092);
/// private pending ones for a reviewer, in the sets `edit_sets` (the viewer owns or edits) and the
/// viewer's own emotes.
#[derive(Clone, Debug, Default)]
pub struct MemberAccess<'a> {
    pub account: Option<Uuid>,
    pub reviewer: bool,
    pub edit_sets: &'a [Uuid],
}

/// The rule of [`MemberAccess`], its fields bound as `$2` (reviewer), `$3` (edit sets) and `$4`
/// (account).
const SHOWN: &str = "(e.state = 'approved'
                    OR (e.state = 'pending'
                        AND (NOT e.private OR $2 OR m.set_id = ANY($3) OR e.owner_account_id = $4)))";

/// The statement `newest_members` runs, with its binds `$1` to `$5` in that order. Public so the
/// scale test can ask Postgres for its plan.
#[doc(hidden)]
pub fn newest_members_sql() -> String {
    // Per set, the members in index order (`emote_set_members_set_newest`) until `per_set` pass
    // the access rule, instead of numbering every member of every set.
    format!(
        "SELECT t.* FROM (SELECT DISTINCT u.id FROM unnest($1::uuid[]) AS u(id)) s
         CROSS JOIN LATERAL (
             SELECT {}
             FROM emote_set_members m
             JOIN emotes e ON e.id = m.emote_id AND e.deleted_at IS NULL
             LEFT JOIN files f ON f.id = e.file_id
             WHERE m.set_id = s.id
               AND {SHOWN}
             ORDER BY m.added_at DESC, m.emote_id DESC, m.name DESC
             LIMIT $5
         ) t
         ORDER BY t.set_id, t.added_at DESC, t.emote_id DESC, t.name DESC",
        member_columns!()
    )
}

/// The newest `per_set` members each of the given sets shows `access`, newest first within each
/// set (by when they were added). Only that many rows are read, whatever the sets hold.
pub async fn newest_members(
    conn: &mut PgConnection,
    set_ids: &[Uuid],
    access: &MemberAccess<'_>,
    per_set: i64,
) -> DbResult<Vec<MemberRow>> {
    Ok(sqlx::query_as(&newest_members_sql())
        .bind(set_ids)
        .bind(access.reviewer)
        .bind(access.edit_sets)
        .bind(access.account)
        .bind(per_set)
        .fetch_all(conn)
        .await?)
}

/// The keys a set's members are ordered by: oldest added first, then emote ID, then the name in
/// the set (one emote can have several slots, ADR 0071).
pub fn member_keys() -> Vec<Key> {
    vec![
        Key::asc("m.added_at", KeyType::Time),
        Key::asc("m.emote_id", KeyType::Uuid),
        Key::asc("m.name", KeyType::Text),
    ]
}

/// A page of one set's members that `access` shows, oldest first (the order `members` reads),
/// narrowed to the ones whose name in the set or own name contains `query` (case-insensitive,
/// literally), with how many match in all. From `offset`, or after the position `after`
/// ([`member_keys`]) when set; the page says where the next one starts.
pub async fn members_page(
    conn: &mut PgConnection,
    set_id: Uuid,
    access: &MemberAccess<'_>,
    query: Option<&str>,
    limit: i64,
    offset: i64,
    after: Option<&[keyset::Value]>,
) -> DbResult<(keyset::Page<MemberRow>, i64)> {
    let keys = member_keys();
    if after.is_some_and(|a| !keyset::fits(&keys, a)) {
        return Err(crate::error::DbError::NotFound);
    }
    let pattern = query.map(str::trim).filter(|q| !q.is_empty()).map(|q| {
        let escaped = q
            .replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_");
        format!("%{escaped}%")
    });
    let rule = format!(
        "m.set_id = $1
               AND {SHOWN}
               AND ($5::text IS NULL OR m.name ILIKE $5 OR e.name ILIKE $5)"
    );
    let (position, fetch) = match after {
        Some(_) => (keyset::after(&keys, 8), limit + 1),
        None => ("TRUE".to_owned(), limit),
    };
    let sql = format!(
        "SELECT {}{}
         FROM emote_set_members m
         JOIN emotes e ON e.id = m.emote_id AND e.deleted_at IS NULL
         LEFT JOIN files f ON f.id = e.file_id
         WHERE {rule} AND {position}
         ORDER BY m.added_at, m.emote_id, m.name
         LIMIT $6 OFFSET $7",
        member_columns!(),
        keyset::columns(&keys)
    );
    let rows = sqlx::query(&sql)
        .bind(set_id)
        .bind(access.reviewer)
        .bind(access.edit_sets)
        .bind(access.account)
        .bind(pattern.as_deref())
        .bind(fetch)
        .bind(if after.is_some() { 0 } else { offset });
    let rows = keyset::bind(rows, after.unwrap_or_default())
        .fetch_all(&mut *conn)
        .await?;
    let rows = keyset::decode::<MemberRow>(&rows, &keys)?;
    let total: i64 = sqlx::query_scalar(&format!(
        "SELECT count(*)
         FROM emote_set_members m
         JOIN emotes e ON e.id = m.emote_id AND e.deleted_at IS NULL
         WHERE {rule}"
    ))
    .bind(set_id)
    .bind(access.reviewer)
    .bind(access.edit_sets)
    .bind(access.account)
    .bind(pattern.as_deref())
    .fetch_one(conn)
    .await?;
    let page = match after {
        Some(_) => keyset::split(rows, limit),
        None => {
            let more = offset + (rows.len() as i64) < total;
            keyset::finish(rows, more)
        }
    };
    Ok((page, total))
}

/// How many members of each given set `access` shows (the rule of `newest_members`). Sets with
/// none are missing.
pub async fn visible_counts(
    conn: &mut PgConnection,
    set_ids: &[Uuid],
    access: &MemberAccess<'_>,
) -> DbResult<HashMap<Uuid, i64>> {
    let rows: Vec<(Uuid, i64)> = sqlx::query_as(&format!(
        "SELECT m.set_id, count(*)
         FROM emote_set_members m
         JOIN emotes e ON e.id = m.emote_id AND e.deleted_at IS NULL
         WHERE m.set_id = ANY($1)
           AND {SHOWN}
         GROUP BY m.set_id"
    ))
    .bind(set_ids)
    .bind(access.reviewer)
    .bind(access.edit_sets)
    .bind(access.account)
    .fetch_all(conn)
    .await?;
    Ok(rows.into_iter().collect())
}

/// The members of the given sets that `access` shows, oldest first within each set.
pub async fn members(
    conn: &mut PgConnection,
    set_ids: &[Uuid],
    access: &MemberAccess<'_>,
) -> DbResult<Vec<MemberRow>> {
    Ok(sqlx::query_as(&format!(
        "{MEMBER_ROW} WHERE m.set_id = ANY($1) AND {SHOWN}
         ORDER BY m.set_id, m.added_at, m.emote_id, m.name"
    ))
    .bind(set_ids)
    .bind(access.reviewer)
    .bind(access.edit_sets)
    .bind(access.account)
    .fetch_all(conn)
    .await?)
}

/// Where a member stands in its set: when it was added, its emote and its name there.
pub type MemberAt = (DateTime<Utc>, Uuid, String);

/// Up to `limit` members of one set that `access` shows, in the order of [`members`], after the
/// member at `after`.
pub async fn members_part(
    conn: &mut PgConnection,
    set_id: Uuid,
    access: &MemberAccess<'_>,
    after: Option<&MemberAt>,
    limit: i64,
) -> DbResult<Vec<MemberRow>> {
    const ORDER: &str = "ORDER BY m.added_at, m.emote_id, m.name LIMIT $5";
    let Some((added_at, emote_id, name)) = after else {
        return Ok(sqlx::query_as(&format!(
            "{MEMBER_ROW} WHERE m.set_id = $1 AND {SHOWN} {ORDER}"
        ))
        .bind(set_id)
        .bind(access.reviewer)
        .bind(access.edit_sets)
        .bind(access.account)
        .bind(limit)
        .fetch_all(conn)
        .await?);
    };
    Ok(sqlx::query_as(&format!(
        "{MEMBER_ROW} WHERE m.set_id = $1 AND {SHOWN}
           AND (m.added_at, m.emote_id, m.name) > ($6::timestamptz, $7::uuid, $8::text) {ORDER}"
    ))
    .bind(set_id)
    .bind(access.reviewer)
    .bind(access.edit_sets)
    .bind(access.account)
    .bind(limit)
    .bind(added_at)
    .bind(emote_id)
    .bind(name)
    .fetch_all(conn)
    .await?)
}

/// The members of one set among `emote_ids` (deleted emotes left out), every slot of each,
/// oldest first: what a delta read (ADR 0035) shows of the members that changed.
pub async fn members_among(
    conn: &mut PgConnection,
    set_id: Uuid,
    emote_ids: &[Uuid],
) -> DbResult<Vec<MemberRow>> {
    if emote_ids.is_empty() {
        return Ok(Vec::new());
    }
    Ok(sqlx::query_as(&format!(
        "{MEMBER_ROW} WHERE m.set_id = $1 AND m.emote_id = ANY($2) ORDER BY m.added_at, m.emote_id, m.name"
    ))
    .bind(set_id)
    .bind(emote_ids)
    .fetch_all(conn)
    .await?)
}

/// The emotes among `emote_ids` that no set shows to everyone, deleted ones too: private and not
/// approved (ADR 0092). Each with its owner. One may have shown while it wasn't private yet.
pub async fn never_open(
    conn: &mut PgConnection,
    emote_ids: &[Uuid],
) -> DbResult<HashMap<Uuid, Option<Uuid>>> {
    if emote_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rows: Vec<(Uuid, Option<Uuid>)> = sqlx::query_as(
        "SELECT id, owner_account_id FROM emotes
         WHERE id = ANY($1) AND private AND state IN ('pending', 'rejected')",
    )
    .bind(emote_ids)
    .fetch_all(conn)
    .await?;
    Ok(rows.into_iter().collect())
}

/// One slot of one set by its name there, if its emote is not deleted.
pub async fn member(
    conn: &mut PgConnection,
    set_id: Uuid,
    name: &str,
) -> DbResult<Option<MemberRow>> {
    Ok(
        sqlx::query_as(&format!("{MEMBER_ROW} WHERE m.set_id = $1 AND m.name = $2"))
            .bind(set_id)
            .bind(name)
            .fetch_optional(conn)
            .await?,
    )
}

/// Tags of each emote, sorted.
pub async fn tags(
    conn: &mut PgConnection,
    emote_ids: &[Uuid],
) -> DbResult<HashMap<Uuid, Vec<String>>> {
    if emote_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rows: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT emote_id, tag FROM emote_tags WHERE emote_id = ANY($1) ORDER BY emote_id, tag",
    )
    .bind(emote_ids)
    .fetch_all(conn)
    .await?;
    let mut out: HashMap<Uuid, Vec<String>> = HashMap::new();
    for (id, tag) in rows {
        out.entry(id).or_default().push(tag);
    }
    Ok(out)
}

/// How an account is shown to others: the name and avatar of the identity it goes by
/// (`accounts.display_platform`, else Twitch first).
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct Summary {
    pub account_id: Uuid,
    pub display_name: String,
    /// The picture of the identity it goes by.
    pub avatar: Option<String>,
    /// The content hash of its cyex.tv picture, when one shows (ADR 0051: set, ready, and the
    /// account a subscriber now).
    #[sqlx(default)]
    pub custom_sha256: Option<Vec<u8>>,
    #[sqlx(default)]
    pub custom_animated: Option<bool>,
    #[sqlx(default)]
    pub avatar_animated: Option<bool>,
}

impl Summary {
    /// Its cyex.tv picture's files, when one shows.
    pub fn custom(&self) -> Option<cyex_tv_shared::model::CustomAvatar> {
        let sha = self.custom_sha256.as_deref()?;
        Some(cyex_tv_shared::avatars::custom_avatar(
            cyex_tv_shared::avatars::cdn_base(),
            &crate::avatars::hex(sha),
            self.custom_animated.unwrap_or(false),
            self.avatar_animated.unwrap_or(true),
        ))
    }
}

impl From<&Summary> for AccountSummary {
    fn from(s: &Summary) -> Self {
        let custom = s.custom();
        Self {
            id: crate::ids::to_text(s.account_id),
            display_name: s.display_name.clone(),
            avatar: cyex_tv_shared::avatars::effective_url(custom.as_ref(), s.avatar.as_deref()),
            avatar_custom: custom,
            avatar_platform: s.avatar.clone(),
        }
    }
}

/// Summaries of live accounts. Deleted accounts and accounts with no identity are left out; a
/// blocked account shows its connection's picture, not its custom one (as `avatars::for_users`).
pub async fn summaries(
    conn: &mut PgConnection,
    account_ids: &[Uuid],
) -> DbResult<HashMap<Uuid, Summary>> {
    if account_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rows: Vec<Summary> = sqlx::query_as(
        "SELECT DISTINCT ON (i.account_id) i.account_id, i.display_name, i.avatar,
                av.sha256 AS custom_sha256, av.animated AS custom_animated,
                a.avatar_animated
         FROM identities i
         JOIN accounts a ON a.id = i.account_id AND a.deleted_at IS NULL
         LEFT JOIN account_avatars av ON av.id = a.current_avatar_id AND av.state = 'ready'
                                     AND account_is_subscriber(a.id)
                                     AND (a.blocked_at IS NULL OR a.blocked_until <= now())
         WHERE i.account_id = ANY($1)
         ORDER BY i.account_id, i.platform IS NOT DISTINCT FROM a.display_platform DESC,
                  i.platform DESC",
    )
    .bind(account_ids)
    .fetch_all(conn)
    .await?;
    Ok(rows.into_iter().map(|s| (s.account_id, s)).collect())
}

/// The statement [`channel_counts`] runs (`$1`: the emote IDs). Public for the scale test's plan.
#[doc(hidden)]
pub const CHANNEL_COUNTS_SQL: &str =
    "SELECT id, channel_count FROM emotes WHERE id = ANY($1) AND channel_count > 0";

/// How many channels have each emote in their active set. Channels of deleted or blocked
/// accounts don't count. Emotes in no channel are missing from the map. The stored count
/// (`emotes.channel_count`, see [`crate::channel_counts`]): at most about a minute old, one
/// primary-key read per emote.
pub async fn channel_counts(
    conn: &mut PgConnection,
    emote_ids: &[Uuid],
) -> DbResult<HashMap<Uuid, u32>> {
    if emote_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rows: Vec<(Uuid, i32)> = sqlx::query_as(CHANNEL_COUNTS_SQL)
        .bind(emote_ids)
        .fetch_all(conn)
        .await?;
    Ok(rows
        .into_iter()
        .map(|(id, n)| (id, u32::try_from(n).unwrap_or(0)))
        .collect())
}

/// Where the account of channel `c` stands among the channels of an emote (`k.position`): the most
/// senior role it shows publicly ([`crate::roles::display_rank`]), a running subscription counting
/// as the Subscriber role. An invisible or hidden role never moves anyone up. Worked out once for
/// everyone holding such a role, not once per channel, so an emote in thousands of channels costs
/// one join.
macro_rules! ranks {
    () => {
        "LEFT JOIN (
             SELECT h.account_id, max(h.position) AS position FROM (
                 SELECT ar.account_id, r.position FROM account_roles ar
                 JOIN roles r ON r.id = ar.role_id AND r.public AND NOT r.invisible
                 UNION ALL
                 SELECT p.account_id, r.position FROM account_subscriptions p
                 JOIN roles r ON lower(r.name) = 'subscriber' AND r.public AND NOT r.invisible
                 WHERE p.revoked_at IS NULL AND p.starts_at <= now() AND p.ends_at > now()
             ) h GROUP BY h.account_id
         ) k ON k.account_id = c.account_id"
    };
}

/// The order that goes with [`ranks`]: by rank, then the newest.
macro_rules! by_rank {
    () => {
        "k.position DESC NULLS LAST, m.added_at DESC, c.id"
    };
}

/// The statement [`emote_channels`] runs (`$1` emote, `$2` limit, `$3` offset). Public for the
/// scale test's plan.
#[doc(hidden)]
pub const EMOTE_CHANNELS_SQL: &str = concat!(
    "SELECT c.id, c.account_id, c.platform, c.platform_channel_id, c.login, c.active_set_id,
                c.separate_sets, c.allow_personal_emotes, c.modifiers, c.created_at, c.updated_at
         FROM emote_set_members m
         JOIN channels c ON c.active_set_id = m.set_id
         JOIN emote_sets s ON s.id = m.set_id AND s.visibility = 'listed'
         JOIN accounts a ON a.id = c.account_id AND a.deleted_at IS NULL AND (a.blocked_at IS NULL OR a.blocked_until <= now())
         ",
    ranks!(),
    "
         WHERE m.emote_id = $1
           AND NOT EXISTS (SELECT 1 FROM emote_set_members n
                           WHERE n.set_id = m.set_id AND n.emote_id = m.emote_id
                             AND (n.added_at, n.name) > (m.added_at, m.name))
         ORDER BY ",
    by_rank!(),
    " LIMIT $2 OFFSET $3"
);

/// Channels whose active set holds the emote (once each, however many slots it has there), by the
/// most senior role their account shows, then the most recently added, `offset` rows in.
/// Channels of deleted or blocked accounts are left out, and those showing a set that isn't listed.
/// Every connection is listed, so an account with both a Twitch and a Kick channel appears twice and
/// the list can be longer than the emote's channel count, which counts accounts.
pub async fn emote_channels(
    conn: &mut PgConnection,
    emote_id: Uuid,
    limit: i64,
    offset: i64,
) -> DbResult<Vec<crate::channels::Channel>> {
    Ok(sqlx::query_as(EMOTE_CHANNELS_SQL)
        .bind(emote_id)
        .bind(limit)
        .bind(offset)
        .fetch_all(conn)
        .await?)
}

/// A channel showing an emote, with the set it is in, the emote's name there and when it was
/// added ([`emote_channel_uses`]).
#[derive(Clone, Debug, PartialEq, FromRow)]
pub struct ChannelUse {
    #[sqlx(flatten)]
    pub channel: crate::channels::Channel,
    pub set_name: String,
    /// The name of its newest slot there.
    pub alias: String,
    /// Every name it has there (ADR 0071), oldest first.
    pub aliases: Vec<String>,
    pub added_at: DateTime<Utc>,
}

/// Channels showing the emote (`$1`) through a listed set, as [`EMOTE_CHANNELS_SQL`]. `also` adds
/// conditions and `page` the order and the slice.
fn channel_uses_sql(also: &str, page: &str) -> String {
    format!(
        "SELECT c.id, c.account_id, c.platform, c.platform_channel_id, c.login, c.active_set_id,
                c.separate_sets, c.allow_personal_emotes, c.modifiers, c.created_at, c.updated_at,
                s.name AS set_name, m.name AS alias, m.added_at,
                ARRAY(SELECT n.name FROM emote_set_members n
                      WHERE n.set_id = m.set_id AND n.emote_id = m.emote_id
                      ORDER BY n.added_at, n.name) AS aliases
         FROM emote_set_members m
         JOIN channels c ON c.active_set_id = m.set_id
         JOIN emote_sets s ON s.id = m.set_id AND s.visibility = 'listed'
         JOIN accounts a ON a.id = c.account_id AND a.deleted_at IS NULL AND (a.blocked_at IS NULL OR a.blocked_until <= now())
         {}
         WHERE m.emote_id = $1
           AND NOT EXISTS (SELECT 1 FROM emote_set_members n
                           WHERE n.set_id = m.set_id AND n.emote_id = m.emote_id
                             AND (n.added_at, n.name) > (m.added_at, m.name))
           {also}
         ORDER BY {}
         {page}",
        ranks!(),
        by_rank!()
    )
}

/// Leaves an account's channel out when another of its channels comes before it in the order, so
/// each account is listed once and paging stays right.
const FIRST_OF_ACCOUNT: &str = "AND NOT EXISTS (
    SELECT 1 FROM channels c2
    JOIN emote_set_members m2 ON m2.set_id = c2.active_set_id AND m2.emote_id = m.emote_id
    JOIN emote_sets s2 ON s2.id = m2.set_id AND s2.visibility = 'listed'
    WHERE c2.account_id = c.account_id AND c2.id <> c.id
      AND (m2.added_at > m.added_at OR (m2.added_at = m.added_at AND c2.id < c.id)))";

/// [`emote_channels`] with the set, the emote's name in it and when it was added. Only listed
/// sets (staff can take one off the listings); channels of deleted or blocked accounts are left
/// out. With `per_account`, only the first channel of each account; the rest come from
/// [`emote_channel_uses_of`].
pub async fn emote_channel_uses(
    conn: &mut PgConnection,
    emote_id: Uuid,
    limit: i64,
    offset: i64,
    per_account: bool,
) -> DbResult<Vec<ChannelUse>> {
    let also = if per_account { FIRST_OF_ACCOUNT } else { "" };
    Ok(
        sqlx::query_as(&channel_uses_sql(also, "LIMIT $2 OFFSET $3"))
            .bind(emote_id)
            .bind(limit)
            .bind(offset)
            .fetch_all(conn)
            .await?,
    )
}

/// Every channel of these accounts showing the emote, in the order of [`emote_channel_uses`].
pub async fn emote_channel_uses_of(
    conn: &mut PgConnection,
    emote_id: Uuid,
    account_ids: &[Uuid],
) -> DbResult<Vec<ChannelUse>> {
    Ok(
        sqlx::query_as(&channel_uses_sql("AND c.account_id = ANY($2)", ""))
            .bind(emote_id)
            .bind(account_ids)
            .fetch_all(conn)
            .await?,
    )
}

/// How close a name has to be (pg_trgm similarity, 0 to 1) to count as a possible duplicate.
pub const DUPLICATE_NAME_SIMILARITY: f32 = 0.5;

/// Another emote that may be the same as the one under review.
#[derive(Clone, Debug, PartialEq, FromRow)]
pub struct DuplicateHit {
    pub id: Uuid,
    /// Made from the very same file (the same sha256).
    pub same_file: bool,
    /// How alike the names are, 0 to 1 (1 when they only differ in case).
    pub similarity: f32,
}

/// Emotes that may duplicate `id`: the same file first, then names at least
/// [`DUPLICATE_NAME_SIMILARITY`] alike, closest first. Any state but deleted, never `id` itself.
/// Two index scans (`emotes_file_id`, `emotes_name_trgm`), so it costs the same on a big table.
pub async fn duplicates(
    conn: &mut PgConnection,
    id: Uuid,
    limit: i64,
) -> DbResult<Vec<DuplicateHit>> {
    Ok(sqlx::query_as(
        "WITH me AS (SELECT id, name, file_id FROM emotes WHERE id = $1),
         hits AS (
             SELECT e.id FROM emotes e, me
             WHERE me.file_id IS NOT NULL AND e.file_id = me.file_id
               AND e.id <> me.id AND e.deleted_at IS NULL
             UNION
             SELECT e.id FROM emotes e, me
             WHERE e.name % me.name AND e.id <> me.id AND e.deleted_at IS NULL
         )
         SELECT e.id,
                (me.file_id IS NOT NULL AND e.file_id IS NOT DISTINCT FROM me.file_id) AS same_file,
                CASE WHEN lower(e.name) = lower(me.name) THEN 1::real
                     ELSE similarity(e.name, me.name) END AS similarity
         FROM hits h JOIN emotes e ON e.id = h.id, me
         WHERE (me.file_id IS NOT NULL AND e.file_id IS NOT DISTINCT FROM me.file_id)
            OR lower(e.name) = lower(me.name)
            OR similarity(e.name, me.name) >= $3
         ORDER BY 2 DESC, 3 DESC, e.created_at, e.id
         LIMIT $2",
    )
    .bind(id)
    .bind(limit)
    .bind(DUPLICATE_NAME_SIMILARITY)
    .fetch_all(conn)
    .await?)
}

/// Public emotes made from the file with this sha256: listed by the rule every emote search
/// shares ([`crate::search::LISTED_EMOTE`]), so the uploader is never told about an emote search
/// wouldn't show. Oldest first.
pub async fn public_by_sha256(
    conn: &mut PgConnection,
    sha256: &[u8],
    limit: i64,
) -> DbResult<Vec<Uuid>> {
    Ok(sqlx::query_scalar(&format!(
        "SELECT e.id FROM files f
         JOIN emotes e ON e.file_id = f.id
         WHERE f.sha256 = $1 AND e.owner_account_id IS NOT NULL AND {}
         ORDER BY e.created_at, e.id
         LIMIT $2",
        crate::search::LISTED_EMOTE
    ))
    .bind(sha256)
    .bind(limit)
    .fetch_all(conn)
    .await?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_columns_go_into_the_emote_select_list() {
        let sql = emote_row_with(", 1 AS keyset_0");
        assert!(
            sql.contains("AS processing_failed, 1 AS keyset_0\n     FROM emotes e"),
            "{sql}"
        );
        assert_eq!(emote_row_with(""), EMOTE_ROW);
    }
}
