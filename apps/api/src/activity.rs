//! The public account activity feed (ADR 0016), like 7TV's profile "Activity" tab. Built from
//! `audit_log` rows that the owner's own changes and their account editors' changes write with
//! the account as their subject; the SQL side is `audit::activity_rows_where`.
//!
//! What never shows: moderation actions, reasons, staff-only changes, pending, private, unlisted
//! (ADR 0020), rejected and taken-down emotes, deleted sets, and anything about a blocked, deleted or unknown account
//! (an empty list). A line about an emote that isn't public (yet) is left out; it appears once
//! the emote is approved. Only listed sets show (ADR 0017): an unlisted set's ID is its secret and
//! a private set is nobody else's business, so lines about them are left out, whatever their
//! visibility was when the line was written.

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Utc};
use cyex_tv_auth::Caller;
use cyex_tv_db::cosmetics as cosmetics_db;
use cyex_tv_db::reads::{self, EmoteRow};
use cyex_tv_db::sets::Set;
use cyex_tv_db::{accounts, audit, channels, emotes as emotes_db, ids, sets};
use cyex_tv_shared::error::ApiResult;
use cyex_tv_shared::model::{
    AccountSummary, ActivityCosmeticChange, ActivityEmote, ActivityEntry, ActivityFilter,
    ActivityGroup, ActivityKind, ActivityPage, ActivitySet, SetVisibility,
};
use cyex_tv_shared::permissions;
use serde_json::Value;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::catalog::{conn, db_error, holds, parse_id, public_emote};
use crate::cosmetics::fonts;
use crate::errors::bad;
use crate::state::AppState;
use crate::views;

/// Candidate rows read per round. Rows can be dropped after the SQL filter (what it can't tell:
/// deleted sets, emotes that aren't public), and the filter looks at a bounded number of rows
/// (`audit::ACTIVITY_CANDIDATES`), so a page may take a few rounds. A page that runs out
/// of rounds comes back short with a `next` cursor to carry on from.
const BATCH: i64 = 100;
const ROUNDS: usize = 4;
/// How far back an account's feed reaches for everyone but its owner and staff: the newest 100
/// lines, all time (owner rule, 2026/11/22). Paging stops at the 100th line.
pub const PUBLIC_LINES: usize = 100;
/// Rounds the search for the 100th line reads at most; a feed that drops more rows than that
/// ends where the search stopped.
const WINDOW_ROUNDS: usize = 20;

/// Everything the rows of one round refer to.
struct Lookup {
    sets: HashMap<Uuid, Set>,
    channels: HashMap<Uuid, channels::Channel>,
    emotes: HashMap<Uuid, ActivityEmote>,
    badges: HashMap<Uuid, String>,
    paints: HashMap<Uuid, String>,
    people: HashMap<Uuid, AccountSummary>,
    /// The account editor who uploaded an emote for its owner (ADR 0014), when one did.
    uploaders: HashMap<Uuid, Uuid>,
    /// Owners of the named sets whose deletion is pending (ADR 0019): their sets go unnamed.
    leaving_set_owners: HashSet<Uuid>,
}

fn activity_set(s: &Set) -> ActivitySet {
    ActivitySet {
        id: ids::to_text(s.id),
        name: s.name.clone(),
    }
}

fn text(v: &Option<Value>, key: &str) -> Option<String> {
    v.as_ref()?.get(key)?.as_str().map(str::to_owned)
}

fn id_of(v: &Option<Value>, key: &str) -> Option<Uuid> {
    text(v, key).and_then(|t| ids::from_text(&t))
}

/// Every ID the rows mention, by kind.
#[derive(Default)]
struct Refs {
    sets: HashSet<Uuid>,
    channels: HashSet<Uuid>,
    emotes: HashSet<Uuid>,
    badges: HashSet<Uuid>,
    paints: HashSet<Uuid>,
    people: HashSet<Uuid>,
}

