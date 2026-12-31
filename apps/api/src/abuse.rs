//! Reports, takedowns and account restrictions. `docs/takedown.md` describes
//! the process for people outside cyex.tv.
//!
//! - **Report:** signed-in users report an emote they can see, or another account's custom
//!   profile picture (ADR 0054) or offline screen (ADR 0093), with a reason; at most 10 an hour in all and one open report per
//!   emote or picture each. Moderators (`emotes.review`, `emotes.takedown` or `reports.manage`)
//!   see the queue and dismiss reports; taking an emote down needs `emotes.takedown`, removing a
//!   reported picture `avatars.remove`, a reported offline screen `offline_screens.remove`.
//! - **Takedown:** the image is taken down wherever it is used, since uploads of the same file
//!   share it: every emote made from it, deleted and merged ones included, becomes `taken_down`
//!   and leaves every set (clients get `emote.updated` and `set.emote_removed`), its file is
//!   blocked (`blocklist`), its owners are notified, open reports on it are closed, and the worker
//!   deletes the files and purges the CDN (`files.delete`). All in one transaction, audited. In
//!   more than `emotes::INLINE_SLOTS` set slots, the emotes are hidden at once and the worker
//!   takes them out of the sets (`emotes::CLEAR_JOB`).
//! - **One emote only:** a report can also end with that emote rejected (`emotes.review`) or
//!   deleted (`emotes.delete_any`) alone, for one whose name is the problem: other emotes made
//!   from the same file stay.
//! - **Blocked files:** staff see the list (`emotes.blocks_view`) and can take a file off it
//!   again (`emotes.blocks_lift`).
//! - **Restrict:** staff stop an account from uploading (`users.restrict_uploads`), from filing
//!   reports and tickets (`users.restrict_tickets`), from filing bug reports
//!   (`users.restrict_bug_reports`, ADR 0062), or block it outright (`users.block`: no sign-in,
//!   sessions ended); `users.restrict` does them all. Each restriction has a reason and
//!   lasts for good or until a time; the API treats one whose time has passed as gone. Every one
//!   placed or lifted is kept in `account_restrictions` and audited. The owner can't be
//!   restricted, and nobody restricts an account whose highest role is at or above their own.

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap};

use async_graphql::SimpleObject;
use axum::http::StatusCode;
use chrono::Utc;
use cyex_tv_auth::Caller;
use cyex_tv_db::accounts::Hold;
use cyex_tv_db::{
    DbError, accounts, avatars as avatars_db, blocklist, emotes, files, ids, jobs, karma,
    notifications, reads, reports, sessions, sets,
};
use cyex_tv_shared::error::{ApiError, ApiResult};
use cyex_tv_shared::model::{
    AccountReports, AccountStatus, AccountSummary, AdminAccount, BatchOutcome, Emote, EmoteState,
    EventType, FileEmote, Notification, Report, ReportAction, ReportKind, ReportQueue, ReportState,
    ReportedPicture, Restriction, RestrictionInput, RestrictionKind, TransferRequestState,
};
use cyex_tv_shared::permissions;
use cyex_tv_shared::text;
use serde_json::{Value, json};
use sqlx::{Connection, PgConnection};
use uuid::Uuid;

use crate::admin::{actor, rule};
use crate::catalog::require_any;
use crate::catalog::{
    db_error, forbidden, load_set, not_found, parse_id, publish_emote_left, publish_member_event,
};
use crate::errors::{Audit, record_audit};
use crate::errors::{bad, conflict, sqlx_error};
use crate::paging::Paged;
use crate::state::AppState;
use crate::views;

/// Reports one account may file per hour.
pub const REPORTS_PER_HOUR: i64 = 10;
/// The worker job that deletes a taken-down file's objects and purges the CDN.
pub const DELETE_JOB: &str = "files.delete";
/// Other accounts' emotes with the same file that one report, or one lookup by file, lists.
pub const SAME_FILE_MAX: i64 = 50;
/// The most emotes of one owner a takedown costs them and tells them about, one by one.
const CHARGED_PER_OWNER: usize = 25;
/// The most emote IDs one takedown's audit row lists.
const AUDITED_IDS: usize = 100;

pub(crate) fn text(raw: &str, what: &'static str) -> ApiResult<String> {
    let t = raw.trim();
    let len = t.chars().count();
    if len == 0 || len > 500 || text::has_unsafe(t, true) {
        return Err(bad(
            "bad_reason",
            format!("Enter a {what} between 1 and 500 characters."),
        ));
    }
    Ok(t.to_owned())
}

fn state_of(raw: &str) -> ReportState {
    match raw {
        "dismissed" => ReportState::Dismissed,
        "actioned" => ReportState::Actioned,
        _ => ReportState::Open,
    }
}

/// A moderator: `emotes.review`, `emotes.takedown` or `reports.manage`.
async fn moderator(conn: &mut PgConnection, caller: &Caller) -> ApiResult<()> {
    require_any(
        conn,
        caller,
        &[
            permissions::EMOTES_REVIEW,
            permissions::EMOTES_TAKEDOWN,
            permissions::REPORTS_MANAGE,
        ],
    )
    .await
}

/// The emotes reported, by ID, in one query. Taken-down and deleted emotes included: moderators
/// need to see what was reported.
async fn emote_views(
    state: &AppState,
    conn: &mut PgConnection,
    ids: &[Uuid],
) -> ApiResult<HashMap<Uuid, Emote>> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rows: Vec<reads::EmoteRow> = sqlx::query_as(
        "SELECT e.id, e.owner_account_id AS owner, e.name, e.zero_width, e.private,
                e.unlisted, e.nsfw, e.animated, e.state, e.listing_review, e.personal_review,
                e.listing_requested, e.created_at, e.deleted_at, f.sha256, f.variants,
                (f.processing_failed_at IS NOT NULL) AS processing_failed
         FROM emotes e LEFT JOIN files f ON f.id = e.file_id WHERE e.id = ANY($1)",
    )
    .bind(ids)
    .fetch_all(&mut *conn)
    .await
    .map_err(sqlx_error)?;
    let built = views::emotes(conn, &rows, &state.cdn_url)
        .await
        .map_err(db_error)?;
    Ok(rows.iter().map(|r| r.id).zip(built).collect())
}

async fn emote_view(
    state: &AppState,
    conn: &mut PgConnection,
    id: Uuid,
) -> ApiResult<Option<Emote>> {
    Ok(emote_views(state, conn, &[id]).await?.remove(&id))
}

/// Emotes as rows of a "made from the same file" list, by ID.
async fn file_emotes(
    conn: &mut PgConnection,
    wanted: &[Uuid],
) -> ApiResult<HashMap<Uuid, FileEmote>> {
    let rows = emotes::get_any(conn, wanted).await.map_err(db_error)?;
    let owners: Vec<Uuid> = rows.iter().filter_map(|e| e.owner_account_id).collect();
    let names = reads::summaries(conn, &owners).await.map_err(db_error)?;
    Ok(rows
        .into_iter()
        .map(|e| {
            let view = FileEmote {
                id: ids::to_text(e.id),
                name: e.name,
                state: e.state,
                deleted: e.deleted_at.is_some(),
                owner: e
                    .owner_account_id
                    .and_then(|o| names.get(&o))
                    .map(AccountSummary::from),
            };
            (e.id, view)
        })
        .collect())
}

