//! Animated offline screens (ADR 0093). Shared by GraphQL and the REST routes.
//!
//! - **Upload:** a subscriber, not stopped by staff, one at a time and at most 5 in 24 hours. The
//!   API gives a presigned `PUT` to the media bucket and never sees the bytes; `finalize` checks
//!   the object's size and queues `offline_screen.convert`. Everything else about the file is
//!   checked by the media worker, which makes the files and the screen current.
//! - **Off** without a media store and its public address (`AppState::media`): uploads answer
//!   `offline_screens_off`, the lookup `null`.
//! - **Staff:** `offline_screens.remove` takes a screen's content down for every account that has
//!   it (files deleted and purged at once, owners notified, audited) and blocks its hash;
//!   `offline_screens.restrict` stops an account uploading, which also cancels an upload in
//!   progress. The guards are the ones of profile pictures (`avatars`); reports are resolved in
//!   `abuse`.
//! - **Clients:** `GET /v1/offline-screens/{platform}/{channel_id}`.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use cyex_tv_auth::Caller;
use cyex_tv_db::keyset::{Key, KeyType, Value as Position};
use cyex_tv_db::offline_screens::{self as db, NewUpload, OfflineScreen as Row};
use cyex_tv_db::{
    DbError, accounts, audit, ids, jobs, notifications, reads, reports, subscriptions,
};
use cyex_tv_shared::config::ConfigError;
use cyex_tv_shared::error::{ApiError, ApiResult};
use cyex_tv_shared::model::{
    AccountSummary, AdminOfflineScreen, AvatarBlock, BlockedPictures, ChannelOfflineScreen,
    MyOfflineScreens, OfflineScreen, OfflineScreenEntry, OfflineScreenFile, OfflineScreenLimits,
    OfflineScreenPage, OfflineScreenState, OfflineScreenTab, Platform,
};
use cyex_tv_shared::offline_screens as rules;
use cyex_tv_shared::permissions;
use cyex_tv_storage::{S3Config, Store, offline_screen_key, upload_key};
use serde_json::{Value, json};
use sqlx::{Connection, PgConnection};
use uuid::Uuid;

use crate::avatars::{blocked_view, day, may_act, may_take_from, parse_hash, restriction_view};
use crate::catalog::{db_error, not_found, parse_id, require_any};
use crate::cosmetics::reason;
use crate::errors::{self, Audit, conflict, record_audit, sqlx_error};
use crate::paging::Paged;
use crate::state::AppState;
use crate::views::time;

/// How long the presigned URL takes a `PUT`, and the upload may be finalized: long enough for
/// 100 MB over a slow line.
pub const UPLOAD_VALID: Duration = Duration::from_secs(30 * 60);
/// How long after the URL's end the worker looks once more for a file sent with it. One begun in
/// the URL's last minute may take long to arrive.
const FORGET_AFTER: Duration = Duration::from_secs(90 * 60);
/// Tries of a conversion.
const CONVERT_TRIES: i32 = 3;
/// The audit action of a removal, which the staff queue's Removed tab lists.
const REMOVED: &str = "offline_screen.removed";

/// The media bucket and the public address its files are served at.
#[derive(Clone)]
pub struct Media {
    pub store: Store,
    /// Without a trailing slash.
    pub url: Arc<str>,
}

impl Media {
    pub fn new(store: Store, url: &str) -> Self {
        Self {
            store,
            url: url.trim_end_matches('/').into(),
        }
    }
}

/// The media bucket's settings and `CYEX_TV_MEDIA_URL`; `None` (the feature is off) with any of
/// them missing.
pub fn config(
    get: impl Fn(&str) -> Option<String>,
) -> Result<Option<(S3Config, String)>, ConfigError> {
    let Some(url) = get("CYEX_TV_MEDIA_URL")
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())
    else {
        return Ok(None);
    };
    let local = ["http://localhost", "http://127.0.0.1"]
        .iter()
        .any(|p| url.starts_with(p));
    if !url.starts_with("https://") && !local {
        return Err(ConfigError::Invalid {
            name: "CYEX_TV_MEDIA_URL",
            reason: "use an https:// address".to_owned(),
        });
    }
    Ok(S3Config::from_media_source(get)?.map(|s3| (s3, url)))
}

// Errors and views

fn off() -> ApiError {
    ApiError::new(
        StatusCode::NOT_IMPLEMENTED,
        "offline_screens_off",
        "Offline screens aren't available right now.",
    )
}

fn subscription_required() -> ApiError {
    ApiError::new(
        StatusCode::FORBIDDEN,
        "subscription_required",
        "Offline screens are for subscribers. Yours are kept and show again once you subscribe.",
    )
}

fn restricted(until: Option<DateTime<Utc>>) -> ApiError {
    let message = match until {
        Some(t) => format!("You can't upload offline screens until {}.", day(t)),
        None => "You can't upload offline screens anymore.".to_owned(),
    };
    ApiError::new(StatusCode::FORBIDDEN, "offline_screen_restricted", message)
}

fn already_finalized() -> ApiError {
    conflict(
        "already_finalized",
        "This upload has already been finalized.",
    )
}

fn unavailable(err: &cyex_tv_storage::StorageError) -> ApiError {
    tracing::error!(error = %err, "the media store failed");
    ApiError::unavailable("Uploads aren't available right now.")
}