fn refs(rows: &[audit::Entry]) -> Refs {
    let mut r = Refs::default();
    for e in rows {
        r.people.extend(e.actor_account_id);
        let target = ids::from_text(&e.target_id);
        match e.action.as_str() {
            "set.created" | "set.renamed" => r.sets.extend(target),
            "set.emote_added" | "set.emote_removed" | "set.emote_updated" => {
                r.sets.extend(target);
                for side in [&e.before_json, &e.after_json] {
                    r.emotes.extend(id_of(side, "emote_id"));
                }
            }
            "channel.settings_changed" => {
                r.channels.extend(target);
                for side in [&e.before_json, &e.after_json] {
                    r.sets.extend(id_of(side, "active_set_id"));
                }
            }
            "cosmetics.selected" => {
                for side in [&e.before_json, &e.after_json] {
                    r.badges.extend(id_of(side, "badge_id"));
                    r.paints.extend(id_of(side, "paint_id"));
                }
            }
            "emote.approved" => r.emotes.extend(target),
            "account.editor_added" => r.people.extend(id_of(&e.after_json, "editor_id")),
            "account.editor_removed" => r.people.extend(id_of(&e.before_json, "editor_id")),
            _ => {}
        }
    }
    r
}

/// The feed-line gate for a named emote: open (ADR 0092), not private, and not unlisted unless it is the
/// one whose own feed this is (`viewed`). The unlisted counterpart of `public_emote`, which lets
/// unlisted emotes through.
fn listed_or_viewed(e: &EmoteRow, viewed: Option<Uuid>) -> bool {
    e.state.open(e.private) && !e.private && (!e.unlisted || viewed == Some(e.id))
}

fn list(set: &HashSet<Uuid>) -> Vec<Uuid> {
    set.iter().copied().collect()
}

/// Everything the lines name, as anyone may see it. `viewed` is the emote whose own feed this is:
/// it shows even when unlisted (its page is open to anyone with the link).
async fn lookup(
    conn: &mut PgConnection,
    rows: &[audit::Entry],
    owners: &[Uuid],
    viewed: Option<Uuid>,
    cdn_url: &str,
) -> ApiResult<Lookup> {
    let mut r = refs(rows);
    // An approval shows the owner as its actor, or the editor who uploaded it for them.
    r.people.extend(owners.iter().copied());
    let uploaders = emotes_db::uploaders(conn, &list(&r.emotes))
        .await
        .map_err(db_error)?;
    r.people.extend(uploaders.values().copied());
    let sets: HashMap<Uuid, Set> = sets::get_many(conn, &list(&r.sets))
        .await
        .map_err(db_error)?
        .into_iter()
        .map(|s| (s.id, s))
        .collect();
    let set_owners: Vec<Uuid> = sets.values().filter_map(|s| s.owner_account_id).collect();
    let leaving_set_owners: HashSet<Uuid> = accounts::deleted_among(conn, &set_owners)
        .await
        .map_err(db_error)?
        .into_iter()
        .collect();
    let channels = channels::get_many(conn, &list(&r.channels))
        .await
        .map_err(db_error)?
        .into_iter()
        .map(|c| (c.id, c))
        .collect();
    // Only emotes anyone may see: approved, not private, not deleted, not unlisted (but the
    // viewed one), and not of an account whose deletion is pending (ADR 0019).
    let emote_rows: Vec<EmoteRow> = reads::emotes(conn, &list(&r.emotes))
        .await
        .map_err(db_error)?
        .into_iter()
        .filter(|e| listed_or_viewed(e, viewed))
        .collect();
    let emote_owners: Vec<Uuid> = emote_rows.iter().filter_map(|e| e.owner).collect();
    let leaving = accounts::deleted_among(conn, &emote_owners)
        .await
        .map_err(db_error)?;
    let emote_rows: Vec<EmoteRow> = emote_rows
        .into_iter()
        .filter(|e| e.owner.is_none_or(|o| !leaving.contains(&o)))
        .collect();
    let built = views::emotes(conn, &emote_rows, cdn_url)
        .await
        .map_err(db_error)?;
    let emotes = emote_rows
        .iter()
        .zip(built)
        .map(|(row, emote)| {
            (
                row.id,
                ActivityEmote {
                    id: emote.id,
                    name: emote.name,
                    host: emote.host,
                    files: emote.files,
                },
            )
        })
        .collect();
    let badges = cosmetics_db::badges(conn, Some(&list(&r.badges)))
        .await
        .map_err(db_error)?
        .into_iter()
        .map(|b| (b.id, b.name))
        .collect();
    let paints = cosmetics_db::paints(conn, Some(&list(&r.paints)))
        .await
        .map_err(db_error)?
        .into_iter()
        .map(|p| (p.id, p.name))
        .collect();
    let people = reads::summaries(conn, &list(&r.people))
        .await
        .map_err(db_error)?
        .into_values()
        .map(|s| (s.account_id, AccountSummary::from(&s)))
        .collect();
    Ok(Lookup {
        sets,
        channels,
        emotes,
        badges,
        paints,
        people,
        uploaders,
        leaving_set_owners,
    })
}

