//! The audit log: every change to roles, grants and moderation state (ADR 0010). Write it in the
//! same transaction as the change. Rows are never changed afterwards.

use chrono::{DateTime, Duration, Utc};
use serde_json::Value;
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::error::DbResult;
use crate::ids::new_id;
use crate::stats::key_floor;

#[derive(Clone, Debug, PartialEq, FromRow)]
pub struct Entry {
    pub id: Uuid,
    pub actor_account_id: Option<Uuid>,
    /// For example `roles.create` or `emotes.approve`.
    pub action: String,
    /// For example `role`, `emote`, `account`.
    pub target_kind: String,
    pub target_id: String,
    pub before_json: Option<Value>,
    pub after_json: Option<Value>,
    pub created_at: DateTime<Utc>,
}

#[derive(Clone, Debug)]
pub struct NewEntry<'a> {
    /// `None` for changes the system makes on its own.
    pub actor: Option<Uuid>,
    pub action: &'a str,
    pub target_kind: &'a str,
    pub target_id: &'a str,
    pub before: Option<Value>,
    pub after: Option<Value>,
}

/// Narrows `list`. Empty fields match everything.
#[derive(Clone, Debug, Default)]
pub struct Filter<'a> {
    pub actor: Option<Uuid>,
    pub target_kind: Option<&'a str>,
    pub target_id: Option<&'a str>,
    /// An exact action name, for example `emotes.approve`.
    pub action: Option<&'a str>,
    /// Any of these exact action names, besides `action`; empty for no narrowing.
    pub actions: &'a [String],
    /// Only entries at or after this time.
    pub since: Option<DateTime<Utc>>,
    /// Only entries before this time.
    pub until: Option<DateTime<Utc>>,
    /// Paging: only entries older than this one.
    pub before_id: Option<Uuid>,
    /// Leaves out entries whose action is `LIKE` any of these (for example [`BILLING_ACTIONS`]
    /// for staff without billing access); empty hides nothing.
    pub hide: &'a [&'a str],
}

/// The actions about money: orders, refunds, gifts, subscription payments and periods, and
/// trials claimed from a campaign or with a code (Polar checkouts). As `LIKE` patterns, for
/// [`Filter::hide`]; only staff with billing access see them (`billing.view`,
/// `subscriptions.manage` or `shop.orders`).
pub const BILLING_ACTIONS: [&str; 5] = [
    "shop.%",
    "subscription.%",
    "campaign.claim%",
    "code.checkout%",
    "code.trial%",
];

const ENTRY: &str = "id, actor_account_id, action, target_kind, target_id, before_json, \
                     after_json, created_at";

pub async fn write(conn: &mut PgConnection, entry: &NewEntry<'_>) -> DbResult<Uuid> {
    write_for(conn, entry, None).await
}

/// Like `write`, for a change the account `subject` can see on its public activity feed. Only
/// changes the owner or its account editors made themselves, never staff actions.
pub async fn write_for(
    conn: &mut PgConnection,
    entry: &NewEntry<'_>,
    subject: Option<Uuid>,
) -> DbResult<Uuid> {
    Ok(sqlx::query_scalar(
        "INSERT INTO audit_log
             (id, actor_account_id, action, target_kind, target_id, before_json, after_json,
              subject_account_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
         RETURNING id",
    )
    .bind(new_id())
    .bind(entry.actor)
    .bind(entry.action)
    .bind(entry.target_kind)
    .bind(entry.target_id)
    .bind(&entry.before)
    .bind(&entry.after)
    .bind(subject)
    .fetch_one(conn)
    .await?)
}

/// Entries newest first. IDs are ULIDs, so `before_id` pages back in time.
pub async fn list(
    conn: &mut PgConnection,
    filter: &Filter<'_>,
    limit: i64,
) -> DbResult<Vec<Entry>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {ENTRY} FROM audit_log
         WHERE ($1::uuid IS NULL OR actor_account_id = $1)
           AND ($2::text IS NULL OR target_kind = $2)
           AND ($3::text IS NULL OR target_id = $3)
           AND ($4::uuid IS NULL OR id < $4)
           AND ($6::text IS NULL OR action = $6)
           AND ($7::timestamptz IS NULL OR created_at >= $7)
           AND ($8::timestamptz IS NULL OR created_at < $8)
           AND (cardinality($9::text[]) = 0 OR action = ANY($9))
           AND NOT (action LIKE ANY($10::text[]))
         ORDER BY id DESC
         LIMIT $5"
    ))
    .bind(filter.actor)
    .bind(filter.target_kind)
    .bind(filter.target_id)
    .bind(filter.before_id)
    .bind(limit)
    .bind(filter.action)
    .bind(filter.since)
    .bind(filter.until)
    .bind(filter.actions)
    .bind(filter.hide)
    .fetch_all(conn)
    .await?)
}

