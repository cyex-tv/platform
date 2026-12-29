//! `POST /v1/emotes`: an upload becomes a pending emote (the transcode job finishes it).
//!
//! 1. The file is read with a hard cap, so an oversized one stops at 8 MB (`too_large`).
//! 2. It is decoded in full under the limits (`crates/media`), never trusted by name or type.
//! 3. Its sha256 and dHash are checked against the blocklist. A file seen before is reused:
//!    same object, same URLs, no second transcode.
//! 4. The original goes to storage (`originals/{sha256}`, never public), the emote is made
//!    `pending`, and a transcode job is queued, all before the transaction commits.
//!
//! An account editor with `emote_upload` on every set may upload for the account they edit
//! (`owner_id`, ADR 0014): it owns the emote, `uploaded_by` names the editor, and the upload is
//! audited (`emote.uploaded`, `"via": "account_editor"`). A hold on uploads of either account
//! refuses it, and the hourly limit counts it against both.
//!
//! An account has at most `pending_emotes` (20 unless its roles or `CYEX_TV_LIMIT_PENDING_EMOTES`
//! say otherwise) emotes waiting for review at once; an upload past that is refused
//! (`too_many_pending`), counted against the emote's owner, under the same lock as the hourly
//! limit so two uploads at once can't both get the last place.
//!
//! A seasonal version (`seasonal_season` and `seasonal_original`, ADR 0063) is checked before the
//! file is decoded, its link is made in the upload's transaction, and it never gets instant
//! approval: its listing is reviewed by hand like any upload's.

use axum::http::StatusCode;
use std::sync::Arc;

use bytes::Bytes;
use chrono::Utc;
use cyex_tv_auth::Caller;
use cyex_tv_db::emotes::{self, NewEmote};
use cyex_tv_db::files::{self, NewFile};
use cyex_tv_db::{accounts, audit, blocklist, ids, jobs, reads, similar};
use cyex_tv_media::{EmoteRules, Limits, MediaError, Probe};
use cyex_tv_shared::error::{ApiError, ApiResult};
use cyex_tv_shared::model::{EditorPermission, Emote, EmoteVisibility, UploadQuota};
use cyex_tv_shared::permissions;
use cyex_tv_shared::ratelimit::OpenSlot;
use cyex_tv_storage::{Put, original_key, sigv4};
use serde_json::json;
use sha2::{Digest, Sha256};
use sqlx::{Connection, PgConnection};
use tokio::sync::{Semaphore, SemaphorePermit};
use uuid::Uuid;

use crate::catalog::{db_error, forbidden, member_name, parse_id};
use crate::errors::{self, sqlx_error};
use crate::limits::{AccountLimit, AccountLimits};
use crate::moderation::clean_tags;
use crate::state::AppState;
use crate::views;

/// The job the worker turns an original into emote files with.
pub const TRANSCODE_JOB: &str = "emote.transcode";

pub fn media_error(err: MediaError) -> ApiError {
    match err {
        MediaError::Unsupported(message) => ApiError::new(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "unsupported_format",
            message,
        ),
        MediaError::TooLarge(message) => {
            ApiError::new(StatusCode::PAYLOAD_TOO_LARGE, "too_large", message)
        }
        MediaError::BadShape(message) => {
            ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, "bad_dimensions", message)
        }
        MediaError::Encode(message) => {
            tracing::error!(%message, "encoder failed during an upload check");
            ApiError::internal()
        }
        // Only the worker cancels; an upload check never does.
        MediaError::Cancelled => ApiError::internal(),
        // The decoder's own words stay in the logs: they can name internals.
        MediaError::Invalid(message) => {
            tracing::info!(%message, "upload refused: not a valid image");
            ApiError::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                "invalid_image",
                INVALID_IMAGE,
            )
        }
    }
}

/// What a client hears about a file that doesn't decode.
pub const INVALID_IMAGE: &str =
    "This file isn't a valid image. Try a PNG, APNG, GIF, WebP, JPEG, or AVIF that opens normally.";

/// An emote file over 8 MB: refused while it is read, before any of it is decoded.
pub fn too_large() -> ApiError {
    too_large_for(&Limits::emote())
}

/// A file of `size` bytes over `limits.max_bytes`: `too_large` with the cap and the size sent.
pub fn too_large_over(limits: &Limits, size: usize) -> ApiError {
    too_large_for(limits).with_details(
        cyex_tv_shared::limit_errors::n(limits.max_bytes),
        cyex_tv_shared::limit_errors::n(size),
    )
}

/// `media_error` for a file of `size` bytes checked under `limits`: a `too_large` for the byte
/// cap says the cap and the size (`details`); one for the side or the frames names them in its
/// message.
pub fn media_error_sized(err: MediaError, limits: &Limits, size: usize) -> ApiError {
    let over = size > limits.max_bytes && matches!(err, MediaError::TooLarge(_));
    let error = media_error(err);
    if over {
        error.with_details(
            cyex_tv_shared::limit_errors::n(limits.max_bytes),
            cyex_tv_shared::limit_errors::n(size),
        )
    } else {
        error
    }
}

