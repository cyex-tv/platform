//! Emote search (ADR 0004): Postgres with `pg_trgm` for names, prefix matches for tags, and a
//! popularity column. Handlers use [`EmoteSearch`], so moving to Typesense or Meilisearch later
//! is a new implementation of it, not a change to them.
//!
//! Only approved, public (not private or unlisted), not deleted emotes are found (a search for one
//! uploader's emotes, as their profile does, finds the unlisted ones too, ADR 0092), and none of an
//! account whose deletion is pending (ADR 0019). NSFW emotes aren't allowed (ADR 0020, amendment
//! 2026/11/22): one still flagged from before is never listed, whatever the caller asks.
//! Ranking: exact name, then name prefix, then name similarity, then popularity.

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Utc};
use cyex_tv_shared::model::{EmoteFlag, EmoteSort, TrendingWindow};
use sqlx::{Connection, FromRow, PgConnection, PgPool};
use uuid::Uuid;

use crate::error::DbResult;
use crate::ids;
use crate::keyset::{self, Key, KeyType, Value};

/// [`LISTED_EMOTE`] as a literal, so `concat!` can build other constants on it.
macro_rules! listed_emote {
    () => {
        "e.state = 'approved' AND e.deleted_at IS NULL
     AND NOT e.private AND NOT e.unlisted AND NOT e.nsfw
     AND NOT EXISTS (SELECT 1 FROM accounts oa
                     WHERE oa.id = e.owner_account_id
                       AND (oa.deleted_at IS NOT NULL
                            OR (oa.blocked_at IS NOT NULL
                                AND (oa.blocked_until IS NULL OR oa.blocked_until > now()))))"
    };
}

/// Which names and tags a text matches in [`SEARCH_WHERE`]: a part of the name, a similar name, or
/// the start of a tag. A literal for the same reason.
macro_rules! rough_matches {
    () => {
        "SELECT n.id FROM emotes n WHERE n.name ILIKE '%' || $5 || '%'
                                 UNION
                                 SELECT n.id FROM emotes n WHERE n.name % $1
                                 UNION
                                 SELECT t.emote_id FROM emote_tags t WHERE t.tag LIKE $5 || '%'"
    };
}

/// What a text that doesn't [`look_inside`] matches instead: the start of the name or of a
/// tag, each one range of an index.
const START_MATCHES: &str = "SELECT n.id FROM emotes n WHERE lower(n.name) LIKE $5 || '%'
                                 UNION
                                 SELECT t.emote_id FROM emote_tags t WHERE t.tag LIKE $5 || '%'";

/// Searches look inside a name from this many letters or digits in a row. Fewer make no trigram, so
/// no index could find them there: they match the start of the name.
pub const SUBSTRING_MIN: usize = 3;

/// Whether `pg_trgm` counts `c` to a word; anything else ends one. Digits of other scripts and
/// combining marks depend on the server's locale, so those it may not count end one here.
fn in_word(c: char) -> bool {
    c.is_alphabetic() || c.is_ascii_digit()
}

/// Whether a search for `text` looks inside names ([`SUBSTRING_MIN`]).
fn look_inside(text: &str) -> bool {
    text.split(|c: char| !in_word(c))
        .any(|word| word.chars().count() >= SUBSTRING_MIN)
}

/// The rule every emote search shares (`search` and its count, `quick`, `trending_top`), so
/// they can't drift: approved, not deleted, public (not private or unlisted), not flagged NSFW
/// (NSFW emotes aren't allowed; an old flag hides the emote until staff clear it, ADR 0020), and
/// not of an account whose deletion is pending (ADR 0019) or that is blocked right now (an ended
/// block lists them again). The emote is `e`.
pub const LISTED_EMOTE: &str = listed_emote!();

/// What to look for. `query` is trimmed and at most 100 characters.
#[derive(Clone, Debug, Default)]
pub struct Query<'a> {
    pub text: &'a str,
    pub animated: Option<bool>,
    pub owner: Option<Uuid>,
    /// Retired: NSFW emotes are never listed ([`LISTED_EMOTE`]), so this changes nothing.
    pub nsfw: bool,
    /// Every listed flag must be set. Duplicates are ignored.
    pub flags: &'a [EmoteFlag],
    /// Every tag must be on the emote (exact, after trim, lowercase and a leading `#` removed).
    /// Empty ones are ignored and only the first 10 count.
    pub tags: &'a [String],
    /// The name must equal `text` (any case) instead of matching it roughly.
    pub exact: bool,
    /// Only for `EmoteSort::Trending`.
    pub window: TrendingWindow,
    pub sort: EmoteSort,
    pub limit: i64,
    /// Ignored when `after` is set.
    pub offset: i64,
    /// Read the page after this position (in [`emote_keys`] order) instead of at `offset`.
    pub after: Option<&'a [Value]>,
    /// Deleted emotes match too (not merged ones), by the same rule otherwise. Only for staff
    /// with `emotes.view_deleted`; the api checks.
    pub include_deleted: bool,
}