impl Lookup {
    /// A listed set of this account, by ID.
    fn set_of(&self, id: Uuid, owner: Uuid) -> Option<&Set> {
        self.sets
            .get(&id)
            .filter(|s| s.owner_account_id == Some(owner) && s.visibility == SetVisibility::Listed)
    }

    fn named_set(&self, id: Uuid, owner: Uuid) -> Option<ActivitySet> {
        self.set_of(id, owner).map(activity_set)
    }

    /// A listed set of any account, by ID: what a channel shows (ADR 0048). Sets of an account
    /// whose deletion is pending are left out.
    fn listed_set(&self, id: Uuid) -> Option<&Set> {
        self.sets.get(&id).filter(|s| {
            s.visibility == SetVisibility::Listed
                && s.owner_account_id
                    .is_none_or(|o| !self.leaving_set_owners.contains(&o))
        })
    }

    fn named_listed_set(&self, id: Uuid) -> Option<ActivitySet> {
        self.listed_set(id).map(activity_set)
    }

    /// The emote as named at the time of the change; `None` when it isn't public.
    fn emote_named(&self, id: Uuid, name: Option<String>) -> Option<ActivityEmote> {
        let mut emote = self.emotes.get(&id)?.clone();
        if let Some(name) = name {
            emote.name = name;
        }
        Some(emote)
    }
}

fn change(
    from: Option<Uuid>,
    to: Option<Uuid>,
    names: &HashMap<Uuid, String>,
) -> Option<ActivityCosmeticChange> {
    if from == to {
        return None;
    }
    Some(ActivityCosmeticChange {
        from_id: from.map(ids::to_text),
        from_name: from.and_then(|id| names.get(&id).cloned()),
        to_id: to.map(ids::to_text),
        to_name: to.and_then(|id| names.get(&id).cloned()),
    })
}

/// The name font change of a row; rows from before name fonts have none.
fn font_change(row: &audit::Entry) -> Option<ActivityCosmeticChange> {
    let from = text(&row.before_json, "font_id");
    let to = text(&row.after_json, "font_id");
    let name = |id: &Option<String>| Some(fonts::name(id.as_deref()?)?.to_owned());
    (from != to).then(|| ActivityCosmeticChange {
        from_name: name(&from),
        to_name: name(&to),
        from_id: from,
        to_id: to,
    })
}

