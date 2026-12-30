//! Custom profile pictures (ADR 0051). Shared by GraphQL and the REST routes.
//!
//! - **Upload** (`POST /v1/me/avatar`): a subscriber, not stopped by staff, at most 10 an hour.
//!   The bytes are checked under the fixed avatar rules, the original stored, and the picture
//!   recorded as current; the worker makes its files (`avatar.transcode`). The same bytes another
//!   account already has made reuse its files at once.
//! - **History:** at most 5; the 6th upload drops the oldest that isn't current, and a hash's
//!   files go (`avatar.delete`) once no account names them.
//! - **Staff:** `avatars.remove` takes a picture's content down for every account that has it
//!   (files deleted and purged at once, owners notified, audited) and blocks its hash, so the
//!   same file can't be uploaded again until a moderator lifts the block; `avatars.restrict`
//!   stops an account uploading, for good or until a time, and lifts that. Reports on pictures
//!   are filed and resolved in `abuse` (ADR 0054).
//! - **Chat clients:** `GET /v1/avatars/users` names what up to 100 chatters show.

use axum::http::StatusCode;
use bytes::Bytes;
use chrono::Utc;
use cyex_tv_auth::Caller;
use cyex_tv_db::avatars::{self as db, Avatar, NewAvatar};
use cyex_tv_db::{accounts, blocklist, ids, jobs, notifications, reads, subscriptions};
use cyex_tv_media::AvatarRules;
use cyex_tv_shared::avatars::{HISTORY_CAP, UPLOADS_PER_HOUR, cdn_base, custom_avatar};
use cyex_tv_shared::error::{ApiError, ApiResult};
use cyex_tv_shared::model::{
    AccountSummary, AdminAvatar, AvatarBlock, AvatarLimits, AvatarPicture, AvatarRestriction,
    AvatarState, BlockedPicture, BlockedPictures, MyAvatars, Platform, UserAvatar,
};
use cyex_tv_shared::permissions;
use cyex_tv_storage::{Put, avatar_original_key};
use serde_json::json;
use sha2::{Digest, Sha256};
use sqlx::{Connection, PgConnection};
use uuid::Uuid;

use crate::admin::{actor, rule};
use crate::catalog::{db_error, not_found, parse_id, require_any};
use crate::check_process::Sizes;
use crate::cosmetics::reason;
use crate::errors::{self, Audit, bad, record_audit, sqlx_error};
use crate::state::AppState;
use crate::views::time;

/// The longest a timed restriction may run (as other restrictions).
pub const MAX_RESTRICTION_DAYS: i64 = 3650;

// Errors and pure rules

/// `403 subscription_required`: uploading needs a running subscription.
pub fn subscription_required() -> ApiError {
    ApiError::new(
        StatusCode::FORBIDDEN,
        "subscription_required",
        "Custom profile pictures are for subscribers. Your pictures are kept and show again once you subscribe.",
    )
}

/// `403 avatar_blocked`: staff removed this file before, so it can't be uploaded again.
pub fn blocked_hash() -> ApiError {
    ApiError::new(
        StatusCode::FORBIDDEN,
        "avatar_blocked",
        "That picture was removed by staff and can't be uploaded again.",
    )
}

/// The date a person reads, `2026/12/24` (the cyex date format).
pub(crate) fn day(t: chrono::DateTime<Utc>) -> String {
    t.format("%Y/%m/%d").to_string()
}

/// `403 avatar_restricted`: staff stopped the account uploading profile pictures.
pub fn restricted(until: Option<chrono::DateTime<Utc>>) -> ApiError {
    let message = match until {
        Some(t) => format!("You can't upload profile pictures until {}.", day(t)),
        None => "You can't upload profile pictures anymore.".to_owned(),
    };
    ApiError::new(StatusCode::FORBIDDEN, "avatar_restricted", message)
}