pub fn limits() -> OfflineScreenLimits {
    OfflineScreenLimits {
        max_bytes: rules::MAX_BYTES,
        min_duration_ms: rules::MIN_DURATION_MS,
        max_duration_ms: rules::MAX_DURATION_MS,
        min_width: rules::MIN_WIDTH,
        min_height: rules::MIN_HEIGHT,
        max_width: rules::MAX_WIDTH,
        max_height: rules::MAX_HEIGHT,
        max_fps: rules::MAX_FPS,
        history: rules::HISTORY as u32,
        uploads_per_day: rules::UPLOADS_PER_DAY,
        formats: rules::FORMATS.map(str::to_owned).to_vec(),
    }
}

fn size(v: Option<i32>) -> Option<u32> {
    v.and_then(|v| u32::try_from(v).ok())
}

/// The address of one file of a finished screen; none while the feature is off or the files
/// aren't made.
fn file_url(state: &AppState, row: &Row, file: &str) -> Option<String> {
    let media = state.media.as_ref()?;
    let sha = row.sha256.as_ref().filter(|_| row.state == "ready")?;
    Some(format!(
        "{}/{}",
        media.url,
        offline_screen_key(&db::hex(sha), file)
    ))
}

/// The video files, largest first, from the column the media worker writes.
fn files(state: &AppState, row: &Row) -> Vec<OfflineScreenFile> {
    let mut out: Vec<OfflineScreenFile> = row
        .files
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|f| {
            let height = u32::try_from(f["height"].as_u64()?).ok()?;
            Some(OfflineScreenFile {
                height,
                url: file_url(state, row, &rules::video_file(height))?,
                bytes: f["bytes"].as_u64()?,
            })
        })
        .collect();
    out.sort_by_key(|f| std::cmp::Reverse(f.height));
    out
}

pub(crate) fn screen(state: &AppState, row: &Row) -> OfflineScreen {
    OfflineScreen {
        id: ids::to_text(row.id),
        state: OfflineScreenState::parse(&row.state),
        progress: if row.state == "ready" {
            100
        } else {
            u32::try_from(row.progress).unwrap_or(0)
        },
        error_code: row.error_code.clone(),
        error: row.error.clone(),
        animated: row.animated.unwrap_or(false),
        width: size(row.width),
        height: size(row.height),
        duration_ms: size(row.duration_ms),
        flashing: row.flashing,
        created_at: time(row.created_at),
        poster_url: file_url(state, row, rules::POSTER),
        files: files(state, row),
    }
}

// The account's own

/// Your screens, what shows and where, and what you may do.
pub async fn mine(state: &AppState, caller: &Caller) -> ApiResult<MyOfflineScreens> {
    let mut conn = errors::conn(state).await?;
    mine_in(state, &mut conn, caller.account_id).await
}

async fn mine_in(
    state: &AppState,
    conn: &mut PgConnection,
    account: Uuid,
) -> ApiResult<MyOfflineScreens> {
    let choice = db::choice(conn, account).await.map_err(db_error)?;
    let list = db::list(conn, account).await.map_err(db_error)?;
    let subscribed = subscriptions::is_subscriber(conn, account)
        .await
        .map_err(db_error)?;
    let blocked = db::running_restriction(conn, account)
        .await
        .map_err(db_error)?
        .map(|r| AvatarBlock {
            until: r.until.map(time),
        });
    let (used, _) = db::recent_attempts(conn, account).await.map_err(db_error)?;
    Ok(MyOfflineScreens {
        enabled: state.media.is_some(),
        subscribed,
        current: list
            .iter()
            .find(|s| Some(s.id) == choice.current_offline_screen_id)
            .map(|s| screen(state, s)),
        history: list.iter().map(|s| screen(state, s)).collect(),
        twitch: choice.offline_screen_twitch,
        kick: choice.offline_screen_kick,
        blocked,
        uploads_left: rules::UPLOADS_PER_DAY.saturating_sub(u32::try_from(used).unwrap_or(0)),
        limits: limits(),
    })
}

/// Who may upload at all: a subscriber, not stopped by staff.
async fn may_upload(conn: &mut PgConnection, account: Uuid) -> ApiResult<()> {
    if !subscriptions::is_subscriber(conn, account)
        .await
        .map_err(db_error)?
    {
        return Err(subscription_required());
    }
    if let Some(r) = db::running_restriction(conn, account)
        .await
        .map_err(db_error)?
    {
        return Err(restricted(r.until));
    }
    Ok(())
}

/// Checks what an upload is declared as. Only a first filter: the media worker reads the bytes.
fn check_declared(content_type: &str, size: u64) -> ApiResult<()> {
    if !rules::FORMATS.contains(&content_type) {
        return Err(ApiError::new(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "unsupported_media_type",
            rules::failure::text(rules::failure::UNSUPPORTED_FORMAT),
        ));
    }
    if size == 0 {
        return Err(errors::bad(
            "bad_form",
            "size is the file's length in bytes, at least 1.",
        ));
    }
    if size > rules::MAX_BYTES {
        return Err(ApiError::new(
            StatusCode::PAYLOAD_TOO_LARGE,
            "too_large",
            rules::failure::text(rules::failure::TOO_LARGE),
        )
        .with_details(rules::MAX_BYTES, size));
    }
    Ok(())
}

/// An upload as opened: where the client sends the bytes.
#[derive(Clone, Debug)]
pub struct Opened {
    pub id: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub expires_at: DateTime<Utc>,
}