/// The feed line a row stands for, or `None` when it must not show.
fn entry(row: &audit::Entry, owner: Uuid, look: &Lookup) -> Option<ActivityEntry> {
    let target = ids::from_text(&row.target_id);
    // An upload is shown as the owner's, or "by" the account editor who uploaded it for them: the
    // approver (the audit actor) isn't shown and may be gone. Every other line needs its own actor.
    let actor = if row.action == "emote.approved" {
        target
            .and_then(|t| look.uploaders.get(&t))
            .and_then(|u| look.people.get(u))
            .or_else(|| look.people.get(&owner))?
    } else {
        look.people.get(&row.actor_account_id?)?
    }
    .clone();
    let mut out = ActivityEntry {
        id: ids::to_text(row.id),
        kind: ActivityKind::SetCreated,
        actor,
        set: None,
        emote: None,
        from_name: None,
        to_name: None,
        badge: None,
        paint: None,
        font: None,
        created_at: views::time(row.created_at),
        editor: None,
    };
    match row.action.as_str() {
        "set.created" => {
            out.kind = ActivityKind::SetCreated;
            out.set = Some(look.named_set(target?, owner)?);
        }
        "set.renamed" => {
            out.kind = ActivityKind::SetRenamed;
            out.set = Some(look.named_set(target?, owner)?);
            out.from_name = text(&row.before_json, "name");
            out.to_name = text(&row.after_json, "name");
            if out.from_name == out.to_name {
                return None;
            }
        }
        "set.emote_added" | "set.emote_removed" | "set.emote_updated" => {
            out.set = Some(look.named_set(target?, owner)?);
            let side = if row.action == "set.emote_removed" {
                &row.before_json
            } else {
                &row.after_json
            };
            let emote_id = id_of(side, "emote_id")?;
            out.emote = Some(look.emote_named(emote_id, text(side, "name"))?);
            match row.action.as_str() {
                "set.emote_added" => out.kind = ActivityKind::SetEmoteAdded,
                "set.emote_removed" => out.kind = ActivityKind::SetEmoteRemoved,
                _ => {
                    out.kind = ActivityKind::SetEmoteRenamed;
                    out.from_name = text(&row.before_json, "name");
                    out.to_name = text(&row.after_json, "name");
                    // Only a new name is news; a row without the old name can't say.
                    if out.from_name.is_none() || out.from_name == out.to_name {
                        return None;
                    }
                }
            }
        }
        "channel.settings_changed" => {
            if look.channels.get(&target?)?.account_id != owner {
                return None;
            }
            let from = id_of(&row.before_json, "active_set_id");
            let to = id_of(&row.after_json, "active_set_id");
            if from == to {
                return None;
            }
            out.kind = ActivityKind::ActiveSetChanged;
            // The channel may show another account's set (ADR 0048): any listed set is named.
            if let Some(to) = to {
                out.set = Some(look.named_listed_set(to)?);
            }
            out.to_name = out.set.as_ref().map(|s| s.name.clone());
            out.from_name = from
                .and_then(|id| look.listed_set(id))
                .map(|s| s.name.clone());
        }
        "cosmetics.selected" => {
            out.kind = ActivityKind::CosmeticsSelected;
            out.badge = change(
                id_of(&row.before_json, "badge_id"),
                id_of(&row.after_json, "badge_id"),
                &look.badges,
            );
            out.paint = change(
                id_of(&row.before_json, "paint_id"),
                id_of(&row.after_json, "paint_id"),
                &look.paints,
            );
            out.font = font_change(row);
            if out.badge.is_none() && out.paint.is_none() && out.font.is_none() {
                return None;
            }
        }
        "emote.approved" => {
            out.kind = ActivityKind::EmoteUploaded;
            out.emote = Some(look.emote_named(target?, None)?);
        }
        // Names only: the permissions and sets in the row never show. An editor who is gone
        // (deleted) takes the line with them.
        "account.editor_added" | "account.editor_removed" => {
            if target? != owner {
                return None;
            }
            let (kind, side) = if row.action == "account.editor_added" {
                (ActivityKind::EditorAdded, &row.after_json)
            } else {
                (ActivityKind::EditorRemoved, &row.before_json)
            };
            out.kind = kind;
            out.editor = Some(look.people.get(&id_of(side, "editor_id")?)?.clone());
        }
        _ => return None,
    }
    Some(out)
}

/// An account's public activity, newest first. `before` is an entry ID to page back from;
/// `limit` is 1 to 100, default 30. Empty for an unknown, deleted or blocked account.
pub async fn account_activity(
    state: &AppState,
    caller: Option<&Caller>,
    account_id: &str,
    before: Option<&str>,
    limit: Option<u32>,
) -> ApiResult<Vec<ActivityEntry>> {
    Ok(
        account_activity_page(state, caller, account_id, before, limit)
            .await?
            .entries,
    )
}

/// `account_activity` with the cursor for the next page.
pub async fn account_activity_page(
    state: &AppState,
    caller: Option<&Caller>,
    account_id: &str,
    before: Option<&str>,
    limit: Option<u32>,
) -> ApiResult<ActivityPage> {
    account_activity_where(state, caller, account_id, before, limit, None).await
}

/// The audit actions behind each group.
fn actions_of(group: ActivityGroup) -> &'static [&'static str] {
    match group {
        ActivityGroup::Emotes => &["set.emote_added", "set.emote_removed", "set.emote_updated"],
        ActivityGroup::Sets => &["set.created", "set.renamed", "channel.settings_changed"],
        ActivityGroup::Cosmetics => &["cosmetics.selected"],
        ActivityGroup::Editors => &["account.editor_added", "account.editor_removed"],
    }
}

fn time_of(raw: Option<&str>, field: &str) -> ApiResult<Option<DateTime<Utc>>> {
    match raw.map(str::trim).filter(|t| !t.is_empty()) {
        None => Ok(None),
        Some(t) => DateTime::parse_from_rfc3339(t)
            .map(|d| Some(d.with_timezone(&Utc)))
            .map_err(|_| {
                bad(
                    "bad_time",
                    format!("`{field}` must be an RFC 3339 time, like 2026-11-19T14:05:00Z."),
                )
            }),
    }
}

