//! Animated offline screens (ADR 0093): opening and finalizing an upload, and the public lookup.
//! The logic is in `crate::offline_screens`.

use std::collections::BTreeMap;

use axum::Json;
use axum::extract::rejection::JsonRejection;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use cyex_tv_auth::AuthError;
use cyex_tv_shared::error::{ApiError, ApiResult, ErrorBody};
use cyex_tv_shared::model::{ChannelOfflineScreenResult, MyOfflineScreens, Platform};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::errors::bad;
use crate::offline_screens;
use crate::routes::v1::{ReadCache, cached, no_app_scope, platform};
use crate::state::{AppState, MaybeCaller};

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(create_upload))
        .routes(routes!(finalize_upload))
        .routes(routes!(get_channel_screen))
}

/// The file about to be uploaded.
#[derive(Clone, Debug, Deserialize, ToSchema)]
pub struct NewOfflineScreenUpload {
    /// The file's exact length in bytes, at most 104857600. Signed into the URL.
    pub size: u64,
    /// `video/mp4`, `video/quicktime`, `video/webm`, `image/gif`, `image/png`, `image/webp` or
    /// `image/jpeg`. Signed into the URL.
    pub content_type: String,
}

/// Where to send the bytes.
#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct OfflineScreenUpload {
    /// The screen's ID, for `POST /v1/me/offline-screen/uploads/{id}/finalize`.
    pub id: String,
    /// Always `PUT`.
    pub method: String,
    /// The presigned address; send the file as the whole body.
    pub url: String,
    /// Headers to send exactly as given (`content-type`, `content-length`).
    pub headers: BTreeMap<String, String>,
    /// Upload and finalize before this (30 minutes).
    pub expires_at: String,
}

/// Start uploading an offline screen (subscribers, ADR 0093).
///
/// Send the file with `PUT` to `url` with exactly `headers`, then call
/// `POST /v1/me/offline-screen/uploads/{id}/finalize`. MP4, QuickTime, WebM, GIF, PNG, WebP or
/// JPEG, up to 100 MB; 1 to 15 seconds when it moves; 1280x720 to 3840x2160, either way round.
/// One upload at a time and at most 5 in 24 hours. Website session only.
#[utoipa::path(
    post,
    path = "/v1/me/offline-screen/uploads",
    operation_id = "create_offline_screen_upload",
    tag = "offline-screens",
    request_body = NewOfflineScreenUpload,
    responses(
        (status = 201, description = "Presigned upload details.", body = OfflineScreenUpload),
        (status = 400, description = "`bad_form`.", body = ErrorBody),
        (status = 401, description = "`signed_out`.", body = ErrorBody),
        (status = 403, description = "`subscription_required`, `offline_screen_restricted` (staff stopped your uploads; the message says until when), `insufficient_scope` or `bad_origin`.", body = ErrorBody),
        (status = 409, description = "`upload_in_progress`: another one is being uploaded or converted.", body = ErrorBody),
        (status = 413, description = "`too_large`: over 100 MB (`details`).", body = ErrorBody),
        (status = 415, description = "`unsupported_media_type`.", body = ErrorBody),
        (status = 429, description = "`rate_limited`: 5 uploads in 24 hours, or the per-IP limit.", body = ErrorBody),
        (status = 501, description = "`offline_screens_off`: this server has no offline screens.", body = ErrorBody)
    )
)]
async fn create_upload(
    State(state): State<AppState>,
    MaybeCaller(caller): MaybeCaller,
    body: Result<Json<NewOfflineScreenUpload>, JsonRejection>,
) -> ApiResult<(StatusCode, Json<OfflineScreenUpload>)> {
    let caller = caller.ok_or_else(|| ApiError::from(AuthError::SignedOut))?;
    no_app_scope(&caller)?;
    crate::linked_accounts::may_upload(&caller)?;
    let Json(body) = body.map_err(|_| bad("bad_form", "Send JSON: { size, content_type }."))?;
    let up = offline_screens::open(&state, &caller, body.size, body.content_type.trim()).await?;
    Ok((
        StatusCode::CREATED,
        Json(OfflineScreenUpload {
            id: up.id,
            method: "PUT".to_owned(),
            url: up.url,
            headers: up.headers.into_iter().collect(),
            expires_at: crate::views::time(up.expires_at),
        }),
    ))
}

/// Finalize an offline screen upload: the file is checked and converted next.
///
/// Only the stored size is compared here. The screen is `checking`, then `converting`, then
/// `ready` (it becomes your screen) or `failed` (`error_code`, `error`): poll
/// `myOfflineScreens`.
#[utoipa::path(
    post,
    path = "/v1/me/offline-screen/uploads/{id}/finalize",
    operation_id = "finalize_offline_screen_upload",
    tag = "offline-screens",
    params(("id" = String, Path, description = "Upload ID.")),
    responses(
        (status = 202, description = "Accepted.", body = MyOfflineScreens),
        (status = 401, description = "`signed_out`.", body = ErrorBody),
        (status = 403, description = "`subscription_required`, `offline_screen_restricted`, `insufficient_scope` or `bad_origin`.", body = ErrorBody),
        (status = 404, description = "`not_found`: no such upload of yours.", body = ErrorBody),
        (status = 409, description = "`upload_missing` (nothing was PUT yet) or `already_finalized`.", body = ErrorBody),
        (status = 410, description = "`upload_expired`: start a new upload.", body = ErrorBody),
        (status = 422, description = "`size_mismatch`: the upload is discarded.", body = ErrorBody),
        (status = 501, description = "`offline_screens_off`.", body = ErrorBody),
        (status = 503, description = "`unavailable`: storage isn't reachable.", body = ErrorBody)
    )
)]
async fn finalize_upload(
    State(state): State<AppState>,
    MaybeCaller(caller): MaybeCaller,
    Path(id): Path<String>,
) -> ApiResult<(StatusCode, Json<MyOfflineScreens>)> {
    let caller = caller.ok_or_else(|| ApiError::from(AuthError::SignedOut))?;
    no_app_scope(&caller)?;
    let mine = offline_screens::finalize(&state, &caller, &id).await?;
    Ok((StatusCode::ACCEPTED, Json(mine)))
}

/// The screen a channel shows while it is offline (ADR 0093), for chat clients.
///
/// `screen` is null for an unknown channel, one without a screen, a lapsed subscription, a
/// blocked account, or a platform the channel switched off. `files` are MP4 without sound, largest
/// first, empty when the screen is a still (`animated` false): show `poster_url`. With `flashing`,
/// or when the viewer prefers reduced motion, show the poster and play only on request. Ask only
/// when an offline channel is opened, without credentials, and keep the platform's own picture on
/// any failure. Public and shared-cacheable for 30 s; the files never change under one address.
#[utoipa::path(
    get,
    path = "/v1/offline-screens/{platform}/{channel_id}",
    tag = "offline-screens",
    params(
        ("platform" = Platform, Path, description = "`twitch` or `kick`."),
        ("channel_id" = String, Path, description = "The broadcaster's platform user ID.")
    ),
    responses(
        (status = 200, body = ChannelOfflineScreenResult),
        (status = 304, description = "Not modified."),
        (status = 400, description = "`unknown_platform`.", body = ErrorBody)
    )
)]
async fn get_channel_screen(
    State(state): State<AppState>,
    Path((raw, channel_id)): Path<(String, String)>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let screen = offline_screens::channel(&state, platform(&raw)?, &channel_id).await?;
    cached(
        &headers,
        &ChannelOfflineScreenResult { screen },
        ReadCache::OFFLINE_SCREEN,
    )
}