/// The actions the public activity feed is built from (see `apps/api/src/activity.rs`).
pub const ACTIVITY_ACTIONS: [&str; 10] = [
    "set.created",
    "set.renamed",
    "set.emote_added",
    "set.emote_removed",
    "set.emote_updated",
    "channel.settings_changed",
    "cosmetics.selected",
    "emote.approved",
    "account.editor_added",
    "account.editor_removed",
];

/// Narrows an account's activity rows. Empty fields match everything.
#[derive(Clone, Debug, Default)]
pub struct ActivityFilter {
    /// Only these actions (each one of `ACTIVITY_ACTIONS`); `None` for all of them.
    pub actions: Option<Vec<&'static str>>,
    /// Only lines shown as by this account: changes it made, and (for the account itself) its
    /// approved uploads.
    pub actor: Option<Uuid>,
    /// Only rows at or after this time.
    pub since: Option<DateTime<Utc>>,
    /// Only rows before this time.
    pub until: Option<DateTime<Utc>>,
}

impl ActivityFilter {
    /// The rows older than `before` that can be in the time range, as their IDs: below the first,
    /// from the second on. An ID is made just before its row is written; an hour covers any clock
    /// skew.
    fn range(&self, before: Option<Uuid>) -> (Option<Uuid>, Option<Uuid>) {
        let skew = Duration::hours(1);
        let until = self.until.map(|t| key_floor(t + skew));
        let since = self.since.map(|t| key_floor(t - skew));
        (before.into_iter().chain(until).min(), since)
    }
}

/// An activity row with the account whose feed it belongs to.
#[derive(Clone, Debug, PartialEq, FromRow)]
pub struct SubjectEntry {
    #[sqlx(flatten)]
    pub entry: Entry,
    pub subject_account_id: Uuid,
}

/// The most rows one read of a feed looks at. What decides whether a row shows (its set is still
/// there and listed, its actor isn't blocked) costs a lookup per row, so thousands of rows that
/// don't show in a row end the read, not the feed: [`Batch::more_after`] says where to go on.
pub const ACTIVITY_CANDIDATES: i64 = 500;
/// The most rows one read of a feed goes through to find those: what is asked for (one kind of
/// change, one person's) can be rare in a long history. This check costs little per row.
pub const ACTIVITY_PASSED: i64 = 2_000;

/// One read of an activity feed: the rows that may show, newest first.
#[derive(Clone, Debug, PartialEq)]
pub struct Batch<T> {
    pub rows: Vec<T>,
    /// The last row looked at when the feed goes on after it; `None` at its end.
    pub more_after: Option<Uuid>,
}

/// The set actions of the feed: they only show for a set its subject owns and lists
/// (ADR 0017), checked in SQL so hidden rows don't use up the api's read rounds.
const LISTED_SET_ONLY: &str = "(a.action NOT IN ('set.created', 'set.renamed', 'set.emote_added',
                                              'set.emote_removed', 'set.emote_updated')
               OR EXISTS (SELECT 1 FROM emote_sets st
                          WHERE st.id = ulid_to_uuid(a.target_id)
                            AND st.owner_account_id = a.subject_account_id
                            AND st.visibility = 'listed'))";

/// What `asked` keeps of the first [`ACTIVITY_PASSED`] rows of `range`; both newest first.
fn asked_for(range: &str, asked: &str) -> String {
    format!(
        "FROM (SELECT a.* {range} LIMIT {ACTIVITY_PASSED}) a
         WHERE {asked}
         ORDER BY a.id DESC"
    )
}