/// Opens an upload of `size` bytes of `content_type`: a presigned `PUT` to the media bucket. It
/// counts against the day's uploads now, whatever becomes of it.
pub async fn open(
    state: &AppState,
    caller: &Caller,
    size: u64,
    content_type: &str,
) -> ApiResult<Opened> {
    let media = state.media.as_ref().ok_or_else(off)?;
    let account = caller.account_id;
    let mut conn = errors::conn(state).await?;
    may_upload(&mut conn, account).await?;
    check_declared(content_type, size)?;
    let id = ids::new_id();
    let put = media
        .store
        .presign_put(
            &upload_key(&ids::to_text(id)),
            content_type,
            size,
            UPLOAD_VALID,
        )
        .ok_or_else(off)?;
    let expires_at =
        Utc::now() + chrono::Duration::from_std(UPLOAD_VALID).map_err(|_| ApiError::internal())?;

    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    // Under the account's lock two uploads at once can't both pass, and a stop placed or a
    // subscription ended meanwhile counts.
    db::lock_account(&mut tx, account).await.map_err(db_error)?;
    may_upload(&mut tx, account).await?;
    if db::in_progress(&mut tx, account).await.map_err(db_error)?
        >= i64::from(rules::UPLOADS_IN_PROGRESS)
    {
        return Err(conflict(
            "upload_in_progress",
            "Another offline screen is still being uploaded or converted. Wait for it or cancel it first.",
        ));
    }
    let (used, oldest) = db::recent_attempts(&mut tx, account)
        .await
        .map_err(db_error)?;
    if used >= i64::from(rules::UPLOADS_PER_DAY) {
        let free = oldest.map_or(0, |at| {
            (at + chrono::Duration::hours(24) - Utc::now()).num_seconds()
        });
        return Err(errors::rate_limited(
            "You can upload up to 5 offline screens in 24 hours. Try again later.",
        )
        .retry_after(u64::try_from(free).unwrap_or(1)));
    }
    db::record_attempt(&mut tx, account)
        .await
        .map_err(db_error)?;
    db::open_upload(
        &mut tx,
        &NewUpload {
            id,
            account_id: account,
            declared_bytes: i64::try_from(size).map_err(|_| ApiError::internal())?,
            declared_mime: content_type,
            expires_at,
        },
    )
    .await
    .map_err(db_error)?;
    jobs::enqueue_in(
        &mut tx,
        rules::JOB_FORGET_UPLOAD,
        &json!({ "id": ids::to_text(id) }),
        jobs::REMOVAL_ATTEMPTS,
        chrono::Duration::from_std(UPLOAD_VALID + FORGET_AFTER)
            .map_err(|_| ApiError::internal())?,
    )
    .await
    .map_err(db_error)?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(Opened {
        id: ids::to_text(id),
        url: put.url,
        headers: put.headers,
        expires_at,
    })
}

/// Checks that the bytes arrived with the declared size (without reading them) and hands the
/// upload to the media worker.
pub async fn finalize(
    state: &AppState,
    caller: &Caller,
    raw_id: &str,
) -> ApiResult<MyOfflineScreens> {
    let media = state.media.as_ref().ok_or_else(off)?;
    let id = parse_id(raw_id)?;
    let account = caller.account_id;
    let mut conn = errors::conn(state).await?;
    // Someone else's upload reads as missing, like an unknown one.
    let upload = db::get(&mut conn, id)
        .await
        .map_err(db_error)?
        .filter(|u| u.account_id == account)
        .ok_or_else(not_found)?;
    // Before the state: a stop cancelled the upload, and that is what to say.
    may_upload(&mut conn, account).await?;
    if upload.state != "uploading" {
        return Err(already_finalized());
    }
    if upload.expires_at <= Utc::now() {
        return Err(ApiError::new(
            StatusCode::GONE,
            "upload_expired",
            "This upload has expired. Start a new one.",
        ));
    }
    drop(conn);
    let key = upload_key(&ids::to_text(id));
    let Some(stored) = media
        .store
        .size_of(&key)
        .await
        .map_err(|e| unavailable(&e))?
    else {
        return Err(conflict(
            "upload_missing",
            "Nothing has been uploaded yet. PUT the file to the upload URL, then finalize.",
        ));
    };
    let declared = u64::try_from(upload.declared_bytes).unwrap_or(0);
    let mut conn = errors::conn(state).await?;
    if stored != declared {
        // Given up: the clean-up deletes the row, and the object if this delete fails.
        db::expire_upload(&mut conn, id).await.map_err(db_error)?;
        discard(media, id).await;
        return Err(ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "size_mismatch",
            format!(
                "Uploaded file is {stored} bytes, which doesn't match the declared {declared} bytes. Start a new upload."
            ),
        ));
    }
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    db::lock_account(&mut tx, account).await.map_err(db_error)?;
    may_upload(&mut tx, account).await?;
    if !db::finalize(&mut tx, id).await.map_err(db_error)? {
        return Err(already_finalized());
    }
    jobs::enqueue(
        &mut tx,
        rules::JOB_CONVERT,
        &json!({ "id": ids::to_text(id) }),
        CONVERT_TRIES,
    )
    .await
    .map_err(db_error)?;
    record_audit(
        &mut tx,
        account,
        Audit::new(
            "offline_screen.uploaded",
            "offline_screen",
            &ids::to_text(id),
        )
        .change(
            None,
            Some(json!({ "bytes": declared, "content_type": upload.declared_mime })),
        )
        .subject(Some(account)),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    mine_in(state, &mut conn, account).await
}

