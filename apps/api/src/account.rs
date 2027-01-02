//! The account hub: your sessions (list, sign out one or all others), your notifications (unread
//! count, mark some read), a copy of everything about your account, and deleting it.
//!
//! Every answer is about the caller only: there is no account argument, so nobody can ask about
//! someone else (IDOR). Sessions are shown by a public ID, never by token or token hash.
//!
//! Deleting an account (ADR 0019, the privacy page: "its data is removed") hides it at once: its
//! profile, sets, emotes and channels read as gone, its sessions end, and it is erased for good by
//! the worker 30 days later (`privacy::erase_account`): sessions, identities, channels, sets,
//! editor grants both ways, cosmetics, roles and notifications go; reports it filed stay without
//! the reporter; its approved emotes that are in other people's sets stay, owned by nobody
//! ("deleted user"); every other emote of it is deleted. The account row stays, marked deleted,
//! so audit rows keep their actor. Signing in again before then offers to restore it
//! (`pendingDeletion`, `restoreAccount`). The owner's account and restricted or blocked accounts
//! can't be deleted this way. Audited.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use cyex_tv_auth::{AuthError, Caller, Via};
use cyex_tv_db::sessions::{self, SessionKind};
use cyex_tv_db::{
    accounts, channels, editors as editors_db, ids, notifications, polar_subscriptions, privacy,
    reads, reports, roles, sets,
};
use cyex_tv_shared::error::{ApiError, ApiResult};
use cyex_tv_shared::model::{AccountSession, PendingDeletion, Platform, SessionKindView};
use futures_util::stream::{self, StreamExt, TryStreamExt};
use serde_json::{Value, json};
use sqlx::{Connection, PgConnection};
use tokio::time::Instant;
use uuid::Uuid;

use crate::catalog::{db_error, my_sets, not_found};
use crate::errors::{Audit, bad, rate_limited_in, record_audit, sqlx_error};
use crate::state::AppState;
use crate::views;

/// A short, human name for the device a session signed in from, from its user agent. Only the
/// browser family and the system are named; versions and everything else are dropped. A console
/// token (ADR 0028) is always `Console token`: it is used from anywhere, not the browser that made it.
pub fn device_name(kind: SessionKind, user_agent: Option<&str>) -> String {
    if kind == SessionKind::Console {
        return CONSOLE_DEVICE.to_owned();
    }
    let Some(ua) = user_agent.map(str::trim).filter(|ua| !ua.is_empty()) else {
        return match kind {
            SessionKind::App => "cyex.tv app".to_owned(),
            SessionKind::Site | SessionKind::Console => "Unknown device".to_owned(),
        };
    };
    let browser = if ua.contains("Edg/") || ua.contains("EdgA/") || ua.contains("EdgiOS/") {
        Some("Edge")
    } else if ua.contains("OPR/") || ua.contains("Opera") {
        Some("Opera")
    } else if ua.contains("Firefox/") || ua.contains("FxiOS/") {
        Some("Firefox")
    } else if ua.contains("Chrome/") || ua.contains("CriOS/") {
        Some("Chrome")
    } else if ua.contains("Safari/") {
        Some("Safari")
    } else {
        None
    };
    let system = if ua.contains("iPhone") {
        Some("iPhone")
    } else if ua.contains("iPad") {
        Some("iPad")
    } else if ua.contains("Android") {
        Some("Android")
    } else if ua.contains("CrOS") {
        Some("ChromeOS")
    } else if ua.contains("Windows") {
        Some("Windows")
    } else if ua.contains("Mac OS X") || ua.contains("Macintosh") {
        Some("macOS")
    } else if ua.contains("Linux") {
        Some("Linux")
    } else {
        None
    };
    match (browser, system, kind) {
        (Some(b), Some(s), _) => format!("{b} on {s}"),
        (Some(b), None, _) => b.to_owned(),
        (None, Some(s), SessionKind::App) => format!("App on {s}"),
        (None, Some(s), SessionKind::Site | SessionKind::Console) => format!("Browser on {s}"),
        (None, None, SessionKind::App) => "cyex.tv app".to_owned(),
        (None, None, SessionKind::Site | SessionKind::Console) => "Unknown device".to_owned(),
    }
}

/// How `mySessions` names a console token (ADR 0028).
pub const CONSOLE_DEVICE: &str = "Console token";

/// The names of the registered apps (ADR 0083) the sessions belong to, by `client_id`, for
/// [`session_view`]. Built-in apps are named in code and need no lookup.
pub(crate) async fn app_names(
    conn: &mut PgConnection,
    list: &[sessions::Session],
) -> ApiResult<std::collections::HashMap<String, String>> {
    let mut ids: Vec<String> = list
        .iter()
        .filter_map(|s| s.app_client_id.clone())
        .filter(|id| cyex_tv_auth::app::client(id).is_none())
        .collect();
    ids.sort();
    ids.dedup();
    Ok(cyex_tv_db::developer_apps::names(conn, &ids)
        .await
        .map_err(db_error)?
        .into_iter()
        .collect())
}