/// A file over `limits.max_bytes`.
pub fn too_large_for(limits: &Limits) -> ApiError {
    media_error(MediaError::TooLarge(cyex_tv_media::too_large_message(
        limits,
    )))
}

/// The country a request came from, from Cloudflare's `CF-IPCountry` (ADR 0046): only when the
/// API trusts Cloudflare's headers (`CYEX_TV_TRUST_CLOUDFLARE=true`, as for `CF-Connecting-IP`),
/// so a request that reaches the API another way can't name one. `XX`, `T1`, empty and
/// malformed values are none. Never the IP.
pub fn request_country(state: &AppState, headers: &axum::http::HeaderMap) -> Option<String> {
    if !state.limits.trust_cloudflare {
        return None;
    }
    headers
        .get("cf-ipcountry")
        .and_then(|v| v.to_str().ok())
        .and_then(cyex_tv_shared::review_hints::parse_country)
}

/// What the form gave us.
pub struct Upload {
    pub name: String,
    pub tags: Vec<String>,
    pub flags: Flags,
    /// The account to upload for (an account the caller edits with `emote_upload`); the caller's
    /// own when `None` or empty.
    pub owner_id: Option<String>,
    pub file: Bytes,
    /// The country the request came from (Cloudflare's `CF-IPCountry`, already checked with
    /// `review_hints::parse_country`; ADR 0046). Staff see it in review; never the IP.
    pub country: Option<String>,
    /// The upload is a seasonal version (ADR 0063): `seasonal_season` and `seasonal_original`.
    pub seasonal: Option<Seasonal>,
    /// `upload_anyway=true`: go ahead although the picture looks like someone else's emote
    /// (`looks_like_existing`). An identical one (`duplicate_emote`) is refused whatever this says.
    pub upload_anyway: bool,
}

/// The seasonal fields of an upload: the season's key and the original's ID, and the client's
/// IP for the hourly limit.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Seasonal {
    pub season: String,
    pub original: String,
    pub ip: String,
}

/// The seasonal fields as the form gave them: both or neither, and never on an upload that won't
/// ask for a public listing (private, unlisted or kept unlisted), since a seasonal version is
/// only ever shown once its listing is approved.
pub fn seasonal_fields(
    season: Option<String>,
    original: Option<String>,
    flags: &Flags,
    ip: &str,
) -> ApiResult<Option<Seasonal>> {
    let given = |v: Option<String>| v.map(|v| v.trim().to_owned()).filter(|v| !v.is_empty());
    match (given(season), given(original)) {
        (None, None) => Ok(None),
        (Some(season), Some(original)) => {
            if flags.private || flags.unlisted || flags.keep_unlisted {
                return Err(cyex_tv_shared::seasonal::errors::bad_seasonal_upload(
                    "A seasonal version is a public upload: leave private, unlisted and keep_unlisted off.",
                ));
            }
            Ok(Some(Seasonal {
                season,
                original,
                ip: ip.to_owned(),
            }))
        }
        _ => Err(cyex_tv_shared::seasonal::errors::bad_seasonal_upload(
            "Send both seasonal_season and seasonal_original, or neither.",
        )),
    }
}

/// The flags an upload may set at once; all off unless the form says otherwise. Uploads are public
/// unless made private; NSFW emotes aren't allowed at all (ADR 0020).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Flags {
    pub zero_width: bool,
    pub private: bool,
    /// Never with `private` (ADR 0020). Staff only (`emotes.flags` or `emotes.edit_any`):
    /// taking an emote off the listings is a moderator's call, not the uploader's.
    pub unlisted: bool,
    /// Don't ask for a public listing (ADR 0041, amendment 2): only an owner with instant
    /// approval. The emote is usable at once, stays unlisted and out of review, and no listing
    /// verdict on it moves the owner's karma (a removal by staff still costs).
    pub keep_unlisted: bool,
}

/// `403 keep_unlisted_not_allowed`: keeping an upload unlisted needs instant approval.
pub fn keep_unlisted_not_allowed() -> ApiError {
    ApiError::new(
        StatusCode::FORBIDDEN,
        "keep_unlisted_not_allowed",
        "Only accounts with instant approval can keep an upload unlisted. Upload it normally and it goes to review.",
    )
}

/// `400 bad_visibility`: uploaders don't choose listed or unlisted (ADR 0039). Every emote is
/// unlisted until a moderator approves its public listing; its owner only makes it private.
pub fn unlisted_staff_only() -> ApiError {
    ApiError::new(
        StatusCode::BAD_REQUEST,
        "bad_visibility",
        "You can't set an emote to listed or unlisted. Emotes stay unlisted until a moderator approves them for public listing, though you can make them private.",
    )
}

/// `400 nsfw_not_allowed`: NSFW emotes aren't allowed on cyex.tv (ADR 0020).
pub fn nsfw_not_allowed() -> ApiError {
    ApiError::new(
        StatusCode::BAD_REQUEST,
        "nsfw_not_allowed",
        "NSFW emotes aren't allowed on cyex.tv, so there is no NSFW flag. Emotes that break the guidelines are removed.",
    )
}