/// Matching IDs in rank order, and how many match in all.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hits {
    pub ids: Vec<Uuid>,
    pub total: i64,
    /// `total` stopped counting at `ACCOUNT_TOTAL_CAP` (account search only).
    pub capped: bool,
    /// Where the next page starts; `None` on the last page.
    pub next: Option<Vec<Value>>,
}

/// The keys an emote search is ordered by, for cursor paging: the same order as the numbered
/// pages, written so that every key goes up (numbers and scores negated, flags as `NOT`), which
/// makes "after a position" one row comparison that the keyset indexes read as a range.
pub fn emote_keys(sort: EmoteSort, text_is_empty: bool) -> Vec<Key> {
    let id = Key::asc("e.id", KeyType::Uuid);
    match sort {
        EmoteSort::Relevance if text_is_empty => {
            vec![Key::asc("(-e.popularity)", KeyType::Int), id]
        }
        EmoteSort::Relevance => vec![
            Key::asc("(NOT lower(e.name) = lower($1))", KeyType::Bool),
            Key::asc("(NOT lower(e.name) LIKE $5 || '%')", KeyType::Bool),
            Key::asc("(-similarity(e.name, $1))", KeyType::Real),
            Key::asc("(-e.popularity)", KeyType::Int),
            id,
        ],
        EmoteSort::Top => vec![
            Key::asc("(-e.popularity)", KeyType::Int),
            Key::asc("lower(e.name)", KeyType::Text),
            id,
        ],
        EmoteSort::New => vec![
            Key::desc("e.created_at", KeyType::Time),
            Key::desc("e.id", KeyType::Uuid),
        ],
        EmoteSort::Trending => vec![
            Key::asc("(-tr.net)", KeyType::Int),
            Key::asc("(-e.popularity)", KeyType::Int),
            id,
        ],
    }
}

/// The join a trending read ranks by; empty for the other orders.
fn trending_join(q: &Query<'_>) -> String {
    if matches!(q.sort, EmoteSort::Trending) {
        format!(
            "JOIN ({}) tr ON tr.emote_id = e.id",
            net_adds(q.window.days())
        )
    } else {
        String::new()
    }
}

/// The count of every match for `q` (its page can't always carry it).
fn count_sql(q: &Query<'_>) -> String {
    let filter = search_where(q);
    format!(
        "SELECT count(*) FROM emotes e {}
         WHERE {filter}
           AND $6::bigint IS NOT NULL AND $7::bigint IS NOT NULL",
        trending_join(q)
    )
}

/// `accounts` counts matches up to this many; more are reported as this, `capped`.
pub const ACCOUNT_TOTAL_CAP: i64 = 1000;
/// Shorter queries (in characters, after trimming) match nobody: one letter is every account.
pub const ACCOUNT_QUERY_MIN: usize = 2;