pub(crate) fn session_view(
    s: &sessions::Session,
    caller: &Caller,
    app_names: &std::collections::HashMap<String, String>,
) -> AccountSession {
    AccountSession {
        id: ids::to_text(s.id),
        kind: match s.kind {
            SessionKind::Site => SessionKindView::Site,
            SessionKind::App => SessionKindView::App,
            SessionKind::Console => SessionKindView::Console,
        },
        // An app signed in through `/v1/auth/app` (ADR 0021) is named after itself, a built-in
        // by its name in code and a registered one (ADR 0083) by the name its developer gave it.
        device: s
            .app_client_id
            .as_deref()
            .and_then(|id| {
                cyex_tv_auth::app::client(id)
                    .map(|c| c.name.to_owned())
                    .or_else(|| app_names.get(id).cloned())
            })
            .unwrap_or_else(|| device_name(s.kind, s.user_agent.as_deref())),
        app_client_id: s.app_client_id.clone(),
        created_at: views::time(s.created_at),
        last_seen_at: views::time(s.last_seen_at),
        expires_at: views::time(s.expires_at),
        current: s.id_hash.as_slice() == caller.token_hash.as_slice(),
    }
}

// Sessions

/// What only the website (the cookie session) may do: an app token that leaks must not be able
/// to take a copy of everything, or sign the person out of the website and keep itself.
fn website_only(message: &str) -> ApiError {
    ApiError::new(StatusCode::FORBIDDEN, "website_only", message)
}

/// The caller's live sessions, the most recently used first.
pub async fn my_sessions(state: &AppState, caller: &Caller) -> ApiResult<Vec<AccountSession>> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let list = sessions::list_for_account(&mut conn, caller.account_id)
        .await
        .map_err(db_error)?;
    let names = app_names(&mut conn, &list).await?;
    Ok(list
        .iter()
        .map(|s| session_view(s, caller, &names))
        .collect())
}

/// The caller's live console token (ADR 0028), as `mySessions` lists it, or `None`. Never the
/// token itself: it is in the answer that made it only.
pub async fn my_console_token(
    state: &AppState,
    caller: &Caller,
) -> ApiResult<Option<AccountSession>> {
    Ok(my_sessions(state, caller)
        .await?
        .into_iter()
        .find(|s| s.kind == SessionKindView::Console))
}

/// The caller's session looked up again inside the transaction that makes a credential for them,
/// with the account locked: the request may have begun before they signed out.
pub(crate) async fn still_signed_in(tx: &mut PgConnection, caller: &Caller) -> ApiResult<()> {
    sessions::lock_live(tx, caller.account_id, &caller.token_hash)
        .await
        .map_err(db_error)?
        .map(|_| ())
        .ok_or_else(|| AuthError::SignedOut.into())
}

/// Signs out one of the caller's sessions (the current one too), and with it the app sign-ins it
/// allowed that weren't picked up yet (ADR 0021). `(false, _)` when they have no session with that
/// ID; another account's ID is just that. The second value says whether it was the session this
/// request came with (the cookie then goes too). Without the website's cookie only that one can
/// end (`website_only`, ADR 0028).
pub async fn revoke_session(
    state: &AppState,
    caller: &Caller,
    id: &str,
) -> ApiResult<(bool, bool)> {
    let Some(id) = ids::from_text(id.trim()) else {
        return Ok((false, false));
    };
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let current = sessions::list_for_account(&mut conn, caller.account_id)
        .await
        .map_err(db_error)?
        .iter()
        .any(|s| s.id == id && s.id_hash.as_slice() == caller.token_hash.as_slice());
    if caller.via != Via::Cookie && !current {
        return Err(website_only("Use cyex.tv to sign out your other sessions."));
    }
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let done = sessions::delete_by_id(&mut tx, caller.account_id, id)
        .await
        .map_err(db_error)?;
    // Signing a session out rotates the console token (ADR 0029).
    if done {
        sessions::end_console(&mut tx, caller.account_id)
            .await
            .map_err(db_error)?;
    }
    tx.commit().await.map_err(sqlx_error)?;
    Ok((done, done && current))
}

/// Signs out every session of the caller, the one this request came with too (the account
/// page's Sign out). Returns how many. With an app token, only that app session ends.
pub async fn revoke_all_sessions(state: &AppState, caller: &Caller) -> ApiResult<u64> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    if let Some(id) = caller.issued_token {
        // A staff-made token (ADR 0091) ends itself and nothing else.
        let gone = cyex_tv_db::issued_tokens::delete(&mut conn, id, Some(caller.account_id))
            .await
            .map_err(db_error)?;
        return Ok(u64::from(gone.is_some()));
    }
    if caller.via != Via::Cookie {
        // The console token rotates with any sign-out (ADR 0029), an app's too.
        let mut tx = conn.begin().await.map_err(sqlx_error)?;
        let done = sessions::delete(&mut tx, &caller.token_hash)
            .await
            .map_err(db_error)?;
        let console = sessions::end_console(&mut tx, caller.account_id)
            .await
            .map_err(db_error)?;
        tx.commit().await.map_err(sqlx_error)?;
        return Ok(u64::from(done) + console);
    }
    sessions::delete_for_account(&mut conn, caller.account_id, None)
        .await
        .map_err(db_error)
}

/// Signs out every session of the caller but the one this request came with. Returns how many.
/// Website only (`website_only` with an app token).
pub async fn revoke_other_sessions(state: &AppState, caller: &Caller) -> ApiResult<u64> {
    if caller.via != Via::Cookie {
        return Err(website_only("Use cyex.tv to sign out your other sessions."));
    }
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    sessions::delete_for_account(&mut conn, caller.account_id, Some(&caller.token_hash))
        .await
        .map_err(db_error)
}

// Notifications

pub async fn unread_count(state: &AppState, caller: &Caller) -> ApiResult<u64> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let n = notifications::count_unread(&mut conn, caller.account_id)
        .await
        .map_err(db_error)?
        + cyex_tv_db::announcements::inbox_unread(&mut conn, caller.account_id)
            .await
            .map_err(db_error)?;
    Ok(u64::try_from(n).unwrap_or(0))
}