/// Other accounts' emotes made from the same file as each of `wanted`: what a takedown of it
/// takes along, and afterwards what it took.
async fn same_file(
    conn: &mut PgConnection,
    wanted: &[Uuid],
) -> ApiResult<HashMap<Uuid, Vec<FileEmote>>> {
    let pairs = emotes::others_with_file(conn, wanted, SAME_FILE_MAX)
        .await
        .map_err(db_error)?;
    let others: Vec<Uuid> = pairs.iter().map(|(_, other)| *other).collect();
    let views = file_emotes(conn, &others).await?;
    let mut out: HashMap<Uuid, Vec<FileEmote>> = HashMap::new();
    for (of, other) in pairs {
        if let Some(view) = views.get(&other) {
            out.entry(of).or_default().push(view.clone());
        }
    }
    Ok(out)
}

/// Every emote made from the file with this sha256 (part of its CDN address), whatever its state
/// and deleted ones included, newest first: how staff find what a reported picture belongs to.
/// Needs `emotes.review`, `emotes.takedown` or `reports.manage`.
pub async fn emotes_of_file(
    state: &AppState,
    caller: &Caller,
    sha256: &str,
) -> ApiResult<Vec<FileEmote>> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    moderator(&mut conn, caller).await?;
    let sha256 = crate::review::parse_sha256(sha256)?;
    let found = emotes::with_sha256(&mut conn, &sha256, SAME_FILE_MAX)
        .await
        .map_err(db_error)?;
    let mut views = file_emotes(&mut conn, &found).await?;
    Ok(found.iter().filter_map(|id| views.remove(id)).collect())
}

/// The pictures reported, by report: the picture, who uploaded it, whether it is still their
/// current one and whether its file is blocked. A picture that is gone has none.
async fn picture_views(
    conn: &mut PgConnection,
    rows: &[reports::Report],
) -> ApiResult<HashMap<Uuid, ReportedPicture>> {
    let avatar_ids: Vec<Uuid> = rows.iter().filter_map(|r| r.avatar_id).collect();
    if avatar_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let found = avatars_db::get_many(conn, &avatar_ids)
        .await
        .map_err(db_error)?;
    let owners: Vec<Uuid> = found.iter().map(|a| a.account_id).collect();
    let names = reads::summaries(conn, &owners).await.map_err(db_error)?;
    let current: HashMap<Uuid, Uuid> = avatars_db::currents(conn, &owners)
        .await
        .map_err(db_error)?
        .into_iter()
        .collect();
    let hashes: Vec<Vec<u8>> = found.iter().map(|a| a.sha256.clone()).collect();
    let blocked = avatars_db::blocked_among(conn, &hashes)
        .await
        .map_err(db_error)?;
    Ok(found
        .iter()
        .map(|a| {
            (
                a.id,
                ReportedPicture {
                    picture: crate::avatars::picture(a, true),
                    account: names.get(&a.account_id).map(AccountSummary::from),
                    current: current.get(&a.account_id) == Some(&a.id),
                    sha256: avatars_db::hex(&a.sha256),
                    blocked: blocked.contains(&a.sha256),
                },
            )
        })
        .collect())
}

async fn report_views(
    state: &AppState,
    conn: &mut PgConnection,
    rows: &[reports::Report],
) -> ApiResult<Vec<Report>> {
    let emote_ids: Vec<Uuid> = rows.iter().filter_map(|r| r.emote_id).collect();
    let emotes = emote_views(state, conn, &emote_ids).await?;
    let shared = same_file(conn, &emote_ids).await?;
    let pictures = picture_views(conn, rows).await?;
    let screen_ids: Vec<Uuid> = rows.iter().filter_map(|r| r.offline_screen_id).collect();
    let screens = crate::offline_screens::report_views(state, conn, &screen_ids).await?;
    Ok(rows
        .iter()
        .map(|r| Report {
            id: ids::to_text(r.id),
            kind: match r.kind.as_str() {
                "avatar" => ReportKind::Picture,
                "offline_screen" => ReportKind::OfflineScreen,
                _ => ReportKind::Emote,
            },
            emote: r.emote_id.and_then(|id| emotes.get(&id).cloned()),
            same_file: r
                .emote_id
                .and_then(|id| shared.get(&id).cloned())
                .unwrap_or_default(),
            picture: r.avatar_id.and_then(|id| pictures.get(&id).cloned()),
            offline_screen: r.offline_screen_id.and_then(|id| screens.get(&id).cloned()),
            reporter_id: r.reporter_id.map(ids::to_text),
            reason: r.reason.clone(),
            state: state_of(&r.state),
            resolution: r.resolution.clone(),
            created_at: views::time(r.created_at),
            resolved_at: r.resolved_at.map(views::time),
        })
        .collect())
}

async fn report_view(
    state: &AppState,
    conn: &mut PgConnection,
    r: &reports::Report,
) -> ApiResult<Report> {
    let mut built = report_views(state, conn, std::slice::from_ref(r)).await?;
    built.pop().ok_or_else(ApiError::internal)
}

// Reports

/// Whether the caller may file a report now: not stopped from filing reports and tickets, their
/// roles allow `reports.file`, and under the hourly cap (every kind of report counts together).
/// Call it in the transaction that files the report: one at a time per account until it ends, so
/// reports sent at once can't all pass the count.
pub(crate) async fn may_report(conn: &mut PgConnection, caller: &Caller) -> ApiResult<()> {
    let me = accounts::get(conn, caller.account_id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    if me.tickets_blocked_at.is_some() {
        let message = match me.tickets_blocked_until {
            Some(until) => format!(
                "Your account can't file reports until {}.",
                until.format("%Y/%m/%d %H:%M UTC")
            ),
            None => "Your account can't file reports.".to_owned(),
        };
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "tickets_blocked",
            &message,
        ));
    }
    // Everyone may report through the User role, unless a more senior role denies it.
    if !crate::catalog::holds(conn, caller, permissions::REPORTS_FILE).await? {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "forbidden",
            "Your roles don't allow filing reports.",
        ));
    }
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('reports:' || $1::text, 0))")
        .bind(caller.account_id)
        .execute(&mut *conn)
        .await
        .map_err(sqlx_error)?;
    let recent = reports::count_by_since(
        conn,
        caller.account_id,
        Utc::now() - chrono::Duration::hours(1),
    )
    .await
    .map_err(db_error)?;
    if recent >= REPORTS_PER_HOUR {
        return Err(ApiError::new(
            StatusCode::TOO_MANY_REQUESTS,
            "rate_limited",
            "Too many reports. Try again in an hour.",
        )
        .retry_after(3600));
    }
    Ok(())
}

