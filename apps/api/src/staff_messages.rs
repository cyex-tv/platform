//! Messages staff write to chosen accounts (ADR 0123): a warning or a note to one person or up to
//! 100 at once, shown in their inbox, as a banner, as a pop-up when they next open the site, or
//! several of these.
//!
//! - Sending needs `users.message`, reading what was sent `users.messages_view`, taking one back
//!   `users.messages_withdraw`; each is its own permission and sends and withdrawals are audited.
//! - The recipients read who wrote it only when the sender said so. Otherwise nothing they can
//!   read (the message, the notification, their data export) tells them more than "cyex.tv".
//! - Also what anyone, and the person, may know of restrictions on an account.

use chrono::{Duration, Utc};
use cyex_tv_auth::{Caller, Via};
use cyex_tv_db::{accounts, ids, reads, staff_messages as db};
use cyex_tv_shared::error::{ApiError, ApiResult};
use cyex_tv_shared::model::{
    AccountSummary, AnnouncementType, OwnRestriction, OwnRestrictionKind, PublicRestriction,
    SentStaffMessage, StaffMessage, StaffMessageInput, StaffMessageRecipient, StaffMessageTone,
};
use cyex_tv_shared::{permissions, text};
use serde_json::json;
use sqlx::{Connection, PgConnection};
use uuid::Uuid;

use crate::catalog::require_any;
use crate::errors::{
    Audit, bad, db_error, not_found, parse_id, rate_limited_in, record_audit, sqlx_error,
};
use crate::state::AppState;
use crate::views;

/// The notification a message with the `INBOX` type makes.
pub const KIND: &str = "staff.message";
pub const RECIPIENTS_MAX: usize = 100;
pub const TITLE_MAX: usize = 80;
pub const TEXT_MAX: usize = 1000;
/// Messages one staff member may send in an hour.
pub const SENT_PER_HOUR: i64 = 60;
/// Messages `myStaffMessages` answers at most, newest first.
const OPEN_MAX: i64 = 10;
/// Sent messages on one page.
const PAGE_MAX: i64 = 50;

/// What the sender wrote, checked before the database is asked anything.
#[derive(Debug, PartialEq, Eq)]
pub struct Checked {
    pub accounts: Vec<Uuid>,
    pub types: Vec<String>,
    pub title: String,
    pub text: String,
}

pub fn check(input: &StaffMessageInput) -> ApiResult<Checked> {
    let recipients = || {
        bad(
            "bad_recipients",
            "Choose 1 to 100 accounts that exist to send this to.",
        )
    };
    if input.account_ids.is_empty() || input.account_ids.len() > RECIPIENTS_MAX {
        return Err(recipients());
    }
    let mut accounts: Vec<Uuid> = input
        .account_ids
        .iter()
        .map(|raw| ids::from_text(raw.trim()).ok_or_else(recipients))
        .collect::<ApiResult<_>>()?;
    accounts.sort_unstable();
    accounts.dedup();
    let mut types: Vec<String> = Vec::new();
    for t in &input.types {
        let t = t.as_str().to_owned();
        if !types.contains(&t) {
            types.push(t);
        }
    }
    if types.is_empty() {
        return Err(bad("bad_types", "Choose at least one place to show it."));
    }
    let title = input.title.trim();
    if title.is_empty() || title.chars().count() > TITLE_MAX || text::has_unsafe(title, false) {
        return Err(bad(
            "bad_title",
            "Titles are one line of 1 to 80 characters.",
        ));
    }
    let body = input.text.trim();
    if body.is_empty() || body.chars().count() > TEXT_MAX || text::has_unsafe(body, true) {
        return Err(bad(
            "bad_text",
            "Messages must be 1 to 1000 characters long.",
        ));
    }
    Ok(Checked {
        accounts,
        types,
        title: title.to_owned(),
        text: body.to_owned(),
    })
}

fn types_of(raw: &[String]) -> Vec<AnnouncementType> {
    raw.iter()
        .filter_map(|t| AnnouncementType::parse(t))
        .collect()
}

async fn sent_views(
    conn: &mut PgConnection,
    rows: Vec<db::SentMessage>,
) -> ApiResult<Vec<SentStaffMessage>> {
    let senders: Vec<Uuid> = rows.iter().filter_map(|r| r.message.created_by).collect();
    let people = reads::summaries(conn, &senders).await.map_err(db_error)?;
    Ok(rows
        .into_iter()
        .map(|r| SentStaffMessage {
            id: ids::to_text(r.message.id),
            tone: StaffMessageTone::parse(&r.message.tone),
            types: types_of(&r.message.types),
            show_sender: r.message.show_sender,
            sent_by: r
                .message
                .created_by
                .and_then(|id| people.get(&id))
                .map(AccountSummary::from),
            title: r.message.title,
            text: r.message.body,
            created_at: views::time(r.message.created_at),
            withdrawn_at: r.message.withdrawn_at.map(views::time),
            recipient_count: u32::try_from(r.recipients).unwrap_or(0),
            seen_count: u32::try_from(r.seen).unwrap_or(0),
        })
        .collect())
}