/// The most IDs one `markNotificationsRead` takes.
pub const MARK_READ_MAX: usize = 100;

/// Marks the given notifications read (only the caller's), or all of them when `ids` is `None`.
pub async fn mark_read(
    state: &AppState,
    caller: &Caller,
    ids_in: Option<&[String]>,
) -> ApiResult<u64> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let Some(raw) = ids_in else {
        let own = notifications::mark_read(&mut conn, caller.account_id)
            .await
            .map_err(db_error)?;
        let broadcast =
            cyex_tv_db::announcements::inbox_mark_read(&mut conn, caller.account_id, None)
                .await
                .map_err(db_error)?;
        return Ok(own + broadcast);
    };
    if raw.len() > MARK_READ_MAX {
        return Err(ApiError::limit(
            "too_many",
            "You can mark up to 100 notifications at once.",
            MARK_READ_MAX as u64,
            cyex_tv_shared::limit_errors::n(raw.len()),
        ));
    }
    let wanted: Vec<Uuid> = raw
        .iter()
        .filter_map(|r| ids::from_text(r.trim()))
        .collect();
    if wanted.is_empty() {
        return Ok(0);
    }
    // The IDs may be notifications or announcements sent to every inbox (ADR 0075).
    let own = notifications::mark_read_ids(&mut conn, caller.account_id, &wanted)
        .await
        .map_err(db_error)?;
    let broadcast =
        cyex_tv_db::announcements::inbox_mark_read(&mut conn, caller.account_id, Some(&wanted))
            .await
            .map_err(db_error)?;
    Ok(own + broadcast)
}

/// Tells an account something. Kinds and payloads are listed on `Notification.kind`.
pub(crate) async fn notify(
    conn: &mut PgConnection,
    account_id: Uuid,
    kind: &str,
    payload: &Value,
) -> ApiResult<()> {
    notifications::create(conn, account_id, kind, payload)
        .await
        .map_err(db_error)?;
    Ok(())
}

// Export

/// Format name and version of the export, so tools can tell what they read.
pub const EXPORT_FORMAT: &str = "cyex.tv account export";
/// 2: `favourite_emotes` is gone (favourites were removed).
pub const EXPORT_VERSION: u32 = 2;

/// The most rows the export keeps of a list that can grow without a cap (notifications, hidden
/// lists): the newest ones. A list that was cut is named in the export's `truncated_lists`.
pub const EXPORT_LIST_CAP: usize = 10_000;
/// The most emotes the export has in all its sets together, the first sets' first. Past it
/// `truncated_lists` names `set_emotes`; every set itself is always there.
pub const EXPORT_SET_EMOTES_CAP: usize = 20_000;

/// Keeps the first `EXPORT_LIST_CAP` of `rows` (fetched with one more than that); true when
/// there were more.
fn cap_list<T>(rows: &mut Vec<T>) -> bool {
    let cut = rows.len() > EXPORT_LIST_CAP;
    rows.truncate(EXPORT_LIST_CAP);
    cut
}

fn to_json<T: serde::Serialize>(value: &T) -> ApiResult<Value> {
    serde_json::to_value(value).map_err(|err| {
        tracing::error!(error = %err, "export didn't serialize");
        ApiError::internal()
    })
}