pub async fn report(
    state: &AppState,
    caller: &Caller,
    emote_id: &str,
    reason: &str,
) -> ApiResult<Report> {
    let reason = text(reason, "reason")?;
    // Only what the caller can see can be reported.
    if crate::moderation::emote_in_chat(state, caller, emote_id)
        .await?
        .is_none()
    {
        return Err(not_found());
    }
    let emote_id = parse_id(emote_id)?;
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    may_report(&mut tx, caller).await?;
    let created = match reports::create(&mut tx, emote_id, caller.account_id, &reason).await {
        Ok(r) => r,
        Err(DbError::AlreadyInSet) => {
            return Err(conflict(
                "already_reported",
                "You've already reported this emote. A moderator will review it.",
            ));
        }
        Err(err) => return Err(db_error(err)),
    };
    tx.commit().await.map_err(sqlx_error)?;
    report_view(state, &mut conn, &created).await
}

/// Reports another account's custom profile picture, the one everyone sees now (set, ready,
/// the account a subscriber and not blocked), as the account's picture is read for anyone. The
/// report points at that `account_avatars` row, so it stands when the account switches pictures.
/// Not your own; the same gates and hourly cap as emote reports; one open report per picture.
pub async fn report_picture(
    state: &AppState,
    caller: &Caller,
    account_id: &str,
    reason: &str,
) -> ApiResult<Report> {
    let reason = text(reason, "reason")?;
    let account = parse_id(account_id)?;
    if account == caller.account_id {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "own_account",
            "You can't report your own picture.",
        ));
    }
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    may_report(&mut tx, caller).await?;
    let shown = avatars_db::shown(&mut tx, account)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    let created =
        match reports::create_avatar(&mut tx, shown.id, &shown.sha256, caller.account_id, &reason)
            .await
        {
            Ok(r) => r,
            Err(DbError::AlreadyInSet) => {
                return Err(conflict(
                    "already_reported",
                    "You've already reported this picture. A moderator will review it.",
                ));
            }
            Err(err) => return Err(db_error(err)),
        };
    tx.commit().await.map_err(sqlx_error)?;
    report_view(state, &mut conn, &created).await
}

pub async fn queue(
    state: &AppState,
    caller: &Caller,
    page: Option<u32>,
    per_page: Option<u32>,
) -> ApiResult<ReportQueue> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    moderator(&mut conn, caller).await?;
    let paged = Paged::ReportQueue.paging(page, per_page);
    let (rows, total) = reports::open(&mut conn, paged.limit, paged.offset)
        .await
        .map_err(db_error)?;
    let items = report_views(state, &mut conn, &rows).await?;
    Ok(ReportQueue {
        items,
        total: u64::try_from(total).unwrap_or(0),
    })
}