/// A restriction's end: in the future and at most ten years out, or `None` for good.
pub fn until(raw: Option<&str>) -> ApiResult<Option<chrono::DateTime<Utc>>> {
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

pub fn limits() -> AvatarLimits {
    AvatarLimits {
        max_bytes: AvatarRules::MAX_BYTES as u64,
        max_side: AvatarRules::MAX_SIDE,
        max_frames: AvatarRules::MAX_FRAMES,
        max_duration_ms: AvatarRules::MAX_DURATION_MS,
        history: HISTORY_CAP as u32,
        uploads_per_hour: UPLOADS_PER_HOUR,
        formats: [
            "image/png",
            "image/gif",
            "image/webp",
            "image/jpeg",
            "image/avif",
        ]
        .map(str::to_owned)
        .to_vec(),
    }
}

pub(crate) fn picture(a: &Avatar, animated_preferred: bool) -> AvatarPicture {
    AvatarPicture {
        id: ids::to_text(a.id),
        state: AvatarState::parse(&a.state),
        error: a.error.clone(),
        animated: a.animated,
        width: u32::try_from(a.width).unwrap_or(0),
        height: u32::try_from(a.height).unwrap_or(0),
        created_at: time(a.created_at),
        files: custom_avatar(
            cdn_base(),
            &db::hex(&a.sha256),
            a.animated,
            animated_preferred,
        ),
    }
}

// The account's own

/// Your pictures, what shows, and what you may do.
pub async fn mine(state: &AppState, caller: &Caller) -> ApiResult<MyAvatars> {
    let mut conn = errors::conn(state).await?;
    mine_in(&mut conn, caller.account_id).await
}

async fn mine_in(conn: &mut PgConnection, account: Uuid) -> ApiResult<MyAvatars> {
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
    let fallback = reads::summaries(conn, &[account])
        .await
        .map_err(db_error)?
        .remove(&account);
    // Which connection the platform picture is from: the one the account goes by.
    let platform = fallback_platform(conn, account).await?;
    Ok(MyAvatars {
        subscribed,
        current_id: choice.current_avatar_id.map(ids::to_text),
        animated: choice.avatar_animated,
        pictures: list
            .iter()
            .map(|a| picture(a, choice.avatar_animated))
            .collect(),
        fallback_platform: platform,
        fallback_avatar: fallback.and_then(|s| s.avatar),
        blocked,
        limits: limits(),
    })
}

/// The connection the account goes by: `identities` lists it first.
async fn fallback_platform(conn: &mut PgConnection, account: Uuid) -> ApiResult<Option<Platform>> {
    Ok(accounts::identities(conn, account)
        .await
        .map_err(db_error)?
        .first()
        .map(|i| i.platform))
}

/// Who may upload at all: a subscriber, not stopped by staff. Read-only: the upload route asks
/// it before taking in the body, and the upload asks again under the account lock.
pub async fn may_upload(conn: &mut PgConnection, account: Uuid) -> ApiResult<()> {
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

/// Counts an upload attempt under the account lock, before its bytes are looked at: two
/// uploads at once can't both pass the cap, and a refused file uses the allowance too.
pub async fn claim_attempt(conn: &mut PgConnection, account: Uuid) -> ApiResult<()> {
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    db::lock_account(&mut tx, account).await.map_err(db_error)?;
    may_upload(&mut tx, account).await?;
    if db::recent_attempts(&mut tx, account)
        .await
        .map_err(db_error)?
        >= i64::from(UPLOADS_PER_HOUR)
    {
        return Err(errors::rate_limited(
            "You can upload up to 10 profile pictures an hour. Try again later.",
        ));
    }
    db::record_attempt(&mut tx, account)
        .await
        .map_err(db_error)?;
    tx.commit().await.map_err(sqlx_error)
}

/// Checks and stores an uploaded picture and makes it current. Its files are made by the worker.
pub async fn upload(state: &AppState, caller: &Caller, file: Bytes) -> ApiResult<MyAvatars> {
    let account = caller.account_id;
    let mut conn = errors::conn(state).await?;
    claim_attempt(&mut conn, account).await?;
    drop(conn);
    let Some(store) = state.store.clone() else {
        return Err(ApiError::unavailable("Uploads aren't available right now."));
    };
    let limits = AvatarRules::limits();
    let gate = crate::check_gate::gate();
    let probe = gate
        .probe(file.clone(), limits)
        .await?
        .map_err(|err| crate::upload::media_error_sized(err, &limits, file.len()))?;
    if probe.animated {
        // Every size must animate within its cap: said now, not after the worker tried.
        gate.animated_sizes(file.clone(), limits, Sizes::Avatar)
            .await?
            .map_err(crate::upload::media_error)?;
    }
    let sha256: [u8; 32] = Sha256::digest(&file).into();
    let sha_hex = db::hex(&sha256);
    let key = avatar_original_key(&sha_hex);
    let side = |v: u32| i32::try_from(v).unwrap_or(i32::MAX);

    let _turn = crate::upload::storing_turn().await?;
    let mut conn = errors::conn(state).await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    db::lock_content(&mut tx, &sha256).await.map_err(db_error)?;
    // A file staff removed stays out, whoever sends it (checked under the hash's lock, which a
    // removal takes too, so a block placed while this was checked counts).
    if db::is_blocked(&mut tx, &sha256).await.map_err(db_error)? {
        return Err(blocked_hash());
    }
    // So does the file of an emote they took down: exactly these bytes, as with pictures.
    if blocklist::blocks_file(&mut tx, &sha256)
        .await
        .map_err(db_error)?
    {
        return Err(crate::upload::blocked_image());
    }
    // A restriction placed or a subscription ended while the file was checked counts.
    db::lock_account(&mut tx, account).await.map_err(db_error)?;
    may_upload(&mut tx, account).await?;
    let unavailable = |err: cyex_tv_storage::StorageError| {
        tracing::error!(error = %err, "storing a profile picture failed");
        ApiError::unavailable("Uploads aren't available right now.")
    };
    if !store.exists(&key).await.map_err(unavailable)? {
        store
            .put(
                &key,
                file,
                Put {
                    content_type: probe.format.mime(),
                    cache_control: None,
                },
            )
            .await
            .map_err(unavailable)?;
    }
    let inserted = db::insert(
        &mut tx,
        account,
        &NewAvatar {
            sha256: &sha256,
            mime: probe.format.mime(),
            width: side(probe.width),
            height: side(probe.height),
            frame_count: side(probe.frames),
            animated: probe.animated,
        },
    )
    .await
    .map_err(db_error)?;
    if let Some(dropped) = &inserted.dropped {
        queue_delete(&mut tx, &dropped.sha256).await?;
    }
    if inserted.avatar.state != "ready" {
        // Another account's picture of the same bytes: its files are this one's.
        match db::ready_files(&mut tx, &sha256).await.map_err(db_error)? {
            Some(files) => db::set_ready(&mut tx, inserted.avatar.id, &files)
                .await
                .map_err(db_error)?,
            None => {
                jobs::enqueue(
                    &mut tx,
                    db::TRANSCODE_JOB,
                    &json!({ "avatar_id": ids::to_text(inserted.avatar.id) }),
                    5,
                )
                .await
                .map_err(db_error)?;
            }
        }
    }
    record_audit(
        &mut tx,
        account,
        Audit::new(
            "avatar.uploaded",
            "avatar",
            &ids::to_text(inserted.avatar.id),
        )
        .change(
            None,
            Some(json!({
                "sha256": sha_hex,
                "animated": probe.animated,
                "again": !inserted.created,
                "dropped": inserted.dropped.as_ref().map(|d| ids::to_text(d.id)),
            })),
        )
        .subject(Some(account)),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    mine_in(&mut conn, account).await
}

async fn queue_delete(conn: &mut PgConnection, sha256: &[u8]) -> ApiResult<()> {
    jobs::enqueue(
        conn,
        db::DELETE_JOB,
        &json!({ "sha256": db::hex(sha256) }),
        // The most there are, about four days: a removed picture has to go, however long storage
        // or the CDN is down.
        100,
    )
    .await
    .map_err(db_error)?;
    Ok(())
}

/// Shows one of your pictures, or none (`id` null: your connection's picture, the history
/// kept). Works without a subscription too; the picture then shows once you subscribe.
pub async fn set_current(
    state: &AppState,
    caller: &Caller,
    id: Option<&str>,
) -> ApiResult<MyAvatars> {
    let id = id.map(parse_id).transpose()?;
    let mut conn = errors::conn(state).await?;
    if id.is_some()
        && !subscriptions::is_subscriber(&mut conn, caller.account_id)
            .await
            .map_err(db_error)?
    {
        return Err(subscription_required());
    }
    if !db::set_current(&mut conn, caller.account_id, id)
        .await
        .map_err(db_error)?
    {
        return Err(not_found());
    }
    mine_in(&mut conn, caller.account_id).await
}

/// Whether the animated version of your picture shows (else its still first frame).
pub async fn set_animated(state: &AppState, caller: &Caller, on: bool) -> ApiResult<MyAvatars> {
    let mut conn = errors::conn(state).await?;
    db::set_animated(&mut conn, caller.account_id, on)
        .await
        .map_err(db_error)?;
    mine_in(&mut conn, caller.account_id).await
}

/// Deletes one of your pictures from the history; the current one leaves you on your
/// connection's picture. Its files go once no account has the same picture.
pub async fn delete(state: &AppState, caller: &Caller, id: &str) -> ApiResult<MyAvatars> {
    let id = parse_id(id)?;
    let mut conn = errors::conn(state).await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let gone = db::delete(&mut tx, caller.account_id, id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    queue_delete(&mut tx, &gone.sha256).await?;
    tx.commit().await.map_err(sqlx_error)?;
    mine_in(&mut conn, caller.account_id).await
}

// Staff

/// The guards every staff action on an account's picture or offline screen shares: the permission,
/// a live account, not the owner, not yourself, and not someone at or above your highest role.
pub(crate) async fn may_act(
    state: &AppState,
    conn: &mut PgConnection,
    caller: &Caller,
    account: Uuid,
    permission: &str,
) -> ApiResult<()> {
    require_any(conn, caller, &[permission]).await?;
    accounts::get(conn, account)
        .await
        .map_err(db_error)?
        .filter(|a| a.deleted_at.is_none() || a.erase_after.is_some())
        .ok_or_else(not_found)?;
    if state
        .auth
        .is_owner(conn, account)
        .await
        .map_err(ApiError::from)?
    {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "owner_protected",
            "The owner's account can't be moderated.",
        ));
    }
    if account == caller.account_id {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "own_account",
            "You can't moderate your own account.",
        ));
    }
    let target_highest = cyex_tv_db::roles::highest_position(conn, account)
        .await
        .map_err(db_error)?;
    actor(conn, caller)
        .await?
        .may_act_on(target_highest)
        .map_err(rule)?;
    Ok(())
}