/// A form flag: `true`/`false`, `1`/`0` or `on`/`off` (any case, spaces trimmed). An empty field
/// is `false`, as an unticked box would be. Anything else is refused.
pub fn parse_flag(raw: &str) -> Option<bool> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "on" => Some(true),
        "false" | "0" | "off" | "" => Some(false),
        _ => None,
    }
}

/// Comma-separated tags from the form field.
pub fn split_tags(raw: Option<&str>) -> Vec<String> {
    raw.unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_owned)
        .collect()
}

/// One of the uploads `account` may have on their way at once, taken before its body is read and
/// given back when it is answered. What their files take is counted apart
/// ([`crate::upload_memory`]).
pub fn take_in(state: &AppState, account: Uuid) -> ApiResult<OpenSlot> {
    state
        .limits
        .uploads
        .try_take(&ids::to_text(account))
        .ok_or_else(|| {
            errors::rate_limited_in(
                "You're already sending several files. Wait for one to finish.",
                std::time::Duration::from_secs(5),
            )
        })
}

/// Uploads written down at once.
static STORING: Semaphore = Semaphore::const_new(4);

/// A turn to write an upload down. Its database connection is held while the file goes to
/// storage, so that a refused one leaves nothing there; slow storage must not take them all.
pub(crate) async fn storing_turn() -> ApiResult<SemaphorePermit<'static>> {
    match tokio::time::timeout(crate::check_gate::WAIT, STORING.acquire()).await {
        Ok(Ok(turn)) => Ok(turn),
        _ => Err(crate::check_gate::busy()),
    }
}

/// Refuses an emote upload before its body is read: by an account that can't upload, that has
/// made its uploads for the hour, or that sends file after file. Checked again in [`upload`].
pub async fn begin(state: &AppState, caller: &Caller) -> ApiResult<OpenSlot> {
    let place = take_in(state, caller.account_id)?;
    let mut conn = errors::conn(state).await?;
    may_upload(&mut conn, caller).await?;
    let limits = state.limits.load_on(&mut conn, caller.account_id).await;
    let hour_ago = Utc::now() - chrono::Duration::hours(1);
    let made = emotes::count_uploaded_since(&mut conn, caller.account_id, hour_ago)
        .await
        .map_err(db_error)?;
    if made >= count_of(&limits, AccountLimit::UploadsPerHour) && !caller.owner {
        return Err(too_many_uploads(TOO_MANY_UPLOADS));
    }
    drop(conn);
    if !caller.owner {
        state
            .limits
            .upload_try(caller.account_id)
            .map_err(|wait| errors::rate_limited_in(TOO_MANY_UPLOADS, wait))?;
    }
    Ok(place)
}

/// Whether `caller` may upload emotes at all.
async fn may_upload(conn: &mut PgConnection, caller: &Caller) -> ApiResult<()> {
    let account = accounts::get(conn, caller.account_id)
        .await
        .map_err(db_error)?
        .ok_or_else(crate::catalog::not_found)?;
    if account.restricted_at.is_some() {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "restricted",
            "Your account can't upload right now.",
        ));
    }
    // Everyone may upload through the User role, unless a more senior role denies it (a "Muted"
    // role, ADR 0010 amendment 2026/11/22).
    if !crate::catalog::holds(conn, caller, permissions::EMOTES_UPLOAD).await? {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "forbidden",
            "Your roles don't allow uploading emotes.",
        ));
    }
    Ok(())
}

const TOO_MANY_UPLOADS: &str = "Too many uploads. Try again in an hour.";

fn too_many_uploads(message: &str) -> ApiError {
    ApiError::new(StatusCode::TOO_MANY_REQUESTS, "rate_limited", message).retry_after(3600)
}

/// What the uploader's and the owner's roles allow (the same when you upload for yourself).
struct Allowed {
    mine: Arc<AccountLimits>,
    theirs: Arc<AccountLimits>,
}

fn count_of(limits: &AccountLimits, limit: AccountLimit) -> i64 {
    i64::from(limits.get(limit))
}

/// At most `uploads_per_hour` uploads an hour: what you uploaded, for yourself and for others,
/// and what the account got from anyone, each against its own limit. The owners aren't limited.
async fn hourly_limit(
    conn: &mut PgConnection,
    caller: &Caller,
    owner: Uuid,
    allowed: &Allowed,
) -> ApiResult<()> {
    let hour_ago = Utc::now() - chrono::Duration::hours(1);
    let mine = emotes::count_uploaded_since(conn, caller.account_id, hour_ago)
        .await
        .map_err(db_error)?;
    let theirs = emotes::count_since(conn, owner, hour_ago)
        .await
        .map_err(db_error)?;
    let mine_over = mine >= count_of(&allowed.mine, AccountLimit::UploadsPerHour);
    let theirs_over = theirs >= count_of(&allowed.theirs, AccountLimit::UploadsPerHour);
    if (mine_over || theirs_over) && !caller.owner {
        return Err(too_many_uploads(
            if mine_over || owner == caller.account_id {
                TOO_MANY_UPLOADS
            } else {
                "That account has reached its hourly upload limit. Try again later."
            },
        ));
    }
    Ok(())
}