/// Ends one report. `seen` is what the reviewer saw of the emote: rejecting it is refused
/// (`not_pending`) when its name or tags changed since, as on the review page.
pub async fn resolve(
    state: &AppState,
    caller: &Caller,
    id: &str,
    action: ReportAction,
    note: Option<&str>,
    seen: crate::moderation::Seen<'_>,
) -> ApiResult<Report> {
    let id = parse_id(id)?;
    let note = note.map(|n| text(n, "note")).transpose()?;
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    moderator(&mut conn, caller).await?;
    let found = reports::get(&mut conn, id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    if found.state != "open" {
        return Err(conflict(
            "not_open",
            "This report has already been resolved.",
        ));
    }
    drop(conn);
    // What each action fits: removing a picture is for the other kinds, dismissing for all.
    let picture = found.kind != "emote";
    let for_emotes = matches!(
        action,
        ReportAction::TakeDown | ReportAction::RejectEmote | ReportAction::DeleteEmote
    );
    if (for_emotes && picture) || (action == ReportAction::RemovePicture && !picture) {
        return Err(bad(
            "bad_report_action",
            "That action doesn't fit this kind of report.",
        ));
    }
    match action {
        ReportAction::Dismiss => {
            let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
            let mut tx = conn.begin().await.map_err(sqlx_error)?;
            let done =
                reports::resolve(&mut tx, id, "dismissed", caller.account_id, note.as_deref())
                    .await
                    .map_err(db_error)?
                    .ok_or_else(|| {
                        conflict("not_open", "This report has already been resolved.")
                    })?;
            record_audit(
                &mut tx,
                caller.account_id,
                Audit::new("report.dismissed", "report", &ids::to_text(id)).change(
                    None,
                    Some(json!({
                        "emote_id": found.emote_id.map(ids::to_text),
                        "avatar_id": found.avatar_id.map(ids::to_text),
                        "offline_screen_id": found.offline_screen_id.map(ids::to_text),
                        "note": note,
                    })),
                ),
            )
            .await?;
            tx.commit().await.map_err(sqlx_error)?;
            report_view(state, &mut conn, &done).await
        }
        ReportAction::TakeDown => {
            // Not the reporter's words: the owners are told this reason.
            let reason = note.unwrap_or_else(|| "Taken down after a report.".to_owned());
            let emote_id = found.emote_id.ok_or_else(ApiError::internal)?;
            takedown(state, caller, &ids::to_text(emote_id), &reason).await?;
            let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
            let done = reports::get(&mut conn, id)
                .await
                .map_err(db_error)?
                .ok_or_else(not_found)?;
            report_view(state, &mut conn, &done).await
        }
        ReportAction::RejectEmote | ReportAction::DeleteEmote => {
            let emote_id = found.emote_id.ok_or_else(ApiError::internal)?;
            let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
            let mut tx = conn.begin().await.map_err(sqlx_error)?;
            // Its own permission first, then as the review page or the emote's page does it.
            let done = if action == ReportAction::RejectEmote {
                require_any(&mut tx, caller, &[permissions::EMOTES_REVIEW]).await?;
                let why = note.as_deref();
                crate::moderation::reject_in(state, &mut tx, caller, emote_id, why, seen).await?;
                "Listing denied after a report."
            } else {
                require_any(&mut tx, caller, &[permissions::EMOTES_DELETE_ANY]).await?;
                let why = note.as_deref();
                let slots = emotes::INLINE_SLOTS;
                if !crate::moderation::delete_in(state, &mut tx, caller, emote_id, why, slots)
                    .await?
                {
                    return Err(not_found());
                }
                "Deleted after a report."
            };
            let resolution = note.as_deref().unwrap_or(done);
            reports::action_all(&mut tx, &[emote_id], caller.account_id, resolution)
                .await
                .map_err(db_error)?;
            tx.commit().await.map_err(sqlx_error)?;
            let done = reports::get(&mut conn, id)
                .await
                .map_err(db_error)?
                .ok_or_else(not_found)?;
            report_view(state, &mut conn, &done).await
        }
        ReportAction::RemovePicture => {
            // Not the reporter's words: the owner is told this reason.
            let why = note.unwrap_or_else(|| "Removed after a report.".to_owned());
            let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
            let mut tx = conn.begin().await.map_err(sqlx_error)?;
            // The report is closed as actioned by the removal itself; a report the picture's
            // owner deleted it under is closed already, so `picture_gone` says what happened.
            if found.kind == "offline_screen" {
                let screen = found.offline_screen_id;
                crate::offline_screens::remove_reported(state, &mut tx, caller, screen, &why)
                    .await?;
            } else {
                crate::avatars::remove_reported(state, &mut tx, caller, found.avatar_id, &why)
                    .await?;
            }
            tx.commit().await.map_err(sqlx_error)?;
            let done = reports::get(&mut conn, id)
                .await
                .map_err(db_error)?
                .ok_or_else(not_found)?;
            report_view(state, &mut conn, &done).await
        }
    }
}

/// Dismisses up to 100 open reports with one note, in one transaction, each with its own
/// `report.dismissed` audit row as a single dismissal has. Reports already resolved (or unknown)
/// are left alone and listed in `failed`. Takedowns stay one at a time. Needs `emotes.review`,
/// `emotes.takedown` or `reports.manage`.
pub async fn dismiss_many(
    state: &AppState,
    caller: &Caller,
    raw_ids: &[String],
    note: Option<&str>,
) -> ApiResult<BatchOutcome> {
    let wanted = crate::moderation::batch_ids(raw_ids)?;
    let note = note
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(|n| text(n, "note"))
        .transpose()?;
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    moderator(&mut tx, caller).await?;
    let mut out = BatchOutcome::default();
    for (raw, id) in wanted {
        let Some(id) = id else {
            out.failed
                .push(crate::moderation::batch_failure(&raw, &not_found()));
            continue;
        };
        let Some(done) =
            reports::resolve(&mut tx, id, "dismissed", caller.account_id, note.as_deref())
                .await
                .map_err(db_error)?
        else {
            let err = match reports::get(&mut tx, id).await.map_err(db_error)? {
                Some(_) => conflict("not_open", "This report has already been resolved."),
                None => not_found(),
            };
            out.failed
                .push(crate::moderation::batch_failure(&raw, &err));
            continue;
        };
        record_audit(
            &mut tx,
            caller.account_id,
            Audit::new("report.dismissed", "report", &ids::to_text(id)).change(
                None,
                Some(json!({
                    "emote_id": done.emote_id.map(ids::to_text),
                    "avatar_id": done.avatar_id.map(ids::to_text),
                    "offline_screen_id": done.offline_screen_id.map(ids::to_text),
                    "note": note,
                    "batch": true,
                })),
            ),
        )
        .await?;
        out.done.push(ids::to_text(id));
    }
    tx.commit().await.map_err(sqlx_error)?;
    Ok(out)
}

// Takedown

/// Takes an emote's image down everywhere, whatever state the emote is in. Needs
/// `emotes.takedown`.
pub async fn takedown(
    state: &AppState,
    caller: &Caller,
    id: &str,
    reason: &str,
) -> ApiResult<Emote> {
    let id = parse_id(id)?;
    let reason = text(reason, "reason")?;
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    require_any(&mut tx, caller, &[permissions::EMOTES_TAKEDOWN]).await?;
    let file_id = emotes::file_of(&mut tx, id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    // The file first: an upload of the same bytes that is under way ends before the emotes made
    // from them are read.
    if let Some(file_id) = file_id {
        files::lock(&mut tx, file_id).await.map_err(db_error)?;
    }
    let target = emotes::lock_any(&mut tx, id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    if target.state == EmoteState::TakenDown {
        return Err(conflict(
            "already_taken_down",
            "This emote has already been taken down.",
        ));
    }
    // Everyone's uploads of the same image go too.
    let affected = match file_id {
        Some(file_id) => emotes::lock_by_file(&mut tx, file_id)
            .await
            .map_err(db_error)?,
        None => vec![target.clone()],
    };
    let affected_ids: Vec<Uuid> = affected.iter().map(|e| e.id).collect();

    let held = emotes::in_sets(&mut tx, &affected_ids)
        .await
        .map_err(db_error)?;
    let later = emotes::in_many_sets(&mut tx, &held, emotes::INLINE_SLOTS)
        .await
        .map_err(db_error)?;
    if later {
        emotes::defer_set_versions(&mut tx, true)
            .await
            .map_err(db_error)?;
        emotes::clear_later(&mut tx, &held)
            .await
            .map_err(db_error)?;
    } else {
        for emote in &held {
            leave_sets(&mut tx, *emote).await?;
        }
    }
    emotes::take_down(&mut tx, &affected_ids)
        .await
        .map_err(db_error)?;
    for emote in charged(&affected, id) {
        let Some(owner) = emote.owner_account_id else {
            continue;
        };
        // A takedown costs each owner karma (ADR 0041), once: not again for one staff deleted.
        let counted = emote.deleted_at.is_some()
            && karma::removal_counted(&mut tx, owner, emote.id)
                .await
                .map_err(db_error)?;
        if !counted {
            crate::karma::penalize(
                state,
                &mut tx,
                Some(owner),
                Some(emote.id),
                caller.account_id,
                crate::karma::Penalty::Removed,
            )
            .await?;
        }
        notifications::create(
            &mut tx,
            owner,
            "emote.taken_down",
            &json!({ "emote_id": ids::to_text(emote.id), "name": emote.name, "reason": reason }),
        )
        .await
        .map_err(db_error)?;
    }

    // Block the image, so it can't come back.
    if let Some(file_id) = file_id {
        // Cut to what the list holds: the reason alone may be as long as that.
        let blocked_for: String = format!("takedown: {reason}").chars().take(500).collect();
        blocklist::block_file(&mut tx, file_id, &blocked_for, caller.account_id)
            .await
            .map_err(db_error)?;
        jobs::enqueue(
            &mut tx,
            DELETE_JOB,
            &json!({ "file_id": ids::to_text(file_id) }),
            jobs::REMOVAL_ATTEMPTS,
        )
        .await
        .map_err(db_error)?;
    }
    reports::action_all(&mut tx, &affected_ids, caller.account_id, &reason)
        .await
        .map_err(db_error)?;
    let live: Vec<Uuid> = affected
        .iter()
        .filter(|e| e.deleted_at.is_none())
        .map(|e| e.id)
        .collect();
    crate::moderation::forget_reads(&mut tx, &live).await?;
    record_audit(
        &mut tx,
        caller.account_id,
        Audit::new("emote.taken_down", "emote", &ids::to_text(id)).change(
            Some(json!({ "state": target.state })),
            Some(json!({
                "state": EmoteState::TakenDown,
                "reason": reason,
                "emotes": affected_ids
                    .iter()
                    .take(AUDITED_IDS)
                    .map(|e| ids::to_text(*e))
                    .collect::<Vec<_>>(),
                "emote_count": affected_ids.len(),
            })),
        ),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    emote_view(state, &mut conn, id)
        .await?
        .ok_or_else(not_found)
}

/// Takes an emote out of every set, with the events: clients showing it hear first that it
/// changed, then that it left each set.
async fn leave_sets(conn: &mut PgConnection, emote: Uuid) -> ApiResult<()> {
    for set_id in emotes::sets_containing(conn, emote)
        .await
        .map_err(db_error)?
    {
        let set = load_set(conn, set_id).await?;
        publish_member_event(conn, &set, EventType::EmoteUpdated, emote, None).await?;
    }
    for (set_id, name) in emotes::remove_from_all_sets(conn, emote)
        .await
        .map_err(db_error)?
    {
        let set = sets::get(conn, set_id)
            .await
            .map_err(db_error)?
            .ok_or_else(not_found)?;
        publish_emote_left(conn, &set, emote, &name).await?;
    }
    Ok(())
}

/// The emotes a takedown costs their owner and tells them about: each one that isn't deleted, and
/// for an owner with only deleted ones the `target`, else their newest. At most
/// [`CHARGED_PER_OWNER`] an owner, since one account can have made very many from one file.
fn charged(affected: &[emotes::Emote], target: Uuid) -> Vec<&emotes::Emote> {
    let mut by_owner: BTreeMap<Uuid, Vec<&emotes::Emote>> = BTreeMap::new();
    for emote in affected {
        if emote.state != EmoteState::TakenDown
            && let Some(owner) = emote.owner_account_id
        {
            by_owner.entry(owner).or_default().push(emote);
        }
    }
    let mut out = Vec::new();
    for mut theirs in by_owner.into_values() {
        // The target first, then live ones, then the newest.
        theirs.sort_by_key(|e| (e.id != target, e.deleted_at.is_some(), Reverse(e.id)));
        if theirs.iter().any(|e| e.deleted_at.is_none()) {
            theirs.retain(|e| e.deleted_at.is_none());
            theirs.truncate(CHARGED_PER_OWNER);
        } else {
            theirs.truncate(1);
        }
        out.extend(theirs);
    }
    out
}

/// [`takedown`], with the other accounts' emotes that were made from the file and so went too.
pub async fn takedown_with_others(
    state: &AppState,
    caller: &Caller,
    id: &str,
    reason: &str,
) -> ApiResult<(Emote, Vec<FileEmote>)> {
    let taken = takedown(state, caller, id, reason).await?;
    let id = parse_id(id)?;
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let others = same_file(&mut conn, &[id]).await?.remove(&id);
    Ok((taken, others.unwrap_or_default()))
}

// Blocked files

/// A picture file nobody can upload as an emote, or import, because an emote made from it was
/// taken down (`blockedEmoteFiles`).
#[derive(Clone, Debug, PartialEq, Eq, SimpleObject)]
pub struct BlockedEmoteFile {
    pub id: String,
    /// The file's SHA-256, as hex: part of its CDN address. Empty for an old entry that only
    /// knows how the picture looks.
    pub sha256: Option<String>,
    pub reason: String,
    /// A taken-down emote made from the file, if there still is one.
    pub emote_id: Option<String>,
    pub emote_name: Option<String>,
    pub created_at: String,
    pub created_by: Option<AccountSummary>,
}

/// A page of the blocked emote files, newest first.
#[derive(Clone, Debug, PartialEq, Eq, SimpleObject)]
pub struct BlockedEmoteFiles {
    pub items: Vec<BlockedEmoteFile>,
    pub total: u64,
}

/// The blocked emote files, or with `sha256` the one with that hash. Needs `emotes.blocks_view`.
pub async fn blocked_files(
    state: &AppState,
    caller: &Caller,
    sha256: Option<&str>,
    page: Option<u32>,
    per_page: Option<u32>,
) -> ApiResult<BlockedEmoteFiles> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    require_any(&mut conn, caller, &[permissions::EMOTES_BLOCKS_VIEW]).await?;
    let sha256 = sha256.map(crate::review::parse_sha256).transpose()?;
    let paged = Paged::ReportQueue.paging(page, per_page);
    let (rows, total) = blocklist::list(&mut conn, sha256.as_ref(), paged.limit, paged.offset)
        .await
        .map_err(db_error)?;
    let people: Vec<Uuid> = rows.iter().filter_map(|b| b.created_by).collect();
    let names = reads::summaries(&mut conn, &people)
        .await
        .map_err(db_error)?;
    Ok(BlockedEmoteFiles {
        items: rows
            .into_iter()
            .map(|b| BlockedEmoteFile {
                id: ids::to_text(b.id),
                sha256: b.sha256.as_deref().map(avatars_db::hex),
                reason: b.reason,
                emote_id: b.emote_id.map(ids::to_text),
                emote_name: b.emote_name,
                created_at: views::time(b.created_at),
                created_by: b
                    .created_by
                    .and_then(|id| names.get(&id))
                    .map(AccountSummary::from),
            })
            .collect(),
        total: u64::try_from(total).unwrap_or(0),
    })
}

/// Takes a file off the block list: it can be uploaded again. What was taken down stays down.
/// Needs `emotes.blocks_lift`. False when it wasn't on the list. Audited.
pub async fn lift_block(
    state: &AppState,
    caller: &Caller,
    id: &str,
    why: Option<&str>,
) -> ApiResult<bool> {
    let id = parse_id(id)?;
    let why = why
        .map(str::trim)
        .filter(|w| !w.is_empty())
        .map(|w| text(w, "reason"))
        .transpose()?;
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    require_any(&mut tx, caller, &[permissions::EMOTES_BLOCKS_LIFT]).await?;
    let Some(lifted) = blocklist::lift(&mut tx, id).await.map_err(db_error)? else {
        return Ok(false);
    };
    record_audit(
        &mut tx,
        caller.account_id,
        Audit::new("emote.block_lifted", "emote_block", &ids::to_text(id)).change(
            Some(json!({
                "sha256": lifted.sha256.as_deref().map(avatars_db::hex),
                "reason": lifted.reason,
                "emote_id": lifted.emote_id.map(ids::to_text),
            })),
            Some(json!({ "reason": why })),
        ),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(true)
}

// Restrictions

/// The longest a timed restriction may run.
pub const MAX_RESTRICTION_DAYS: i64 = 3650;

fn hold_of(kind: RestrictionKind) -> Hold {
    match kind {
        RestrictionKind::Uploads => Hold::Uploads,
        RestrictionKind::Tickets => Hold::Tickets,
        RestrictionKind::BugReports => Hold::BugReports,
        RestrictionKind::Account => Hold::Account,
    }
}

fn kind_of(hold: Hold) -> RestrictionKind {
    match hold {
        Hold::Uploads => RestrictionKind::Uploads,
        Hold::Tickets => RestrictionKind::Tickets,
        Hold::BugReports => RestrictionKind::BugReports,
        Hold::Account => RestrictionKind::Account,
    }
}

/// The permission that places or lifts `hold`, besides `users.restrict` (which does them all).
fn permission_for(hold: Hold) -> &'static str {
    match hold {
        Hold::Uploads => permissions::USERS_RESTRICT_UPLOADS,
        Hold::Tickets => permissions::USERS_RESTRICT_TICKETS,
        Hold::BugReports => permissions::USERS_RESTRICT_BUG_REPORTS,
        Hold::Account => permissions::USERS_BLOCK,
    }
}

/// Every permission that can see an account's restrictions.
const SEE_RESTRICTIONS: [&str; 6] = [
    permissions::USERS_VIEW,
    permissions::USERS_RESTRICT,
    permissions::USERS_RESTRICT_UPLOADS,
    permissions::USERS_RESTRICT_TICKETS,
    permissions::USERS_RESTRICT_BUG_REPORTS,
    permissions::USERS_BLOCK,
];

async fn sees_restrictions(conn: &mut PgConnection, caller: &Caller) -> ApiResult<bool> {
    let held = crate::catalog::permissions_of(conn, caller).await?;
    Ok(caller.owner || SEE_RESTRICTIONS.iter().any(|p| held.iter().any(|h| h == p)))
}

pub(crate) fn status_of(account: &accounts::Account) -> AccountStatus {
    AccountStatus {
        id: ids::to_text(account.id),
        uploads_blocked: account.restricted_at.is_some(),
        blocked: account.blocked_at.is_some(),
        tickets_blocked: account.tickets_blocked_at.is_some(),
        uploads_blocked_until: account.restricted_until.map(views::time),
        blocked_until: account.blocked_until.map(views::time),
        tickets_blocked_until: account.tickets_blocked_until.map(views::time),
        bug_reports_blocked: account.bug_reports_blocked_at.is_some(),
        bug_reports_blocked_until: account.bug_reports_blocked_until.map(views::time),
    }
}

/// A restriction's end: in the future and at most ten years out, or `None` for good.
pub(crate) fn until(raw: Option<&str>) -> ApiResult<Option<chrono::DateTime<Utc>>> {
    let Some(raw) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let at = chrono::DateTime::parse_from_rfc3339(raw)
        .map(|t| t.with_timezone(&Utc))
        .map_err(|_| {
            bad(
                "bad_time",
                "until must be a time like 2026-11-17T00:00:00Z.",
            )
        })?;
    let now = Utc::now();
    if at <= now {
        return Err(bad("bad_time", "End time must be in the future."));
    }
    if at > now + chrono::Duration::days(MAX_RESTRICTION_DAYS) {
        return Err(bad(
            "bad_time",
            "Restrictions can last up to 10 years. Leave the end time empty for a permanent restriction.",
        ));
    }
    Ok(Some(at))
}

/// Not erased. An account waiting for its deletion can be restricted and blocked like any other:
/// signing in brings it back (ADR 0019).
pub(crate) fn still_there(account: &accounts::Account) -> bool {
    account.deleted_at.is_none() || account.erase_after.is_some()
}

/// Who may restrict `account_id` for `holds`: the owner can't be, nobody acts on their own account
/// or one at or above their own highest role, and each hold needs its permission (or
/// `users.restrict`).
async fn may_restrict(
    state: &AppState,
    conn: &mut PgConnection,
    caller: &Caller,
    account_id: Uuid,
    holds_wanted: &[Hold],
) -> ApiResult<accounts::Account> {
    let held = crate::catalog::permissions_of(conn, caller).await?;
    let has = |p: &str| caller.owner || held.iter().any(|h| h == p);
    if holds_wanted.is_empty() && !has(permissions::USERS_RESTRICT) {
        return Err(forbidden("Requires users.restrict."));
    }
    for hold in holds_wanted {
        if !has(permissions::USERS_RESTRICT) && !has(permission_for(*hold)) {
            return Err(forbidden(&format!(
                "Requires users.restrict or {}.",
                permission_for(*hold)
            )));
        }
    }
    let before = accounts::get(conn, account_id)
        .await
        .map_err(db_error)?
        .filter(still_there)
        .ok_or_else(not_found)?;
    if state
        .auth
        .is_owner(conn, account_id)
        .await
        .map_err(ApiError::from)?
    {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "owner_protected",
            "The owner's account can't be restricted.",
        ));
    }
    // Nobody places, changes or lifts their own holds: lifting one would undo what someone
    // more senior decided.
    if account_id == caller.account_id {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "own_account",
            "You can't change restrictions on your own account.",
        ));
    }
    let target_highest = cyex_tv_db::roles::highest_position(conn, account_id)
        .await
        .map_err(db_error)?;
    actor(conn, caller)
        .await?
        .may_act_on(target_highest)
        .map_err(rule)?;
    Ok(before)
}