async fn sent_view(conn: &mut PgConnection, id: Uuid) -> ApiResult<SentStaffMessage> {
    let row = db::sent_one(conn, id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    sent_views(conn, vec![row])
        .await?
        .pop()
        .ok_or_else(not_found)
}

/// The seniority every staff action on a person follows: none of `accounts` is an owner (unless the
/// caller is one) or holds a role at or above the caller's highest. The caller themselves is fine.
async fn below_caller(
    state: &AppState,
    conn: &mut PgConnection,
    caller: &Caller,
    accounts: &[Uuid],
) -> ApiResult<()> {
    let others: Vec<Uuid> = accounts
        .iter()
        .copied()
        .filter(|id| *id != caller.account_id)
        .collect();
    if caller.owner || others.is_empty() {
        return Ok(());
    }
    if state
        .auth
        .any_owner(conn, &others)
        .await
        .map_err(ApiError::from)?
    {
        return Err(ApiError::new(
            axum::http::StatusCode::FORBIDDEN,
            "owner_protected",
            "Only an owner can do this to an owner's account.",
        ));
    }
    let highest = db::highest_position(conn, &others)
        .await
        .map_err(db_error)?;
    crate::admin::actor(conn, caller)
        .await?
        .may_act_on(highest)
        .map_err(crate::admin::rule)
}

/// Sends a message. Needs `users.message`; only to accounts below the caller's highest role;
/// audited (`staff_message.sent`).
pub async fn send(
    state: &AppState,
    caller: &Caller,
    input: &StaffMessageInput,
) -> ApiResult<SentStaffMessage> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    require_any(&mut conn, caller, &[permissions::USERS_MESSAGE]).await?;
    let m = check(input)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let now = Utc::now();
    let hour = Duration::hours(1);
    let (sent, oldest) = db::sent_since(&mut tx, caller.account_id, now - hour)
        .await
        .map_err(db_error)?;
    if sent >= SENT_PER_HOUR {
        let wait = oldest
            .and_then(|at| (at + hour - now).to_std().ok())
            .unwrap_or_default();
        return Err(rate_limited_in(
            "You can send 60 messages an hour. Try again later.",
            wait,
        ));
    }
    let reachable = db::reachable(&mut tx, &m.accounts)
        .await
        .map_err(db_error)?;
    if reachable.len() != m.accounts.len() {
        return Err(bad(
            "bad_recipients",
            "One of these accounts no longer exists. Take it off the list and send again.",
        ));
    }
    below_caller(state, &mut tx, caller, &m.accounts).await?;
    let mut payload = json!({
        "title": m.title,
        "text": m.text,
        "tone": input.tone.as_str(),
    });
    if input.show_sender {
        let me = reads::summaries(&mut tx, &[caller.account_id])
            .await
            .map_err(db_error)?;
        payload["from_id"] = json!(ids::to_text(caller.account_id));
        payload["from_name"] = json!(me.get(&caller.account_id).map(|s| &s.display_name));
    }
    let inbox = m.types.iter().any(|t| t == "inbox");
    let row = db::create(
        &mut tx,
        &db::NewMessage {
            tone: input.tone.as_str(),
            types: &m.types,
            title: &m.title,
            body: &m.text,
            show_sender: input.show_sender,
            created_by: caller.account_id,
        },
        &m.accounts,
        inbox.then_some((KIND, payload)),
    )
    .await
    .map_err(db_error)?;
    // Not the text or the names: those are in the message itself, which goes with the accounts it
    // went to, while this row stays.
    record_audit(
        &mut tx,
        caller.account_id,
        Audit::new("staff_message.sent", "staff_message", &ids::to_text(row.id)).change(
            None,
            Some(json!({
                "recipients": m.accounts.len(),
                "tone": row.tone,
                "types": row.types,
                "show_sender": row.show_sender,
            })),
        ),
    )
    .await?;
    let view = sent_view(&mut tx, row.id).await?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(view)
}

/// What staff sent, newest first. Needs `users.messages_view`.
pub async fn sent(
    state: &AppState,
    caller: &Caller,
    before: Option<&str>,
    account_id: Option<&str>,
) -> ApiResult<Vec<SentStaffMessage>> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    require_any(&mut conn, caller, &[permissions::USERS_MESSAGES_VIEW]).await?;
    let before = before.map(parse_id).transpose()?;
    let account = account_id.map(parse_id).transpose()?;
    let rows = db::sent(&mut conn, before, account, PAGE_MAX)
        .await
        .map_err(db_error)?;
    sent_views(&mut conn, rows).await
}