/// Whether the caller may take a picture away from this other holder of the same bytes: not the
/// owner's, and only from an account ranked below the caller (as `may_act` for the target).
pub(crate) async fn may_take_from(
    state: &AppState,
    tx: &mut PgConnection,
    caller: &Caller,
    holder: Uuid,
) -> ApiResult<bool> {
    if holder == caller.account_id {
        return Ok(true);
    }
    if state
        .auth
        .is_owner(tx, holder)
        .await
        .map_err(ApiError::from)?
    {
        return Ok(false);
    }
    let highest = cyex_tv_db::roles::highest_position(tx, holder)
        .await
        .map_err(db_error)?;
    Ok(actor(tx, caller).await?.may_act_on(highest).is_ok())
}

/// Removes the account's current picture, as content (see [`remove_content_in`]). Inside `tx`;
/// the target was checked by `may_act`.
async fn remove_in(
    state: &AppState,
    tx: &mut PgConnection,
    caller: &Caller,
    account: Uuid,
    why: &str,
) -> ApiResult<bool> {
    // An upload still waiting for its files doesn't become the picture afterwards.
    db::cancel_pending(tx, account).await.map_err(db_error)?;
    let choice = db::choice(tx, account).await.map_err(db_error)?;
    let Some(current) = choice.current_avatar_id else {
        return Ok(false);
    };
    let Some(avatar) = db::get(tx, current).await.map_err(db_error)? else {
        return Ok(false);
    };
    remove_content_in(state, tx, caller, &avatar, why).await?;
    Ok(true)
}