/// Every group but editors: the feed as it was before filters.
fn default_actions() -> Vec<&'static str> {
    [
        ActivityGroup::Emotes,
        ActivityGroup::Sets,
        ActivityGroup::Cosmetics,
    ]
    .into_iter()
    .flat_map(|g| actions_of(g).iter().copied())
    .collect()
}

/// What a filter asks the SQL for. Each action comes once, however often a group is named.
pub(crate) fn sql_filter(filter: Option<&ActivityFilter>) -> ApiResult<audit::ActivityFilter> {
    let Some(f) = filter else {
        return Ok(audit::ActivityFilter {
            actions: Some(default_actions()),
            ..audit::ActivityFilter::default()
        });
    };
    let mut groups: Vec<ActivityGroup> = Vec::new();
    for group in f.groups.iter().flatten() {
        if !groups.contains(group) {
            groups.push(*group);
        }
    }
    let actions = if groups.is_empty() {
        default_actions()
    } else {
        groups
            .iter()
            .flat_map(|g| actions_of(*g).iter().copied())
            .collect()
    };
    let actor = match f
        .actor_id
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty())
    {
        Some(raw) => Some(parse_id(raw)?),
        None => None,
    };
    Ok(audit::ActivityFilter {
        actions: Some(actions),
        actor,
        since: time_of(f.since.as_deref(), "since")?,
        until: time_of(f.until.as_deref(), "until")?,
    })
}

/// `account_activity_page`, narrowed by `filter`: groups, who did it, and a time range.
///
/// For anyone but the owner and staff (`users.view`), the feed is the newest [`PUBLIC_LINES`]
/// lines, all time: `since` and `until` are ignored, and paging ends at the 100th line (a cursor
/// past it gets an empty page).
pub async fn account_activity_where(
    state: &AppState,
    caller: Option<&Caller>,
    account_id: &str,
    before: Option<&str>,
    limit: Option<u32>,
    filter: Option<&ActivityFilter>,
) -> ApiResult<ActivityPage> {
    let mut wanted = sql_filter(filter)?;
    let before_id = before.map(parse_id).transpose()?;
    let limit = crate::paging::Paged::Activity.params().size(limit) as usize;
    let Some(owner) = ids::from_text(account_id.trim()) else {
        return Ok(ActivityPage::default());
    };
    let mut conn = conn(state).await?;
    let Some(account) = accounts::get(&mut conn, owner).await.map_err(db_error)? else {
        return Ok(ActivityPage::default());
    };
    if account.deleted_at.is_some() || account.blocked_at.is_some() {
        return Ok(ActivityPage::default());
    }
    let mut floor = None;
    let mut first = None;
    if !sees_all(&mut conn, caller, owner).await? {
        wanted.since = None;
        wanted.until = None;
        // A first page of fewer than 100 lines is inside the window by itself.
        if before_id.is_some() || limit >= PUBLIC_LINES {
            let window = public_window(&mut conn, owner, &wanted, &state.cdn_url).await?;
            if let Some(last) = window.floor
                && before_id.is_some_and(|b| b <= last)
            {
                return Ok(ActivityPage::default());
            }
            floor = window.floor;
            // Only a page from the top of the feed starts with the round the window read.
            if before_id.is_none() {
                first = window.first;
            }
        }
    }
    let mut page = Page::new(limit, before_id);
    page.floor = floor;
    while page.wants_more() {
        let (batch, look) = match first.take() {
            Some(round) if page.cursor.is_none() => round,
            _ => {
                let batch =
                    audit::activity_rows_where(&mut conn, owner, page.cursor, BATCH, &wanted)
                        .await
                        .map_err(db_error)?;
                let look = lookup(&mut conn, &batch.rows, &[owner], None, &state.cdn_url).await?;
                (batch, look)
            }
        };
        let lines = batch
            .rows
            .iter()
            .map(|row| (row.id, entry(row, owner, &look)));
        page.round(batch.more_after, lines);
    }
    Ok(page.finish())
}

/// Whether `caller` sees all of `owner`'s feed and may narrow it by time: the owner, or staff
/// (`users.view`).
pub(crate) async fn sees_all(
    conn: &mut PgConnection,
    caller: Option<&Caller>,
    owner: Uuid,
) -> ApiResult<bool> {
    let Some(caller) = caller else {
        return Ok(false);
    };
    if caller.account_id == owner {
        return Ok(true);
    }
    holds(conn, caller, permissions::USERS_VIEW).await
}