/// Selects the last row a read looks at when it takes `most` of [`asked_for`]: null when that
/// is the end of the range.
fn looked_to(range: &str, asked: &str, most: &str) -> String {
    format!(
        "SELECT coalesce((SELECT a.id {} OFFSET {most} - 1 LIMIT 1),
                         (SELECT a.id {range} OFFSET {ACTIVITY_PASSED} - 1 LIMIT 1))",
        asked_for(range, asked)
    )
}

/// The rows naming the emote `$1`, before row `$2`: one range of `audit_log_emote_activity`.
const EMOTE_ROWS: &str = "FROM audit_log a
         WHERE a.subject_account_id IS NOT NULL
           AND ($2::uuid IS NULL OR a.id < $2)
           AND coalesce(a.after_json ->> 'emote_id', a.before_json ->> 'emote_id') = $1
         ORDER BY a.id DESC";
/// The set changes among them, with `$4` only those by that account.
const EMOTE_CHANGES: &str =
    "a.action IN ('set.emote_added', 'set.emote_removed', 'set.emote_updated')
           AND ($4::uuid IS NULL OR a.actor_account_id = $4)";

/// The statement [`emote_activity_rows`] runs (`$1` emote ID text, `$2` rows before this ID,
/// `$3` limit, `$4` only lines shown as by this account, `$5` rows looked at). Public so the
/// scale test can ask Postgres for its plan.
#[doc(hidden)]
pub fn emote_activity_sql() -> String {
    // Two branches, each read newest first from its own index (the approval by target, the set
    // changes by `audit_log_emote_activity`) and cut at `limit`, so an emote in thousands of
    // channels reads a page, not every row naming it. No row is in both (the actions differ).
    const COLUMNS: &str = "a.id, a.actor_account_id, a.action, a.target_kind, a.target_id,
                a.before_json, a.after_json, a.created_at, a.subject_account_id";
    const LIVE_SUBJECT: &str = "JOIN accounts s ON s.id = a.subject_account_id
                        AND s.deleted_at IS NULL AND (s.blocked_at IS NULL OR s.blocked_until <= now())";
    let changes = asked_for(EMOTE_ROWS, EMOTE_CHANGES);
    format!(
        "SELECT * FROM (
             (SELECT {COLUMNS} FROM audit_log a {LIVE_SUBJECT}
             WHERE a.subject_account_id IS NOT NULL
               AND ($2::uuid IS NULL OR a.id < $2)
               AND a.action = 'emote.approved' AND a.target_kind = 'emote' AND a.target_id = $1
               AND NOT EXISTS (SELECT 1 FROM audit_log p
                               WHERE p.action = 'emote.approved' AND p.target_kind = 'emote'
                                 AND p.target_id = a.target_id AND p.id < a.id)
               AND ($4::uuid IS NULL OR a.subject_account_id = $4)
             ORDER BY a.id DESC
             LIMIT $3)
             UNION ALL
             (SELECT {COLUMNS}
             FROM (SELECT a.* {changes} LIMIT $5) a
             {LIVE_SUBJECT}
             JOIN accounts act ON act.id = a.actor_account_id
                              AND (act.blocked_at IS NULL OR act.blocked_until <= now()) AND act.deleted_at IS NULL
             WHERE (a.actor_account_id = a.subject_account_id
                    OR a.after_json ->> 'via' = 'account_editor')
               AND {LISTED_SET_ONLY}
             ORDER BY a.id DESC
             LIMIT $3)
         ) r
         ORDER BY id DESC
         LIMIT $3"
    )
}