/// Removes one picture as content: every account's picture of the same bytes goes, each owner is
/// told, open reports on them close as actioned, the files are deleted and purged at once, and
/// the hash is blocked so the same file can't come back (ADR 0054). A holder the caller may not
/// act on (the owner, staff ranked as high or higher) keeps its picture, and then the files stay.
async fn remove_content_in(
    state: &AppState,
    tx: &mut PgConnection,
    caller: &Caller,
    avatar: &Avatar,
    why: &str,
) -> ApiResult<()> {
    let account = avatar.account_id;
    db::lock_content(tx, &avatar.sha256)
        .await
        .map_err(db_error)?;
    let mut allowed = vec![account];
    let mut kept = false;
    for holder in db::holders(tx, &avatar.sha256).await.map_err(db_error)? {
        if holder == account {
            continue;
        }
        if may_take_from(state, tx, caller, holder).await? {
            allowed.push(holder);
        } else {
            kept = true;
        }
    }
    cyex_tv_db::reports::action_for_picture_content(
        tx,
        &avatar.sha256,
        &allowed,
        caller.account_id,
        why,
    )
    .await
    .map_err(db_error)?;
    let gone = db::delete_content(tx, &avatar.sha256, &allowed)
        .await
        .map_err(db_error)?;
    let mut owners: Vec<Uuid> = gone.iter().map(|a| a.account_id).collect();
    owners.sort();
    owners.dedup();
    for owner in &owners {
        notifications::create(
            tx,
            *owner,
            "account.avatar_removed",
            &json!({ "reason": why }),
        )
        .await
        .map_err(db_error)?;
    }
    if !kept {
        queue_delete(tx, &avatar.sha256).await?;
    }
    let newly = db::block(tx, &avatar.sha256, caller.account_id)
        .await
        .map_err(db_error)?;
    record_audit(
        tx,
        caller.account_id,
        Audit::new("avatar.removed", "account", &ids::to_text(account))
            .change(
                Some(json!({ "avatar_id": ids::to_text(avatar.id), "sha256": db::hex(&avatar.sha256) })),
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
    Ok(())
}

/// Removes the picture a report is about (`avatars.remove`), whether or not it is the account's
/// current one: the guards of any staff action on the account, then [`remove_content_in`].
/// `picture_gone` when the row is already gone. Inside `tx`.
pub async fn remove_reported(
    state: &AppState,
    tx: &mut PgConnection,
    caller: &Caller,
    avatar_id: Option<Uuid>,
    why: &str,
) -> ApiResult<()> {
    let avatar = match avatar_id {
        Some(id) => db::get(tx, id).await.map_err(db_error)?,
        None => None,
    }
    .ok_or_else(|| {
        errors::conflict(
            "picture_gone",
            "That picture is gone already. Dismiss the report.",
        )
    })?;
    may_act(
        state,
        tx,
        caller,
        avatar.account_id,
        permissions::AVATARS_REMOVE,
    )
    .await?;
    remove_content_in(state, tx, caller, &avatar, why).await
}

/// Removes an account's current profile picture (`avatars.remove`). It reverts to its
/// connection's picture. False when none was set.
pub async fn remove(
    state: &AppState,
    caller: &Caller,
    account_id: &str,
    why: &str,
) -> ApiResult<bool> {
    let account = parse_id(account_id)?;
    let why = reason(why)?;
    let mut conn = errors::conn(state).await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    may_act(state, &mut tx, caller, account, permissions::AVATARS_REMOVE).await?;
    let removed = remove_in(state, &mut tx, caller, account, &why).await?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(removed)
}

/// Stops an account uploading profile pictures (`avatars.restrict`), for good or until a time;
/// with `remove_current` its current picture goes too (needs `avatars.remove` as well). It is told.
pub async fn restrict(
    state: &AppState,
    caller: &Caller,
    account_id: &str,
    until_raw: Option<&str>,
    why: &str,
    remove_current: bool,
) -> ApiResult<AdminAvatar> {
    let account = parse_id(account_id)?;
    let why = reason(why)?;
    let ends = until(until_raw)?;
    let mut conn = errors::conn(state).await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    may_act(
        state,
        &mut tx,
        caller,
        account,
        permissions::AVATARS_RESTRICT,
    )
    .await?;
    if remove_current {
        require_any(&mut tx, caller, &[permissions::AVATARS_REMOVE]).await?;
    }
    let placed = db::restrict(&mut tx, account, ends, &why, caller.account_id)
        .await
        .map_err(db_error)?;
    record_audit(
        &mut tx,
        caller.account_id,
        Audit::new("avatar.restricted", "account", &ids::to_text(account))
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
    tell_uploads_stopped(&mut tx, account, "avatar", ends, Some(&why)).await?;
    if remove_current {
        remove_in(state, &mut tx, caller, account, &why).await?;
    }
    tx.commit().await.map_err(sqlx_error)?;
    admin_in(&mut conn, account).await
}

/// `account.uploads_stopped`: staff stopped an account uploading one kind of picture (`what`:
/// `emote`, `avatar` or `offline_screen`), until a time or for good.
pub(crate) async fn tell_uploads_stopped(
    conn: &mut PgConnection,
    account: Uuid,
    what: &str,
    ends: Option<chrono::DateTime<Utc>>,
    why: Option<&str>,
) -> ApiResult<()> {
    crate::account::notify(
        conn,
        account,
        "account.uploads_stopped",
        &json!({ "what": what, "until": ends.map(time), "reason": why }),
    )
    .await
}

/// Lifts the running stop on uploading (`avatars.restrict`). Lifting none changes nothing.
pub async fn lift(
    state: &AppState,
    caller: &Caller,
    account_id: &str,
    why: Option<&str>,
) -> ApiResult<AdminAvatar> {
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
        permissions::AVATARS_RESTRICT,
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
                "avatar.restriction_lifted",
                "account",
                &ids::to_text(account),
            )
            .change(None, Some(json!({ "reason": why })))
            .subject(Some(account)),
        )
        .await?;
    }
    tx.commit().await.map_err(sqlx_error)?;
    admin_in(&mut conn, account).await
}