/// The part of a feed everyone may page through.
struct Window {
    /// The row of the 100th line, or the last one the search for it looked at: a page ends there,
    /// and none starts at or after it (older rows have lower IDs). `None` when the feed has fewer
    /// lines (all of it is open).
    floor: Option<Uuid>,
    /// The newest round as read (rows and what they name), for a page that starts at the top
    /// of the feed: it needs the same round and need not read it again.
    first: Option<(audit::Batch<audit::Entry>, Lookup)>,
}

/// Finds the newest [`PUBLIC_LINES`] lines of `owner`'s feed under `wanted`.
async fn public_window(
    conn: &mut PgConnection,
    owner: Uuid,
    wanted: &audit::ActivityFilter,
    cdn_url: &str,
) -> ApiResult<Window> {
    let mut lines = 0;
    let mut cursor = None;
    let mut first = None;
    for _ in 0..WINDOW_ROUNDS {
        let batch = audit::activity_rows_where(conn, owner, cursor, BATCH, wanted)
            .await
            .map_err(db_error)?;
        let look = lookup(conn, &batch.rows, &[owner], None, cdn_url).await?;
        let mut floor = None;
        for row in &batch.rows {
            if entry(row, owner, &look).is_some() {
                lines += 1;
                if lines == PUBLIC_LINES {
                    floor = Some(row.id);
                    break;
                }
            }
        }
        let next = batch.more_after;
        if cursor.is_none() {
            first = Some((batch, look));
        }
        if floor.is_some() || next.is_none() {
            return Ok(Window { floor, first });
        }
        cursor = next;
    }
    // Out of rounds: the feed ends at the last row looked at.
    Ok(Window {
        floor: cursor,
        first,
    })
}

/// One emote's public activity, newest first (gap list G2): when it was uploaded (approved), and
/// when it was added to, removed from or renamed in listed sets, by their owners or account
/// editors. Each line is built as on the set owner's own feed, so the same things never show
/// (moderation, reviewers, reasons, unlisted, private and deleted sets). Empty unless the emote
/// is public: approved, not private, not deleted. `before` and `limit` as `accountActivity`.
pub async fn emote_activity(
    state: &AppState,
    emote_id: &str,
    before: Option<&str>,
    limit: Option<u32>,
) -> ApiResult<Vec<ActivityEntry>> {
    Ok(emote_activity_page(state, emote_id, before, limit)
        .await?
        .entries)
}

/// `emote_activity` with the cursor for the next page.
pub async fn emote_activity_page(
    state: &AppState,
    emote_id: &str,
    before: Option<&str>,
    limit: Option<u32>,
) -> ApiResult<ActivityPage> {
    emote_activity_where(state, emote_id, before, limit, None).await
}

/// `emote_activity_page`, only the lines shown as by `actor_id` (an approval is the owner's).
pub async fn emote_activity_where(
    state: &AppState,
    emote_id: &str,
    before: Option<&str>,
    limit: Option<u32>,
    actor_id: Option<&str>,
) -> ApiResult<ActivityPage> {
    let actor = actor_id
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(parse_id)
        .transpose()?;
    let before_id = before.map(parse_id).transpose()?;
    let limit = crate::paging::Paged::Activity.params().size(limit) as usize;
    let Some(emote) = ids::from_text(emote_id.trim()) else {
        return Ok(ActivityPage::default());
    };
    let mut conn = conn(state).await?;
    // An unlisted emote's page is open to anyone with the link, its activity too.
    if !public_emote(&mut conn, emote).await? {
        return Ok(ActivityPage::default());
    }
    let key = ids::to_text(emote);
    let mut page = Page::new(limit, before_id);
    while page.wants_more() {
        let batch = audit::emote_activity_rows(&mut conn, &key, page.cursor, BATCH, actor)
            .await
            .map_err(db_error)?;
        let entries: Vec<audit::Entry> = batch.rows.iter().map(|r| r.entry.clone()).collect();
        let owners: Vec<Uuid> = batch
            .rows
            .iter()
            .map(|r| r.subject_account_id)
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        let look = lookup(&mut conn, &entries, &owners, Some(emote), &state.cdn_url).await?;
        let lines = batch
            .rows
            .iter()
            .map(|r| (r.entry.id, entry(&r.entry, r.subject_account_id, &look)));
        page.round(batch.more_after, lines);
    }
    Ok(page.finish())
}