/// Public activity rows about one emote, newest first: its approval (once) and the set changes
/// naming it, written by the owner of the set or their account editors. Rows about accounts that
/// are blocked or deleted, rows by blocked or deleted actors and rows about sets that aren't
/// listed are left out. The api drops what is still private in ways SQL can't tell (deleted sets).
/// With `actor`, only the lines shown as by that account (an approval is the emote owner's).
pub async fn emote_activity_rows(
    conn: &mut PgConnection,
    emote_id: &str,
    before_id: Option<Uuid>,
    limit: i64,
    actor: Option<Uuid>,
) -> DbResult<Batch<SubjectEntry>> {
    let mut rows: Vec<SubjectEntry> = sqlx::query_as(&emote_activity_sql())
        .bind(emote_id)
        .bind(before_id)
        .bind(limit)
        .bind(actor)
        .bind(ACTIVITY_CANDIDATES)
        .fetch_all(&mut *conn)
        .await?;
    // A full page that ends in a set change has every row down to it. Otherwise the set changes may
    // have been cut before the page's end, and an approval older than that waits for its turn.
    let whole = rows.len() as i64 >= limit
        && rows
            .last()
            .is_some_and(|r| r.entry.action != "emote.approved");
    let end: Option<Uuid> = if whole {
        None
    } else {
        sqlx::query_scalar(&looked_to(EMOTE_ROWS, EMOTE_CHANGES, "$3"))
            .bind(emote_id)
            .bind(before_id)
            .bind(ACTIVITY_CANDIDATES)
            .bind(actor)
            .fetch_one(conn)
            .await?
    };
    if let Some(end) = end {
        rows.retain(|r| r.entry.id >= end);
    }
    let more_after = if rows.len() as i64 >= limit {
        rows.last().map(|r| r.entry.id)
    } else {
        end
    };
    Ok(Batch { rows, more_after })
}

/// The audit actions an emote's history is built from (see `apps/api/src/lifecycle.rs`).
pub const EMOTE_LIFECYCLE_ACTIONS: [&str; 10] = [
    "emote.approved",
    "emote.rejected",
    "emote.approvals_changed",
    "emote.flags_changed",
    "emote.updated",
    "emote.transferred",
    "emote.deleted",
    "emote.taken_down",
    "emote.resubmitted",
    "emote.restored",
];

/// The rows about emote `emote_id` (ULID text) with one of [`EMOTE_LIFECYCLE_ACTIONS`], newest
/// first, `limit` of them before `before_id`. One read of the `audit_log_target` index.
pub async fn emote_lifecycle_rows(
    conn: &mut PgConnection,
    emote_id: &str,
    before_id: Option<Uuid>,
    limit: i64,
) -> DbResult<Vec<Entry>> {
    Ok(sqlx::query_as(
        "SELECT id, actor_account_id, action, target_kind, target_id, before_json, after_json,
                created_at
         FROM audit_log
         WHERE target_kind = 'emote' AND target_id = $1
           AND action = ANY($2)
           AND ($3::uuid IS NULL OR id < $3)
         ORDER BY id DESC
         LIMIT $4",
    )
    .bind(emote_id)
    .bind(EMOTE_LIFECYCLE_ACTIONS.to_vec())
    .bind(before_id)
    .bind(limit)
    .fetch_all(conn)
    .await?)
}

/// The actions `filter` keeps, in `ACTIVITY_ACTIONS` order.
fn activity_actions(filter: &ActivityFilter) -> Vec<&'static str> {
    match &filter.actions {
        Some(only) => ACTIVITY_ACTIONS
            .iter()
            .copied()
            .filter(|a| only.contains(a))
            .collect(),
        None => ACTIVITY_ACTIONS.to_vec(),
    }
}

/// The rows about the account `$1`, before row `$2` and from row `$3` on: one range of
/// `audit_log_subject`.
const ACCOUNT_ROWS: &str = "FROM audit_log a
         WHERE a.subject_account_id = $1
           AND ($2::uuid IS NULL OR a.id < $2)
           AND ($3::uuid IS NULL OR a.id >= $3)
         ORDER BY a.id DESC";

/// The ones among them the filter asks for: `$4` actions, `$5` actor, `$6` since, `$7` until.
fn account_changes() -> String {
    format!(
        "a.action = ANY($4)
           AND ($5::uuid IS NULL OR {ACTIVITY_SHOWN_ACTOR} = $5)
           AND ($6::timestamptz IS NULL OR a.created_at >= $6)
           AND ($7::timestamptz IS NULL OR a.created_at < $7)"
    )
}

