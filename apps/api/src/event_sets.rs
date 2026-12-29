//! Events and their event sets (ADR 0044).
//!
//! - Staff with `events.manage` make, change, publish, end and delete events, and edit the event
//!   set with the usual set mutations (`catalog::edit_grant`). Every change is audited.
//! - Staff with `events.grant` give the set to one account or a list of logins or IDs, take it
//!   back, and see the holders. Redeem codes can give it too (`codes`), and a signed-in account
//!   can claim it while the event's claim window is open (optionally only with a role).
//! - Giving the set also gives the event's badges and paints, with entitlement source `event`.
//! - Every earned event set shows in its holder's chat, after their personal set
//!   (`catalog::chatter_emote_sets`); `personal.updated` on the holder's `user:` topics says
//!   when the list changed.

use std::collections::{HashMap, HashSet};

use axum::http::StatusCode;
use chrono::Utc;
use cyex_tv_auth::Caller;
use cyex_tv_db::events::{self as db, EventPatch, EventRow, Grant, NewEvent};
use cyex_tv_db::{accounts, cosmetics as cosmetics_db, ids, outbox, reads, roles, sets};
use cyex_tv_shared::cosmetics::CosmeticKind;
use cyex_tv_shared::error::{ApiError, ApiResult};
use cyex_tv_shared::events::{
    CreateEvent, EarnedEventSet, EmoteEvent, EventGrantOutcome, EventHolder, EventHolderPage,
    EventListGrant, EventRevokeOutcome, EventSetSource, EventState, EventSummary, UpdateEvent,
};
use cyex_tv_shared::model::{AccountSummary, EventType};
use cyex_tv_shared::{permissions, text};
use serde_json::json;
use sqlx::{Connection, PgConnection};
use uuid::Uuid;

use crate::catalog::{db_error, not_found, parse_id, require_any, viewer};
use crate::errors::{self, Audit, bad, conflict, forbidden, record_audit, sqlx_error};
use crate::shop::{Cosmetics, bundle, check_exist, limited, staff_rate_limited, timestamp};
use crate::state::AppState;
use crate::views::{self, OpenSet, time};

/// The most events one `events` answer lists, newest first.
pub const EVENTS_MAX: i64 = 200;
/// The most logins or IDs one list grant takes.
pub const LIST_GRANT_MAX: usize = 1000;

const EDIT: &[&str] = &[permissions::EVENTS_MANAGE, permissions::EVENTS_EDIT];
const DELETE: &[&str] = &[permissions::EVENTS_MANAGE, permissions::EVENTS_DELETE];
const GRANT: &[&str] = &[permissions::EVENTS_GRANT];
const STAFF: &[&str] = &[
    permissions::EVENTS_MANAGE,
    permissions::EVENTS_VIEW,
    permissions::EVENTS_EDIT,
    permissions::EVENTS_DELETE,
    permissions::EVENTS_GRANT,
    permissions::EVENTS_REVOKE,
];
const REVOKE: &[&str] = &[permissions::EVENTS_REVOKE];

// Checks on input (pure, unit-tested below)

/// 1 to 48 lowercase letters, digits and dashes, not starting or ending with a dash.
pub fn slug(raw: &str) -> ApiResult<String> {
    let s = raw.trim().to_ascii_lowercase();
    let ok = (1..=48).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !s.starts_with('-')
        && !s.ends_with('-');
    if !ok {
        return Err(bad(
            "bad_slug",
            "Event addresses must be 1 to 48 lowercase letters, digits and dashes, not starting or ending with a dash.",
        ));
    }
    Ok(s)
}

pub fn title(raw: &str) -> ApiResult<String> {
    let t = raw.trim();
    let len = t.chars().count();
    if len == 0 || len > 64 || text::has_unsafe(t, false) {
        return Err(bad("bad_name", "Event titles must be 1 to 64 characters."));
    }
    Ok(t.to_owned())
}

pub fn description(raw: &str) -> ApiResult<String> {
    let d = raw.trim();
    if d.chars().count() > 1000 || text::has_unsafe(d, true) {
        return Err(bad(
            "bad_description",
            "Descriptions can be up to 1.000 characters.",
        ));
    }
    Ok(d.to_owned())
}

fn reason(raw: Option<&str>) -> ApiResult<Option<String>> {
    let Some(r) = raw.map(str::trim).filter(|r| !r.is_empty()) else {
        return Ok(None);
    };
    if r.chars().count() > 200 || text::has_unsafe(r, false) {
        return Err(bad("bad_reason", "Reasons can be up to 200 characters."));
    }
    Ok(Some(r.to_owned()))
}

/// An optional ID where an empty string clears: `None` leaves it, `Some(None)` clears.
fn clearable_id(raw: Option<&str>) -> ApiResult<Option<Option<Uuid>>> {
    match raw.map(str::trim) {
        None => Ok(None),
        Some("") => Ok(Some(None)),
        Some(id) => parse_id(id).map(|id| Some(Some(id))),
    }
}

fn clearable_time(raw: Option<&str>) -> ApiResult<Option<Option<chrono::DateTime<Utc>>>> {
    match raw.map(str::trim) {
        None => Ok(None),
        Some("") => Ok(Some(None)),
        Some(t) => timestamp(Some(t)).map(Some),
    }
}

fn window_ok(
    from: Option<chrono::DateTime<Utc>>,
    until: Option<chrono::DateTime<Utc>>,
) -> ApiResult<()> {
    if let (Some(f), Some(u)) = (from, until)
        && u <= f
    {
        return Err(bad(
            "bad_time",
            "The claim window must end after it starts.",
        ));
    }
    Ok(())
}