fn snapshot(a: &accounts::Account) -> Value {
    json!({
        "uploads_blocked": a.restricted_at.is_some(),
        "uploads_blocked_until": a.restricted_until.map(views::time),
        "tickets_blocked": a.tickets_blocked_at.is_some(),
        "tickets_blocked_until": a.tickets_blocked_until.map(views::time),
        "bug_reports_blocked": a.bug_reports_blocked_at.is_some(),
        "bug_reports_blocked_until": a.bug_reports_blocked_until.map(views::time),
        "blocked": a.blocked_at.is_some(),
        "blocked_until": a.blocked_until.map(views::time),
    })
}

/// The older switch: block or unblock uploads and the whole account, for good and without a
/// reason. Kept as it was; each change is also recorded in the account's restrictions.
pub async fn restrict(
    state: &AppState,
    caller: &Caller,
    account_id: &str,
    uploads_blocked: Option<bool>,
    blocked: Option<bool>,
) -> ApiResult<AccountStatus> {
    let account_id = parse_id(account_id)?;
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let wanted: Vec<Hold> = [
        uploads_blocked.map(|_| Hold::Uploads),
        blocked.map(|_| Hold::Account),
    ]
    .into_iter()
    .flatten()
    .collect();
    let before = may_restrict(state, &mut tx, caller, account_id, &wanted).await?;
    let mut after = before.clone();
    for (hold, on) in [(Hold::Uploads, uploads_blocked), (Hold::Account, blocked)] {
        let Some(on) = on else { continue };
        after = accounts::set_hold(&mut tx, account_id, hold, on, None)
            .await
            .map_err(db_error)?;
        if hold == Hold::Account {
            crate::cosmetics::publish_picks(&mut tx, account_id).await?;
        }
        if on {
            accounts::record_hold(
                &mut tx,
                account_id,
                hold,
                None,
                None,
                Some(caller.account_id),
            )
            .await
            .map_err(db_error)?;
            // Not when they were stopped for good already: nothing changed for them.
            if hold == Hold::Uploads
                && (before.restricted_at.is_none() || before.restricted_until.is_some())
            {
                crate::avatars::tell_uploads_stopped(&mut tx, account_id, "emote", None, None)
                    .await?;
            }
        } else {
            accounts::end_records(&mut tx, account_id, hold, Some(caller.account_id))
                .await
                .map_err(db_error)?;
        }
        if hold == Hold::Account && on {
            sessions::delete_for_account(&mut tx, account_id, None)
                .await
                .map_err(db_error)?;
            // A block ends the account's developer API keys (ADR 0033) and turns its channels'
            // webhooks off (ADR 0034).
            cyex_tv_db::api_keys::delete_for_account(&mut tx, account_id)
                .await
                .map_err(db_error)?;
            cyex_tv_db::issued_tokens::delete_for_account(&mut tx, account_id)
                .await
                .map_err(db_error)?;
            cyex_tv_db::webhooks::disable_for_account(&mut tx, account_id)
                .await
                .map_err(db_error)?;
            // And signs out everyone its developer apps signed in (ADR 0083).
            cyex_tv_db::developer_apps::end_sign_ins_for_owner(&mut tx, account_id)
                .await
                .map_err(db_error)?;
            // Nobody can sign in to cancel any more, so nothing renews.
            cyex_tv_db::polar_subscriptions::stop_renewing(&mut tx, account_id, "account_blocked")
                .await
                .map_err(db_error)?;
        }
    }
    record_audit(&mut tx, caller.account_id, Audit::new("account.restricted", "account", &ids::to_text(account_id)).change(Some(json!({ "uploads_blocked": before.restricted_at.is_some(), "blocked": before.blocked_at.is_some() })), Some(json!({ "uploads_blocked": after.restricted_at.is_some(), "blocked": after.blocked_at.is_some() }))))
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    state.key_cache.forget_account(account_id);
    Ok(status_of(&after))
}