/// Everything about the caller's account, as one JSON document: the account, identities,
/// sessions (no tokens), channels, emotes in every state with their tags, sets with their emotes
/// and editors, account editors both ways, cosmetics owned and shown, roles, reports filed,
/// notifications, shop orders (bought and received), redeemed codes, profile pictures and
/// upload stops on them, favorite emotes, hidden lists (notifications and hidden lists: the newest 10.000 each; sets: 20.000 emotes in all of them
/// together; `truncated` says if any was cut) and the account's own preferences (notification kinds off, pop-ups off, collection shown).
/// Website only
/// (`website_only` with an app token). 5 an hour. Audited (`account.exported`, no content).
pub async fn export(state: &AppState, caller: &Caller) -> ApiResult<String> {
    if caller.via != Via::Cookie {
        return Err(website_only("Use cyex.tv to download your data."));
    }
    state
        .limits
        .take(
            crate::limits::AccountLimit::DataExport,
            &ids::to_text(caller.account_id),
            Some(caller.account_id),
        )
        .map_err(|wait| {
            rate_limited_in("Too many data export requests. Try again in an hour.", wait)
        })?;
    let account_id = caller.account_id;
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let account = accounts::get(&mut conn, account_id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;

    let identities: Vec<Value> = accounts::identities(&mut conn, account_id)
        .await
        .map_err(db_error)?
        .into_iter()
        .map(|i| {
            json!({
                "platform": i.platform,
                "platform_user_id": i.platform_user_id,
                "login": i.login,
                "display_name": i.display_name,
                "avatar": i.avatar,
                "linked_at": views::time(i.linked_at),
                "refreshed_at": views::time(i.refreshed_at),
            })
        })
        .collect();
    let session_list = sessions::list_for_account(&mut conn, account_id)
        .await
        .map_err(db_error)?;
    let names = app_names(&mut conn, &session_list).await?;
    let sessions_out: Vec<Value> = session_list
        .iter()
        .map(|s| to_json(&session_view(s, caller, &names)))
        .collect::<ApiResult<_>>()?;
    let channels_out: Vec<Value> = channels::list_for_account(&mut conn, account_id)
        .await
        .map_err(db_error)?
        .into_iter()
        .map(|c| {
            json!({
                "platform": c.platform,
                "platform_channel_id": c.platform_channel_id,
                "login": c.login,
                "active_set_id": c.active_set_id.map(ids::to_text),
                "allow_personal_emotes": c.allow_personal_emotes,
                "modifiers": c.modifiers,
                "created_at": views::time(c.created_at),
            })
        })
        .collect();

    // Emotes in every state, newest first, in pages.
    let mut emotes_out = Vec::new();
    let mut offset = 0;
    loop {
        let (rows, total) = reads::emotes_by_owner(&mut conn, account_id, 500, offset)
            .await
            .map_err(db_error)?;
        let n = rows.len() as i64;
        for e in views::emotes(&mut conn, &rows, &state.cdn_url)
            .await
            .map_err(db_error)?
        {
            emotes_out.push(to_json(&e)?);
        }
        offset += n;
        if n == 0 || offset >= total {
            break;
        }
    }

    drop(conn);
    let (sets_out, sets_cut) = my_sets(state, caller, EXPORT_SET_EMOTES_CAP).await?;
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let mut set_editors = Vec::new();
    for set in sets::list_for_owner(&mut conn, account_id)
        .await
        .map_err(db_error)?
    {
        let eds: Vec<String> = sets::editors(&mut conn, set.id)
            .await
            .map_err(db_error)?
            .into_iter()
            .map(|e| ids::to_text(e.account_id))
            .collect();
        if !eds.is_empty() {
            set_editors.push(json!({ "set_id": ids::to_text(set.id), "editor_ids": eds }));
        }
    }
    let grant = |g: editors_db::Grant| {
        json!({
            "account_id": ids::to_text(g.account_id),
            "editor_id": ids::to_text(g.editor_id),
            "permissions": g.permissions,
            "granted_at": views::time(g.granted_at),
        })
    };
    let account_editors: Vec<Value> = editors_db::list_for_account(&mut conn, account_id)
        .await
        .map_err(db_error)?
        .into_iter()
        .map(grant)
        .collect();
    let editor_of: Vec<Value> = editors_db::list_for_editor(&mut conn, account_id)
        .await
        .map_err(db_error)?
        .into_iter()
        .map(grant)
        .collect();
    let role_names: Vec<String> = roles::roles_of(&mut conn, account_id)
        .await
        .map_err(db_error)?
        .into_iter()
        .map(|r| r.name)
        .collect();
    let reports_out: Vec<Value> = reports::filed_by(&mut conn, account_id)
        .await
        .map_err(db_error)?
        .into_iter()
        .map(|r| {
            json!({
                "id": ids::to_text(r.id),
                "emote_id": r.emote_id.map(ids::to_text),
                "kind": r.kind,
                "avatar_id": r.avatar_id.map(ids::to_text),
                "offline_screen_id": r.offline_screen_id.map(ids::to_text),
                "reason": r.reason,
                "state": r.state,
                "created_at": views::time(r.created_at),
                "resolved_at": r.resolved_at.map(views::time),
            })
        })
        .collect();
    let mut truncated_lists: Vec<&str> = Vec::new();
    if sets_cut {
        truncated_lists.push("set_emotes");
    }
    let mut note_rows =
        notifications::newest_for(&mut conn, account_id, EXPORT_LIST_CAP as i64 + 1)
            .await
            .map_err(db_error)?;
    if cap_list(&mut note_rows) {
        truncated_lists.push("notifications");
    }
    let notes: Vec<Value> = note_rows
        .into_iter()
        .map(|n| {
            json!({
                "id": ids::to_text(n.id),
                "kind": n.kind,
                "payload": n.payload,
                "created_at": views::time(n.created_at),
                "read_at": n.read_at.map(views::time),
            })
        })
        .collect();
    let mut lists = serde_json::Map::new();
    for (key, list) in [
        ("hidden_emotes", cyex_tv_db::personal::List::HiddenEmotes),
        (
            "hidden_creators",
            cyex_tv_db::personal::List::HiddenCreators,
        ),
    ] {
        let mut rows =
            cyex_tv_db::personal::newest(&mut conn, list, account_id, EXPORT_LIST_CAP as i64 + 1)
                .await
                .map_err(db_error)?;
        if cap_list(&mut rows) {
            truncated_lists.push(key);
        }
        let entries: Vec<Value> = rows
            .into_iter()
            .map(|e| json!({ "id": ids::to_text(e.id), "added_at": views::time(e.created_at) }))
            .collect();
        lists.insert(key.to_owned(), Value::Array(entries));
    }
    let favorites_out: Vec<Value> = cyex_tv_db::favorites::stored(&mut conn, account_id)
        .await
        .map_err(db_error)?
        .into_iter()
        .map(|f| json!({ "key": f.key, "added_at": views::time(f.added_at) }))
        .collect();
    let mut messages = cyex_tv_db::staff_messages::all_for(
        &mut conn,
        account_id,
        i64::try_from(EXPORT_LIST_CAP + 1).unwrap_or(i64::MAX),
    )
    .await
    .map_err(db_error)?;
    if cap_list(&mut messages) {
        truncated_lists.push("staff_messages");
    }
    let messages_out: Vec<Value> = messages
        .into_iter()
        .map(|m| {
            json!({
                "title": m.title,
                "text": m.body,
                "shown_as": m.types,
                "sent_at": views::time(m.created_at),
                "withdrawn_at": m.withdrawn_at.map(views::time),
            })
        })
        .collect();
    let prefs = cyex_tv_db::prefs::get(&mut conn, account_id)
        .await
        .map_err(db_error)?;
    let orders_out = export_orders(&mut conn, account_id).await?;
    let gifts_out = crate::subscription_gifts::export(&mut conn, account_id).await?;
    let billing_out = crate::subscription::export(&mut conn, account_id).await?;
    let redemptions_out: Vec<Value> = cyex_tv_db::codes::redemptions_of(&mut conn, account_id)
        .await
        .map_err(db_error)?
        .into_iter()
        .map(|r| {
            json!({
                "code_id": ids::to_text(r.code_id),
                "batch_id": ids::to_text(r.batch_id),
                "batch_name": r.batch_name,
                "redeemed_at": views::time(r.redeemed_at),
            })
        })
        .collect();
    let (profile_pictures, avatar_restrictions) = export_avatars(&mut conn, account_id).await?;
    let (offline_screens, offline_screen_restrictions) =
        crate::offline_screens::export(&mut conn, account_id).await?;
    let addresses_out = crate::linked_accounts::export(&mut conn, account_id).await?;
    drop(conn);
    let cosmetics_out = to_json(&crate::cosmetics::my_cosmetics(state, caller, None).await?)?;

    let mut doc = json!({
        "format": EXPORT_FORMAT,
        "version": EXPORT_VERSION,
        "exported_at": views::time(chrono::Utc::now()),
        "account": {
            "id": ids::to_text(account.id),
            "created_at": views::time(account.created_at),
            "uploads_blocked": account.restricted_at.is_some(),
        },
        "identities": identities,
        "sessions": sessions_out,
        "addresses": addresses_out,
        "channels": channels_out,
        "emotes": emotes_out,
        "sets": [],
        "set_editors": set_editors,
        "account_editors": account_editors,
        "editor_of": editor_of,
        "cosmetics": cosmetics_out,
        "roles": role_names,
        "reports_filed": reports_out,
        "notifications": notes,
        "truncated": !truncated_lists.is_empty(),
        "truncated_lists": truncated_lists,
        "orders": orders_out,
        "subscription_gifts": gifts_out,
        "renewing_subscriptions": billing_out["subscriptions"],
        "subscription_payments": billing_out["payments"],
        "code_redemptions": redemptions_out,
        "profile_pictures": profile_pictures,
        "avatar_restrictions": avatar_restrictions,
        "offline_screens": offline_screens,
        "offline_screen_restrictions": offline_screen_restrictions,
        "hidden_emotes": lists["hidden_emotes"],
        "hidden_creators": lists["hidden_creators"],
        "favorite_emotes": favorites_out,
        "staff_messages": messages_out,
        "preferences": {
            "notifications_off": prefs.notify_off,
            "popups_off": prefs.toast_off,
            "show_collection": prefs.show_collection,
        },
    });
    // Moved in: `json!` would copy it.
    doc["sets"] = Value::Array(sets_out);

    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    record_audit(
        &mut conn,
        account_id,
        Audit::new("account.exported", "account", &ids::to_text(account_id)).change(None, None),
    )
    .await?;
    serde_json::to_string(&doc).map_err(|_| ApiError::internal())
}

/// The account's profile pictures (newest first, which shows, whether the animated version
/// shows) and the stops on uploading them (the reason, not who placed them).
async fn export_avatars(conn: &mut PgConnection, account_id: Uuid) -> ApiResult<(Value, Value)> {
    use cyex_tv_db::avatars as avatars_db;
    let choice = avatars_db::choice(conn, account_id)
        .await
        .map_err(db_error)?;
    let pictures: Vec<Value> = avatars_db::list(conn, account_id)
        .await
        .map_err(db_error)?
        .into_iter()
        .map(|a| {
            json!({
                "id": ids::to_text(a.id),
                "sha256": avatars_db::hex(&a.sha256),
                "state": a.state,
                "animated": a.animated,
                "current": choice.current_avatar_id == Some(a.id),
                "uploaded_at": views::time(a.created_at),
            })
        })
        .collect();
    let stops: Vec<Value> = avatars_db::restrictions(conn, account_id)
        .await
        .map_err(db_error)?
        .into_iter()
        .map(|r| {
            json!({
                "reason": r.reason,
                "placed_at": views::time(r.created_at),
                "until": r.until.map(views::time),
                "lifted_at": r.lifted_at.map(views::time),
            })
        })
        .collect();
    Ok((
        json!({ "show_animated": choice.avatar_animated, "pictures": pictures }),
        Value::Array(stops),
    ))
}

/// The account's orders, bought and received, newest first. The provider's checkout ID is the only
/// provider ID in them; staff refund notes aren't.
async fn export_orders(conn: &mut PgConnection, account_id: Uuid) -> ApiResult<Vec<Value>> {
    use cyex_tv_db::shop::{self as shop_db, OrderFilter};
    // As `myOrders` shows them: a gift's recipient gets it once paid, without the money.
    let filter = OrderFilter {
        party: Some(account_id),
        ..OrderFilter::default()
    };
    let mut out = Vec::new();
    let mut offset = 0;
    loop {
        let (rows, total) = shop_db::orders(conn, &filter, 100, offset)
            .await
            .map_err(db_error)?;
        let n = rows.len() as i64;
        for o in rows {
            let money = o.account_id == Some(account_id);
            out.push(json!({
                "id": ids::to_text(o.id),
                "as_buyer": o.account_id == Some(account_id),
                "as_recipient": o.recipient_id == Some(account_id),
                "buyer_id": o.account_id.map(ids::to_text),
                "recipient_id": o.recipient_id.map(ids::to_text),
                "item_id": ids::to_text(o.item_id),
                "item_name": o.item_name,
                "status": crate::shop::order_status(&o.status).as_str(),
                "gift": o.is_gift,
                "amount_cents": money.then_some(o.amount_cents),
                "currency": o.currency,
                "paid_total_cents": o.paid_total_cents.filter(|_| money),
                "paid_currency": o.paid_currency.filter(|_| money),
                "provider": o.provider,
                "provider_transaction_id": o.provider_transaction_id.filter(|_| money),
                "created_at": views::time(o.created_at),
                "paid_at": o.paid_at.map(views::time),
                "refunded_at": o.refunded_at.map(views::time),
                "failed_at": o.failed_at.map(views::time),
            }));
        }
        offset += n;
        if n == 0 || offset >= total {
            break;
        }
    }
    Ok(out)
}

// Finding someone by login

/// How long a login we stored is taken as it is.
fn login_fresh() -> chrono::Duration {
    chrono::Duration::hours(24)
}

/// The account that has this Twitch or Kick login, for giving it something: a gift, a place as an
/// editor. We learn a login when its owner signs in, and logins change hands. One we stored over a
/// day ago is checked with the platform by the account's ID, which never changes, so nothing goes to
/// someone who used to have the name. `None` when nobody here has it; `unavailable` when the platform
/// can't be asked. Holds no database connection while it asks.
pub async fn by_login(
    state: &AppState,
    platform: Platform,
    login: &str,
) -> ApiResult<Option<Uuid>> {
    find_login(state, platform, login, None).await
}

/// How often one list of logins may ask a platform, how many at the same time, and for how long.
const LIST_ASKS: usize = 200;
const LIST_ASKS_AT_ONCE: usize = 4;
const LIST_ASKS_FOR: Duration = Duration::from_secs(15);

/// What is left of a list's questions to the platforms.
struct Asks {
    left: AtomicUsize,
    until: Instant,
}

impl Asks {
    fn new() -> Self {
        Self {
            left: AtomicUsize::new(LIST_ASKS),
            until: Instant::now() + LIST_ASKS_FOR,
        }
    }

    /// Whether one more may be asked; counts it.
    fn take(&self) -> bool {
        Instant::now() < self.until
            && self
                .left
                .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_sub(1))
                .is_ok()
    }
}