fn state_of(row: &EventRow) -> EventState {
    EventState::parse(&row.state).unwrap_or(EventState::Draft)
}

fn source_of(raw: &str) -> EventSetSource {
    EventSetSource::parse(raw).unwrap_or(EventSetSource::Grant)
}

pub fn summary(row: &EventRow) -> EventSummary {
    EventSummary {
        id: ids::to_text(row.id),
        slug: row.slug.clone(),
        title: row.title.clone(),
        state: state_of(row),
    }
}

fn account_summary(summaries: &HashMap<Uuid, reads::Summary>, id: Uuid) -> AccountSummary {
    match summaries.get(&id) {
        Some(s) => AccountSummary::from(s),
        None => AccountSummary {
            id: ids::to_text(id),
            display_name: String::new(),
            avatar: None,
            avatar_custom: None,
            avatar_platform: None,
        },
    }
}

// Views

/// An event and its set. The view's own `set` has no emotes yet: whoever answers with them reads
/// them where every whole set is read (`catalog::whole_sets`).
pub(crate) type Unread<T> = (T, OpenSet);

async fn event_views(
    state: &AppState,
    conn: &mut PgConnection,
    caller: Option<&Caller>,
    rows: &[EventRow],
) -> ApiResult<Vec<Unread<EmoteEvent>>> {
    let event_ids: Vec<Uuid> = rows.iter().map(|r| r.id).collect();
    let set_ids: Vec<Uuid> = rows.iter().map(|r| r.set_id).collect();
    let bundles = db::cosmetics_of(conn, &event_ids).await.map_err(db_error)?;
    let all: Vec<(CosmeticKind, Uuid)> = bundles.values().flatten().copied().collect();
    let cosmetics = Cosmetics::load(state, conn, all.iter()).await?;
    let counts = db::holder_counts(conn, &set_ids).await.map_err(db_error)?;
    let mut set_rows = sets::get_many(conn, &set_ids).await.map_err(db_error)?;
    let order: HashMap<Uuid, usize> = set_ids.iter().enumerate().map(|(i, id)| (*id, i)).collect();
    set_rows.sort_by_key(|s| order.get(&s.id).copied().unwrap_or(usize::MAX));
    let viewer = viewer(conn, caller).await?;
    let opened = views::open_sets(conn, &set_rows, &viewer, &state.cdn_url)
        .await
        .map_err(db_error)?;
    let mut set_views: HashMap<Uuid, OpenSet> = opened.into_iter().map(|s| (s.id(), s)).collect();
    let now = Utc::now();
    let mut goals = crate::event_gift_goals::public_goals(state, conn, &event_ids).await?;
    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        let Some(set) = set_views.remove(&r.set_id) else {
            continue;
        };
        let banner = match r.banner_image_id {
            Some(id) => cosmetics_db::get_image(conn, id)
                .await
                .map_err(db_error)?
                .map(|img| crate::cosmetics::image_view(&img, &state.cdn_url)),
            None => None,
        };
        let role_name = match r.claim_role_id {
            Some(id) => roles::get(conn, id)
                .await
                .map_err(db_error)?
                .map(|r| r.name),
            None => None,
        };
        let held = match caller {
            Some(c) => Some(
                db::holds(conn, c.account_id, r.set_id)
                    .await
                    .map_err(db_error)?,
            ),
            None => None,
        };
        let (badges, paints) = cosmetics.of(bundles.get(&r.id).map_or(&[][..], Vec::as_slice));
        let view = EmoteEvent {
            id: ids::to_text(r.id),
            slug: r.slug.clone(),
            title: r.title.clone(),
            description: r.description.clone(),
            banner,
            state: state_of(r),
            claim_from: r.claim_from.map(time),
            claim_until: r.claim_until.map(time),
            claim_role_id: r.claim_role_id.map(ids::to_text),
            claim_role_name: role_name,
            claim_open: r.claim_open(now),
            set: set.facts().clone(),
            badges,
            paints,
            holder_count: counts
                .get(&r.set_id)
                .map_or(0, |n| u64::try_from(*n).unwrap_or(0)),
            gift_goals: goals.remove(&r.id).unwrap_or_default(),
            held,
            created_at: time(r.created_at),
            updated_at: time(r.updated_at),
        };
        out.push((view, set));
    }
    Ok(out)
}

async fn one_view(
    state: &AppState,
    conn: &mut PgConnection,
    caller: Option<&Caller>,
    row: &EventRow,
) -> ApiResult<Unread<EmoteEvent>> {
    event_views(state, conn, caller, std::slice::from_ref(row))
        .await?
        .pop()
        .ok_or_else(ApiError::internal)
}

async fn load(conn: &mut PgConnection, id: Uuid) -> ApiResult<EventRow> {
    db::get(conn, id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)
}

// Reads

/// Events newest first (staff with `events.manage` or `events.grant`), of one state or all.
pub async fn events(
    state: &AppState,
    caller: &Caller,
    filter: Option<EventState>,
) -> ApiResult<Vec<Unread<EmoteEvent>>> {
    let mut conn = errors::conn(state).await?;
    require_any(&mut conn, caller, STAFF).await?;
    let rows = db::list(&mut conn, filter.map(EventState::as_str), EVENTS_MAX)
        .await
        .map_err(db_error)?;
    event_views(state, &mut conn, Some(caller), &rows).await
}