/// Places a restriction with a reason, for good or until a time. One of the same kind that is
/// running is replaced (its end changes; its record is marked lifted). Audited
/// (`account.restriction_placed`).
pub async fn place(
    state: &AppState,
    caller: &Caller,
    account_id: &str,
    input: &RestrictionInput,
) -> ApiResult<AccountStatus> {
    let account_id = parse_id(account_id)?;
    let reason = text(&input.reason, "reason")?;
    let ends = until(input.until.as_deref())?;
    let hold = hold_of(input.kind);
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let before = may_restrict(state, &mut tx, caller, account_id, &[hold]).await?;
    let after = accounts::set_hold(&mut tx, account_id, hold, true, ends)
        .await
        .map_err(db_error)?;
    if hold == Hold::Account {
        crate::cosmetics::publish_picks(&mut tx, account_id).await?;
    }
    let record = accounts::record_hold(
        &mut tx,
        account_id,
        hold,
        Some(&reason),
        ends,
        Some(caller.account_id),
    )
    .await
    .map_err(db_error)?;
    if hold == Hold::Account {
        sessions::delete_for_account(&mut tx, account_id, None)
            .await
            .map_err(db_error)?;
        cyex_tv_db::api_keys::delete_for_account(&mut tx, account_id)
            .await
            .map_err(db_error)?;
        cyex_tv_db::issued_tokens::delete_for_account(&mut tx, account_id)
            .await
            .map_err(db_error)?;
        cyex_tv_db::webhooks::disable_for_account(&mut tx, account_id)
            .await
            .map_err(db_error)?;
        cyex_tv_db::developer_apps::end_sign_ins_for_owner(&mut tx, account_id)
            .await
            .map_err(db_error)?;
        // For good: nobody can sign in to cancel any more, so nothing renews.
        if ends.is_none() {
            cyex_tv_db::polar_subscriptions::stop_renewing(&mut tx, account_id, "account_blocked")
                .await
                .map_err(db_error)?;
        } else {
            // What runs keeps running; nothing new can be paid for.
            cyex_tv_db::polar_subscriptions::close_open_checkouts(&mut tx, account_id)
                .await
                .map_err(db_error)?;
        }
    }
    let mut after_snap = snapshot(&after);
    after_snap["kind"] = json!(hold.kind());
    after_snap["reason"] = json!(reason);
    after_snap["until"] = json!(ends.map(views::time));
    after_snap["restriction_id"] = json!(ids::to_text(record.id));
    record_audit(
        &mut tx,
        caller.account_id,
        Audit::new(
            "account.restriction_placed",
            "account",
            &ids::to_text(account_id),
        )
        .change(Some(snapshot(&before)), Some(after_snap)),
    )
    .await?;
    // As for the other pictures. Whoever may not file reports or bug reports is told when they
    // try, and a blocked account can't read its inbox.
    if hold == Hold::Uploads {
        crate::avatars::tell_uploads_stopped(&mut tx, account_id, "emote", ends, Some(&reason))
            .await?;
    }
    tx.commit().await.map_err(sqlx_error)?;
    state.key_cache.forget_account(account_id);
    Ok(status_of(&after))
}