#[allow(async_fn_in_trait)]
pub trait EmoteSearch {
    async fn search(&self, query: &Query<'_>) -> DbResult<Hits>;
}

/// The Postgres implementation.
pub struct PgSearch {
    pub pool: PgPool,
}

/// `%` and `_` mean something in `LIKE`; a search for them means the characters.
pub(crate) fn like_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if matches!(c, '%' | '_' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// Most tags `search` looks at.
pub const TAGS_MAX: usize = 10;
/// A tag's length at most, in characters (as uploads take them).
pub const TAG_LEN_MAX: usize = 32;

/// The tags as stored: trimmed, lowercase, no leading `#`, no empties or repeats, the first 10.
/// None when one can never be on an emote (they are 1 to 32 letters, digits, `-` or `_`).
pub fn clean_tags(tags: &[String]) -> Option<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    for raw in tags {
        let tag = cyex_tv_shared::text::normalize_tag(raw);
        let tag = tag.trim_start_matches('#');
        if tag.is_empty() || out.iter().any(|t| t == tag) {
            continue;
        }
        if out.len() == TAGS_MAX {
            break;
        }
        out.push(tag.to_owned());
    }
    // The same rule uploads and edits store tags by (1 to 32 letters, digits, `-` or `_`), so
    // every stored tag can be searched for.
    let valid = |t: &String| {
        t.chars().count() <= TAG_LEN_MAX && t.chars().all(cyex_tv_shared::text::is_tag_char)
    };
    out.iter().all(valid).then_some(out)
}

/// Net channel adds per emote in the last `days`, only those above zero.
fn net_adds(days: i32) -> String {
    format!(
        "SELECT emote_id, sum(adds - removes)::bigint AS net
         FROM emote_channel_adds
         WHERE hour > now() - make_interval(days => {days})
         GROUP BY emote_id
         HAVING sum(adds - removes) > 0"
    )
}

/// The filters every emote search applies. `$1` text, `$2` animated, `$3` owner, `$4` nsfw
/// (retired), `$5` the lowercase LIKE pattern, `$8` zero-width, `$9` wide, `$10` NSFW only
/// (retired: finds nothing, since NSFW emotes are never listed), `$11` tags,
/// `$12` exact, `$13` approved for personal use (ADR 0039). Each costly check comes after a cheap test that skips it when it isn't asked
/// for (Postgres stops an `OR` at the first true), and the name match finds its candidates
/// through the name, word and tag indexes instead of testing every emote.
#[doc(hidden)]
pub const SEARCH_WHERE: &str = concat!(
    listed_emote!(),
    "
           AND ($2::boolean IS NULL OR e.animated = $2)
           AND ($3::uuid IS NULL OR e.owner_account_id = $3)
           AND ($4 OR NOT $4)
           AND NOT $10
           AND (NOT $8 OR e.zero_width)
           AND (NOT $13 OR e.personal_review = 'approved')
           AND (NOT $9 OR EXISTS (SELECT 1 FROM files f
                                  WHERE f.id = e.file_id AND f.width * 4 >= f.height * 7))
           AND (cardinality($11::text[]) = 0
                OR (SELECT count(*) FROM emote_tags t
                    WHERE t.emote_id = e.id AND t.tag = ANY($11::text[])) = cardinality($11::text[]))
           AND ($1 = ''
                OR ($12 AND lower(e.name) = lower($1))
                OR (NOT $12
                    AND e.id IN (",
    rough_matches!(),
    ")))"
);

/// [`SEARCH_WHERE`], or with deleted (not merged) emotes let in, or, for one uploader's emotes
/// (their profile), with the unlisted ones; a text that doesn't [`look_inside`] matches the start
/// of a name. The default statement is the constant itself, so its plans don't change.
fn search_where(q: &Query<'_>) -> String {
    let mut filter = if q.include_deleted {
        with_deleted(SEARCH_WHERE)
    } else {
        SEARCH_WHERE.to_owned()
    };
    let text: String = q.text.trim().chars().take(100).collect();
    if !text.is_empty() && !look_inside(&text) {
        filter = filter.replacen(rough_matches!(), START_MATCHES, 1);
    }
    if q.owner.is_some() {
        with_unlisted(&filter)
    } else {
        filter
    }
}

/// `filter` (built on [`LISTED_EMOTE`]) with unlisted emotes let in, those waiting for review
/// included once their files are ready (ADR 0092). Private, rejected and taken-down ones stay out.
fn with_unlisted(filter: &str) -> String {
    filter
        .replacen(
            "e.state = 'approved'",
            "(e.state = 'approved' OR (e.state = 'pending' AND NOT EXISTS (
                SELECT 1 FROM files pf WHERE pf.id = e.file_id AND pf.variants = '[]'::jsonb)))",
            1,
        )
        .replacen("AND NOT e.unlisted", "", 1)
}

/// `filter` (built on [`LISTED_EMOTE`]) with its "not deleted" test widened to "not merged".
fn with_deleted(filter: &str) -> String {
    filter.replacen(
        "e.deleted_at IS NULL",
        "(e.deleted_at IS NULL OR e.merged_into IS NULL)",
        1,
    )
}

/// Binds `$1` to `$13` of [`SEARCH_WHERE`] and the page statements, in order.
macro_rules! bind_search {
    ($query:expr, $text:expr, $pattern:expr, $tags:expr, $q:expr) => {
        $query
            .bind($text)
            .bind($q.animated)
            .bind($q.owner)
            .bind($q.nsfw)
            .bind($pattern)
            .bind($q.limit)
            .bind($q.offset)
            .bind($q.flags.contains(&EmoteFlag::ZeroWidth))
            .bind($q.flags.contains(&EmoteFlag::Wide))
            .bind($q.flags.contains(&EmoteFlag::Nsfw))
            .bind($tags)
            .bind($q.exact)
            .bind($q.flags.contains(&EmoteFlag::PersonalUse))
    };
}

/// The statement that reads one page of ids (and, for trending, the total).
fn page_sql(q: &Query<'_>, text_is_empty: bool) -> String {
    let keys = emote_keys(q.sort, text_is_empty);
    let filter = search_where(q);
    let cols = keyset::columns(&keys);
    if q.after.is_some() {
        // After a position: the rows past it in key order, one more than a page to know whether
        // another follows. The total is counted apart.
        return format!(
            "SELECT e.id{cols}
             FROM emotes e
             {}
             WHERE {filter}
               AND $7::bigint IS NOT NULL
               AND {}
             ORDER BY {}
             LIMIT $6 + 1",
            trending_join(q),
            keyset::after(&keys, 14),
            keyset::order(&keys)
        );
    }
    // The order and the join are fixed strings, never user text. Without text, the relevance
    // order is popularity then ID (the text terms are the same for every row), which an index
    // reads in order.
    let order = match q.sort {
        EmoteSort::Relevance if text_is_empty => "e.popularity DESC, e.id",
        EmoteSort::Relevance => {
            "($1 <> '' AND lower(e.name) = lower($1)) DESC,
                  ($1 <> '' AND lower(e.name) LIKE $5 || '%') DESC,
                  CASE WHEN $1 = '' THEN 0 ELSE similarity(e.name, $1) END DESC,
                  e.popularity DESC,
                  e.id"
        }
        EmoteSort::Top => "e.popularity DESC, lower(e.name), e.id",
        EmoteSort::New => "e.created_at DESC, e.id DESC",
        EmoteSort::Trending => "tr.net DESC, e.popularity DESC, e.id",
    };
    // Trending ranks every emote with adds anyway, so it counts in the same pass. The other
    // orders read just the page (in index order where there is no text) and count apart.
    let (join, total_col) = if matches!(q.sort, EmoteSort::Trending) {
        (
            format!(
                "JOIN ({}) tr ON tr.emote_id = e.id",
                net_adds(q.window.days())
            ),
            "count(*) OVER ()",
        )
    } else {
        (String::new(), "0::bigint")
    };
    format!(
        "SELECT e.id, {total_col} AS total{cols}
         FROM emotes e
         {join}
         WHERE {filter}
         ORDER BY {order}
         LIMIT $6 OFFSET $7"
    )
}

/// Postgres' plan (`EXPLAIN (COSTS OFF)`, as text) for the page statement [`search`] runs for
/// `q`, with `q`'s own values bound. Public so the scale test can check, from the plan, that a
/// page isn't a whole-table read.
#[doc(hidden)]
pub async fn explain_page(conn: &mut PgConnection, q: &Query<'_>) -> DbResult<String> {
    let Some(tags) = clean_tags(q.tags) else {
        return Ok(String::new());
    };
    let text: String = q.text.trim().chars().take(100).collect();
    let pattern = like_escape(&text.to_lowercase());
    let sql = format!("EXPLAIN (COSTS OFF) {}", page_sql(q, text.is_empty()));
    let query = bind_search!(sqlx::query(&sql), &text, &pattern, &tags, q);
    let rows = keyset::bind(query, q.after.unwrap_or_default())
        .fetch_all(conn)
        .await?;
    let lines: Vec<String> = rows
        .iter()
        .map(|r| sqlx::Row::try_get::<String, _>(r, 0))
        .collect::<Result<_, _>>()?;
    Ok(lines.join(
        "
",
    ))
}

pub async fn search(conn: &mut PgConnection, q: &Query<'_>) -> DbResult<Hits> {
    Ok(search_with_total(conn, q, None).await?.0)
}

/// [`search`], for a caller that may already hold the total of every match (`known_total`, from
/// an earlier call with the same text and filters): the count is then not run again. Also
/// returns the total when this call counted it, for the caller to keep; `None` when it came
/// with the page, from the page's length, or from `known_total`. A trending search counts in
/// its page read, so `known_total` changes nothing there.
pub async fn search_with_total(
    conn: &mut PgConnection,
    q: &Query<'_>,
    known_total: Option<i64>,
) -> DbResult<(Hits, Option<i64>)> {
    let Some(tags) = clean_tags(q.tags) else {
        return Ok((
            Hits {
                ids: Vec::new(),
                total: 0,
                capped: false,
                next: None,
            },
            None,
        ));
    };
    let text: String = q.text.trim().chars().take(100).collect();
    let pattern = like_escape(&text.to_lowercase());
    let trending = matches!(q.sort, EmoteSort::Trending);
    let keys = emote_keys(q.sort, text.is_empty());
    let sql = page_sql(q, text.is_empty());
    if let Some(after) = q.after {
        if !keyset::fits(&keys, after) {
            return Err(crate::error::DbError::NotFound);
        }
        let query = bind_search!(sqlx::query(&sql), &text, &pattern, &tags, q);
        let rows = keyset::bind(query, after).fetch_all(&mut *conn).await?;
        let page = keyset::split(keyset::decode::<(Uuid,)>(&rows, &keys)?, q.limit);
        let (total, counted) = match known_total.filter(|_| !trending) {
            Some(total) => (total, None),
            None => {
                let total: i64 =
                    bind_search!(sqlx::query_scalar(&count_sql(q)), &text, &pattern, &tags, q)
                        .fetch_one(&mut *conn)
                        .await?;
                (total, Some(total))
            }
        };
        return Ok((
            Hits {
                ids: page.rows.into_iter().map(|(id,)| id).collect(),
                total,
                capped: false,
                next: page.next,
            },
            counted,
        ));
    }
    let rows = bind_search!(sqlx::query(&sql), &text, &pattern, &tags, q)
        .fetch_all(&mut *conn)
        .await?;
    let rows = keyset::decode::<(Uuid, i64)>(&rows, &keys)?;
    let ids: Vec<Uuid> = rows.iter().map(|((id, _), _)| *id).collect();
    // A page past the last one has no rows and, as before, a total of 0. A short page is the
    // last one, so its total needs no count.
    let mut counted = None;
    let total = if trending || ids.is_empty() {
        rows.first().map_or(0, |((_, t), _)| *t)
    } else if (ids.len() as i64) < q.limit {
        q.offset + ids.len() as i64
    } else if let Some(total) = known_total {
        // A full page is more than a kept total may know of: never let it end the paging early.
        known_total_for_full_page(total, q.offset, ids.len())
    } else {
        let total: i64 = bind_search!(sqlx::query_scalar(&count_sql(q)), &text, &pattern, &tags, q)
            .fetch_one(&mut *conn)
            .await?;
        counted = Some(total);
        total
    };
    let more = q.offset + (ids.len() as i64) < total;
    Ok((
        Hits {
            ids,
            total,
            capped: false,
            next: keyset::finish(rows, more).next,
        },
        counted,
    ))
}

/// The total to report for a full page when it comes from a kept (possibly stale) count: at least
/// one more than the page reaches, so `more` stays true and a new page can be asked for.
fn known_total_for_full_page(known: i64, offset: i64, page_len: usize) -> i64 {
    known.max(offset + page_len as i64 + 1)
}

/// The header search: up to `limit` emote IDs for `text` (trimmed, at most 100 characters; empty
/// finds nothing), best first. Same visibility as [`search`] (approved, listed, not deleted, no
/// NSFW). Tiers: exact name, same ignoring case, name prefix, word or initials prefix
/// (`PepePoint` is found by `point` and `pp`; a text without a letter or digit starts no word), and
/// from [`SUBSTRING_MIN`] letters or digits in a row substring, then similar names.
/// Within a tier: most used, shorter name, name, ID; similar names by similarity first.
pub async fn quick(conn: &mut PgConnection, text: &str, limit: i64) -> DbResult<Vec<Uuid>> {
    quick_with(conn, text, limit, false).await
}

/// [`quick`], with deleted (not merged) emotes let in when `include_deleted` (staff with
/// `emotes.view_deleted`; the api checks).
pub async fn quick_with(
    conn: &mut PgConnection,
    text: &str,
    limit: i64,
    include_deleted: bool,
) -> DbResult<Vec<Uuid>> {
    let listed = if include_deleted {
        with_deleted(LISTED_EMOTE)
    } else {
        LISTED_EMOTE.to_owned()
    };
    let text: String = text.trim().chars().take(100).collect();
    if text.is_empty() {
        return Ok(Vec::new());
    }
    let lower = text.to_lowercase();
    let pattern = like_escape(&lower);
    let anywhere = if look_inside(&text) {
        "e.name ILIKE '%' || $3 || '%' OR e.name % $1"
    } else {
        "lower(e.name) LIKE $3 || '%'"
    };
    // The start of a word makes a trigram from its first letter or digit; without one, no index
    // could find it.
    let words = if text.chars().any(in_word) {
        "OR (' ' || e.name_words) LIKE '% ' || $3 || '%'"
    } else {
        ""
    };
    let rows: Vec<(Uuid,)> = sqlx::query_as(&format!(
        "SELECT id FROM (
             SELECT e.id, e.name, e.popularity,
                    CASE WHEN e.name = $1 THEN 1
                         WHEN lower(e.name) = $2 THEN 2
                         WHEN e.name ILIKE $3 || '%' THEN 3
                         WHEN (' ' || e.name_words) LIKE '% ' || $3 || '%'
                              OR e.name_initials LIKE $3 || '%' THEN 4
                         WHEN e.name ILIKE '%' || $3 || '%' THEN 5
                         ELSE 6 END AS tier,
                    similarity(e.name, $1) AS sim
             FROM emotes e
             WHERE {listed}
               AND ({anywhere}
                    {words}
                    OR e.name_initials LIKE $3 || '%')
         ) r
         ORDER BY tier,
                  CASE WHEN tier = 6 THEN sim END DESC NULLS LAST,
                  popularity DESC,
                  CASE WHEN tier < 6 THEN char_length(name) END,
                  CASE WHEN tier < 6 THEN lower(name) END,
                  id
         LIMIT $4"
    ))
    .bind(&text)
    .bind(&lower)
    .bind(&pattern)
    .bind(limit)
    .fetch_all(conn)
    .await?;
    Ok(rows.into_iter().map(|(id,)| id).collect())
}