/// One event by its slug or ID. Drafts only for staff; for everyone else they don't exist.
pub async fn event(
    state: &AppState,
    caller: Option<&Caller>,
    key: &str,
) -> ApiResult<Option<Unread<EmoteEvent>>> {
    let key = key.trim();
    let mut conn = errors::conn(state).await?;
    let mut row = db::by_slug(&mut conn, &key.to_ascii_lowercase())
        .await
        .map_err(db_error)?;
    if row.is_none()
        && let Some(id) = ids::from_text(key)
    {
        row = db::get(&mut conn, id).await.map_err(db_error)?;
    }
    let Some(row) = row else {
        return Ok(None);
    };
    if row.state == "draft" {
        let staff = match caller {
            Some(c) => crate::catalog::holds_any(&mut conn, c, STAFF).await?,
            None => false,
        };
        if !staff {
            return Ok(None);
        }
    }
    one_view(state, &mut conn, caller, &row).await.map(Some)
}

/// The event sets an account holds (not of drafts), newest earned first, as chat shows them.
/// Public: they show in chat anyway. Empty for unknown, deleted and blocked accounts.
pub async fn account_event_sets(
    state: &AppState,
    caller: Option<&Caller>,
    account_id: &str,
) -> ApiResult<Vec<Unread<EarnedEventSet>>> {
    let Some(id) = ids::from_text(account_id.trim()) else {
        return Ok(Vec::new());
    };
    let mut conn = errors::conn(state).await?;
    let live = accounts::get(&mut conn, id)
        .await
        .map_err(db_error)?
        .is_some_and(|a| a.deleted_at.is_none() && a.blocked_at.is_none());
    if !live {
        return Ok(Vec::new());
    }
    let held = db::held_by(&mut conn, id).await.map_err(db_error)?;
    let set_ids: Vec<Uuid> = held.iter().map(|h| h.set_id).collect();
    let mut set_rows = sets::get_many(&mut conn, &set_ids)
        .await
        .map_err(db_error)?;
    let order: HashMap<Uuid, usize> = set_ids.iter().enumerate().map(|(i, id)| (*id, i)).collect();
    set_rows.sort_by_key(|s| order.get(&s.id).copied().unwrap_or(usize::MAX));
    let viewer = viewer(&mut conn, caller).await?;
    let opened = views::open_sets(&mut conn, &set_rows, &viewer, &state.cdn_url)
        .await
        .map_err(db_error)?;
    let mut by_set: HashMap<Uuid, OpenSet> = opened.into_iter().map(|s| (s.id(), s)).collect();
    let mut out = Vec::with_capacity(held.len());
    for h in held {
        let Some(event) = db::by_set(&mut conn, h.set_id).await.map_err(db_error)? else {
            continue;
        };
        let Some(set) = by_set.remove(&h.set_id) else {
            continue;
        };
        let earned = EarnedEventSet {
            event: summary(&event),
            set: set.facts().clone(),
            source: source_of(&h.source),
            earned_at: time(h.granted_at),
        };
        out.push((earned, set));
    }
    Ok(out)
}

/// One page of an event's holders, newest first, narrowed by login or name (staff).
pub async fn holders(
    state: &AppState,
    caller: &Caller,
    event_id: &str,
    search: Option<&str>,
    page: Option<u32>,
    per_page: Option<u32>,
) -> ApiResult<EventHolderPage> {
    let id = parse_id(event_id)?;
    let paged = crate::paging::Paged::Orders.paging(page, per_page);
    let mut conn = errors::conn(state).await?;
    require_any(&mut conn, caller, STAFF).await?;
    let event = load(&mut conn, id).await?;
    let (rows, total) =
        db::holders_page(&mut conn, event.set_id, search, paged.limit, paged.offset)
            .await
            .map_err(db_error)?;
    let people: Vec<Uuid> = rows
        .iter()
        .flat_map(|h| [Some(h.account_id), h.granted_by])
        .flatten()
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let summaries = reads::summaries(&mut conn, &people)
        .await
        .map_err(db_error)?;
    let holder_ids: Vec<Uuid> = rows.iter().map(|h| h.account_id).collect();
    let given = db::cosmetics_given(&mut conn, event.id, &holder_ids)
        .await
        .map_err(db_error)?;
    let of = |account: Uuid, kind: CosmeticKind| -> Vec<String> {
        given
            .get(&account)
            .map(|g| {
                g.iter()
                    .filter(|(k, _)| *k == kind)
                    .map(|(_, id)| ids::to_text(*id))
                    .collect()
            })
            .unwrap_or_default()
    };
    Ok(EventHolderPage {
        items: rows
            .iter()
            .map(|h| EventHolder {
                account: account_summary(&summaries, h.account_id),
                source: source_of(&h.source),
                reason: h.reason.clone(),
                granted_by: h.granted_by.map(|g| account_summary(&summaries, g)),
                granted_at: time(h.granted_at),
                badge_ids: of(h.account_id, CosmeticKind::Badge),
                paint_ids: of(h.account_id, CosmeticKind::Paint),
            })
            .collect(),
        total: u64::try_from(total).unwrap_or(0),
    })
}

// Staff writes

async fn check_role(conn: &mut PgConnection, id: Option<Uuid>) -> ApiResult<()> {
    if let Some(id) = id
        && roles::get(conn, id).await.map_err(db_error)?.is_none()
    {
        return Err(bad("bad_role", "No role found with that ID."));
    }
    Ok(())
}