/// Deletes an upload's staging object now. The clean-up retries what fails here.
async fn discard(media: &Media, id: Uuid) {
    if let Err(err) = media.store.delete(&upload_key(&ids::to_text(id))).await {
        tracing::warn!(error = %err, "deleting a given up upload failed; the clean-up retries");
    }
}

/// Shows one of your screens, or none (`id` null, the history kept). One still in progress shows
/// once it is ready.
pub async fn set_current(
    state: &AppState,
    caller: &Caller,
    id: Option<&str>,
) -> ApiResult<MyOfflineScreens> {
    let id = id.map(parse_id).transpose()?;
    let account = caller.account_id;
    let mut conn = errors::conn(state).await?;
    if id.is_some()
        && !subscriptions::is_subscriber(&mut conn, account)
            .await
            .map_err(db_error)?
    {
        return Err(subscription_required());
    }
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    if !db::set_current(&mut tx, account, id)
        .await
        .map_err(db_error)?
    {
        return Err(not_found());
    }
    tx.commit().await.map_err(sqlx_error)?;
    mine_in(state, &mut conn, account).await
}

/// On which platforms your screen shows; `None` leaves one as it is.
pub async fn set_platforms(
    state: &AppState,
    caller: &Caller,
    twitch: Option<bool>,
    kick: Option<bool>,
) -> ApiResult<MyOfflineScreens> {
    let mut conn = errors::conn(state).await?;
    db::set_platforms(&mut conn, caller.account_id, twitch, kick)
        .await
        .map_err(db_error)?;
    mine_in(state, &mut conn, caller.account_id).await
}

/// Deletes one of your screens, or cancels the upload in progress. Its files go once no account
/// has the same screen.
pub async fn delete(state: &AppState, caller: &Caller, id: &str) -> ApiResult<MyOfflineScreens> {
    let id = parse_id(id)?;
    let mut conn = errors::conn(state).await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let gone = db::delete(&mut tx, caller.account_id, id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    tx.commit().await.map_err(sqlx_error)?;
    if gone.state == "uploading"
        && let Some(media) = &state.media
    {
        discard(media, id).await;
    }
    mine_in(state, &mut conn, caller.account_id).await
}

/// Reports a finished screen of another account, by the ID the lookup gives. It may have been
/// switched away from since the caller saw it. The same gates and hourly cap as other reports.
pub async fn report(state: &AppState, caller: &Caller, id: &str, why: &str) -> ApiResult<bool> {
    let why = crate::abuse::text(why, "reason")?;
    let id = parse_id(id)?;
    let mut conn = errors::conn(state).await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    crate::abuse::may_report(&mut tx, caller).await?;
    let found = db::get(&mut tx, id)
        .await
        .map_err(db_error)?
        .filter(|s| s.state == "ready")
        .ok_or_else(not_found)?;
    if found.account_id == caller.account_id {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "own_account",
            "You can't report your own offline screen.",
        ));
    }
    let sha = found.sha256.as_deref().ok_or_else(ApiError::internal)?;
    match reports::create_offline_screen(&mut tx, id, sha, caller.account_id, &why).await {
        Ok(_) => {
            tx.commit().await.map_err(sqlx_error)?;
            Ok(true)
        }
        Err(DbError::AlreadyInSet) => Err(conflict(
            "already_reported",
            "You've already reported this offline screen. A moderator will review it.",
        )),
        Err(err) => Err(db_error(err)),
    }
}

// Staff

/// Removes one screen as content: every account's screen of the same bytes goes, each owner is
/// told, open reports on them close as actioned, the files are deleted and purged at once, and the
/// hash is blocked. A holder the caller may not act on keeps its screen, and then the files stay.
/// The target was checked by `may_act`. False when the screen has no content yet or is gone.
async fn remove_content_in(
    state: &AppState,
    tx: &mut PgConnection,
    caller: &Caller,
    row: &Row,
    why: &str,
) -> ApiResult<bool> {
    let Some(sha) = &row.sha256 else {
        return Ok(false);
    };
    let account = row.account_id;
    db::lock_content(tx, sha).await.map_err(db_error)?;
    let mut allowed = vec![account];
    let mut kept = false;
    for holder in db::holders(tx, sha).await.map_err(db_error)? {
        if holder == account {
            continue;
        }
        if may_take_from(state, tx, caller, holder).await? {
            allowed.push(holder);
        } else {
            kept = true;
        }
    }
    reports::action_for_offline_screen_content(tx, sha, &allowed, caller.account_id, why)
        .await
        .map_err(db_error)?;
    let owners = db::delete_content(tx, sha, &allowed)
        .await
        .map_err(db_error)?;
    if owners.is_empty() {
        // Someone else removed it while this waited for the lock.
        return Ok(false);
    }
    for owner in &owners {
        notifications::create(
            tx,
            *owner,
            "account.offline_screen_removed",
            &json!({ "reason": why }),
        )
        .await
        .map_err(db_error)?;
    }
    if !kept {
        db::queue_delete(tx, sha).await.map_err(db_error)?;
    }
    let newly = db::block(tx, sha, caller.account_id)
        .await
        .map_err(db_error)?;
    record_audit(
        tx,
        caller.account_id,
        Audit::new(REMOVED, "account", &ids::to_text(account))
            .change(
                Some(json!({ "offline_screen_id": ids::to_text(row.id), "sha256": db::hex(sha) })),
                Some(json!({
                    "reason": why,
                    "accounts": owners.iter().map(|o| ids::to_text(*o)).collect::<Vec<_>>(),
                    "files_kept": kept,
                    "blocked": newly,
                })),
            )
            .subject(Some(account)),
    )
    .await?;
    Ok(true)
}