/// [`by_login`] for a list, by platform and lower-cased login: the account, or `not_found` or
/// `unavailable` for the ones nobody could confirm. What it learned is stored, so a long list sent
/// again gets further. Holds no database connection while it asks.
pub async fn by_logins(
    state: &AppState,
    logins: &[(Platform, String)],
) -> ApiResult<HashMap<(Platform, String), Result<Uuid, &'static str>>> {
    let mut wanted: HashMap<Platform, HashSet<String>> = HashMap::new();
    for (platform, login) in logins {
        wanted
            .entry(*platform)
            .or_default()
            .insert(login.to_lowercase());
    }
    let mut out = HashMap::new();
    let mut old = Vec::new();
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    for (platform, names) in wanted {
        let names: Vec<String> = names.into_iter().collect();
        let known: HashMap<String, accounts::Identity> =
            accounts::find_by_logins(&mut conn, platform, &names)
                .await
                .map_err(db_error)?
                .into_iter()
                .map(|i| (i.login.to_lowercase(), i))
                .collect();
        for name in names {
            match known.get(&name) {
                None => {
                    out.insert((platform, name), Err("not_found"));
                }
                Some(i) if Utc::now() - i.refreshed_at < login_fresh() => {
                    out.insert((platform, name), Ok(i.account_id));
                }
                Some(_) => old.push((platform, name)),
            }
        }
    }
    drop(conn);
    let asks = &Asks::new();
    let checked: Vec<_> = stream::iter(old)
        .map(|(platform, name)| async move {
            let found = match find_login(state, platform, &name, Some(asks)).await {
                Ok(found) => found.ok_or("not_found"),
                Err(err) if err.code == "unavailable" => Err("unavailable"),
                Err(err) => return Err(err),
            };
            Ok(((platform, name), found))
        })
        .buffer_unordered(LIST_ASKS_AT_ONCE)
        .try_collect()
        .await?;
    out.extend(checked);
    Ok(out)
}