/// The statement behind [`activity_rows_where`]: `columns` of the [`account_changes`] that may
/// show, at most `$9` of the first `$8`. The account a line is shown as by is
/// `ACTIVITY_SHOWN_ACTOR`.
fn activity_sql(columns: &str) -> String {
    format!(
        "SELECT {columns}
         FROM (SELECT a.* {} LIMIT $8) a
         LEFT JOIN accounts act ON act.id = a.actor_account_id
         WHERE (
               (a.action = 'emote.approved'
                AND NOT EXISTS (SELECT 1 FROM audit_log p
                                WHERE p.action = 'emote.approved' AND p.target_kind = 'emote'
                                  AND p.target_id = a.target_id AND p.id < a.id))
               OR (a.action <> 'emote.approved'
                   AND act.id IS NOT NULL AND (act.blocked_at IS NULL OR act.blocked_until <= now()) AND act.deleted_at IS NULL
                   AND (a.actor_account_id = a.subject_account_id
                        OR a.after_json ->> 'via' = 'account_editor'))
           )
           AND {LISTED_SET_ONLY}
         ORDER BY a.id DESC
         LIMIT $9",
        asked_for(ACCOUNT_ROWS, &account_changes())
    )
}

/// Who a feed line is shown as by: an approved upload is the subject's own (the feed's owner),
/// every other line is by whoever made the change.
const ACTIVITY_SHOWN_ACTOR: &str =
    "(CASE WHEN a.action = 'emote.approved' THEN a.subject_account_id ELSE a.actor_account_id END)";

/// Candidate rows for `subject`'s public activity feed, newest first, narrowed by `filter` (kind,
/// who, when). The rows pass the checks that fit in SQL: they are about the account, are one of
/// `ACTIVITY_ACTIONS`, were made by the account itself or through an account editor grant (never
/// by staff acting on their own permissions), by an actor who isn't blocked or deleted, an
/// emote's approval counts once, and set changes are about a set the account lists. The api drops
/// what's still private (pending emotes, deleted sets and so on).
pub async fn activity_rows_where(
    conn: &mut PgConnection,
    subject: Uuid,
    before_id: Option<Uuid>,
    limit: i64,
    filter: &ActivityFilter,
) -> DbResult<Batch<Entry>> {
    let actions = activity_actions(filter);
    let (before, from) = filter.range(before_id);
    let rows: Vec<Entry> = sqlx::query_as(&activity_sql(
        "a.id, a.actor_account_id, a.action, a.target_kind, a.target_id, a.before_json,
                a.after_json, a.created_at",
    ))
    .bind(subject)
    .bind(before)
    .bind(from)
    .bind(&actions)
    .bind(filter.actor)
    .bind(filter.since)
    .bind(filter.until)
    .bind(ACTIVITY_CANDIDATES)
    .bind(limit)
    .fetch_all(&mut *conn)
    .await?;
    let more_after = if rows.len() as i64 >= limit {
        rows.last().map(|r| r.id)
    } else {
        sqlx::query_scalar(&looked_to(ACCOUNT_ROWS, &account_changes(), "$8"))
            .bind(subject)
            .bind(before)
            .bind(from)
            .bind(&actions)
            .bind(filter.actor)
            .bind(filter.since)
            .bind(filter.until)
            .bind(ACTIVITY_CANDIDATES)
            .fetch_one(conn)
            .await?
    };
    Ok(Batch { rows, more_after })
}

/// How many of the newest rows a "top people" count looks at: enough to say who is busy there
/// lately, few enough that a long history reads a bounded page from its index.
pub const TOP_WINDOW: i64 = 2000;

/// One person and how many rows they have in a list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, FromRow)]
pub struct PersonCount {
    pub account_id: Uuid,
    pub count: i64,
}