/// Removes the screen a report is about (`offline_screens.remove`), whether or not it is the
/// account's current one. `picture_gone` when it is gone already. Inside `tx`.
pub async fn remove_reported(
    state: &AppState,
    tx: &mut PgConnection,
    caller: &Caller,
    screen_id: Option<Uuid>,
    why: &str,
) -> ApiResult<()> {
    let gone = || {
        conflict(
            "picture_gone",
            "That offline screen is gone already. Dismiss the report.",
        )
    };
    let row = match screen_id {
        Some(id) => db::get(tx, id).await.map_err(db_error)?,
        None => None,
    }
    .ok_or_else(gone)?;
    may_act(
        state,
        tx,
        caller,
        row.account_id,
        permissions::OFFLINE_SCREENS_REMOVE,
    )
    .await?;
    if remove_content_in(state, tx, caller, &row, why).await? {
        Ok(())
    } else {
        Err(gone())
    }
}

/// The account's current screen, removed as content. False when none is set.
async fn remove_current_in(
    state: &AppState,
    tx: &mut PgConnection,
    caller: &Caller,
    account: Uuid,
    why: &str,
) -> ApiResult<bool> {
    let choice = db::choice(tx, account).await.map_err(db_error)?;
    let current = match choice.current_offline_screen_id {
        Some(id) => db::get(tx, id).await.map_err(db_error)?,
        None => None,
    };
    let removed = match current {
        Some(row) => remove_content_in(state, tx, caller, &row, why).await?,
        None => false,
    };
    // An upload in progress doesn't take its place afterwards.
    db::cancel_pending(tx, account).await.map_err(db_error)?;
    Ok(removed)
}

/// Removes one of an account's screens (`offline_screens.remove`): the one named, or the current
/// one. False when there was none.
pub async fn remove(
    state: &AppState,
    caller: &Caller,
    account_id: &str,
    id: Option<&str>,
    why: &str,
) -> ApiResult<bool> {
    let account = parse_id(account_id)?;
    let id = id.map(parse_id).transpose()?;
    let why = reason(why)?;
    let mut conn = errors::conn(state).await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    may_act(
        state,
        &mut tx,
        caller,
        account,
        permissions::OFFLINE_SCREENS_REMOVE,
    )
    .await?;
    let removed = match id {
        None => remove_current_in(state, &mut tx, caller, account, &why).await?,
        Some(id) => {
            let row = db::get(&mut tx, id)
                .await
                .map_err(db_error)?
                .filter(|s| s.account_id == account)
                .ok_or_else(not_found)?;
            remove_content_in(state, &mut tx, caller, &row, &why).await?
        }
    };
    tx.commit().await.map_err(sqlx_error)?;
    Ok(removed)
}

/// Stops an account uploading offline screens (`offline_screens.restrict`), for good or until a
/// time, and cancels its upload in progress; with `remove_current` its screen goes too (needs
/// `offline_screens.remove` as well). It is told.
pub async fn restrict(
    state: &AppState,
    caller: &Caller,
    account_id: &str,
    until_raw: Option<&str>,
    why: &str,
    remove_current: bool,
) -> ApiResult<AdminOfflineScreen> {
    let account = parse_id(account_id)?;
    let why = reason(why)?;
    let ends = crate::avatars::until(until_raw)?;
    let mut conn = errors::conn(state).await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    may_act(
        state,
        &mut tx,
        caller,
        account,
        permissions::OFFLINE_SCREENS_RESTRICT,
    )
    .await?;
    if remove_current {
        require_any(&mut tx, caller, &[permissions::OFFLINE_SCREENS_REMOVE]).await?;
        // Before the stop, which locks the account: a removal locks the file first.
        remove_current_in(state, &mut tx, caller, account, &why).await?;
    }
    let placed = db::restrict(&mut tx, account, ends, &why, caller.account_id)
        .await
        .map_err(db_error)?;
    record_audit(
        &mut tx,
        caller.account_id,
        Audit::new(
            "offline_screen.restricted",
            "account",
            &ids::to_text(account),
        )
        .change(
            None,
            Some(json!({
                "restriction_id": ids::to_text(placed.id),
                "until": ends.map(time),
                "reason": why,
                "remove_current": remove_current,
            })),
        )
        .subject(Some(account)),
    )
    .await?;
    crate::avatars::tell_uploads_stopped(&mut tx, account, "offline_screen", ends, Some(&why))
        .await?;
    tx.commit().await.map_err(sqlx_error)?;
    admin_in(state, &mut conn, account).await
}