/// What a refusal at the pending cap says.
pub fn too_many_pending(max: u32, for_someone: bool) -> ApiError {
    let waiting = if max == 1 {
        "1 emote".to_owned()
    } else {
        format!("{max} emotes")
    };
    ApiError::limit(
        "too_many_pending",
        if for_someone {
            format!(
                "That account already has {waiting} pending review. Wait until some are reviewed before uploading more."
            )
        } else {
            format!(
                "You already have {waiting} pending review. Wait until some are reviewed before uploading more."
            )
        },
        max,
        max,
    )
}

/// At most `pending_emotes` of the owner's emotes wait for review at once.
async fn pending_limit(
    conn: &mut PgConnection,
    caller: &Caller,
    owner: Uuid,
    for_someone: bool,
    allowed: &Allowed,
) -> ApiResult<()> {
    // The owners aren't capped, like the hourly limit.
    if caller.owner {
        return Ok(());
    }
    let pending = emotes::count_pending(conn, owner).await.map_err(db_error)?;
    let max = allowed.theirs.get(AccountLimit::PendingEmotes);
    if pending >= i64::from(max) {
        return Err(too_many_pending(max, for_someone));
    }
    Ok(())
}

/// Where `owner` stands with uploads: its pending emotes and their cap, its uploads this hour
/// and their limit. Yours, or an account you may upload for (`emote_upload` on every set).
pub async fn quota(
    state: &AppState,
    caller: &Caller,
    owner_id: Option<&str>,
) -> ApiResult<UploadQuota> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let owner = match owner_id.map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => parse_id(raw)?,
        None => caller.account_id,
    };
    if owner != caller.account_id
        && !crate::editors::has_emote_flag(
            &mut conn,
            owner,
            caller.account_id,
            EditorPermission::EmoteUpload,
        )
        .await?
    {
        return Err(forbidden(
            "To view another account's uploads, you must be an editor with the upload permission on all sets.",
        ));
    }
    let limits = state.limits.load_on(&mut conn, owner).await;
    let pending = emotes::count_pending(&mut conn, owner)
        .await
        .map_err(db_error)?;
    let hour = emotes::count_since(&mut conn, owner, Utc::now() - chrono::Duration::hours(1))
        .await
        .map_err(db_error)?;
    // The caller uploads, so their roles' media limits apply (to the owner's account too).
    let int = |n: i64| i32::try_from(n).unwrap_or(i32::MAX);
    let lim = |l: AccountLimit| i32::try_from(limits.get(l)).unwrap_or(i32::MAX);
    Ok(UploadQuota {
        account_id: ids::to_text(owner),
        pending: int(pending),
        pending_max: (!caller.owner).then(|| lim(AccountLimit::PendingEmotes)),
        uploads_this_hour: int(hour),
        uploads_per_hour: lim(AccountLimit::UploadsPerHour),
        // The emote rules: fixed, the same for everyone (`EmoteRules`).
        max_bytes: int(i64::try_from(EmoteRules::MAX_BYTES).unwrap_or(i64::MAX)),
        max_side: int(i64::from(EmoteRules::MAX_SIDE)),
        max_frames: int(i64::from(EmoteRules::MAX_FRAMES)),
        max_fps: int(i64::from(EmoteRules::MAX_FPS)),
        max_aspect: int(i64::from(EmoteRules::MAX_ASPECT)),
        max_tall: int(i64::from(EmoteRules::MAX_TALL)),
        instant_approval: crate::karma::has_instant_approval(state, &mut conn, owner).await?,
    })
}

/// Keeps a new upload unlisted by its owner's choice (ADR 0041, amendment 2): usable now, its
/// listing not asked for, so it is not in the review queue and no listing verdict on it moves
/// karma (a removal by staff still costs). Personal use
/// still waits for review. Audited as `emote.approved` by the system, `"via": "keep_unlisted"`;
/// the owner chose it, so nobody is told.
async fn keep_unlisted(tx: &mut PgConnection, emote: &emotes::Emote, owner: Uuid) -> ApiResult<()> {
    let Some(done) = emotes::keep_unlisted(&mut *tx, emote.id)
        .await
        .map_err(db_error)?
    else {
        return Ok(());
    };
    audit::write_for(
        tx,
        &audit::NewEntry {
            actor: None,
            action: "emote.approved",
            target_kind: "emote",
            target_id: &ids::to_text(emote.id),
            before: Some(json!({
                "state": emote.state,
                "public_listing": emote.listing_review,
                "personal_use": emote.personal_review,
            })),
            after: Some(json!({
                "state": done.state,
                "visibility": EmoteVisibility::of(done.private, done.unlisted),
                "public_listing": done.listing_review,
                "listing_requested": false,
                "personal_use": done.personal_review,
                "automatic": true,
                "via": "keep_unlisted",
            })),
        },
        Some(owner),
    )
    .await
    .map_err(db_error)?;
    Ok(())
}

/// An emote file that decoded under the emote rules.
pub(crate) struct CheckedFile {
    pub probe: Probe,
    pub sha256: [u8; 32],
    pub sha_hex: String,
    /// The first frame's hash, as `files.dhash` keeps it.
    pub dhash: i64,
}