async fn check_banner(conn: &mut PgConnection, id: Option<Uuid>) -> ApiResult<()> {
    if let Some(id) = id
        && cosmetics_db::get_image(conn, id)
            .await
            .map_err(db_error)?
            .is_none()
    {
        return Err(bad("bad_image", "No uploaded picture found with that ID."));
    }
    Ok(())
}

pub async fn create_event(
    state: &AppState,
    caller: &Caller,
    input: &CreateEvent,
) -> ApiResult<Unread<EmoteEvent>> {
    let title = title(&input.title)?;
    let slug = slug(&input.slug)?;
    let description = description(input.description.as_deref().unwrap_or_default())?;
    let banner = clearable_id(input.banner_image_id.as_deref())?.flatten();
    let role = clearable_id(input.claim_role_id.as_deref())?.flatten();
    let from = timestamp(input.claim_from.as_deref())?;
    let until = timestamp(input.claim_until.as_deref())?;
    window_ok(from, until)?;
    let capacity = input.capacity.unwrap_or(sets::EVENT_CAPACITY as u32);
    if capacity == 0 || capacity > sets::EVENT_CAPACITY_MAX as u32 {
        return Err(bad("bad_capacity", "An event set takes 1 to 100 slots."));
    }
    let gives = bundle(&input.badge_ids, &input.paint_ids, true)?;
    let mut conn = errors::conn(state).await?;
    require_any(&mut conn, caller, EDIT).await?;
    staff_rate_limited(state, caller)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    check_exist(&mut tx, &gives).await?;
    check_role(&mut tx, role).await?;
    check_banner(&mut tx, banner).await?;
    let row = db::create(
        &mut tx,
        &NewEvent {
            slug: &slug,
            title: &title,
            description: &description,
            banner_image_id: banner,
            claim_from: from,
            claim_until: until,
            claim_role_id: role,
            capacity: i32::try_from(capacity).unwrap_or(sets::EVENT_CAPACITY),
            created_by: Some(caller.account_id),
        },
        &gives,
    )
    .await
    .map_err(db_error)?;
    record_audit(
        &mut tx,
        Some(caller.account_id),
        Audit::new("event.created", "event", &ids::to_text(row.id)).change(
            None,
            Some(json!({
                "slug": row.slug,
                "title": row.title,
                "set_id": ids::to_text(row.set_id),
                "capacity": capacity,
            })),
        ),
    )
    .await?;
    let view = one_view(state, &mut tx, Some(caller), &row).await?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(view)
}

pub async fn update_event(
    state: &AppState,
    caller: &Caller,
    id: &str,
    input: &UpdateEvent,
) -> ApiResult<Unread<EmoteEvent>> {
    let id = parse_id(id)?;
    let title = input.title.as_deref().map(title).transpose()?;
    let slug = input.slug.as_deref().map(slug).transpose()?;
    let description = input.description.as_deref().map(description).transpose()?;
    let banner = clearable_id(input.banner_image_id.as_deref())?;
    let role = clearable_id(input.claim_role_id.as_deref())?;
    let from = clearable_time(input.claim_from.as_deref())?;
    let until = clearable_time(input.claim_until.as_deref())?;
    let gives = match (&input.badge_ids, &input.paint_ids) {
        (None, None) => None,
        (b, p) => Some(bundle(
            b.as_deref().unwrap_or_default(),
            p.as_deref().unwrap_or_default(),
            true,
        )?),
    };
    let mut conn = errors::conn(state).await?;
    require_any(&mut conn, caller, EDIT).await?;
    staff_rate_limited(state, caller)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let before = load(&mut tx, id).await?;
    window_ok(
        from.unwrap_or(before.claim_from),
        until.unwrap_or(before.claim_until),
    )?;
    if input.state == Some(EventState::Draft) && before.state != "draft" {
        return Err(conflict(
            "bad_event_state",
            "A published event can't go back to draft. End it instead.",
        ));
    }
    check_role(&mut tx, role.flatten()).await?;
    check_banner(&mut tx, banner.flatten()).await?;
    if let Some(g) = &gives {
        check_exist(&mut tx, g).await?;
        // Keep the old cosmetics when one is missing: they are merged only if (b, p) both given.
        let old = db::cosmetics_of(&mut tx, &[id])
            .await
            .map_err(db_error)?
            .remove(&id)
            .unwrap_or_default();
        let mut next: Vec<(CosmeticKind, Uuid)> = g.clone();
        if input.badge_ids.is_none() {
            next.extend(old.iter().filter(|(k, _)| *k == CosmeticKind::Badge));
        }
        if input.paint_ids.is_none() {
            next.extend(old.iter().filter(|(k, _)| *k == CosmeticKind::Paint));
        }
        db::set_cosmetics(&mut tx, id, &next)
            .await
            .map_err(db_error)?;
    }
    let after = db::update(
        &mut tx,
        id,
        &EventPatch {
            slug: slug.as_deref(),
            title: title.as_deref(),
            description: description.as_deref(),
            banner_image_id: banner,
            claim_from: from,
            claim_until: until,
            claim_role_id: role,
            state: input.state.map(EventState::as_str),
        },
    )
    .await
    .map_err(db_error)?;
    let action = match (before.state.as_str(), after.state.as_str()) {
        ("draft", "live") => "event.published",
        (b, "ended") if b != "ended" => "event.ended",
        _ => "event.updated",
    };
    record_audit(
        &mut tx,
        Some(caller.account_id),
        Audit::new(action, "event", &ids::to_text(id))
            .change(Some(audit_view(&before)), Some(audit_view(&after))),
    )
    .await?;
    // The event's set name follows its title: cached reads of it go.
    let forget = if title.is_some() {
        let keys = vec![crate::read_cache::set_key(after.set_id)];
        outbox::publish_cache_forget(&mut tx, &keys)
            .await
            .map_err(db_error)?;
        keys
    } else {
        Vec::new()
    };
    let view = one_view(state, &mut tx, Some(caller), &after).await?;
    tx.commit().await.map_err(sqlx_error)?;
    state.forget_cached(&forget);
    Ok(view)
}