fn login_unchecked() -> ApiError {
    ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "unavailable",
        "We can't check who has that login right now. Try again in a few minutes.",
    )
}

/// [`by_login`], within what is left of a list's `asks`.
async fn find_login(
    state: &AppState,
    platform: Platform,
    login: &str,
    asks: Option<&Asks>,
) -> ApiResult<Option<Uuid>> {
    // Each round brings one stored login up to date; the next finds who else has it, if anyone.
    for _ in 0..3 {
        let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
        let found = accounts::find_by_login(&mut conn, platform, login)
            .await
            .map_err(db_error)?;
        drop(conn);
        let Some(identity) = found else {
            return Ok(None);
        };
        if Utc::now() - identity.refreshed_at < login_fresh() {
            return Ok(Some(identity.account_id));
        }
        if asks.is_some_and(|a| !a.take()) {
            return Err(login_unchecked());
        }
        let asking = state.auth.user_by_id(platform, &identity.platform_user_id);
        let answer = match asks {
            Some(a) => tokio::time::timeout_at(a.until, asking)
                .await
                .map_err(|_| login_unchecked())?,
            None => asking.await,
        };
        let user = answer.map_err(|err| {
            tracing::warn!(%platform, error = %err, "asking the platform about a login failed");
            login_unchecked()
        })?;
        let Some(user) = user else {
            return Ok(None);
        };
        let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
        accounts::refresh(
            &mut conn,
            accounts::Profile {
                platform,
                platform_user_id: &user.id,
                login: &user.login,
                display_name: &user.display_name,
                avatar: user.avatar.as_deref(),
            },
        )
        .await
        .map_err(db_error)?;
    }
    Ok(None)
}