/// The keys `accounts` ranks by, for cursor paging: tier, then similarity (both best first),
/// then account ID.
pub fn account_keys() -> Vec<Key> {
    vec![
        Key::asc("(-r.tier)", KeyType::Int),
        Key::asc("(-r.score)", KeyType::Real),
        Key::asc("r.account_id", KeyType::Uuid),
    ]
}

/// Live accounts (not deleted, not blocked) whose Twitch or Kick login or display name matches
/// `text` (lowercase, trimmed, at most 64 characters, at least `ACCOUNT_QUERY_MIN`), in rank order,
/// and how many match (counted up to `ACCOUNT_TOTAL_CAP`). Under [`SUBSTRING_MIN`] letters or digits
/// in a row only what a login or name starts with matches.
/// Ranking: exact login, then login prefix, then display name prefix, then similarity.
pub async fn accounts(
    conn: &mut PgConnection,
    text: &str,
    limit: i64,
    offset: i64,
) -> DbResult<Hits> {
    accounts_page(conn, text, limit, offset, None).await
}

/// `accounts`, from `offset` or, when `after` is set, after that position ([`account_keys`]).
pub async fn accounts_page(
    conn: &mut PgConnection,
    text: &str,
    limit: i64,
    offset: i64,
    after: Option<&[Value]>,
) -> DbResult<Hits> {
    if after.is_some_and(|a| !keyset::fits(&account_keys(), a)) {
        return Err(crate::error::DbError::NotFound);
    }
    let hits = accounts_window(conn, text, limit, offset, after).await?;
    // A page past the last one has no rows to carry the count; ask for the first row instead.
    if hits.ids.is_empty() && (offset > 0 || after.is_some()) {
        let first = accounts_window(conn, text, 1, 0, None).await?;
        return Ok(Hits {
            ids: Vec::new(),
            next: None,
            ..first
        });
    }
    Ok(hits)
}