/// Lifts a restriction early. Lifting one that isn't on changes nothing (and isn't audited).
pub async fn lift(
    state: &AppState,
    caller: &Caller,
    account_id: &str,
    kind: RestrictionKind,
    reason: Option<&str>,
) -> ApiResult<AccountStatus> {
    let account_id = parse_id(account_id)?;
    let reason = reason
        .map(str::trim)
        .filter(|r| !r.is_empty())
        .map(|r| text(r, "reason"))
        .transpose()?;
    let hold = hold_of(kind);
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let before = may_restrict(state, &mut tx, caller, account_id, &[hold]).await?;
    if hold.of(&before).0.is_none() {
        return Ok(status_of(&before));
    }
    let after = accounts::set_hold(&mut tx, account_id, hold, false, None)
        .await
        .map_err(db_error)?;
    if hold == Hold::Account {
        crate::cosmetics::publish_picks(&mut tx, account_id).await?;
    }
    accounts::end_records(&mut tx, account_id, hold, Some(caller.account_id))
        .await
        .map_err(db_error)?;
    let mut after_snap = snapshot(&after);
    after_snap["kind"] = json!(hold.kind());
    after_snap["reason"] = json!(reason);
    record_audit(
        &mut tx,
        caller.account_id,
        Audit::new(
            "account.restriction_lifted",
            "account",
            &ids::to_text(account_id),
        )
        .change(Some(snapshot(&before)), Some(after_snap)),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    state.key_cache.forget_account(account_id);
    Ok(status_of(&after))
}

/// Every restriction placed on an account, newest first (the latest 100), running or over.
/// Needs `users.restriction_history`.
pub async fn restrictions(
    state: &AppState,
    caller: &Caller,
    account_id: &str,
) -> ApiResult<Vec<Restriction>> {
    let account_id = parse_id(account_id)?;
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    require_any(&mut conn, caller, &[permissions::USERS_RESTRICTION_HISTORY]).await?;
    let account = accounts::get(&mut conn, account_id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    let rows = accounts::restrictions(&mut conn, account_id, 100)
        .await
        .map_err(db_error)?;
    let now = Utc::now();
    Ok(rows
        .into_iter()
        .filter_map(|r| {
            let hold = Hold::from_kind(&r.kind)?;
            // Running: not lifted, not past its end, and the account still holds that kind (the
            // record of an older switch-off may predate this table).
            let active = r.lifted_at.is_none()
                && r.ends_at.is_none_or(|e| e > now)
                && hold.of(&account).0.is_some();
            Some(Restriction {
                id: ids::to_text(r.id),
                kind: kind_of(hold),
                reason: r.reason,
                ends_at: r.ends_at.map(views::time),
                created_by: r.created_by.map(ids::to_text),
                created_at: views::time(r.created_at),
                lifted_at: r.lifted_at.map(views::time),
                lifted_by: r.lifted_by.map(ids::to_text),
                active,
            })
        })
        .collect())
}

/// What an account may do now. Needs `users.view`, `users.restrict` or one of the narrower
/// restrict permissions.
pub async fn status(
    state: &AppState,
    caller: &Caller,
    account_id: &str,
) -> ApiResult<AccountStatus> {
    let account_id = parse_id(account_id)?;
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    if !sees_restrictions(&mut conn, caller).await? {
        return Err(forbidden("Requires users.view or users.restrict."));
    }
    let account = accounts::get(&mut conn, account_id)
        .await
        .map_err(db_error)?
        .filter(still_there)
        .ok_or_else(not_found)?;
    Ok(status_of(&account))
}

/// Reports about an account's emotes and reports it filed. For moderators.
pub async fn account_reports(
    state: &AppState,
    caller: &Caller,
    account_id: &str,
) -> ApiResult<AccountReports> {
    let account_id = parse_id(account_id)?;
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    moderator(&mut conn, caller).await?;
    let about = reports::about_owner(&mut conn, account_id, 50)
        .await
        .map_err(db_error)?;
    let by = reports::by_reporter(&mut conn, account_id, 50)
        .await
        .map_err(db_error)?;
    Ok(AccountReports {
        about: report_views(state, &mut conn, &about).await?,
        by: report_views(state, &mut conn, &by).await?,
    })
}

/// An account with its identities and restrictions. Needs `users.view` or `users.restrict`.
pub async fn admin_account(
    state: &AppState,
    caller: &Caller,
    account_id: &str,
) -> ApiResult<AdminAccount> {
    let account_id = parse_id(account_id)?;
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    if !sees_restrictions(&mut conn, caller).await? {
        return Err(forbidden("Requires users.view or users.restrict."));
    }
    let account = accounts::get(&mut conn, account_id)
        .await
        .map_err(db_error)?
        .filter(still_there)
        .ok_or_else(not_found)?;
    let identities: Vec<_> = accounts::identities(&mut conn, account_id)
        .await
        .map_err(db_error)?
        .into_iter()
        .map(|i| cyex_tv_shared::model::Identity {
            platform: i.platform,
            platform_user_id: i.platform_user_id,
            login: i.login,
            display_name: i.display_name,
            avatar: i.avatar,
        })
        .collect();
    Ok(AdminAccount {
        id: ids::to_text(account_id),
        display_name: identities
            .first()
            .map(|i| i.display_name.clone())
            .unwrap_or_default(),
        avatar: identities.iter().find_map(|i| i.avatar.clone()),
        identities,
        created_at: views::time(account.created_at),
        uploads_blocked: account.restricted_at.is_some(),
        blocked: account.blocked_at.is_some(),
        tickets_blocked: account.tickets_blocked_at.is_some(),
        uploads_blocked_until: account.restricted_until.map(views::time),
        blocked_until: account.blocked_until.map(views::time),
        tickets_blocked_until: account.tickets_blocked_until.map(views::time),
        bug_reports_blocked: account.bug_reports_blocked_at.is_some(),
        bug_reports_blocked_until: account.bug_reports_blocked_until.map(views::time),
    })
}

// Notifications

pub async fn my_notifications(
    state: &AppState,
    caller: &Caller,
    unread_only: bool,
) -> ApiResult<Vec<Notification>> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let mut rows = notifications::list(&mut conn, caller.account_id, unread_only)
        .await
        .map_err(db_error)?;
    // The announcements staff sent to every inbox, merged by time (ADR 0075).
    rows.extend(
        cyex_tv_db::announcements::inbox_list(&mut conn, caller.account_id, unread_only, 100)
            .await
            .map_err(db_error)?,
    );
    rows.sort_by(|a, b| b.created_at.cmp(&a.created_at).then(b.id.cmp(&a.id)));
    rows.truncate(100);
    let request_of = |n: &notifications::Notification| {
        (n.kind == "emote.transfer_requested")
            .then(|| {
                n.payload
                    .get("request_id")?
                    .as_str()
                    .and_then(ids::from_text)
            })
            .flatten()
    };
    let wanted: Vec<Uuid> = rows.iter().filter_map(request_of).collect();
    let states: std::collections::HashMap<Uuid, TransferRequestState> = if wanted.is_empty() {
        std::collections::HashMap::new()
    } else {
        cyex_tv_db::transfers::states_of(&mut conn, &wanted)
            .await
            .map_err(db_error)?
            .into_iter()
            .map(|(id, s)| (id, TransferRequestState::from(s)))
            .collect()
    };
    Ok(rows
        .into_iter()
        .map(|n| Notification {
            transfer_state: request_of(&n).and_then(|id| states.get(&id).copied()),
            id: ids::to_text(n.id),
            kind: n.kind,
            payload: n.payload.to_string(),
            created_at: views::time(n.created_at),
            read: n.read_at.is_some(),
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reasons_are_bounded() {
        assert_eq!(text("  spam ", "reason").unwrap(), "spam");
        assert!(text("", "reason").is_err());
        assert!(text(&"x".repeat(501), "note").is_err());
    }

    #[test]
    fn restriction_ends_are_bounded() {
        assert_eq!(until(None).unwrap(), None);
        assert_eq!(until(Some("  ")).unwrap(), None);
        assert_eq!(
            until(Some("2001-01-01T00:00:00Z")).unwrap_err().code,
            "bad_time"
        );
        assert_eq!(until(Some("tomorrow")).unwrap_err().code, "bad_time");
        let soon = (Utc::now() + chrono::Duration::hours(1)).to_rfc3339();
        assert!(until(Some(&soon)).unwrap().is_some());
        let far = (Utc::now() + chrono::Duration::days(MAX_RESTRICTION_DAYS + 1)).to_rfc3339();
        assert!(until(Some(&far)).is_err());
    }

    #[test]
    fn each_hold_has_its_permission_and_kind() {
        for hold in Hold::ALL {
            assert_eq!(hold_of(kind_of(hold)), hold);
            assert!(permissions::is_known(permission_for(hold)));
        }
    }

    #[test]
    fn report_states_read_back() {
        assert_eq!(state_of("open"), ReportState::Open);
        assert_eq!(state_of("dismissed"), ReportState::Dismissed);
        assert_eq!(state_of("actioned"), ReportState::Actioned);
    }
}