/// Lifts the running stop on uploading (`offline_screens.restrict`). Lifting none changes nothing.
pub async fn lift(
    state: &AppState,
    caller: &Caller,
    account_id: &str,
    why: Option<&str>,
) -> ApiResult<AdminOfflineScreen> {
    let account = parse_id(account_id)?;
    let why = why
        .map(str::trim)
        .filter(|r| !r.is_empty())
        .map(reason)
        .transpose()?;
    let mut conn = errors::conn(state).await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    may_act(
        state,
        &mut tx,
        caller,
        account,
        permissions::OFFLINE_SCREENS_RESTRICT,
    )
    .await?;
    if db::lift(&mut tx, account, caller.account_id)
        .await
        .map_err(db_error)?
    {
        record_audit(
            &mut tx,
            caller.account_id,
            Audit::new(
                "offline_screen.restriction_lifted",
                "account",
                &ids::to_text(account),
            )
            .change(None, Some(json!({ "reason": why })))
            .subject(Some(account)),
        )
        .await?;
    }
    tx.commit().await.map_err(sqlx_error)?;
    admin_in(state, &mut conn, account).await
}

/// An account's offline screen and upload stop, for the admin account page. Needs `users.view`,
/// `offline_screens.remove` or `offline_screens.restrict`.
pub async fn admin(
    state: &AppState,
    caller: &Caller,
    account_id: &str,
) -> ApiResult<AdminOfflineScreen> {
    let account = parse_id(account_id)?;
    let mut conn = errors::conn(state).await?;
    require_any(
        &mut conn,
        caller,
        &[
            permissions::USERS_VIEW,
            permissions::OFFLINE_SCREENS_REMOVE,
            permissions::OFFLINE_SCREENS_RESTRICT,
        ],
    )
    .await?;
    accounts::get(&mut conn, account)
        .await
        .map_err(db_error)?
        .filter(|a| a.deleted_at.is_none() || a.erase_after.is_some())
        .ok_or_else(not_found)?;
    admin_in(state, &mut conn, account).await
}

async fn admin_in(
    state: &AppState,
    conn: &mut PgConnection,
    account: Uuid,
) -> ApiResult<AdminOfflineScreen> {
    let choice = db::choice(conn, account).await.map_err(db_error)?;
    let list = db::list(conn, account).await.map_err(db_error)?;
    let current = list
        .iter()
        .find(|s| Some(s.id) == choice.current_offline_screen_id);
    let shown = match current {
        Some(s) => !shown_among(state, conn, &[s.id]).await?.is_empty(),
        None => false,
    };
    let running = db::running_restriction(conn, account)
        .await
        .map_err(db_error)?;
    Ok(AdminOfflineScreen {
        current: current.map(|s| screen(state, s)),
        shown,
        screens: u32::try_from(list.iter().filter(|s| s.state == "ready").count()).unwrap_or(0),
        restriction: restriction_view(conn, running).await?,
    })
}

/// Which of these screens clients show now; none while the feature is off.
async fn shown_among(
    state: &AppState,
    conn: &mut PgConnection,
    ids: &[Uuid],
) -> ApiResult<Vec<Uuid>> {
    if state.media.is_none() || ids.is_empty() {
        return Ok(Vec::new());
    }
    db::shown_among(conn, ids).await.map_err(db_error)
}

// The staff queue

const QUEUE: [&str; 2] = [
    permissions::OFFLINE_SCREENS_REMOVE,
    permissions::OFFLINE_SCREENS_RESTRICT,
];

/// How many screens wait in the queue's reported tab, for the admin menu.
pub async fn reported_count(state: &AppState, caller: &Caller) -> ApiResult<i64> {
    let mut conn = errors::conn(state).await?;
    require_any(&mut conn, caller, &QUEUE).await?;
    db::reported_count(&mut conn).await.map_err(db_error)
}

/// One tab of the staff queue (`offline_screens.remove` or `offline_screens.restrict`), paged by
/// cursor.
pub async fn queue(
    state: &AppState,
    caller: &Caller,
    tab: OfflineScreenTab,
    after: Option<&str>,
    per_page: Option<u32>,
) -> ApiResult<OfflineScreenPage> {
    let mut conn = errors::conn(state).await?;
    require_any(&mut conn, caller, &QUEUE).await?;
    let limit = i64::from(Paged::OfflineScreens.params().size(per_page));
    let (scope, keys) = match tab {
        OfflineScreenTab::Recent => ("offline_screens:recent", db::recent_keys()),
        OfflineScreenTab::Reported => ("offline_screens:reported", db::reported_keys()),
        OfflineScreenTab::Removed => (
            "offline_screens:removed",
            vec![Key::desc("id", KeyType::Uuid)],
        ),
    };
    let after = crate::cursor::decode(after, scope, &keys)?;
    let page = match tab {
        OfflineScreenTab::Recent => db::recent(&mut conn, after.as_deref(), limit).await,
        OfflineScreenTab::Reported => db::reported(&mut conn, after.as_deref(), limit).await,
        OfflineScreenTab::Removed => {
            let before = match after.as_deref() {
                Some([Position::Uuid(id)]) => Some(*id),
                _ => None,
            };
            let (items, last) = removed(&mut conn, before, limit).await?;
            return Ok(OfflineScreenPage {
                items,
                next: last.map(|id| crate::cursor::encode(scope, &[Position::Uuid(id)])),
            });
        }
    }
    .map_err(db_error)?;
    Ok(OfflineScreenPage {
        items: entries(state, &mut conn, &page.rows).await?,
        next: crate::cursor::next(scope, page.next.as_ref()),
    })
}