/// The platform and login a page showed for the account it sends, when it sent both.
pub fn shown_login(platform: Option<Platform>, login: Option<&str>) -> Option<(Platform, &str)> {
    let login = login.map(str::trim).filter(|l| !l.is_empty())?;
    Some((platform?, login))
}

/// Whether `account` still has the login it was picked by, by the rule of [`by_login`]: the ID says
/// who is meant only as far as the name beside it was theirs. Any of an account's logins will do.
/// `unavailable` when the platform can't be asked. Holds no database connection while it asks.
pub async fn still_has_login(
    state: &AppState,
    account: Uuid,
    platform: Platform,
    login: &str,
) -> ApiResult<bool> {
    let login = login.trim().trim_start_matches('@');
    if login.is_empty() || login.len() > 64 {
        return Ok(false);
    }
    Ok(by_login(state, platform, login).await? == Some(account))
}

// Deleting

/// Whether `confirm` names one of the account's logins (any case, a leading `@` allowed).
pub fn confirms(confirm: &str, logins: &[String]) -> bool {
    let typed = confirm.trim().trim_start_matches('@');
    !typed.is_empty() && logins.iter().any(|l| l.eq_ignore_ascii_case(typed))
}

/// Deletes the caller's account, as the module says: hidden at once, erased after 30 days unless
/// restored. `confirm` must be one of its Twitch or Kick logins, and the request must come from
/// the website (the cookie session), not an app token. The owner's account can't be deleted. 3
/// tries an hour per account (`rate_limited`). Returns when it will be erased.
pub async fn delete_account(
    state: &AppState,
    caller: &Caller,
    confirm: &str,
) -> ApiResult<DateTime<Utc>> {
    if caller.via != Via::Cookie {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "website_only",
            "Use cyex.tv to delete your account.",
        ));
    }
    if caller.owner {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "owner_protected",
            "The owner's account can't be deleted.",
        ));
    }
    // Counts every try, so a wrong confirmation can't be guessed at.
    state
        .limits
        .delete_account
        .check(&ids::to_text(caller.account_id))
        .map_err(|wait| {
            rate_limited_in(
                "Too many account deletion attempts. Try again in an hour.",
                wait,
            )
        })?;
    let account_id = caller.account_id;
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    privacy::lock_live(&mut tx, account_id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    // A restricted or blocked account can't delete itself: signing in again after it is erased
    // would make a fresh, unrestricted account.
    let account = accounts::get(&mut tx, account_id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    let uploads = cyex_tv_db::avatars::running_restriction(&mut tx, account_id)
        .await
        .map_err(db_error)?
        .is_some()
        || cyex_tv_db::offline_screens::running_restriction(&mut tx, account_id)
            .await
            .map_err(db_error)?
            .is_some();
    if account.held() || uploads {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "restricted",
            "A restricted account can't be deleted. Write to us if you want it removed.",
        ));
    }
    let logins: Vec<String> = accounts::identities(&mut tx, account_id)
        .await
        .map_err(db_error)?
        .into_iter()
        .map(|i| i.login)
        .collect();
    if !confirms(confirm, &logins) {
        return Err(bad(
            "confirm_mismatch",
            "Enter one of your Twitch or Kick logins to confirm.",
        ));
    }
    let erase_after = Utc::now() + chrono::Duration::days(privacy::UNDO_DAYS);
    if !privacy::schedule_erase(&mut tx, account_id, erase_after)
        .await
        .map_err(db_error)?
    {
        return Err(not_found());
    }
    record_audit(
        &mut tx,
        account_id,
        Audit::new(
            "account.deletion_scheduled",
            "account",
            &ids::to_text(account_id),
        )
        .change(
            None,
            Some(json!({ "erase_after": views::time(erase_after) })),
        ),
    )
    .await?;
    // A subscription stops renewing: the paid time runs out, and the 30 days to undo the deletion
    // still apply. Queued with the deletion itself, so nothing that happens to this request can
    // leave a deleted account being charged; the worker tells Polar and tries until it answers.
    polar_subscriptions::stop_renewing(&mut tx, account_id, "account_deletion")
        .await
        .map_err(db_error)?;
    tx.commit().await.map_err(sqlx_error)?;
    state.key_cache.forget_account(account_id);
    tracing::info!(account = %ids::to_text(account_id), "account deletion scheduled");
    Ok(erase_after)
}

/// The deletion a signed-in-to-restore session may undo (`pendingDeletion`): when it was asked
/// for, when the account will be erased, and the name it showed. `None` when there is none.
pub async fn pending_deletion(
    state: &AppState,
    pending: &Caller,
) -> ApiResult<Option<PendingDeletion>> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let Some(account) = accounts::get(&mut conn, pending.account_id)
        .await
        .map_err(db_error)?
    else {
        return Ok(None);
    };
    if !account.restorable(Utc::now()) {
        return Ok(None);
    }
    let (Some(deleted_at), Some(erase_after)) = (account.deleted_at, account.erase_after) else {
        return Ok(None);
    };
    let identity = accounts::identities(&mut conn, account.id)
        .await
        .map_err(db_error)?
        .into_iter()
        .next();
    Ok(Some(PendingDeletion {
        requested_at: views::time(deleted_at),
        erase_after: views::time(erase_after),
        display_name: identity.as_ref().map(|i| i.display_name.clone()),
        avatar: identity.and_then(|i| i.avatar),
    }))
}