async fn accounts_window(
    conn: &mut PgConnection,
    text: &str,
    limit: i64,
    offset: i64,
    after: Option<&[Value]>,
) -> DbResult<Hits> {
    let text: String = text.trim().to_lowercase().chars().take(64).collect();
    if text.chars().count() < ACCOUNT_QUERY_MIN {
        return Ok(Hits {
            ids: Vec::new(),
            total: 0,
            capped: false,
            next: None,
        });
    }
    let pattern = like_escape(&text);
    let keys = account_keys();
    let (position, fetch) = match after {
        Some(_) => (keyset::after(&keys, 6), limit + 1),
        None => ("TRUE".to_owned(), limit),
    };
    let matches = if look_inside(&text) {
        "lower(i.login) LIKE '%' || $2 || '%'
                    OR lower(i.display_name) LIKE '%' || $2 || '%'
                    OR lower(i.login) % $1
                    OR lower(i.display_name) % $1"
    } else {
        "lower(i.login) LIKE $2 || '%' OR lower(i.display_name) LIKE $2 || '%'"
    };
    let sql = format!(
        "WITH hits AS (
             SELECT i.account_id,
                    max(CASE WHEN lower(i.login) = $1 THEN 3
                             WHEN lower(i.login) LIKE $2 || '%' THEN 2
                             WHEN lower(i.display_name) LIKE $2 || '%' THEN 1
                             ELSE 0 END) AS tier,
                    max(greatest(similarity(lower(i.login), $1),
                                 similarity(lower(i.display_name), $1))) AS score
             FROM identities i
             JOIN accounts a ON a.id = i.account_id
                            AND a.deleted_at IS NULL AND (a.blocked_at IS NULL OR a.blocked_until <= now())
             WHERE i.platform <> 'discord'
               AND ({matches})
             GROUP BY i.account_id
         )
         , ranked AS (
             SELECT account_id, tier, score FROM hits
             ORDER BY tier DESC, score DESC, account_id
             LIMIT $5
         )
         , counted AS (
             SELECT account_id, tier, score, count(*) OVER () AS total FROM ranked
         )
         SELECT r.account_id, r.total{}
         FROM counted r
         WHERE {position}
         ORDER BY r.tier DESC, r.score DESC, r.account_id
         LIMIT $3 OFFSET $4",
        keyset::columns(&keys)
    );
    let query = sqlx::query(&sql)
        .bind(&text)
        .bind(&pattern)
        .bind(fetch)
        .bind(if after.is_some() { 0 } else { offset })
        .bind(ACCOUNT_TOTAL_CAP + 1);
    let rows = keyset::bind(query, after.unwrap_or_default())
        .fetch_all(conn)
        .await?;
    let rows = keyset::decode::<(Uuid, i64)>(&rows, &keys)?;
    let counted = rows.first().map_or(0, |((_, t), _)| *t);
    let total = counted.min(ACCOUNT_TOTAL_CAP);
    let page = if after.is_some() {
        keyset::split(rows, limit)
    } else {
        let more = offset + (rows.len() as i64) < total;
        keyset::finish(rows, more)
    };
    Ok(Hits {
        ids: page.rows.into_iter().map(|(id, _)| id).collect(),
        total,
        capped: counted > ACCOUNT_TOTAL_CAP,
        next: page.next,
    })
}