fn audit_view(r: &EventRow) -> serde_json::Value {
    json!({
        "slug": r.slug,
        "title": r.title,
        "state": r.state,
        "claim_from": r.claim_from.map(time),
        "claim_until": r.claim_until.map(time),
        "claim_role_id": r.claim_role_id.map(ids::to_text),
        "banner_image_id": r.banner_image_id.map(ids::to_text),
    })
}

/// Deletes an event and its set. Only while nobody holds the set: an event people earned is
/// ended, not deleted.
pub async fn delete_event(state: &AppState, caller: &Caller, id: &str) -> ApiResult<bool> {
    let id = parse_id(id)?;
    let mut conn = errors::conn(state).await?;
    require_any(&mut conn, caller, DELETE).await?;
    staff_rate_limited(state, caller)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let Some(row) = db::get(&mut tx, id).await.map_err(db_error)? else {
        return Ok(false);
    };
    let any_holder: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM event_set_holders WHERE set_id = $1 AND revoked_at IS NULL)",
    )
    .bind(row.set_id)
    .fetch_one(&mut *tx)
    .await
    .map_err(sqlx_error)?;
    if any_holder {
        return Err(conflict(
            "event_has_holders",
            "People hold this event's set. End the event instead.",
        ));
    }
    let deleted = db::delete(&mut tx, id).await.map_err(db_error)?;
    record_audit(
        &mut tx,
        Some(caller.account_id),
        Audit::new("event.deleted", "event", &ids::to_text(id))
            .change(Some(audit_view(&row)), None),
    )
    .await?;
    let keys = vec![crate::read_cache::set_key(row.set_id)];
    outbox::publish_cache_forget(&mut tx, &keys)
        .await
        .map_err(db_error)?;
    tx.commit().await.map_err(sqlx_error)?;
    state.forget_cached(&keys);
    Ok(deleted)
}

// Giving and taking back

/// `personal.updated` on the account's `user:` topics, with the event sets it holds now: chat
/// clients look the chatter up again.
async fn publish_holder_change(
    conn: &mut PgConnection,
    account: Uuid,
    set_id: Uuid,
) -> ApiResult<()> {
    let topics: Vec<String> = accounts::identities(conn, account)
        .await
        .map_err(db_error)?
        .iter()
        .map(|i| outbox::user_topic(i.platform, &i.platform_user_id))
        .collect();
    if topics.is_empty() {
        return Ok(());
    }
    let held: Vec<String> = db::held_by(conn, account)
        .await
        .map_err(db_error)?
        .iter()
        .map(|h| ids::to_text(h.set_id))
        .collect();
    outbox::publish(
        conn,
        &outbox::NewEvent {
            event_type: EventType::PersonalUpdated,
            topics,
            set_id: Some(set_id),
            payload: json!({ "set_id": ids::to_text(set_id), "event_set_ids": held }),
        },
    )
    .await
    .map_err(db_error)?;
    Ok(())
}

/// Gives `account` the event's set and its badges and paints, in the caller's transaction: the
/// holder row, the entitlements (source `event`), the notification and the live update. False
/// when the account held the set already (its cosmetics are still given if it lacks them), or
/// when staff took it back and this isn't a staff grant.
pub(crate) async fn give(
    state: &AppState,
    conn: &mut PgConnection,
    event: &EventRow,
    account: Uuid,
    grant: Grant<'_>,
) -> ApiResult<bool> {
    let new = db::grant(conn, account, event.set_id, grant)
        .await
        .map_err(db_error)?;
    let mut gives = db::cosmetics_of(conn, &[event.id])
        .await
        .map_err(db_error)?
        .remove(&event.id)
        .unwrap_or_default();
    // Entitlements are locked badges first, then paints, each by ID (as everywhere else).
    gives.sort_by_key(|(kind, id)| (*kind == CosmeticKind::Paint, *id));
    let why = format!("Event: {}", event.title);
    let mut granted = Vec::new();
    for (kind, cosmetic) in &gives {
        if db::grant_cosmetic(
            conn,
            *kind,
            account,
            *cosmetic,
            event.id,
            &why,
            grant.granted_by,
        )
        .await
        .map_err(db_error)?
        {
            granted.push((*kind, *cosmetic));
        }
    }
    for (kind, cosmetic) in &granted {
        crate::cosmetics::announce_release(conn, &state.cdn_url, *kind, *cosmetic, true).await?;
    }
    crate::shop::notify_cosmetics(
        conn,
        account,
        "cosmetic.granted",
        &granted,
        "event",
        &why,
        None,
    )
    .await?;
    if new {
        crate::account::notify(
            conn,
            account,
            "event_set.earned",
            &json!({
                "event_id": ids::to_text(event.id),
                "slug": event.slug,
                "title": event.title,
                "set_id": ids::to_text(event.set_id),
                "source": grant.source,
            }),
        )
        .await?;
        publish_holder_change(conn, account, event.set_id).await?;
    }
    Ok(new)
}