/// Decodes `bytes` in full under the emote rules: what every upload and import goes through
/// before anything is stored.
pub(crate) async fn check_file(bytes: &Bytes) -> ApiResult<CheckedFile> {
    // The fixed emote rules apply (the worker checks the same ones again before it makes files).
    let limits = Limits::emote();
    let probe = crate::check_gate::gate()
        .probe(bytes.clone(), limits)
        .await?
        .map_err(|err| media_error_sized(err, &limits, bytes.len()))?;
    let sha256: [u8; 32] = Sha256::digest(bytes).into();
    let sha_hex = sigv4::hex(&sha256);
    // The first frame's hash is what `files.dhash` keeps (always the first entry).
    let dhash = probe.frame_hashes.first().copied().unwrap_or(0);
    // Stored as the bigint with the same bits.
    let dhash = i64::from_ne_bytes(dhash.to_ne_bytes());
    Ok(CheckedFile {
        probe,
        sha256,
        sha_hex,
        dhash,
    })
}

/// `422 blocked`: the file, or a picture that looks like it, is on the emote block list.
pub(crate) fn blocked_image() -> ApiError {
    ApiError::new(
        StatusCode::UNPROCESSABLE_ENTITY,
        "blocked",
        "This image can't be uploaded to cyex.tv.",
    )
}

/// Refuses a checked file the blocklist knows, by its bytes, its pixels or its look. Every frame
/// counts: a blocked image can be the second frame of an animation.
async fn check_blocklist(
    conn: &mut PgConnection,
    sha256: &[u8; 32],
    probe: &Probe,
) -> ApiResult<()> {
    let hashes: Vec<i64> = probe
        .frame_hashes
        .iter()
        .map(|h| i64::from_ne_bytes(h.to_ne_bytes()))
        .collect();
    if blocklist::check_picture(conn, sha256, Some(&probe.pixel_hash), &hashes)
        .await
        .map_err(db_error)?
        .is_some()
    {
        return Err(blocked_image());
    }
    Ok(())
}

/// A file recorded by [`store_file`].
pub(crate) struct StoredFile {
    pub id: Uuid,
    /// Its bytes are new here.
    pub created: bool,
    /// Its original still has to go to storage ([`StoredFile::put_original`]).
    put: bool,
}

impl StoredFile {
    /// Sends the original to storage when it has to go there. Called in the same transaction once
    /// nothing can refuse the upload any more, so a refused one leaves no object behind.
    pub(crate) async fn put_original(
        &self,
        store: &cyex_tv_storage::Store,
        checked: &CheckedFile,
        bytes: &Bytes,
    ) -> ApiResult<()> {
        if !self.put {
            return Ok(());
        }
        store
            .put(
                &original_key(&checked.sha_hex),
                bytes.clone(),
                Put {
                    content_type: checked.probe.format.mime(),
                    cache_control: None,
                },
            )
            .await
            .map_err(|err| {
                tracing::error!(error = %err, "storing an original failed");
                ApiError::unavailable("Uploads aren't available right now.")
            })
    }
}

/// Records a checked file in `tx`, refusing a blocked image first: the file row (reused when the
/// same bytes were seen before), with a transcode job when it is new, was taken along by a
/// deleted account, went missing, failed to transcode before, or has no pictures and no job that
/// makes them. The job takes its turn among those of `owner`. The caller sends the original to
/// storage before it commits ([`StoredFile::put_original`]).
pub(crate) async fn store_file(
    tx: &mut PgConnection,
    store: &cyex_tv_storage::Store,
    checked: &CheckedFile,
    owner: Uuid,
) -> ApiResult<StoredFile> {
    check_blocklist(tx, &checked.sha256, &checked.probe).await?;
    let probe = &checked.probe;
    let side = |v: u32| i32::try_from(v).unwrap_or(i32::MAX);
    let key = original_key(&checked.sha_hex);
    let (file, created) = files::insert_or_get(
        tx,
        &NewFile {
            sha256: &checked.sha256,
            dhash: Some(checked.dhash),
            mime: probe.format.mime(),
            width: side(probe.width),
            height: side(probe.height),
            frame_count: side(probe.frames),
            storage_key: &key,
        },
    )
    .await
    .map_err(db_error)?;
    // Once more, now that a takedown of the file waits for this one or has ended.
    check_blocklist(tx, &checked.sha256, &checked.probe).await?;
    // The same bytes as a file a deleted account took along: store and transcode it again.
    let revived = !created
        && file.purged_at.is_some()
        && files::revive(tx, file.id).await.map_err(db_error)?;
    // Bytes we know whose original is gone from storage (it moved, or lost it): store it and make
    // the files again, and forget the old files until they are.
    let lost = !created && !revived && {
        let gone = |err| {
            tracing::error!(error = %err, "checking an emote file in storage failed");
            ApiError::unavailable("Uploads aren't available right now.")
        };
        !store.exists(&key).await.map_err(gone)?
    };
    if lost {
        files::set_variants(tx, file.id, &json!([]))
            .await
            .map_err(db_error)?;
    }
    // An earlier upload of these bytes failed to transcode: try again.
    let retry = !created
        && !revived
        && !lost
        && files::clear_failed(tx, file.id).await.map_err(db_error)?;
    let put = created
        || revived
        || lost
        || retry
        || files::lacks_pictures(tx, &file).await.map_err(db_error)?;
    if put {
        jobs::enqueue_turn(
            tx,
            TRANSCODE_JOB,
            &json!({
                "file_id": ids::to_text(file.id),
            }),
            5,
            owner,
        )
        .await
        .map_err(db_error)?;
    }
    // Kept for the duplicate check; older files get theirs when the same bytes come again.
    files::set_pixel_hash(tx, file.id, &probe.pixel_hash)
        .await
        .map_err(db_error)?;
    Ok(StoredFile {
        id: file.id,
        created,
        put,
    })
}