/// The paging loop's state: lines so far, where the next round reads from, and whether the
/// feed has more.
struct Page {
    limit: usize,
    rounds: usize,
    cursor: Option<Uuid>,
    out: Vec<ActivityEntry>,
    /// The last row looked at, when the page ended before the feed did.
    more_after: Option<Uuid>,
    done: bool,
    /// The last row this reader may see (a visitor's 100th line): the page ends there.
    floor: Option<Uuid>,
}

impl Page {
    fn new(limit: usize, cursor: Option<Uuid>) -> Self {
        Self {
            limit,
            rounds: 0,
            cursor,
            out: Vec::new(),
            more_after: None,
            done: false,
            floor: None,
        }
    }

    fn wants_more(&self) -> bool {
        !self.done && self.rounds < ROUNDS
    }

    /// Takes one round's rows (their IDs, newest first, with the line each makes if any) and the
    /// last row the round looked at, `None` when that was the end of the feed.
    fn round(
        &mut self,
        looked_to: Option<Uuid>,
        lines: impl Iterator<Item = (Uuid, Option<ActivityEntry>)>,
    ) {
        self.rounds += 1;
        self.more_after = None;
        let mut lines = lines.peekable();
        while let Some((id, line)) = lines.next() {
            if self.floor.is_some_and(|floor| id < floor) {
                self.done = true;
                return;
            }
            let at_floor = self.floor == Some(id);
            if let Some(line) = line {
                self.out.push(line);
                if self.out.len() == self.limit {
                    // Resume right after the line that filled the page, unless that was the
                    // feed's last row (or the reader's floor): nothing is left then.
                    let exhausted = at_floor || (lines.peek().is_none() && looked_to.is_none());
                    self.more_after = if exhausted { None } else { Some(id) };
                    self.done = true;
                    return;
                }
            }
            if at_floor {
                self.done = true;
                return;
            }
        }
        match looked_to.filter(|to| self.floor.is_none_or(|floor| *to > floor)) {
            Some(to) => {
                self.cursor = Some(to);
                self.more_after = Some(to);
            }
            None => self.done = true,
        }
    }

    fn finish(self) -> ActivityPage {
        ActivityPage {
            entries: self.out,
            next: self.more_after.map(ids::to_text),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_filter_is_the_old_feed_without_editors() {
        let actions = sql_filter(None).unwrap().actions.unwrap();
        assert_eq!(actions.len(), 7);
        // Uploads and approvals live in the emote's own history, not the profile's feed.
        assert!(!actions.contains(&"emote.approved"));
        assert!(!actions.iter().any(|a| a.starts_with("account.editor")));
        let empty = sql_filter(Some(&ActivityFilter::default())).unwrap();
        assert_eq!(empty.actions.unwrap(), actions);
    }

    #[test]
    fn groups_pick_their_actions() {
        let f = sql_filter(Some(&ActivityFilter {
            groups: Some(vec![ActivityGroup::Editors, ActivityGroup::Cosmetics]),
            ..ActivityFilter::default()
        }))
        .unwrap();
        assert_eq!(
            f.actions.unwrap(),
            [
                "account.editor_added",
                "account.editor_removed",
                "cosmetics.selected"
            ]
        );
    }

    #[test]
    fn a_group_named_many_times_asks_for_its_actions_once() {
        let f = sql_filter(Some(&ActivityFilter {
            groups: Some(vec![ActivityGroup::Sets; 50_000]),
            ..ActivityFilter::default()
        }))
        .unwrap();
        assert_eq!(
            f.actions.unwrap(),
            ["set.created", "set.renamed", "channel.settings_changed"]
        );
    }

    #[test]
    fn times_must_be_rfc3339() {
        let ok = sql_filter(Some(&ActivityFilter {
            since: Some("2026-11-19T00:00:00+01:00".into()),
            until: Some(" ".into()),
            ..ActivityFilter::default()
        }))
        .unwrap();
        assert_eq!(ok.since.unwrap().to_rfc3339(), "2026-11-18T23:00:00+00:00");
        assert!(ok.until.is_none());
        let err = sql_filter(Some(&ActivityFilter {
            until: Some("2026/11/19".into()),
            ..ActivityFilter::default()
        }))
        .unwrap_err();
        assert_eq!(err.code, "bad_time");
    }
}