async fn live_account(conn: &mut PgConnection, id: Uuid) -> ApiResult<()> {
    accounts::get(conn, id)
        .await
        .map_err(db_error)?
        .filter(|a| a.deleted_at.is_none())
        .ok_or_else(not_found)
        .map(|_| ())
}

/// Gives one account the event set (staff). False when it held it already. Nobody but the owner
/// gives it to themselves (`own_account`), since its badges and paints come with it.
pub async fn grant_one(
    state: &AppState,
    caller: &Caller,
    event_id: &str,
    account_id: &str,
    why: Option<&str>,
) -> ApiResult<bool> {
    let event_id = parse_id(event_id)?;
    let account = parse_id(account_id)?;
    let why = reason(why)?;
    let mut conn = errors::conn(state).await?;
    require_any(&mut conn, caller, GRANT).await?;
    crate::cosmetics::not_to_oneself(caller, account)?;
    staff_rate_limited(state, caller)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let event = load(&mut tx, event_id).await?;
    live_account(&mut tx, account).await?;
    let new = give(
        state,
        &mut tx,
        &event,
        account,
        Grant {
            source: "grant",
            source_ref: None,
            reason: why.as_deref(),
            granted_by: Some(caller.account_id),
        },
    )
    .await?;
    if new {
        record_audit(
            &mut tx,
            Some(caller.account_id),
            Audit::new("event_set.granted", "account", &ids::to_text(account))
                .change(
                    None,
                    Some(json!({
                        "event_id": ids::to_text(event.id),
                        "set_id": ids::to_text(event.set_id),
                        "source": "grant",
                        "reason": why,
                    })),
                )
                .subject(Some(account)),
        )
        .await?;
    }
    tx.commit().await.map_err(sqlx_error)?;
    Ok(new)
}

/// Gives the event set to up to 1.000 logins or numeric IDs on one platform, in one transaction.
/// Says who got it, who had it and who has no account, or a login the platform couldn't confirm
/// ([`crate::account::by_logins`]). The caller's own account is left out and
/// named in `refused`, unless they are the owner. Running it again is safe: everyone it gave the
/// set to shows as `already`.
pub async fn grant_list(
    state: &AppState,
    caller: &Caller,
    event_id: &str,
    input: &EventListGrant,
) -> ApiResult<EventGrantOutcome> {
    let event_id = parse_id(event_id)?;
    let why = reason(input.reason.as_deref())?;
    if input.users.len() > LIST_GRANT_MAX {
        return Err(ApiError::limit(
            "too_many",
            "You can grant to up to 1.000 people at once.",
            LIST_GRANT_MAX as u64,
            cyex_tv_shared::limit_errors::n(input.users.len()),
        ));
    }
    // As given, trimmed, each once (ignoring case); an `@` before a login is dropped.
    let mut seen = HashSet::new();
    let users: Vec<String> = input
        .users
        .iter()
        .map(|u| u.trim().trim_start_matches('@').to_owned())
        .filter(|u| !u.is_empty() && u.len() <= 64)
        .filter(|u| seen.insert(u.to_lowercase()))
        .collect();
    let mut conn = errors::conn(state).await?;
    require_any(&mut conn, caller, GRANT).await?;
    staff_rate_limited(state, caller)?;
    load(&mut conn, event_id).await?;
    let lowered: Vec<String> = users.iter().map(|u| u.to_lowercase()).collect();
    let mut found = db::accounts_by_user_id(&mut conn, input.platform, &lowered)
        .await
        .map_err(db_error)?;
    // The platform may be asked about old logins: no connection is held meanwhile.
    drop(conn);
    let logins: Vec<_> = lowered
        .into_iter()
        .filter(|u| !found.contains_key(u))
        .map(|u| (input.platform, u))
        .collect();
    let holders = crate::account::by_logins(state, &logins).await?;
    let mut conn = errors::conn(state).await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    require_any(&mut tx, caller, GRANT).await?;
    let event = load(&mut tx, event_id).await?;
    found.extend(
        holders
            .into_iter()
            .filter_map(|((_, login), account)| Some((login, account.ok()?))),
    );
    let accounts: Vec<Uuid> = found.values().copied().collect();
    let gone = accounts::deleted_among(&mut tx, &accounts)
        .await
        .map_err(db_error)?;
    found.retain(|_, account| !gone.contains(account));
    let mut out = EventGrantOutcome::default();
    let mut done: HashMap<Uuid, bool> = HashMap::new();
    for user in &users {
        let Some(account) = found.get(&user.to_lowercase()).copied() else {
            out.not_found.push(user.clone());
            continue;
        };
        if crate::cosmetics::not_to_oneself(caller, account).is_err() {
            out.refused.push(user.clone());
            continue;
        }
        // Two names for one account: the second one finds it held.
        let new = match done.get(&account) {
            Some(_) => false,
            None => {
                let new = give(
                    state,
                    &mut tx,
                    &event,
                    account,
                    Grant {
                        source: "list",
                        source_ref: None,
                        reason: why.as_deref(),
                        granted_by: Some(caller.account_id),
                    },
                )
                .await?;
                done.insert(account, new);
                if new {
                    record_audit(
                        &mut tx,
                        Some(caller.account_id),
                        Audit::new("event_set.granted", "account", &ids::to_text(account))
                            .change(
                                None,
                                Some(json!({
                                    "event_id": ids::to_text(event.id),
                                    "set_id": ids::to_text(event.set_id),
                                    "source": "list",
                                    "reason": why,
                                })),
                            )
                            .subject(Some(account)),
                    )
                    .await?;
                }
                new
            }
        };
        if new {
            out.granted.push(user.clone());
        } else {
            out.already.push(user.clone());
        }
    }
    tx.commit().await.map_err(sqlx_error)?;
    Ok(out)
}