/// The same picture as someone else's emote: the same file or the same decoded pixels.
pub fn duplicate_emote(matches: Vec<cyex_tv_shared::model::SimilarEmote>) -> ApiError {
    ApiError::new(
        StatusCode::CONFLICT,
        "duplicate_emote",
        "This image is already an emote on cyex.tv, so it can't be uploaded again.",
    )
    .with_matches(matches)
}

/// A picture at least 90% like someone else's emote: the upload waits for a second go.
pub fn looks_like_existing(matches: Vec<cyex_tv_shared::model::SimilarEmote>) -> ApiError {
    ApiError::new(
        StatusCode::CONFLICT,
        "looks_like_existing",
        "This looks like an existing emote. Upload it anyway if it is your own work.",
    )
    .with_matches(matches)
}

/// Refuses an upload that is identical to an emote of someone else, and pauses one that looks
/// like it (90% or more) until it is sent again with `upload_anyway`. One query, no writes.
/// Your own emotes (the owner's and the uploader's) and the seasonal original's family don't
/// count (`original`). Only emotes anyone can see are named.
async fn check_similar(
    state: &AppState,
    conn: &mut PgConnection,
    own: &[Uuid],
    checked: &CheckedFile,
    original: Option<Uuid>,
    upload_anyway: bool,
) -> ApiResult<()> {
    let found = similar::find(
        conn,
        &similar::Lookup {
            sha256: &checked.sha256,
            pixel_hash: Some(&checked.probe.pixel_hash),
            dhash: Some(checked.dhash),
            own,
            related_to: original,
            reveal_all: false,
            limit: similar::MATCHES_MAX,
        },
    )
    .await
    .map_err(db_error)?;
    let identical = found.iter().any(|m| m.identical);
    if found.is_empty() || (upload_anyway && !identical) {
        return Ok(());
    }
    let shown: Vec<similar::Match> = found.into_iter().filter(|m| m.listed).collect();
    let matches = crate::review::similar_emotes(state, conn, &shown).await?;
    Err(if identical {
        duplicate_emote(matches)
    } else {
        looks_like_existing(matches)
    })
}

/// Denies personal use of a new emote wider than 3:1 (ADR 0043), with no reviewer, audited as
/// `emote.approvals_changed` (`"automatic": true`, `"via": "shape"`).
pub(crate) async fn deny_wide_personal(
    tx: &mut PgConnection,
    emote_id: Uuid,
    owner: Option<Uuid>,
) -> ApiResult<()> {
    let Some(done) =
        emotes::deny_personal_automatically(tx, emote_id, emotes::TOO_WIDE_FOR_PERSONAL)
            .await
            .map_err(db_error)?
    else {
        return Ok(());
    };
    audit::write_for(
        tx,
        &audit::NewEntry {
            actor: None,
            action: "emote.approvals_changed",
            target_kind: "emote",
            target_id: &ids::to_text(emote_id),
            before: Some(json!({ "personal_use": "pending" })),
            after: Some(json!({
                "personal_use": done.personal_review,
                "reason": emotes::TOO_WIDE_FOR_PERSONAL,
                "automatic": true,
                "via": "shape",
            })),
        },
        owner,
    )
    .await
    .map_err(db_error)?;
    Ok(())
}