impl EmoteSearch for PgSearch {
    async fn search(&self, query: &Query<'_>) -> DbResult<Hits> {
        let mut conn = self.pool.acquire().await?;
        search(&mut conn, query).await
    }
}

/// Recomputes `popularity`: live, unblocked accounts with a channel whose active set holds the
/// emote. An account on both Twitch and Kick counts once. Returns rows changed.
/// The used set is computed once; emotes in it change when the count differs, and the others
/// drop to zero when they were above it.
pub async fn refresh_popularity(conn: &mut PgConnection) -> DbResult<u64> {
    let changed: i64 = sqlx::query_scalar(
        "WITH used AS (
             SELECT m.emote_id, count(DISTINCT c.account_id)::integer AS n
             FROM channels c
             JOIN accounts a ON a.id = c.account_id AND a.deleted_at IS NULL
                            AND (a.blocked_at IS NULL OR a.blocked_until <= now())
             JOIN emote_set_members m ON m.set_id = c.active_set_id
             GROUP BY m.emote_id
         ), raised AS (
             UPDATE emotes e SET popularity = u.n
             FROM used u
             WHERE e.id = u.emote_id AND e.popularity <> u.n
             RETURNING 1
         ), zeroed AS (
             UPDATE emotes e SET popularity = 0
             WHERE e.popularity > 0
               AND NOT EXISTS (SELECT 1 FROM used u WHERE u.emote_id = e.id)
             RETURNING 1
         )
         SELECT (SELECT count(*) FROM raised) + (SELECT count(*) FROM zeroed)",
    )
    .fetch_one(conn)
    .await?;
    Ok(u64::try_from(changed).unwrap_or(0))
}