/// Whom a message went to. Needs `users.messages_view`.
pub async fn recipients(
    state: &AppState,
    caller: &Caller,
    id: &str,
) -> ApiResult<Vec<StaffMessageRecipient>> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    require_any(&mut conn, caller, &[permissions::USERS_MESSAGES_VIEW]).await?;
    let rows = db::recipients(&mut conn, parse_id(id)?)
        .await
        .map_err(db_error)?;
    let accounts: Vec<Uuid> = rows.iter().map(|r| r.0).collect();
    let people = reads::summaries(&mut conn, &accounts)
        .await
        .map_err(db_error)?;
    let mut out: Vec<_> = rows
        .into_iter()
        .filter_map(|(id, seen)| {
            Some(StaffMessageRecipient {
                account: AccountSummary::from(people.get(&id)?),
                seen_at: seen.map(views::time),
            })
        })
        .collect();
    out.sort_by_key(|r| r.account.display_name.to_lowercase());
    Ok(out)
}

/// Takes a message back. Needs `users.messages_withdraw`; audited (`staff_message.withdrawn`).
/// Someone else's only when they are below the caller. Withdrawing it twice changes nothing.
pub async fn withdraw(state: &AppState, caller: &Caller, id: &str) -> ApiResult<bool> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    require_any(&mut conn, caller, &[permissions::USERS_MESSAGES_WITHDRAW]).await?;
    let id = parse_id(id)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let sent = db::sent_one(&mut tx, id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    if let Some(author) = sent.message.created_by {
        below_caller(state, &mut tx, caller, &[author]).await?;
    }
    if !db::withdraw(&mut tx, id, caller.account_id)
        .await
        .map_err(db_error)?
    {
        return Ok(false);
    }
    record_audit(
        &mut tx,
        caller.account_id,
        Audit::new(
            "staff_message.withdrawn",
            "staff_message",
            &ids::to_text(id),
        ),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(true)
}

/// Only the person on the website: what staff wrote to you is none of an app's business.
fn on_the_site(caller: &Caller) -> ApiResult<()> {
    if caller.via == Via::Cookie {
        return Ok(());
    }
    Err(ApiError::new(
        axum::http::StatusCode::FORBIDDEN,
        "website_only",
        "Use cyex.tv for this.",
    ))
}

/// The messages to you that still show as a banner or a pop-up, newest first. Website only.
pub async fn mine(state: &AppState, caller: &Caller) -> ApiResult<Vec<StaffMessage>> {
    on_the_site(caller)?;
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let rows = db::open_for(&mut conn, caller.account_id, OPEN_MAX)
        .await
        .map_err(db_error)?;
    let senders: Vec<Uuid> = rows
        .iter()
        .filter(|r| r.message.show_sender)
        .filter_map(|r| r.message.created_by)
        .collect();
    let people = reads::summaries(&mut conn, &senders)
        .await
        .map_err(db_error)?;
    Ok(rows
        .into_iter()
        .map(|r| {
            let sender = r
                .message
                .created_by
                .filter(|_| r.message.show_sender)
                .and_then(|id| people.get(&id));
            let places = [
                (r.banner, AnnouncementType::Banner),
                (r.popup, AnnouncementType::Popup),
            ];
            StaffMessage {
                id: ids::to_text(r.message.id),
                tone: StaffMessageTone::parse(&r.message.tone),
                title: r.message.title,
                text: r.message.body,
                sender_name: sender.map(|s| s.display_name.clone()),
                open: places
                    .into_iter()
                    .filter_map(|(on, t)| on.then_some(t))
                    .collect(),
                created_at: views::time(r.message.created_at),
            }
        })
        .collect())
}

/// Closes one of your messages where it shows. Website only.
pub async fn close(
    state: &AppState,
    caller: &Caller,
    id: &str,
    place: AnnouncementType,
) -> ApiResult<bool> {
    on_the_site(caller)?;
    let popup = match place {
        AnnouncementType::Banner => false,
        AnnouncementType::Popup => true,
        AnnouncementType::Inbox => {
            return Err(bad("bad_types", "Only a banner or a pop-up can be closed."));
        }
    };
    let id = parse_id(id)?;
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    if !db::close(&mut tx, caller.account_id, id, popup)
        .await
        .map_err(db_error)?
    {
        return Err(not_found());
    }
    tx.commit().await.map_err(sqlx_error)?;
    Ok(true)
}

/// What anyone sees of the restrictions running on an account.
fn public_view(holds: &[accounts::RunningHold]) -> Option<PublicRestriction> {
    let whole = holds.iter().find(|h| h.kind == "account");
    let temporary = match whole {
        Some(h) => h.until.is_some(),
        None => holds.iter().all(|h| h.until.is_some()),
    };
    (!holds.is_empty()).then_some(PublicRestriction {
        whole_account: whole.is_some(),
        temporary,
    })
}

/// Whether an account is restricted, for anyone: never what for, why or until when. `None` for
/// one that isn't, and for an unknown or deleted one.
pub async fn public_restriction(
    state: &AppState,
    account_id: &str,
) -> ApiResult<Option<PublicRestriction>> {
    let Some(id) = ids::from_text(account_id.trim()) else {
        return Ok(None);
    };
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let holds = accounts::running_holds(&mut conn, id)
        .await
        .map_err(db_error)?;
    Ok(public_view(&holds))
}

/// Your own running restrictions, with when each ends. Website only.
pub async fn my_restrictions(state: &AppState, caller: &Caller) -> ApiResult<Vec<OwnRestriction>> {
    on_the_site(caller)?;
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let holds = accounts::running_holds(&mut conn, caller.account_id)
        .await
        .map_err(db_error)?;
    Ok(holds
        .into_iter()
        .filter_map(|h| {
            Some(OwnRestriction {
                kind: match h.kind.as_str() {
                    "uploads" => OwnRestrictionKind::Uploads,
                    "tickets" => OwnRestrictionKind::Tickets,
                    "bug_reports" => OwnRestrictionKind::BugReports,
                    "avatars" => OwnRestrictionKind::Avatars,
                    "offline_screens" => OwnRestrictionKind::OfflineScreens,
                    // The whole account: no session is left to ask with.
                    _ => return None,
                },
                ends_at: h.until.map(views::time),
            })
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input() -> StaffMessageInput {
        StaffMessageInput {
            account_ids: vec![ids::to_text(ids::new_id())],
            tone: StaffMessageTone::Warning,
            types: vec![AnnouncementType::Inbox],
            title: " Please read ".to_owned(),
            text: "One\nTwo".to_owned(),
            show_sender: false,
        }
    }

    fn code(i: &StaffMessageInput) -> String {
        check(i).unwrap_err().code.to_string()
    }

    #[test]
    fn a_message_is_checked_before_anything_is_read() {
        let ok = check(&input()).unwrap();
        assert_eq!(
            (ok.title.as_str(), ok.text.as_str()),
            ("Please read", "One\nTwo")
        );

        let mut i = input();
        i.account_ids = vec![];
        assert_eq!(code(&i), "bad_recipients");
        i.account_ids = (0..=RECIPIENTS_MAX)
            .map(|_| ids::to_text(ids::new_id()))
            .collect();
        assert_eq!(code(&i), "bad_recipients");
        i.account_ids = vec!["nobody".to_owned()];
        assert_eq!(code(&i), "bad_recipients");

        let mut i = input();
        i.types = vec![];
        assert_eq!(code(&i), "bad_types");

        for title in [
            "",
            "  ",
            "two\nlines",
            "\u{202e}abc",
            &"x".repeat(TITLE_MAX + 1),
        ] {
            let mut i = input();
            i.title = title.to_owned();
            assert_eq!(code(&i), "bad_title", "{title:?}");
        }
        for text in ["", "\n \n", "a\u{202e}b", &"x".repeat(TEXT_MAX + 1)] {
            let mut i = input();
            i.text = text.to_owned();
            assert_eq!(code(&i), "bad_text", "{text:?}");
        }
    }

    #[test]
    fn someone_named_twice_gets_it_once() {
        let mut i = input();
        i.account_ids.push(i.account_ids[0].clone());
        i.types = vec![AnnouncementType::Popup, AnnouncementType::Popup];
        let ok = check(&i).unwrap();
        assert_eq!((ok.accounts.len(), ok.types.len()), (1, 1));
    }

    #[test]
    fn anyone_sees_only_whether_it_ends() {
        let hold = |kind: &str, ends: bool| accounts::RunningHold {
            kind: kind.to_owned(),
            until: ends.then(Utc::now),
        };
        let see = |holds: &[accounts::RunningHold]| {
            public_view(holds).map(|r| (r.whole_account, r.temporary))
        };
        assert_eq!(see(&[]), None);
        assert_eq!(see(&[hold("uploads", true)]), Some((false, true)));
        // One that never ends makes it indefinite.
        assert_eq!(
            see(&[hold("uploads", true), hold("tickets", false)]),
            Some((false, false))
        );
        // The whole account decides alone.
        assert_eq!(
            see(&[hold("account", true), hold("tickets", false)]),
            Some((true, true))
        );
    }
}