/// Takes the event set back (staff with `events.revoke`) until staff grant it again: the account
/// can't claim it or get it by code meanwhile. The badges and paints the event gave stay: they are
/// taken back like any other cosmetic, one by one. False when the account didn't hold it.
pub async fn revoke(
    state: &AppState,
    caller: &Caller,
    event_id: &str,
    account_id: &str,
    why: Option<&str>,
) -> ApiResult<bool> {
    let event_id = parse_id(event_id)?;
    let account = parse_id(account_id)?;
    let why = reason(why)?;
    let mut conn = errors::conn(state).await?;
    require_any(&mut conn, caller, REVOKE).await?;
    crate::cosmetics::staff_reach(state, &mut conn, caller, account).await?;
    staff_rate_limited(state, caller)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let event = load(&mut tx, event_id).await?;
    let Some(gone) = db::revoke(&mut tx, account, event.set_id)
        .await
        .map_err(db_error)?
    else {
        return Ok(false);
    };
    record_audit(
        &mut tx,
        Some(caller.account_id),
        Audit::new("event_set.revoked", "account", &ids::to_text(account))
            .change(
                Some(json!({
                    "event_id": ids::to_text(event.id),
                    "set_id": ids::to_text(event.set_id),
                    "source": gone.source,
                    "reason": gone.reason,
                })),
                Some(json!({ "reason": why })),
            )
            .subject(Some(account)),
    )
    .await?;
    tell_revoked(&mut tx, caller, account, &event, why.as_deref()).await?;
    publish_holder_change(&mut tx, account, event.set_id).await?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(true)
}

/// `event_set.revoked`: whoever staff took an event set from hears of it, with the reason.
async fn tell_revoked(
    conn: &mut PgConnection,
    caller: &Caller,
    account: Uuid,
    event: &EventRow,
    why: Option<&str>,
) -> ApiResult<()> {
    if account == caller.account_id {
        return Ok(());
    }
    crate::account::notify(
        conn,
        account,
        "event_set.revoked",
        &json!({
            "event_id": ids::to_text(event.id),
            "slug": event.slug,
            "title": event.title,
            "reason": why,
        }),
    )
    .await
}

/// Takes back everything an event gave one account: its set (`events.revoke`) and every badge
/// and paint it still holds because of the event (also `cosmetics.grant`, which every cosmetic
/// revoke needs). One transaction; each part audited and the account told, as the single
/// revokes do. Cosmetics it holds through another source (a grant, a purchase, a code) stay.
pub async fn revoke_everything(
    state: &AppState,
    caller: &Caller,
    event_id: &str,
    account_id: &str,
    why: Option<&str>,
) -> ApiResult<EventRevokeOutcome> {
    let event_id = parse_id(event_id)?;
    let account = parse_id(account_id)?;
    let why = reason(why)?;
    let mut conn = errors::conn(state).await?;
    require_any(&mut conn, caller, REVOKE).await?;
    crate::cosmetics::staff_reach(state, &mut conn, caller, account).await?;
    staff_rate_limited(state, caller)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let event = load(&mut tx, event_id).await?;
    let given = db::cosmetics_given(&mut tx, event.id, &[account])
        .await
        .map_err(db_error)?
        .remove(&account)
        .unwrap_or_default();
    if !given.is_empty() {
        require_any(&mut tx, caller, &[permissions::COSMETICS_GRANT]).await?;
    }
    let mut out = EventRevokeOutcome::default();
    if let Some(gone) = db::revoke(&mut tx, account, event.set_id)
        .await
        .map_err(db_error)?
    {
        record_audit(
            &mut tx,
            Some(caller.account_id),
            Audit::new("event_set.revoked", "account", &ids::to_text(account))
                .change(
                    Some(json!({
                        "event_id": ids::to_text(event.id),
                        "set_id": ids::to_text(event.set_id),
                        "source": gone.source,
                        "reason": gone.reason,
                    })),
                    Some(json!({ "reason": why, "everything": true })),
                )
                .subject(Some(account)),
        )
        .await?;
        tell_revoked(&mut tx, caller, account, &event, why.as_deref()).await?;
        publish_holder_change(&mut tx, account, event.set_id).await?;
        out.set = true;
    }
    for (kind, cosmetic) in given {
        let losing = cosmetics_db::Losing::Event(event.id);
        let actor = caller.account_id;
        if crate::cosmetics::revoke_in(
            &mut tx,
            actor,
            account,
            kind,
            cosmetic,
            losing,
            why.as_deref(),
        )
        .await?
        .is_some_and(|taken| taken.lost())
        {
            match kind {
                CosmeticKind::Badge => out.badge_ids.push(ids::to_text(cosmetic)),
                CosmeticKind::Paint => out.paint_ids.push(ids::to_text(cosmetic)),
            }
        }
    }
    tx.commit().await.map_err(sqlx_error)?;
    Ok(out)
}

fn claim_closed() -> ApiError {
    conflict("claim_closed", "This event can't be claimed right now.")
}