/// An emote coming into or leaving a set, from the outbox ([`rollup_channel_adds`]).
#[derive(FromRow)]
struct SlotEvent {
    set_id: Option<Uuid>,
    emote: Option<String>,
    added: bool,
    all_slots: bool,
    topics: Vec<String>,
    hour: DateTime<Utc>,
}

/// Adds the hourly buckets of `emote_channel_adds` up from the events outbox: how many distinct
/// channels added and removed each emote in each hour. An account on both Twitch and Kick counts
/// once; a channel no longer connected counts as itself. Buckets older than the redone hours stay
/// as they are, so ones written by channel rather than by account are not recounted. A set can hold an emote under several names
/// (ADR 0071): only the first slot in and the last one out count. It redoes the hour of the newest
/// bucket onwards (the whole outbox when the table is empty), so it can run any time and twice
/// gives the same table. Run it before the outbox is pruned. Returns the buckets written.
pub async fn rollup_channel_adds(conn: &mut PgConnection) -> DbResult<u64> {
    let mut tx = conn.begin().await?;
    // Never earlier than the outbox still reaches, or a bucket would be redone from half its events.
    let since: DateTime<Utc> = sqlx::query_scalar(
        "SELECT CASE WHEN max(hour) IS NULL THEN date_trunc('hour', now() - interval '48 hours')
                     ELSE greatest(max(hour), date_trunc('hour', now()) - interval '47 hours')
                END
         FROM emote_channel_adds",
    )
    .fetch_one(&mut *tx)
    .await?;
    // Newest first. An event names its emote by the Snowflake (`outbox::publish`), an old one by
    // the ULID; one without a name in the set is about every slot of the emote there.
    let rows: Vec<SlotEvent> = sqlx::query_as(
        "SELECT o.set_id, o.payload->>'emote_id' AS emote, o.type = 'set.emote_added' AS added,
                o.payload->>'name' IS NULL AS all_slots, o.topics,
                date_trunc('hour', o.created_at) AS hour
         FROM events_outbox o
         WHERE o.type IN ('set.emote_added', 'set.emote_removed')
           AND o.created_at >= $1
         ORDER BY o.id DESC",
    )
    .bind(since)
    .fetch_all(&mut *tx)
    .await?;
    let named = |row: &SlotEvent| row.emote.as_deref().and_then(crate::public_ids::parse);
    let mut publics: Vec<i64> = rows.iter().filter_map(named).collect();
    publics.sort_unstable();
    publics.dedup();
    let resolved = crate::public_ids::resolve(&mut tx, &publics).await?;
    let emote_of = |row: &SlotEvent| match named(row) {
        Some(public) => resolved.get(&public).copied(),
        None => row.emote.as_deref().and_then(ids::from_text),
    };
    let (held_sets, held_emotes): (Vec<Uuid>, Vec<Uuid>) = rows
        .iter()
        .filter_map(|r| Some((r.set_id?, emote_of(r)?)))
        .collect::<HashSet<_>>()
        .into_iter()
        .unzip();
    let held: Vec<(Uuid, Uuid, i64)> = sqlx::query_as(
        "SELECT m.set_id, m.emote_id, count(*)
         FROM emote_set_members m
         JOIN unnest($1::uuid[], $2::uuid[]) AS h(set_id, emote_id)
           ON m.set_id = h.set_id AND m.emote_id = h.emote_id
         GROUP BY m.set_id, m.emote_id",
    )
    .bind(&held_sets)
    .bind(&held_emotes)
    .fetch_all(&mut *tx)
    .await?;
    // How many slots each set had after the event at hand, going back from what it holds now.
    let mut slots: HashMap<(Uuid, Uuid), i64> =
        held.into_iter().map(|(s, e, n)| ((s, e), n)).collect();
    let mut buckets: HashMap<(Uuid, DateTime<Utc>), [HashSet<&str>; 2]> = HashMap::new();
    for row in &rows {
        let Some(id) = emote_of(row) else {
            continue;
        };
        if let Some(set) = row.set_id {
            let after = slots.entry((set, id)).or_default();
            let before = match (row.added, row.all_slots) {
                (true, _) => (*after - 1).max(0),
                (false, true) => 1,
                (false, false) => *after + 1,
            };
            let counts = if row.added { before == 0 } else { *after == 0 };
            *after = before;
            if !counts {
                continue;
            }
        }
        buckets.entry((id, row.hour)).or_default()[usize::from(!row.added)].extend(
            row.topics
                .iter()
                .map(String::as_str)
                .filter(|t| t.starts_with("channel:")),
        );
    }
    // Whose each channel topic is, in one query.
    let topics: Vec<&str> = buckets
        .values()
        .flatten()
        .flatten()
        .copied()
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let accounts: HashMap<String, Uuid> = sqlx::query_as::<_, (String, Uuid)>(
        "SELECT t.topic, c.account_id
         FROM unnest($1::text[]) AS t(topic)
         JOIN channels c ON c.platform = split_part(t.topic, ':', 2)
                        AND c.platform_channel_id = split_part(t.topic, ':', 3)",
    )
    .bind(&topics[..])
    .fetch_all(&mut *tx)
    .await?
    .into_iter()
    .collect();
    let distinct = |topics: &HashSet<&str>| {
        let who: HashSet<Result<Uuid, &str>> = topics
            .iter()
            .map(|t| accounts.get(*t).copied().ok_or(*t))
            .collect();
        i32::try_from(who.len()).unwrap_or(i32::MAX)
    };
    let (mut emote_ids, mut hours, mut adds, mut removes) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for ((id, hour), [a, r]) in &buckets {
        if a.is_empty() && r.is_empty() {
            continue;
        }
        emote_ids.push(*id);
        hours.push(*hour);
        adds.push(distinct(a));
        removes.push(distinct(r));
    }
    sqlx::query("DELETE FROM emote_channel_adds WHERE hour >= $1")
        .bind(since)
        .execute(&mut *tx)
        .await?;
    let done = sqlx::query(
        "INSERT INTO emote_channel_adds (emote_id, hour, adds, removes)
         SELECT u.emote_id, u.hour, u.adds, u.removes
         FROM unnest($1::uuid[], $2::timestamptz[], $3::int[], $4::int[])
              AS u(emote_id, hour, adds, removes)
         JOIN emotes e ON e.id = u.emote_id",
    )
    .bind(&emote_ids)
    .bind(&hours)
    .bind(&adds)
    .bind(&removes)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(done.rows_affected())
}