/// Restores the account a signed-in-to-restore session belongs to, within the window: it and
/// everything it had show again, and the session becomes a normal one. Audited
/// (`account.restored`). `nothing_to_restore` when the window has passed or there was nothing.
pub async fn restore_account(state: &AppState, pending: &Caller) -> ApiResult<()> {
    if pending.via != Via::Cookie {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "website_only",
            "Use cyex.tv to restore your account.",
        ));
    }
    let account_id = pending.account_id;
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    if !privacy::restore(&mut tx, account_id)
        .await
        .map_err(db_error)?
    {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            "nothing_to_restore",
            "There's no deleted account to restore.",
        ));
    }
    record_audit(
        &mut tx,
        account_id,
        Audit::new("account.restored", "account", &ids::to_text(account_id)).change(None, None),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    tracing::info!(account = %ids::to_text(account_id), "account restored");
    Ok(())
}

/// `me.setSlots` (ADR 0057) from the account's standing at `now`: what is unlocked, the next
/// step, and when it is reached while a subscription runs (subscribed time grows only then).
pub fn set_slots(
    standing: cyex_tv_db::set_slots::Standing,
    now: DateTime<Utc>,
) -> cyex_tv_shared::model::SetSlots {
    let rules = standing.rules;
    let unlocked = standing.unlocked();
    let next = rules.next_after(unlocked);
    let next_at = next.filter(|_| standing.running).map(|n| {
        let left = (rules.seconds_for(n) - standing.seconds).max(0);
        views::time(now + chrono::Duration::seconds(left))
    });
    cyex_tv_shared::model::SetSlots {
        unlocked: u32::try_from(unlocked).unwrap_or(0),
        max: u32::try_from(rules.max).unwrap_or(0),
        step: u32::try_from(rules.step).unwrap_or(0),
        next: next.and_then(|n| u32::try_from(n).ok()),
        next_at,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_lists_are_cut_to_the_cap_and_say_so() {
        let mut fits: Vec<usize> = (0..EXPORT_LIST_CAP).collect();
        assert!(!cap_list(&mut fits));
        assert_eq!(fits.len(), EXPORT_LIST_CAP);
        let mut over: Vec<usize> = (0..=EXPORT_LIST_CAP).collect();
        assert!(cap_list(&mut over));
        assert_eq!(over.len(), EXPORT_LIST_CAP);
        // The kept rows are the first (newest) ones.
        assert_eq!(over[0], 0);
        assert_eq!(over[EXPORT_LIST_CAP - 1], EXPORT_LIST_CAP - 1);
    }

    #[test]
    fn set_slots_name_the_next_step_while_subscribed() {
        use cyex_tv_db::set_slots::{Rules, Standing};
        let now = Utc::now();
        let never = set_slots(
            Standing {
                rules: Rules::DEFAULTS,
                stored: 1000,
                started: false,
                seconds: 0,
                running: false,
            },
            now,
        );
        assert_eq!((never.unlocked, never.next), (1000, Some(1050)));
        assert_eq!(never.next_at, None);
        let ten_days = 10 * 86_400;
        let running = set_slots(
            Standing {
                rules: Rules::DEFAULTS,
                stored: 1050,
                started: true,
                seconds: ten_days,
                running: true,
            },
            now,
        );
        assert_eq!((running.unlocked, running.next), (1050, Some(1100)));
        assert_eq!(
            running.next_at,
            Some(views::time(now + chrono::Duration::days(20)))
        );
        let lapsed = set_slots(
            Standing {
                rules: Rules::DEFAULTS,
                stored: 1100,
                started: true,
                seconds: 40 * 86_400,
                running: false,
            },
            now,
        );
        assert_eq!((lapsed.unlocked, lapsed.next_at), (1100, None));
        let top = set_slots(
            Standing {
                rules: Rules::DEFAULTS,
                stored: 2500,
                started: true,
                seconds: 0,
                running: true,
            },
            now,
        );
        assert_eq!((top.unlocked, top.next, top.next_at), (2500, None, None));
        assert_eq!((top.max, top.step), (2500, 50));
    }

    #[test]
    fn devices_are_named_without_versions() {
        let site = SessionKind::Site;
        for (ua, want) in [
            (
                "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Edg/131.0.0.0",
                "Edge on Windows",
            ),
            (
                "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:133.0) Gecko/20100101 Firefox/133.0",
                "Firefox on Windows",
            ),
            (
                "Mozilla/5.0 (iPhone; CPU iPhone OS 18_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Mobile/15E148 Safari/604.1",
                "Safari on iPhone",
            ),
            (
                "Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Mobile Safari/537.36",
                "Chrome on Android",
            ),
            (
                "Mozilla/5.0 (Macintosh; Intel Mac OS X 14_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Safari/605.1.15",
                "Safari on macOS",
            ),
            ("curl/8.9.1", "Unknown device"),
        ] {
            assert_eq!(device_name(site, Some(ua)), want, "{ua}");
        }
        assert_eq!(device_name(site, None), "Unknown device");
        assert_eq!(device_name(SessionKind::App, None), "cyex.tv app");
        assert_eq!(
            device_name(SessionKind::App, Some("cyex-deck/1.2 (Windows)")),
            "App on Windows"
        );
        // A console token is named for what it is, whichever browser made it.
        assert_eq!(
            device_name(
                SessionKind::Console,
                Some("Mozilla/5.0 (Windows NT 10.0) Firefox/140.0")
            ),
            "Console token"
        );
        assert_eq!(device_name(SessionKind::Console, None), "Console token");
    }

    #[test]
    fn confirm_needs_a_login() {
        let logins = vec!["Lumen_Fox".to_owned(), "lumenkick".to_owned()];
        assert!(confirms("lumen_fox", &logins));
        assert!(confirms(" @LUMENKICK ", &logins));
        assert!(!confirms("", &logins));
        assert!(!confirms("@", &logins));
        assert!(!confirms("lumen", &logins));
    }
}