/// Claims the event's set for the caller while its claim window is open. With a role
/// condition, only accounts holding that role may (`claim_role_required`). One staff took back
/// isn't given again (`forbidden`).
pub async fn claim(
    state: &AppState,
    caller: &Caller,
    event_id: &str,
) -> ApiResult<Unread<EmoteEvent>> {
    let event_id = parse_id(event_id)?;
    limited(state, crate::limits::AccountLimit::Redeem, caller)?;
    let mut conn = errors::conn(state).await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let event = load(&mut tx, event_id).await?;
    if event.state == "draft" {
        return Err(not_found());
    }
    if !event.claim_open(Utc::now()) {
        return Err(claim_closed());
    }
    if let Some(role) = event.claim_role_id
        && !caller.owner
        && !db::has_role(&mut tx, caller.account_id, role)
            .await
            .map_err(db_error)?
    {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "claim_role_required",
            "This event can only be claimed with a certain role.",
        ));
    }
    if db::holds(&mut tx, caller.account_id, event.set_id)
        .await
        .map_err(db_error)?
    {
        return Err(conflict("already_held", "You already have this event set."));
    }
    let new = give(
        state,
        &mut tx,
        &event,
        caller.account_id,
        Grant {
            source: "claim",
            source_ref: None,
            reason: None,
            granted_by: None,
        },
    )
    .await?;
    // Not new and not held: staff took it back. Nothing of this claim is kept.
    if !new
        && !db::holds(&mut tx, caller.account_id, event.set_id)
            .await
            .map_err(db_error)?
    {
        return Err(forbidden(
            "Staff took this event set back, so you can't claim it again.",
        ));
    }
    record_audit(
        &mut tx,
        Some(caller.account_id),
        Audit::new(
            "event_set.claimed",
            "account",
            &ids::to_text(caller.account_id),
        )
        .change(
            None,
            Some(json!({
                "event_id": ids::to_text(event.id),
                "set_id": ids::to_text(event.set_id),
            })),
        ),
    )
    .await?;
    let view = one_view(state, &mut tx, Some(caller), &event).await?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(view)
}

/// The events that exist among `ids` (for a code batch). `bad_events` when one doesn't.
pub(crate) async fn existing(conn: &mut PgConnection, raw: &[String]) -> ApiResult<Vec<Uuid>> {
    let mut out = Vec::new();
    for r in raw {
        let id = ids::from_text(r.trim())
            .ok_or_else(|| bad("bad_events", "One of the events doesn't exist."))?;
        if !out.contains(&id) {
            out.push(id);
        }
    }
    let found = db::get_many(conn, &out).await.map_err(db_error)?;
    if found.len() != out.len() {
        return Err(bad("bad_events", "One of the events doesn't exist."));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration;

    #[test]
    fn slugs() {
        assert_eq!(slug(" Winter-2026 ").unwrap(), "winter-2026");
        for bad_slug in ["", "-a", "a-", "a b", "ä", &"a".repeat(49), "a_b"] {
            assert_eq!(slug(bad_slug).unwrap_err().code, "bad_slug", "{bad_slug}");
        }
        assert!(slug(&"a".repeat(48)).is_ok());
    }

    #[test]
    fn titles_and_descriptions() {
        assert!(title("Winter event").is_ok());
        assert_eq!(title("  ").unwrap_err().code, "bad_name");
        assert_eq!(title(&"x".repeat(65)).unwrap_err().code, "bad_name");
        assert!(description("").is_ok());
        assert_eq!(
            description(&"x".repeat(1001)).unwrap_err().code,
            "bad_description"
        );
    }

    #[test]
    fn clearing_fields() {
        assert_eq!(clearable_id(None).unwrap(), None);
        assert_eq!(clearable_id(Some("")).unwrap(), Some(None));
        assert_eq!(clearable_time(None).unwrap(), None);
        assert_eq!(clearable_time(Some(" ")).unwrap(), Some(None));
        assert!(
            clearable_time(Some("2027-01-01T00:00:00Z"))
                .unwrap()
                .flatten()
                .is_some()
        );
        assert_eq!(
            clearable_time(Some("tomorrow")).unwrap_err().code,
            "bad_time"
        );
    }

    #[test]
    fn claim_windows() {
        let now = Utc::now();
        let mut row = EventRow {
            id: Uuid::nil(),
            slug: "e".into(),
            title: "E".into(),
            description: String::new(),
            banner_image_id: None,
            set_id: Uuid::nil(),
            state: "live".into(),
            claim_from: None,
            claim_until: None,
            claim_role_id: None,
            claim_needs_role: false,
            created_by: None,
            created_at: now,
            updated_at: now,
        };
        // No window: no claim.
        assert!(!row.claim_open(now));
        row.claim_from = Some(now - Duration::hours(1));
        assert!(row.claim_open(now));
        row.claim_until = Some(now);
        assert!(!row.claim_open(now), "the end is exclusive");
        row.claim_until = Some(now + Duration::hours(1));
        assert!(row.claim_open(now));
        row.state = "ended".into();
        assert!(!row.claim_open(now));
        row.state = "draft".into();
        assert!(!row.claim_open(now));
        // Its claim role was deleted: closed, not open to everyone.
        row.state = "live".into();
        row.claim_needs_role = true;
        assert!(!row.claim_open(now));
        row.claim_role_id = Some(Uuid::nil());
        assert!(row.claim_open(now));
        assert!(window_ok(Some(now), Some(now)).is_err());
        assert!(window_ok(Some(now), None).is_ok());
    }
}