/// An account's picture and upload stop, for the admin account page. Needs `users.view`,
/// `avatars.remove` or `avatars.restrict`.
pub async fn admin(state: &AppState, caller: &Caller, account_id: &str) -> ApiResult<AdminAvatar> {
    let account = parse_id(account_id)?;
    let mut conn = errors::conn(state).await?;
    require_any(
        &mut conn,
        caller,
        &[
            permissions::USERS_VIEW,
            permissions::AVATARS_REMOVE,
            permissions::AVATARS_RESTRICT,
        ],
    )
    .await?;
    accounts::get(&mut conn, account)
        .await
        .map_err(db_error)?
        .filter(|a| a.deleted_at.is_none() || a.erase_after.is_some())
        .ok_or_else(not_found)?;
    admin_in(&mut conn, account).await
}

async fn admin_in(conn: &mut PgConnection, account: Uuid) -> ApiResult<AdminAvatar> {
    let choice = db::choice(conn, account).await.map_err(db_error)?;
    let list = db::list(conn, account).await.map_err(db_error)?;
    let current = choice
        .current_avatar_id
        .and_then(|id| list.iter().find(|a| a.id == id));
    let subscribed = subscriptions::is_subscriber(conn, account)
        .await
        .map_err(db_error)?;
    let running = db::running_restriction(conn, account)
        .await
        .map_err(db_error)?;
    Ok(AdminAvatar {
        shown: cyex_tv_shared::avatars::custom_shows(
            current.is_some(),
            current.is_some_and(|a| a.state == "ready"),
            subscribed,
        ),
        current: current.map(|a| picture(a, choice.avatar_animated)),
        pictures: u32::try_from(list.len()).unwrap_or(0),
        restriction: restriction_view(conn, running).await?,
    })
}