pub async fn upload(state: &AppState, caller: &Caller, input: Upload) -> ApiResult<Emote> {
    let blocked = crate::name_settings::blocked_now(state).await?;
    let name = member_name(input.name.trim(), &blocked)?.to_owned();
    let tags = clean_tags(&input.tags)?;
    let Some(store) = state.store.clone() else {
        return Err(ApiError::unavailable("Uploads aren't available right now."));
    };

    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let owner = match input
        .owner_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(raw) => parse_id(raw)?,
        None => caller.account_id,
    };
    let for_someone = owner != caller.account_id;
    if for_someone
        && !crate::editors::has_emote_flag(
            &mut conn,
            owner,
            caller.account_id,
            EditorPermission::EmoteUpload,
        )
        .await?
    {
        return Err(forbidden(
            "To upload for another account, you must be an editor with the upload permission on all sets.",
        ));
    }
    may_upload(&mut conn, caller).await?;
    if input.flags.unlisted
        && !input.flags.private
        && !crate::catalog::holds_any(
            &mut conn,
            caller,
            &[permissions::EMOTES_FLAGS, permissions::EMOTES_EDIT_ANY],
        )
        .await?
    {
        return Err(unlisted_staff_only());
    }
    if for_someone
        && accounts::get(&mut conn, owner)
            .await
            .map_err(db_error)?
            .is_none_or(|a| a.restricted_at.is_some())
    {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "restricted",
            "That account can't upload right now, so editors can't upload for it either.",
        ));
    }
    if input.flags.keep_unlisted
        && !crate::karma::has_instant_approval(state, &mut conn, owner).await?
    {
        return Err(keep_unlisted_not_allowed());
    }
    let allowed = Allowed {
        mine: state.limits.load_on(&mut conn, caller.account_id).await,
        theirs: state.limits.load_on(&mut conn, owner).await,
    };
    // Checked early so a refused upload isn't decoded, and again under the lock below. One
    // snapshot for both checks: read separately, an upload committing between them could be
    // counted by the pending check but not the hourly one, refusing with `too_many_pending`
    // where `rate_limited` is the answer.
    let mut early = conn.begin().await.map_err(sqlx_error)?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(&mut *early)
        .await
        .map_err(sqlx_error)?;
    hourly_limit(&mut early, caller, owner, &allowed).await?;
    pending_limit(&mut early, caller, owner, for_someone, &allowed).await?;
    early.rollback().await.map_err(sqlx_error)?;
    drop(conn);
    // A seasonal version (ADR 0063): who may make links, the season and the original are
    // checked before the file is decoded; the link is made in the upload's transaction.
    let seasonal = match &input.seasonal {
        Some(s) => {
            Some(crate::seasonal::check_upload(state, caller, &s.ip, &s.season, &s.original).await?)
        }
        None => None,
    };

    let checked = check_file(&input.file).await?;
    let probe = &checked.probe;

    let _turn = storing_turn().await?;
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    // A blocked image is refused as blocked, before the duplicate check could name a taken-down
    // copy of it; `store_file` checks again in the transaction.
    check_blocklist(&mut conn, &checked.sha256, probe).await?;
    check_similar(
        state,
        &mut conn,
        &[owner, caller.account_id],
        &checked,
        seasonal.as_ref().map(|s| s.original),
        input.upload_anyway,
    )
    .await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    // Two uploads at once could both pass the early check; under this lock the second one sees
    // the first.
    emotes::lock_upload_quota(&mut tx, &[caller.account_id, owner])
        .await
        .map_err(db_error)?;
    hourly_limit(&mut tx, caller, owner, &allowed).await?;
    pending_limit(&mut tx, caller, owner, for_someone, &allowed).await?;
    let file = store_file(&mut tx, &store, &checked, owner).await?;
    let emote = emotes::create(
        &mut tx,
        &NewEmote {
            owner_account_id: owner,
            file_id: Some(file.id),
            name: &name,
            animated: probe.animated,
            zero_width: input.flags.zero_width,
            private: input.flags.private,
            unlisted: input.flags.unlisted && !input.flags.private,
            nsfw: false,
        },
    )
    .await
    .map_err(db_error)?;
    if !tags.is_empty() {
        emotes::set_tags(&mut tx, emote.id, &tags)
            .await
            .map_err(db_error)?;
    }
    if input.country.is_some() {
        emotes::set_upload_country(&mut tx, emote.id, input.country.as_deref())
            .await
            .map_err(db_error)?;
    }
    // Personal emotes can't be wider than 3:1 (ADR 0043): personal use is denied at once.
    if emotes::too_wide_for_personal(probe.width, probe.height) {
        deny_wide_personal(&mut tx, emote.id, Some(owner)).await?;
    }
    if for_someone {
        emotes::set_uploader(&mut tx, emote.id, caller.account_id)
            .await
            .map_err(db_error)?;
        audit::write_for(
            &mut tx,
            &audit::NewEntry {
                actor: Some(caller.account_id),
                action: "emote.uploaded",
                target_kind: "emote",
                target_id: &ids::to_text(emote.id),
                before: None,
                after: Some(json!({
                    "name": name,
                    "owner_id": ids::to_text(owner),
                    "uploaded_by": ids::to_text(caller.account_id),
                    "via": "account_editor",
                })),
            },
            Some(owner),
        )
        .await
        .map_err(db_error)?;
    }
    if let Some(link) = &seasonal {
        crate::seasonal::link_upload(
            &mut tx,
            caller,
            emote.id,
            link,
            &checked.sha256,
            checked.dhash,
        )
        .await?;
    }
    // Any upload starts the owner's decay clock again (ADR 0041, amendment 2).
    crate::karma::upload_made(state, &mut tx, owner).await?;
    // Every seasonal version is approved by hand (ADR 0063): its listing goes to the review
    // queue whatever the owner's standing.
    let via = if seasonal.is_some() {
        None
    } else {
        crate::karma::instant_approval_via(state, &mut tx, owner).await?
    };
    if input.flags.keep_unlisted && via.is_none() {
        return Err(keep_unlisted_not_allowed());
    }
    // After the last refusal, and before the campaign rules lock rows other people wait for.
    file.put_original(&store, &checked, &input.file).await?;
    // Campaign trigger rules on `emotes.uploaded` (ADR 0060), in a savepoint of the upload's
    // transaction: a failing rule is logged and rolled back, and the upload carries on.
    crate::campaign_rules::emotes_uploaded(&mut tx, owner, probe.animated, for_someone).await;
    if input.flags.keep_unlisted {
        keep_unlisted(&mut tx, &emote, owner).await?;
    }
    // Instant approval (ADR 0041): an owner whose karma is at the threshold, or whom staff gave
    // the flag, gets the public listing approved now, with no reviewer (it earns nothing);
    // personal use still waits for review. Audited as `emote.approved` by the system, `"via":
    // "karma"` or `"instant_approval"`.
    else if let Some(via) = via
        && let Some(done) = emotes::auto_approve_listing(&mut tx, emote.id)
            .await
            .map_err(db_error)?
    {
        let visibility = EmoteVisibility::of(done.private, done.unlisted);
        audit::write_for(
            &mut tx,
            &audit::NewEntry {
                actor: None,
                action: "emote.approved",
                target_kind: "emote",
                target_id: &ids::to_text(emote.id),
                before: Some(json!({
                    "state": emote.state,
                    "public_listing": emote.listing_review,
                    "personal_use": emote.personal_review,
                })),
                after: Some(json!({
                    "state": done.state,
                    "visibility": visibility,
                    "public_listing": done.listing_review,
                    "personal_use": done.personal_review,
                    "automatic": true,
                    "via": via,
                })),
            },
            Some(owner),
        )
        .await
        .map_err(db_error)?;
        crate::account::notify(
            &mut tx,
            owner,
            "emote.approved",
            &json!({
                "emote_id": ids::to_text(emote.id),
                "name": done.name,
                "visibility": visibility,
                "public_listing": done.listing_review,
                "personal_use": done.personal_review,
                "automatic": true,
            }),
        )
        .await?;
    }
    tx.commit().await.map_err(sqlx_error)?;
    tracing::info!(
        emote = %ids::to_text(emote.id),
        sha256 = %checked.sha_hex,
        reused = !file.created,
        format = probe.format.mime(),
        frames = probe.frames,
        "emote uploaded"
    );

    let rows = reads::emotes(&mut conn, &[emote.id])
        .await
        .map_err(db_error)?;
    let mut built = views::emotes(&mut conn, &rows, &state.cdn_url)
        .await
        .map_err(db_error)?;
    built.pop().ok_or_else(ApiError::internal)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decoder_errors_stay_in_the_logs() {
        let err = media_error(MediaError::Invalid(
            "png: chunk IDAT at offset 0x1f crc mismatch".into(),
        ));
        assert_eq!(err.code, "invalid_image");
        assert_eq!(err.message, INVALID_IMAGE);
        assert!(!err.message.contains("IDAT"));
    }

    #[test]
    fn the_pending_refusal_says_how_many_wait() {
        let err = too_many_pending(20, false);
        assert_eq!(err.code, "too_many_pending");
        assert_eq!(err.status, StatusCode::CONFLICT);
        assert_eq!(
            err.message,
            "You already have 20 emotes pending review. Wait until some are reviewed before uploading more."
        );
        assert!(
            too_many_pending(1, true)
                .message
                .starts_with("That account already has 1 emote pending")
        );
    }

    #[test]
    fn tags_split_on_commas() {
        assert_eq!(
            split_tags(Some(" pog, funny ,,cat ")),
            ["pog", "funny", "cat"]
        );
        assert!(split_tags(None).is_empty());
    }

    #[test]
    fn flags_parse_like_a_form() {
        for on in ["true", "TRUE", " 1 ", "on"] {
            assert_eq!(parse_flag(on), Some(true), "{on}");
        }
        for off in ["false", "0", "off", "", "  "] {
            assert_eq!(parse_flag(off), Some(false), "{off:?}");
        }
        assert_eq!(parse_flag("yes"), None);
        assert_eq!(parse_flag("2"), None);
        assert_eq!(
            Flags::default(),
            Flags {
                zero_width: false,
                private: false,
                unlisted: false,
                keep_unlisted: false,
            }
        );
    }

    #[test]
    fn media_errors_map_to_http() {
        assert_eq!(
            media_error(MediaError::Unsupported("x".into())).status,
            StatusCode::UNSUPPORTED_MEDIA_TYPE
        );
        assert_eq!(too_large().status, StatusCode::PAYLOAD_TOO_LARGE);
        assert_eq!(too_large().message, "File exceeds the 8 MB upload limit.");
        assert_eq!(
            too_large_for(&Limits::default()).message,
            "File exceeds the 5 MB upload limit."
        );
        assert_eq!(
            media_error(MediaError::Invalid("x".into())).code,
            "invalid_image"
        );
    }

    #[test]
    fn dhash_round_trips_through_bigint() {
        for v in [0u64, 1, u64::MAX, 0x8000_0000_0000_0000] {
            let stored = i64::from_ne_bytes(v.to_ne_bytes());
            assert_eq!(u64::from_ne_bytes(stored.to_ne_bytes()), v);
        }
    }
}