/// Screens as queue lines: whose they are, whether they show, their open reports and whether the
/// file is blocked (a holder the remover could not act on keeps its screen).
async fn entries(
    state: &AppState,
    conn: &mut PgConnection,
    rows: &[db::Queued],
) -> ApiResult<Vec<OfflineScreenEntry>> {
    let ids: Vec<Uuid> = rows.iter().map(|r| r.screen.id).collect();
    let owners: Vec<Uuid> = rows.iter().map(|r| r.screen.account_id).collect();
    let hashes: Vec<Vec<u8>> = rows
        .iter()
        .filter_map(|r| r.screen.sha256.clone())
        .collect();
    let names = reads::summaries(conn, &owners).await.map_err(db_error)?;
    let shown = shown_among(state, conn, &ids).await?;
    let mut open = db::open_reports(conn, &ids).await.map_err(db_error)?;
    let blocked = db::blocked_among(conn, &hashes).await.map_err(db_error)?;
    Ok(rows
        .iter()
        .map(|r| {
            let s = &r.screen;
            let (reports, reasons) = open.remove(&s.id).unwrap_or_default();
            OfflineScreenEntry {
                id: ids::to_text(s.id),
                at: time(r.at),
                account: names.get(&s.account_id).map(AccountSummary::from),
                screen: Some(screen(state, s)),
                frames_url: s
                    .animated
                    .unwrap_or(false)
                    .then(|| file_url(state, s, rules::FRAMES))
                    .flatten(),
                shown: shown.contains(&s.id),
                open_reports: u32::try_from(reports).unwrap_or(0),
                reasons,
                removed_by: None,
                sha256: s.sha256.as_deref().map(db::hex),
                blocked: s.sha256.as_ref().is_some_and(|h| blocked.contains(h)),
            }
        })
        .collect())
}

/// Staff removals from the audit log, newest first, and the last one's ID when more follow.
async fn removed(
    conn: &mut PgConnection,
    before: Option<Uuid>,
    limit: i64,
) -> ApiResult<(Vec<OfflineScreenEntry>, Option<Uuid>)> {
    let mut rows = audit::list(
        conn,
        &audit::Filter {
            action: Some(REMOVED),
            before_id: before,
            ..audit::Filter::default()
        },
        limit + 1,
    )
    .await
    .map_err(db_error)?;
    let limit = usize::try_from(limit).unwrap_or(0);
    let more = rows.len() > limit;
    rows.truncate(limit);
    let last = rows.last().filter(|_| more).map(|r| r.id);

    let hash = |r: &audit::Entry| {
        r.before_json
            .as_ref()
            .and_then(|b| b["sha256"].as_str())
            .and_then(|h| parse_hash(h).ok())
    };
    let hashes: Vec<Vec<u8>> = rows.iter().filter_map(hash).map(|h| h.to_vec()).collect();
    let blocked = db::blocked_among(conn, &hashes).await.map_err(db_error)?;
    let people: Vec<Uuid> = rows
        .iter()
        .flat_map(|r| [ids::from_text(&r.target_id), r.actor_account_id])
        .flatten()
        .collect();
    let names = reads::summaries(conn, &people).await.map_err(db_error)?;
    let who = |id: Option<Uuid>| id.and_then(|i| names.get(&i)).map(AccountSummary::from);
    let items = rows
        .iter()
        .map(|r| {
            let sha = hash(r);
            OfflineScreenEntry {
                id: ids::to_text(r.id),
                at: time(r.created_at),
                account: who(ids::from_text(&r.target_id)),
                screen: None,
                frames_url: None,
                shown: false,
                open_reports: 0,
                reasons: r
                    .after_json
                    .as_ref()
                    .and_then(|a| a["reason"].as_str())
                    .map(str::to_owned)
                    .into_iter()
                    .collect(),
                removed_by: who(r.actor_account_id),
                sha256: sha.map(|h| db::hex(&h)),
                blocked: sha.is_some_and(|h| blocked.iter().any(|b| b[..] == h)),
            }
        })
        .collect();
    Ok((items, last))
}

// The block list

/// The files staff removed, newest 100 first (needs `offline_screens.remove`).
pub async fn blocked_list(state: &AppState, caller: &Caller) -> ApiResult<BlockedPictures> {
    let mut conn = errors::conn(state).await?;
    require_any(&mut conn, caller, &[permissions::OFFLINE_SCREENS_REMOVE]).await?;
    let (rows, total) = db::blocked(&mut conn, 100).await.map_err(db_error)?;
    blocked_view(&mut conn, &rows, total).await
}

/// Lifts a block (needs `offline_screens.remove`): the same file can be used again. False when the
/// hash wasn't blocked. Audited.
pub async fn lift_block(state: &AppState, caller: &Caller, sha256: &str) -> ApiResult<bool> {
    let mut conn = errors::conn(state).await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    require_any(&mut tx, caller, &[permissions::OFFLINE_SCREENS_REMOVE]).await?;
    let sha = parse_hash(sha256)?;
    db::lock_content(&mut tx, &sha).await.map_err(db_error)?;
    let lifted = db::unblock(&mut tx, &sha).await.map_err(db_error)?;
    if lifted {
        record_audit(
            &mut tx,
            caller.account_id,
            Audit::new(
                "offline_screen.block_lifted",
                "offline_screen_hash",
                &db::hex(&sha),
            ),
        )
        .await?;
    }
    tx.commit().await.map_err(sqlx_error)?;
    Ok(lifted)
}