/// The people `subject`'s public feed shows most often as by, among the rows `filter` asks for
/// in its newest [`ACTIVITY_PASSED`] (its `actor` is ignored: this is what picks one), most
/// lines first, then the newest. The same SQL checks as [`activity_rows_where`].
pub async fn activity_top_actors(
    conn: &mut PgConnection,
    subject: Uuid,
    filter: &ActivityFilter,
    limit: i64,
) -> DbResult<Vec<PersonCount>> {
    let actions = activity_actions(filter);
    let (before, from) = filter.range(None);
    let rows = activity_sql(&format!(
        "{ACTIVITY_SHOWN_ACTOR} AS who, a.id, a.created_at"
    ));
    Ok(sqlx::query_as(&format!(
        "SELECT r.who AS account_id, count(*) AS count FROM ({rows}) r
         JOIN accounts x ON x.id = r.who AND x.deleted_at IS NULL
         GROUP BY r.who ORDER BY count(*) DESC, max(r.created_at) DESC, r.who LIMIT $10"
    ))
    .bind(subject)
    .bind(before)
    .bind(from)
    .bind(&actions)
    .bind(None::<Uuid>)
    .bind(filter.since)
    .bind(filter.until)
    .bind(TOP_WINDOW)
    .bind(TOP_WINDOW)
    .bind(limit)
    .fetch_all(conn)
    .await?)
}

/// The people one emote's public feed shows most often as by (an approval is its owner's), among
/// its newest `TOP_WINDOW` rows, most lines first. The same checks as [`emote_activity_rows`].
pub async fn emote_top_actors(
    conn: &mut PgConnection,
    emote_id: &str,
    limit: i64,
) -> DbResult<Vec<PersonCount>> {
    let rows = emote_activity_sql();
    Ok(sqlx::query_as(&format!(
        "SELECT r.who AS account_id, count(*) AS count FROM (
             SELECT CASE WHEN f.action = 'emote.approved' THEN f.subject_account_id
                         ELSE f.actor_account_id END AS who, f.id, f.created_at
             FROM ({rows}) f) r
         JOIN accounts x ON x.id = r.who AND x.deleted_at IS NULL
         GROUP BY r.who ORDER BY count(*) DESC, max(r.created_at) DESC, r.who LIMIT $6"
    ))
    .bind(emote_id)
    .bind(None::<Uuid>)
    .bind(TOP_WINDOW)
    .bind(None::<Uuid>)
    .bind(TOP_WINDOW)
    .bind(limit)
    .fetch_all(conn)
    .await?)
}

/// Which side of an audit entry [`top_people`] counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuditSide {
    /// Who made the changes.
    Actor,
    /// The accounts the changes were about (`target_kind = 'account'`).
    Target,
}

/// The accounts with the most entries among the newest `TOP_WINDOW` that pass `filter` (its
/// `before_id` is ignored), as actors or as account targets, most entries first, then the newest.
pub async fn top_people(
    conn: &mut PgConnection,
    filter: &Filter<'_>,
    side: AuditSide,
    limit: i64,
) -> DbResult<Vec<PersonCount>> {
    let (who, kind) = match side {
        AuditSide::Actor => ("actor_account_id", filter.target_kind),
        AuditSide::Target => ("ulid_to_uuid(target_id)", Some("account")),
    };
    Ok(sqlx::query_as(&format!(
        "SELECT r.who AS account_id, count(*) AS count FROM (
             SELECT {who} AS who, id, created_at FROM audit_log
             WHERE ($1::uuid IS NULL OR actor_account_id = $1)
               AND ($2::text IS NULL OR target_kind = $2)
               AND ($3::text IS NULL OR target_id = $3)
               AND ($4::text IS NULL OR action = $4)
               AND ($5::timestamptz IS NULL OR created_at >= $5)
               AND ($6::timestamptz IS NULL OR created_at < $6)
               AND (cardinality($9::text[]) = 0 OR action = ANY($9))
               AND NOT (action LIKE ANY($10::text[]))
             ORDER BY id DESC
             LIMIT $7) r
         JOIN accounts x ON x.id = r.who AND x.deleted_at IS NULL
         GROUP BY r.who ORDER BY count(*) DESC, max(r.created_at) DESC, r.who LIMIT $8"
    ))
    .bind(filter.actor)
    .bind(kind)
    .bind(filter.target_id)
    .bind(filter.action)
    .bind(filter.since)
    .bind(filter.until)
    .bind(TOP_WINDOW)
    .bind(limit)
    .bind(filter.actions)
    .bind(filter.hide)
    .fetch_all(conn)
    .await?)
}