/// A stop on uploading as staff see it, with who placed and lifted it.
pub(crate) async fn restriction_view(
    conn: &mut PgConnection,
    found: Option<db::Restriction>,
) -> ApiResult<Option<AvatarRestriction>> {
    let people: Vec<Uuid> = found
        .iter()
        .flat_map(|r| [r.created_by, r.lifted_by])
        .flatten()
        .collect();
    let names = reads::summaries(conn, &people).await.map_err(db_error)?;
    let who = |id: Option<Uuid>| id.and_then(|i| names.get(&i)).map(AccountSummary::from);
    let now = Utc::now();
    Ok(found.map(|r| AvatarRestriction {
        id: ids::to_text(r.id),
        until: r.until.map(time),
        reason: r.reason.clone(),
        created_by: who(r.created_by),
        created_at: time(r.created_at),
        lifted_at: r.lifted_at.map(time),
        lifted_by: who(r.lifted_by),
        active: r.active(now),
    }))
}

// The block list

/// The picture files staff removed, newest 100 first (needs `avatars.remove`).
pub async fn blocked_list(state: &AppState, caller: &Caller) -> ApiResult<BlockedPictures> {
    let mut conn = errors::conn(state).await?;
    require_any(&mut conn, caller, &[permissions::AVATARS_REMOVE]).await?;
    let (rows, total) = db::blocked(&mut conn, 100).await.map_err(db_error)?;
    blocked_view(&mut conn, &rows, total).await
}