// Reports, the export and clients

/// The reported screens by ID; one that is gone has none.
pub(crate) async fn report_views(
    state: &AppState,
    conn: &mut PgConnection,
    ids: &[Uuid],
) -> ApiResult<HashMap<Uuid, OfflineScreen>> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    Ok(db::get_many(conn, ids)
        .await
        .map_err(db_error)?
        .iter()
        .map(|s| (s.id, screen(state, s)))
        .collect())
}

/// The account's offline screens and the stops on uploading them (the reason, not who placed
/// them), for the data export.
pub(crate) async fn export(conn: &mut PgConnection, account: Uuid) -> ApiResult<(Value, Value)> {
    let choice = db::choice(conn, account).await.map_err(db_error)?;
    let screens: Vec<Value> = db::list(conn, account)
        .await
        .map_err(db_error)?
        .iter()
        .map(|s| {
            json!({
                "id": ids::to_text(s.id),
                "sha256": s.sha256.as_deref().map(db::hex),
                "state": s.state,
                "animated": s.animated,
                "bytes": s.declared_bytes,
                "content_type": s.declared_mime,
                "current": choice.current_offline_screen_id == Some(s.id),
                "uploaded_at": time(s.created_at),
            })
        })
        .collect();
    let stops: Vec<Value> = db::restrictions(conn, account)
        .await
        .map_err(db_error)?
        .iter()
        .map(|r| {
            json!({
                "reason": r.reason,
                "placed_at": time(r.created_at),
                "until": r.until.map(time),
                "lifted_at": r.lifted_at.map(time),
            })
        })
        .collect();
    Ok((
        json!({
            "show_on_twitch": choice.offline_screen_twitch,
            "show_on_kick": choice.offline_screen_kick,
            "screens": screens,
        }),
        json!(stops),
    ))
}

/// The screen a channel shows while offline, or `None` (see `offline_screens::for_channel`).
pub async fn channel(
    state: &AppState,
    platform: Platform,
    channel_id: &str,
) -> ApiResult<Option<ChannelOfflineScreen>> {
    let id = channel_id.trim();
    let valid = (1..=20).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit());
    if state.media.is_none() || !valid {
        return Ok(None);
    }
    let mut conn = errors::conn(state).await?;
    Ok(db::for_channel(&mut conn, platform, id)
        .await
        .map_err(db_error)?
        .and_then(|s| {
            Some(ChannelOfflineScreen {
                id: ids::to_text(s.id),
                animated: s.animated.unwrap_or(false),
                width: size(s.width)?,
                height: size(s.height)?,
                duration_ms: size(s.duration_ms),
                flashing: s.flashing,
                poster_url: file_url(state, &s, rules::POSTER)?,
                files: files(state, &s),
            })
        }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn declared_types_and_sizes_are_checked() {
        for ok in rules::FORMATS {
            assert!(check_declared(ok, rules::MAX_BYTES).is_ok(), "{ok}");
        }
        let over = check_declared("video/mp4", rules::MAX_BYTES + 1).unwrap_err();
        assert_eq!(
            (over.status, over.code),
            (StatusCode::PAYLOAD_TOO_LARGE, "too_large")
        );
        assert_eq!(over.details.unwrap().limit, 104_857_600);
        for bad in ["video/x-matroska", "image/svg+xml", "", "video/mp4; x=1"] {
            let err = check_declared(bad, 10).unwrap_err();
            assert_eq!(
                (err.status, err.code),
                (StatusCode::UNSUPPORTED_MEDIA_TYPE, "unsupported_media_type"),
                "{bad}"
            );
        }
        assert_eq!(check_declared("video/mp4", 0).unwrap_err().code, "bad_form");
    }

    #[test]
    fn a_restriction_names_the_day_or_says_anymore() {
        let t = DateTime::parse_from_rfc3339("2026-12-24T10:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        assert_eq!(
            restricted(Some(t)).message,
            "You can't upload offline screens until 2026/12/24."
        );
        assert_eq!(
            restricted(None).message,
            "You can't upload offline screens anymore."
        );
        assert_eq!(restricted(None).code, "offline_screen_restricted");
    }

    #[test]
    fn the_feature_needs_the_bucket_and_its_public_address() {
        let full = [
            ("CYEX_TV_MEDIA_S3_ENDPOINT", "https://s3.example.test"),
            ("CYEX_TV_MEDIA_S3_BUCKET", "media"),
            ("CYEX_TV_MEDIA_S3_ACCESS_KEY_ID", "id"),
            ("CYEX_TV_MEDIA_S3_SECRET_ACCESS_KEY", "secret"),
            ("CYEX_TV_MEDIA_URL", "https://media.example.test"),
        ];
        let load = |pairs: &[(&str, &str)]| {
            let map: HashMap<String, String> = pairs
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect();
            config(|name| map.get(name).cloned())
        };
        assert!(load(&full).unwrap().is_some());
        for missing in 0..full.len() {
            let mut pairs = full.to_vec();
            pairs.remove(missing);
            assert!(load(&pairs).unwrap().is_none(), "{}", full[missing].0);
        }
        let mut plain = full;
        plain[4].1 = "http://media.example.test";
        assert!(load(&plain).is_err(), "plain http");
    }
}