/// The first `top` emotes of `TRENDING` over the last `window_days`, each with its net channel
/// adds. Approved, public (not private or unlisted), not deleted emotes with net adds above zero,
/// in the order of the `TRENDING` sort.
pub async fn trending_top(
    conn: &mut PgConnection,
    window_days: i32,
    top: i64,
) -> DbResult<Vec<(Uuid, i64)>> {
    let net = net_adds(window_days);
    Ok(sqlx::query_as(&format!(
        "SELECT e.id, tr.net
         FROM emotes e
         JOIN ({net}) tr ON tr.emote_id = e.id
         WHERE {LISTED_EMOTE}
         ORDER BY tr.net DESC, e.popularity DESC, e.id
         LIMIT $1"
    ))
    .bind(top)
    .fetch_all(conn)
    .await?)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_full_page_with_a_stale_total_still_has_more() {
        // Kept total 40, page 2 of 20 is full: the real count has grown, so there is a page 3.
        assert!(40 < known_total_for_full_page(40, 20, 20));
        // A total ahead of the page is kept as it is.
        assert_eq!(known_total_for_full_page(100, 20, 20), 100);
    }

    use super::*;

    fn tags(list: &[&str]) -> Vec<String> {
        list.iter().map(|t| (*t).to_owned()).collect()
    }

    #[test]
    fn tags_are_cleaned_and_bad_ones_match_nothing() {
        assert_eq!(
            clean_tags(&tags(&[" #Pog ", "pog", "", "#", "a_1"])),
            Some(tags(&["pog", "a_1"]))
        );
        assert_eq!(clean_tags(&tags(&["a b"])), None);
        assert_eq!(clean_tags(&tags(&["a!"])), None);
        assert_eq!(clean_tags(&["a".repeat(33)]), None);
        // Every tag an upload may carry can be searched for: dashes, non-Latin letters, 32 long.
        assert_eq!(
            clean_tags(&tags(&["Pepe-the-frog", "猫ダンス", &"a".repeat(32)])),
            Some(tags(&["pepe-the-frog", "猫ダンス", &"a".repeat(32)]))
        );
        assert_eq!(clean_tags(&[]), Some(Vec::new()));
        let many: Vec<String> = (0..15).map(|i| format!("t{i}")).collect();
        assert_eq!(clean_tags(&many).map(|t| t.len()), Some(TAGS_MAX));
    }

    #[test]
    fn only_texts_with_three_letters_in_a_row_look_inside_names() {
        for (text, inside) in [
            ("a", false),
            (" ab ", false),
            ("abc", true),
            ("猫ダ", false),
            ("猫ダン", true),
            ("123", true),
            ("a b c", false),
            ("o_o", false),
            ("ab_cd", false),
            ("a_bcd", true),
            (":)", false),
            ("----", false),
            ("😀😀😀", false),
            ("😀abc", true),
        ] {
            let q = Query {
                text,
                ..Query::default()
            };
            for sql in [page_sql(&q, false), count_sql(&q)] {
                assert_eq!(sql.contains("'%' || $5"), inside, "{text}");
                assert_eq!(sql.contains(START_MATCHES), !inside, "{text}");
            }
        }
    }

    #[test]
    fn like_patterns_are_escaped() {
        assert_eq!(like_escape("50%_off"), "50\\%\\_off");
        assert_eq!(like_escape("a\\b"), "a\\\\b");
        assert_eq!(like_escape("pog"), "pog");
    }
}