/// Blocked hashes with the moderator who blocked each.
pub(crate) async fn blocked_view(
    conn: &mut PgConnection,
    rows: &[db::Blocked],
    total: i64,
) -> ApiResult<BlockedPictures> {
    let people: Vec<Uuid> = rows.iter().filter_map(|r| r.created_by).collect();
    let names = reads::summaries(conn, &people).await.map_err(db_error)?;
    Ok(BlockedPictures {
        items: rows
            .iter()
            .map(|r| BlockedPicture {
                sha256: db::hex(&r.sha256),
                created_at: time(r.created_at),
                created_by: r
                    .created_by
                    .and_then(|id| names.get(&id))
                    .map(AccountSummary::from),
            })
            .collect(),
        total: u64::try_from(total).unwrap_or(0),
    })
}

/// A hash as the API takes it: 64 hexadecimal digits.
pub(crate) fn parse_hash(raw: &str) -> ApiResult<[u8; 32]> {
    let raw = raw.trim();
    let invalid = || {
        bad(
            "bad_hash",
            "That isn't a file hash (64 hexadecimal digits).",
        )
    };
    if raw.len() != 64 || !raw.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(invalid());
    }
    let mut out = [0u8; 32];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&raw[i * 2..i * 2 + 2], 16).map_err(|_| invalid())?;
    }
    Ok(out)
}

/// Lifts a block (needs `avatars.remove`): the same file can be uploaded again. False when the
/// hash wasn't blocked. Audited.
pub async fn lift_block(state: &AppState, caller: &Caller, sha256: &str) -> ApiResult<bool> {
    let mut conn = errors::conn(state).await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    require_any(&mut tx, caller, &[permissions::AVATARS_REMOVE]).await?;
    let sha = parse_hash(sha256)?;
    // Under the hash's lock, so an upload and the lift don't interleave.
    db::lock_content(&mut tx, &sha).await.map_err(db_error)?;
    let lifted = db::unblock(&mut tx, &sha).await.map_err(db_error)?;
    if lifted {
        record_audit(
            &mut tx,
            caller.account_id,
            Audit::new("avatar.block_lifted", "avatar_hash", &db::hex(&sha)),
        )
        .await?;
    }
    tx.commit().await.map_err(sqlx_error)?;
    Ok(lifted)
}

// Chat clients

/// What up to 100 chatters show: their cyex.tv picture while it shows, and their platform one.
pub async fn user_avatars(
    state: &AppState,
    platform: Platform,
    raw_ids: &[String],
) -> ApiResult<Vec<UserAvatar>> {
    let wanted = crate::cosmetics::user_ids(raw_ids)?;
    if wanted.is_empty() {
        return Ok(Vec::new());
    }
    static TURNS: crate::looks::Turns =
        crate::looks::Turns::new(crate::looks::READS, crate::looks::WAITING);
    let _turn = TURNS.take().await?;
    let mut conn = errors::conn(state).await?;
    Ok(db::for_users(&mut conn, platform, &wanted)
        .await
        .map_err(db_error)?
        .into_iter()
        .map(|u| UserAvatar {
            custom: u.custom_sha256.as_deref().map(|sha| {
                custom_avatar(
                    cdn_base(),
                    &db::hex(sha),
                    u.custom_animated.unwrap_or(false),
                    u.avatar_animated,
                )
            }),
            platform_user_id: u.platform_user_id,
            platform_url: u.platform_avatar,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restriction_messages_name_the_day_or_say_anymore() {
        let t = chrono::DateTime::parse_from_rfc3339("2026-12-24T10:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        assert_eq!(
            restricted(Some(t)).message,
            "You can't upload profile pictures until 2026/12/24."
        );
        assert_eq!(
            restricted(None).message,
            "You can't upload profile pictures anymore."
        );
        assert_eq!(restricted(None).code, "avatar_restricted");
        assert_eq!(subscription_required().code, "subscription_required");
    }

    #[test]
    fn reasons_and_ends_are_checked() {
        assert!(reason("  ").is_err());
        assert_eq!(reason(" nsfw ").unwrap(), "nsfw");
        assert!(reason(&"x".repeat(501)).is_err());
        assert_eq!(until(None).unwrap(), None);
        assert_eq!(until(Some(" ")).unwrap(), None);
        assert!(until(Some("2020-01-01T00:00:00Z")).is_err());
        assert!(until(Some("tomorrow")).is_err());
        let soon = (Utc::now() + chrono::Duration::days(3)).to_rfc3339();
        assert!(until(Some(&soon)).unwrap().is_some());
    }

    #[test]
    fn a_blocked_file_has_its_own_code_and_sentence() {
        let e = blocked_hash();
        assert_eq!(e.code, "avatar_blocked");
        assert_eq!(
            e.message,
            "That picture was removed by staff and can't be uploaded again."
        );
    }

    #[test]
    fn hashes_are_64_hex_digits() {
        let hex = "ab".repeat(32);
        assert_eq!(parse_hash(&hex).unwrap(), [0xab; 32]);
        assert_eq!(parse_hash(&format!(" {hex} ")).unwrap(), [0xab; 32]);
        assert!(parse_hash("abc").is_err());
        assert!(parse_hash(&"zz".repeat(32)).is_err());
        assert!(parse_hash(&"é".repeat(32)).is_err());
    }

    #[test]
    fn the_limits_line_matches_the_rules() {
        let l = limits();
        assert_eq!(l.max_bytes, 8 * 1024 * 1024);
        assert_eq!((l.history, l.uploads_per_hour), (5, 10));
    }
}
